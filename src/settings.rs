use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_REPO_URL: &str = "https://github.com/dkaraush/tinyasr";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypingMode {
    /// Types finalized sentences/phrases (`Event::Commit`) at pauses — safe in every app and terminal.
    CommittedPhrases,
    /// Types live streaming words (`Event::Partial`) and refines them via smart BackSpace diffing.
    LiveStreaming,
}

impl TypingMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::CommittedPhrases => "Finalized Phrases (Recommended — Clean & Safe)",
            Self::LiveStreaming => "Live Streaming (Real-Time with Auto-Correction)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InjectionMethod {
    /// X11 XTest with dynamic Unicode keysym mapping (does not touch clipboard).
    UnicodeKeysym,
    /// Temporarily sets clipboard, triggers paste (`Ctrl+V` / `Ctrl+Shift+V` in terminals), and restores clipboard.
    ClipboardPaste,
    /// Copies recognized speech to system clipboard without simulating keystrokes.
    ClipboardOnly,
}

impl InjectionMethod {
    pub fn label(self) -> &'static str {
        match self {
            Self::UnicodeKeysym => "Direct Keyboard Typing (X11 Unicode Keysyms)",
            Self::ClipboardPaste => "Instant Clipboard Paste (Ctrl+V — Best for RTL/CJK)",
            Self::ClipboardOnly => "Copy to Clipboard Only (No Keystrokes)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppSettings {
    // Audio / Microphone
    pub selected_mic: Option<String>,
    pub mic_gain: f32,
    pub noise_gate_db: f32,

    // Speech Recognition (tinyasr) & Model Repository
    pub model_file: String,
    pub language: String,
    pub beam_size: usize,
    pub threads: usize,
    pub low_cpu: bool,
    pub repo_url: String,
    pub custom_models_dir: String,

    // Writing / Text Injection
    pub typing_mode: TypingMode,
    pub injection_method: InjectionMethod,
    pub trailing_space: bool,
    pub strip_trailing_period: bool,
    pub keystroke_delay_ms: u64,

    // Window, Tray & Hotkey
    pub close_to_tray: bool,
    pub start_minimized: bool,
    pub hide_on_start_writing: bool,
    pub global_hotkey_enabled: bool,
    pub global_hotkey: String,
    pub dark_mode: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        let default_threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(1, 4))
            .unwrap_or(2);
        Self {
            selected_mic: None,
            mic_gain: 1.0,
            noise_gate_db: -65.0,
            // Empty on first run: user downloads their chosen model from GitHub first
            model_file: String::new(),
            language: "auto".to_string(),
            beam_size: tinyasr::DEFAULT_BEAM,
            threads: default_threads,
            low_cpu: false,
            repo_url: DEFAULT_REPO_URL.to_string(),
            custom_models_dir: String::new(),
            typing_mode: TypingMode::CommittedPhrases,
            injection_method: InjectionMethod::UnicodeKeysym,
            trailing_space: true,
            strip_trailing_period: false,
            keystroke_delay_ms: 4,
            close_to_tray: true,
            start_minimized: false,
            hide_on_start_writing: true,
            global_hotkey_enabled: true,
            global_hotkey: "Ctrl+Shift+Space".to_string(),
            dark_mode: true,
        }
    }
}

impl AppSettings {
    pub fn config_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("tinyasr-gui").join("settings.json")
    }

    pub fn default_managed_models_dir() -> PathBuf {
        let base = dirs::data_local_dir()
            .or_else(dirs::config_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("tinyasr-gui").join("models")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = fs::read_to_string(&path)
            && let Ok(mut parsed) = serde_json::from_str::<Self>(&raw)
        {
            if parsed.repo_url.trim().is_empty() {
                parsed.repo_url = DEFAULT_REPO_URL.to_string();
            }
            // If `model_file` in old settings does not exist in the managed models dir, reset or pick an installed one
            let dir = parsed.resolve_models_dir();
            if !parsed.model_file.is_empty() && !model_exists_in(&dir, &parsed.model_file) {
                parsed.model_file = first_installed_model(&dir).unwrap_or_default();
            }
            return parsed;
        }
        Self::default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)?;
        Ok(())
    }

    /// Returns the dedicated app-data models folder (`~/.local/share/tinyasr-gui/models`),
    /// which starts empty on first launch until the user downloads a model from GitHub.
    pub fn resolve_models_dir(&self) -> PathBuf {
        if !self.custom_models_dir.trim().is_empty() {
            return PathBuf::from(self.custom_models_dir.trim());
        }
        Self::default_managed_models_dir()
    }

    pub fn has_selected_model_on_disk(&self) -> bool {
        if self.model_file.trim().is_empty() {
            return false;
        }
        let dir = self.resolve_models_dir();
        vad_exists_in(&dir) && model_exists_in(&dir, &self.model_file)
    }
}

pub fn vad_exists_in(dir: &Path) -> bool {
    dir.join("silero_vad.onnx.gz").exists() || dir.join("silero_vad.onnx").exists()
}

pub fn model_exists_in(dir: &Path, model_file: &str) -> bool {
    if model_file.trim().is_empty() {
        return false;
    }
    dir.join(model_file).exists() || dir.join(format!("{model_file}.gz")).exists()
}

pub fn first_installed_model(dir: &Path) -> Option<String> {
    if !vad_exists_in(dir) {
        return None;
    }
    discover_models(dir)
        .into_iter()
        .find(|m| m.available_on_disk)
        .map(|m| m.file)
}

pub fn delete_model_from_disk(dir: &Path, model_file: &str) -> anyhow::Result<()> {
    let plain = dir.join(model_file);
    let gz = dir.join(format!("{model_file}.gz"));
    if plain.exists() {
        fs::remove_file(&plain)?;
    }
    if gz.exists() {
        fs::remove_file(&gz)?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelCatalogItem {
    pub file: String,
    pub title: String,
    pub langs: Vec<String>,
    pub size_mb: f32,
    pub available_on_disk: bool,
}

pub fn discover_models(models_dir: &Path) -> Vec<ModelCatalogItem> {
    let vad_ok = vad_exists_in(models_dir);
    let known: &[(&str, &str, &[&str], f32)] = &[
        (
            "en-fa.tzf",
            "English & Persian (فارسی)",
            &["en", "fa"],
            28.7,
        ),
        (
            "en-ru-uk.tzf",
            "English, Russian & Ukrainian",
            &["en", "ru", "uk"],
            31.9,
        ),
        (
            "en-es-it-pt.tzf",
            "English, Spanish, Italian & Portuguese",
            &["en", "es", "it", "pt"],
            30.7,
        ),
        ("fr-de.tzf", "French & German", &["fr", "de"], 30.8),
        (
            "ar.tzf",
            "Arabic (Standard + 11 Dialects)",
            &[
                "ar",
                "ar-EG",
                "ar-Levantine",
                "ar-Gulf",
                "ar-IQ",
                "ar-MA",
                "ar-DZ",
                "ar-TN",
                "ar-LY",
                "ar-SD",
                "ar-YE",
                "ar-MR",
            ],
            29.8,
        ),
        (
            "zh.tzf",
            "Chinese (Simplified & Traditional)",
            &["zh-Hans", "zh-Hant"],
            35.5,
        ),
        ("tr-az.tzf", "Turkish & Azerbaijani", &["tr", "az"], 29.9),
        (
            "hi-mr-ur.tzf",
            "Hindi, Marathi & Urdu",
            &["hi", "hi-Deva", "mr", "mr-Deva", "ur"],
            30.4,
        ),
        ("id-ms.tzf", "Indonesian & Malay", &["id", "ms"], 29.9),
        (
            "uz.tzf",
            "Uzbek (Latin, Mixed & Cyrillic)",
            &["uz-Latn", "uz-Latin-Russian", "uz-Cyrl"],
            32.6,
        ),
        ("en-km.tzf", "English & Khmer", &["en", "km"], 28.7),
    ];

    let mut out = Vec::new();
    for &(file, title, langs, size_mb) in known {
        let available = vad_ok && model_exists_in(models_dir, file);
        out.push(ModelCatalogItem {
            file: file.to_string(),
            title: title.to_string(),
            langs: langs.iter().map(|s| (*s).to_string()).collect(),
            size_mb,
            available_on_disk: available,
        });
    }

    if let Ok(entries) = fs::read_dir(models_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let base = if let Some(stripped) = name.strip_suffix(".tzf.gz") {
                Some(format!("{stripped}.tzf"))
            } else if name.ends_with(".tzf") {
                Some(name)
            } else {
                None
            };
            if let Some(base_file) = base
                && !out.iter().any(|m| m.file == base_file)
            {
                let size_mb = entry
                    .metadata()
                    .map(|m| m.len() as f32 / (1024.0 * 1024.0))
                    .unwrap_or(0.0);
                out.push(ModelCatalogItem {
                    file: base_file.clone(),
                    title: format!("Custom Model ({base_file})"),
                    langs: vec![],
                    size_mb,
                    available_on_disk: vad_ok,
                });
            }
        }
    }

    out
}

pub fn language_display_name(code: &str) -> String {
    if code.eq_ignore_ascii_case("auto") || code.is_empty() {
        return "Auto-Detect (Model Languages)".to_string();
    }
    let lower = code.to_ascii_lowercase();
    let (base, sub) = match lower.split_once('-') {
        Some((b, s)) => (b, Some(s)),
        None => match lower.split_once('_') {
            Some((b, s)) => (b, Some(s)),
            None => (lower.as_str(), None),
        },
    };
    let name = match base {
        "en" => "English",
        "fa" => "Persian (فارسی)",
        "ru" => "Russian (Русский)",
        "uk" => "Ukrainian (Українська)",
        "es" => "Spanish (Español)",
        "it" => "Italian (Italiano)",
        "pt" => "Portuguese (Português)",
        "fr" => "French (Français)",
        "de" => "German (Deutsch)",
        "ar" => "Arabic (العربية)",
        "zh" => "Chinese (中文)",
        "tr" => "Turkish (Türkçe)",
        "az" => "Azerbaijani (Azərbaycan)",
        "hi" => "Hindi (हिन्दी)",
        "mr" => "Marathi (मराठी)",
        "ur" => "Urdu (اردو)",
        "id" => "Indonesian",
        "ms" => "Malay",
        "uz" => "Uzbek (Oʻzbekcha)",
        "km" => "Khmer (ខ្មែរ)",
        _ => code,
    };
    match sub {
        Some("hans") => format!("{name} — Simplified"),
        Some("hant") => format!("{name} — Traditional"),
        Some("latn") => format!("{name} — Latin"),
        Some("cyrl") | Some("cyrillic") => format!("{name} — Cyrillic"),
        Some("deva") => format!("{name} — Devanagari"),
        Some(other) => format!("{name} ({})", other.to_uppercase()),
        None => name.to_string(),
    }
}
