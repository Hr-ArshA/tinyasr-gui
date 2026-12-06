use crate::settings::{AppSettings, InjectionMethod, TypingMode};
use anyhow::{Result, anyhow};
use std::thread;
use std::time::Duration;
use x11rb::CURRENT_TIME;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, Keycode, Keysym, Window,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveWindowInfo {
    pub window_id: u32,
    pub title: String,
    pub wm_class: String,
    pub pid: Option<u32>,
    pub is_self: bool,
}

impl ActiveWindowInfo {
    pub fn is_terminal(&self) -> bool {
        let c = self.wm_class.to_ascii_lowercase();
        [
            "terminal",
            "konsole",
            "kitty",
            "alacritty",
            "wezterm",
            "xterm",
            "urxvt",
            "foot",
            "tilix",
            "terminator",
            "ghostty",
            "yakuake",
        ]
        .iter()
        .any(|t| c.contains(t))
    }

    pub fn display_label(&self) -> String {
        if self.is_self {
            return "TinyASR Window (Focus another app to write there)".to_string();
        }
        if !self.title.is_empty() && !self.wm_class.is_empty() {
            format!("{} ({})", truncate_str(&self.title, 44), self.wm_class)
        } else if !self.title.is_empty() {
            truncate_str(&self.title, 52)
        } else if !self.wm_class.is_empty() {
            self.wm_class.clone()
        } else {
            "Active Desktop Window".to_string()
        }
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let head: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

pub struct X11Typer {
    conn: RustConnection,
    root: Window,
    scratch_keycodes: [Keycode; 2],
    scratch_idx: usize,
    keysyms_per_keycode: u8,
    orig_scratch_syms: [Vec<Keysym>; 2],
    backspace_kc: Keycode,
    ctrl_kc: Keycode,
    shift_kc: Keycode,
    v_kc: Keycode,
    self_pid: u32,
}

impl X11Typer {
    pub fn connect() -> Result<Self> {
        let (conn, screen_num) = RustConnection::connect(None)
            .map_err(|e| anyhow!("Could not connect to X11 display: {e}"))?;
        let setup = conn.setup();
        let screen = setup
            .roots
            .get(screen_num)
            .ok_or_else(|| anyhow!("No X11 screen found"))?;
        let root = screen.root;

        let min_kc = setup.min_keycode;
        let max_kc = setup.max_keycode;
        let count = max_kc.saturating_sub(min_kc).saturating_add(1);
        let map = conn
            .get_keyboard_mapping(min_kc, count)?
            .reply()
            .map_err(|e| anyhow!("Failed to read X11 keyboard mapping: {e}"))?;

        let kpk = map.keysyms_per_keycode.max(1) as usize;
        let mut empty_kcs = Vec::new();
        let mut backspace_kc = None;
        let mut ctrl_kc = None;
        let mut shift_kc = None;
        let mut v_kc = None;

        for idx in 0..(count as usize) {
            let kc = min_kc.wrapping_add(idx as u8);
            let slice = &map.keysyms[idx * kpk..((idx + 1) * kpk).min(map.keysyms.len())];
            if slice.iter().all(|&sym| sym == 0) && kc >= 120 {
                empty_kcs.push(kc);
            }
            for &sym in slice {
                match sym {
                    0xff08 if backspace_kc.is_none() => backspace_kc = Some(kc),
                    0xffe3 | 0xffe4 if ctrl_kc.is_none() => ctrl_kc = Some(kc),
                    0xffe1 | 0xffe2 if shift_kc.is_none() => shift_kc = Some(kc),
                    0x0076 | 0x0056 if v_kc.is_none() => v_kc = Some(kc),
                    _ => {}
                }
            }
        }

        // Pick two high keycodes for layout-independent Unicode injection (save original mapping for clean restore)
        let kc_a = empty_kcs
            .iter()
            .rev()
            .copied()
            .next()
            .unwrap_or(max_kc.saturating_sub(1));
        let kc_b = empty_kcs
            .iter()
            .rev()
            .copied()
            .nth(1)
            .unwrap_or(max_kc.saturating_sub(2));

        let orig_for = |kc: Keycode| -> Vec<Keysym> {
            let i = (kc - min_kc) as usize;
            map.keysyms
                .get(i * kpk..(i + 1) * kpk)
                .map(|s| s.to_vec())
                .unwrap_or_else(|| vec![0; kpk])
        };

        Ok(Self {
            conn,
            root,
            scratch_keycodes: [kc_a, kc_b],
            scratch_idx: 0,
            keysyms_per_keycode: map.keysyms_per_keycode.max(4),
            orig_scratch_syms: [orig_for(kc_a), orig_for(kc_b)],
            backspace_kc: backspace_kc.unwrap_or(22),
            ctrl_kc: ctrl_kc.unwrap_or(37),
            shift_kc: shift_kc.unwrap_or(50),
            v_kc: v_kc.unwrap_or(55),
            self_pid: std::process::id(),
        })
    }

    pub fn query_active_window(&self) -> ActiveWindowInfo {
        let mut win = self.active_window_id().unwrap_or(0);
        if win == 0
            && let Ok(cookie) = self.conn.get_input_focus()
            && let Ok(reply) = cookie.reply()
        {
            win = reply.focus;
        }
        if win == 0 || win == 1 {
            return ActiveWindowInfo::default();
        }

        let pid = self.window_pid(win);
        let title = self.window_title(win);
        let wm_class = self.window_class(win);
        let is_self = pid == Some(self.self_pid)
            || wm_class.to_ascii_lowercase().contains("tinyasr")
            || title.contains("TinyASR Studio");

        ActiveWindowInfo {
            window_id: win,
            title,
            wm_class,
            pid,
            is_self,
        }
    }

    fn active_window_id(&self) -> Option<Window> {
        let atom = self
            .conn
            .intern_atom(false, b"_NET_ACTIVE_WINDOW")
            .ok()?
            .reply()
            .ok()?
            .atom;
        let prop = self
            .conn
            .get_property(false, self.root, atom, AtomEnum::WINDOW, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        prop.value32()?.next().filter(|&w| w != 0)
    }

    fn window_pid(&self, mut win: Window) -> Option<u32> {
        let pid_atom = self
            .conn
            .intern_atom(false, b"_NET_WM_PID")
            .ok()?
            .reply()
            .ok()?
            .atom;
        for _ in 0..4 {
            if let Ok(c) = self
                .conn
                .get_property(false, win, pid_atom, AtomEnum::CARDINAL, 0, 1)
                && let Ok(r) = c.reply()
                && let Some(mut v) = r.value32()
                && let Some(pid) = v.next()
                && pid > 0
            {
                return Some(pid);
            }
            let tree = self.conn.query_tree(win).ok()?.reply().ok()?;
            if tree.parent == 0 || tree.parent == self.root {
                break;
            }
            win = tree.parent;
        }
        None
    }

    fn window_title(&self, win: Window) -> String {
        if let Ok(net_wm_name) = self.conn.intern_atom(false, b"_NET_WM_NAME")
            && let Ok(net_wm_name) = net_wm_name.reply()
            && let Ok(utf8) = self.conn.intern_atom(false, b"UTF8_STRING")
            && let Ok(utf8) = utf8.reply()
            && let Ok(prop) = self
                .conn
                .get_property(false, win, net_wm_name.atom, utf8.atom, 0, 256)
            && let Ok(reply) = prop.reply()
            && !reply.value.is_empty()
        {
            return String::from_utf8_lossy(&reply.value).trim().to_string();
        }
        if let Ok(prop) =
            self.conn
                .get_property(false, win, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 256)
            && let Ok(reply) = prop.reply()
            && !reply.value.is_empty()
        {
            return String::from_utf8_lossy(&reply.value).trim().to_string();
        }
        String::new()
    }

    fn window_class(&self, mut win: Window) -> String {
        for _ in 0..4 {
            if let Ok(prop) = self.conn.get_property(
                false,
                win,
                AtomEnum::WM_CLASS,
                AtomEnum::STRING,
                0,
                128,
            ) && let Ok(reply) = prop.reply()
                && !reply.value.is_empty()
            {
                let parts: Vec<&str> = reply
                    .value
                    .split(|&b| b == 0)
                    .filter_map(|s| std::str::from_utf8(s).ok())
                    .filter(|s| !s.is_empty())
                    .collect();
                if let Some(&cls) = parts.last() {
                    return cls.to_string();
                }
            }
            let Ok(cookie) = self.conn.query_tree(win) else {
                break;
            };
            let Ok(tree) = cookie.reply() else {
                break;
            };
            if tree.parent == 0 || tree.parent == self.root {
                break;
            }
            win = tree.parent;
        }
        String::new()
    }

    pub fn send_backspaces(&mut self, count: usize, delay_ms: u64) -> Result<()> {
        for _ in 0..count {
            self.conn.xtest_fake_input(
                KEY_PRESS_EVENT,
                self.backspace_kc,
                CURRENT_TIME,
                self.root,
                0,
                0,
                0,
            )?;
            self.conn.xtest_fake_input(
                KEY_RELEASE_EVENT,
                self.backspace_kc,
                CURRENT_TIME,
                self.root,
                0,
                0,
                0,
            )?;
            self.conn.flush()?;
            if delay_ms > 0 {
                thread::sleep(Duration::from_millis(delay_ms.min(12)));
            }
        }
        Ok(())
    }

    pub fn type_unicode_str(&mut self, text: &str, delay_ms: u64) -> Result<()> {
        let kpk = self.keysyms_per_keycode as usize;
        for ch in text.chars() {
            let sym = char_to_keysym(ch);
            let kc = self.scratch_keycodes[self.scratch_idx];
            self.scratch_idx = (self.scratch_idx + 1) % self.scratch_keycodes.len();

            // Fill all columns/groups with `sym` so active XKB layout (EN, FA, RU, AR) never alters the character
            let syms = vec![sym; kpk];
            self.conn
                .change_keyboard_mapping(1, kc, self.keysyms_per_keycode, &syms)?;
            self.conn.sync()?;

            self.conn
                .xtest_fake_input(KEY_PRESS_EVENT, kc, CURRENT_TIME, self.root, 0, 0, 0)?;
            self.conn
                .xtest_fake_input(KEY_RELEASE_EVENT, kc, CURRENT_TIME, self.root, 0, 0, 0)?;
            self.conn.sync()?;

            let wait = delay_ms.max(2);
            thread::sleep(Duration::from_millis(wait));
        }
        Ok(())
    }

    pub fn send_paste_shortcut(&mut self, is_terminal: bool) -> Result<()> {
        self.conn.xtest_fake_input(
            KEY_PRESS_EVENT,
            self.ctrl_kc,
            CURRENT_TIME,
            self.root,
            0,
            0,
            0,
        )?;
        if is_terminal {
            self.conn.xtest_fake_input(
                KEY_PRESS_EVENT,
                self.shift_kc,
                CURRENT_TIME,
                self.root,
                0,
                0,
                0,
            )?;
        }
        self.conn.xtest_fake_input(
            KEY_PRESS_EVENT,
            self.v_kc,
            CURRENT_TIME,
            self.root,
            0,
            0,
            0,
        )?;
        self.conn.xtest_fake_input(
            KEY_RELEASE_EVENT,
            self.v_kc,
            CURRENT_TIME,
            self.root,
            0,
            0,
            0,
        )?;
        if is_terminal {
            self.conn.xtest_fake_input(
                KEY_RELEASE_EVENT,
                self.shift_kc,
                CURRENT_TIME,
                self.root,
                0,
                0,
                0,
            )?;
        }
        self.conn.xtest_fake_input(
            KEY_RELEASE_EVENT,
            self.ctrl_kc,
            CURRENT_TIME,
            self.root,
            0,
            0,
            0,
        )?;
        self.conn.sync()?;
        Ok(())
    }
}

impl Drop for X11Typer {
    fn drop(&mut self) {
        for (i, &kc) in self.scratch_keycodes.iter().enumerate() {
            let orig = &self.orig_scratch_syms[i];
            if !orig.is_empty() {
                let _ = self
                    .conn
                    .change_keyboard_mapping(1, kc, orig.len() as u8, orig);
            }
        }
        let _ = self.conn.flush();
    }
}

pub fn char_to_keysym(ch: char) -> Keysym {
    match ch {
        '\n' | '\r' => 0xff0d, // XK_Return
        '\t' => 0xff09,        // XK_Tab
        '\u{0008}' => 0xff08,  // XK_BackSpace
        c if (' '..='~').contains(&c) => c as u32,
        c if ('\u{00a0}'..='\u{00ff}').contains(&c) => c as u32,
        c => 0x0100_0000 | (c as u32),
    }
}

/// Formats `tinyasr::Word` items respecting `word.join` (no leading space for CJK / Khmer sub-word units).
pub fn format_words(words: &[tinyasr::Word], strip_period: bool) -> String {
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        if i > 0 && !w.join {
            out.push(' ');
        }
        out.push_str(&w.text);
    }
    if strip_period {
        for mark in ['.', '。', '۔'] {
            if out.ends_with(mark) && !out.ends_with("...") {
                out.pop();
                break;
            }
        }
    }
    out
}

/// Manages incremental typing into external applications (both CommittedPhrases and LiveStreaming modes).
pub struct DictationInjector {
    x11: Option<X11Typer>,
    clipboard: Option<arboard::Clipboard>,
    live_typed_chars: Vec<char>,
}

impl DictationInjector {
    pub fn new() -> Self {
        Self {
            x11: X11Typer::connect().ok(),
            clipboard: arboard::Clipboard::new().ok(),
            live_typed_chars: Vec::new(),
        }
    }

    pub fn active_window(&self) -> ActiveWindowInfo {
        self.x11
            .as_ref()
            .map(|x| x.query_active_window())
            .unwrap_or_default()
    }

    pub fn reset_session(&mut self) {
        self.live_typed_chars.clear();
    }

    pub fn on_partial(
        &mut self,
        open: &[tinyasr::Word],
        tail: &[tinyasr::Word],
        settings: &AppSettings,
    ) -> Result<()> {
        if settings.typing_mode != TypingMode::LiveStreaming {
            return Ok(());
        }
        if settings.injection_method == InjectionMethod::ClipboardOnly {
            return Ok(());
        }
        let win = self.active_window();
        if win.is_self {
            return Ok(());
        }

        let mut combined: Vec<tinyasr::Word> = Vec::with_capacity(open.len() + tail.len());
        combined.extend_from_slice(open);
        combined.extend_from_slice(tail);
        let mut new_text = format_words(&combined, false);
        // Strip temporary "..." unfinished pause marker during live streaming so we don't needlessly backspace dots
        if let Some(stripped) = new_text.strip_suffix("...") {
            new_text = stripped.to_string();
        }
        let new_chars: Vec<char> = new_text.chars().collect();
        self.apply_diff(&new_chars, &win, settings)?;
        self.live_typed_chars = new_chars;
        Ok(())
    }

    pub fn on_commit(&mut self, words: &[tinyasr::Word], settings: &AppSettings) -> Result<()> {
        if words.is_empty() {
            return Ok(());
        }
        let mut phrase = format_words(words, settings.strip_trailing_period);
        if phrase.is_empty() {
            return Ok(());
        }
        let ends_cjk = phrase
            .chars()
            .last()
            .is_some_and(|c| matches!(c, '。' | '？' | '！'));
        if settings.trailing_space && !ends_cjk {
            phrase.push(' ');
        }

        if settings.injection_method == InjectionMethod::ClipboardOnly {
            if let Some(cb) = &mut self.clipboard {
                let _ = cb.set_text(phrase.trim_end().to_string());
            }
            self.live_typed_chars.clear();
            return Ok(());
        }

        let win = self.active_window();
        if win.is_self {
            // Still copy to clipboard when TinyASR window itself is focused so user never loses dictated text
            if let Some(cb) = &mut self.clipboard {
                let _ = cb.set_text(phrase.trim_end().to_string());
            }
            self.live_typed_chars.clear();
            return Ok(());
        }

        if settings.typing_mode == TypingMode::LiveStreaming && !self.live_typed_chars.is_empty() {
            let committed_chars: Vec<char> = phrase.chars().collect();
            self.apply_diff(&committed_chars, &win, settings)?;
            self.live_typed_chars.clear();
        } else {
            self.inject_string(&phrase, &win, settings)?;
            self.live_typed_chars.clear();
        }
        Ok(())
    }

    fn apply_diff(
        &mut self,
        target: &[char],
        win: &ActiveWindowInfo,
        settings: &AppSettings,
    ) -> Result<()> {
        let lcp = self
            .live_typed_chars
            .iter()
            .zip(target.iter())
            .take_while(|(a, b)| a == b)
            .count();
        let backspaces = self.live_typed_chars.len().saturating_sub(lcp);
        if backspaces > 0
            && let Some(x11) = &mut self.x11
        {
            x11.send_backspaces(backspaces, settings.keystroke_delay_ms)?;
        }
        if lcp < target.len() {
            let suffix: String = target[lcp..].iter().collect();
            self.inject_string(&suffix, win, settings)?;
        }
        Ok(())
    }

    fn inject_string(
        &mut self,
        text: &str,
        win: &ActiveWindowInfo,
        settings: &AppSettings,
    ) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        match settings.injection_method {
            InjectionMethod::UnicodeKeysym => {
                if let Some(x11) = &mut self.x11 {
                    x11.type_unicode_str(text, settings.keystroke_delay_ms)?;
                }
            }
            InjectionMethod::ClipboardPaste => {
                let prev_clip = self.clipboard.as_mut().and_then(|c| c.get_text().ok());
                if let Some(cb) = &mut self.clipboard {
                    cb.set_text(text.to_string())
                        .map_err(|e| anyhow!("Clipboard error: {e}"))?;
                }
                thread::sleep(Duration::from_millis(18));
                if let Some(x11) = &mut self.x11 {
                    x11.send_paste_shortcut(win.is_terminal())?;
                }
                thread::sleep(Duration::from_millis(45));
                if let (Some(cb), Some(prev)) = (&mut self.clipboard, prev_clip) {
                    let _ = cb.set_text(prev);
                }
            }
            InjectionMethod::ClipboardOnly => {
                if let Some(cb) = &mut self.clipboard {
                    let _ = cb.set_text(text.to_string());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_words_and_joined_units_properly() {
        let ws = vec![
            tinyasr::Word {
                text: "Hello,".into(),
                start: 0.0,
                end: 0.4,
                join: false,
            },
            tinyasr::Word {
                text: "world.".into(),
                start: 0.5,
                end: 0.9,
                join: false,
            },
        ];
        assert_eq!(format_words(&ws, false), "Hello, world.");
        assert_eq!(format_words(&ws, true), "Hello, world");

        let zh = vec![
            tinyasr::Word {
                text: "你".into(),
                start: 0.0,
                end: 0.2,
                join: false,
            },
            tinyasr::Word {
                text: "好。".into(),
                start: 0.2,
                end: 0.5,
                join: true,
            },
        ];
        assert_eq!(format_words(&zh, false), "你好。");
        assert_eq!(format_words(&zh, true), "你好");
    }

    #[test]
    fn unicode_keysym_conversion_covers_ascii_and_persian() {
        assert_eq!(char_to_keysym('A'), 0x41);
        assert_eq!(char_to_keysym('\n'), 0xff0d);
        assert_eq!(char_to_keysym('س'), 0x0100_0000 | ('س' as u32));
    }
}
