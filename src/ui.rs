use crate::audio::{MicDeviceInfo, list_microphones};
use crate::downloader::{DownloadProgress, download_model_bundle};
use crate::engine::{EngineCommand, EngineHandle, EngineSnapshot, EngineStatus, SessionMode};
use crate::icon::generate_rgba_icon;
use crate::settings::{
    AppSettings, DEFAULT_REPO_URL, InjectionMethod, ModelCatalogItem, TypingMode,
    delete_model_from_disk, discover_models, first_installed_model, language_display_name,
};
use dioxus::desktop::tao::keyboard::ModifiersState;
use dioxus::desktop::trayicon::menu::{Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use dioxus::desktop::trayicon::{Icon as TrayIconImage, TrayIcon, TrayIconBuilder, TrayIconEvent};
use dioxus::desktop::{
    HotKeyState, WindowCloseBehaviour, use_global_shortcut, use_muda_event_handler,
    use_tray_icon_event_handler, use_tray_menu_event_handler, window,
};
use dioxus::events::KeyCode;
use dioxus::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Studio,
    Microphone,
    Recognition,
    WritingAndTray,
    About,
}

#[derive(Debug, Clone, PartialEq)]
struct SelectOption {
    value: String,
    label: String,
    badge: Option<String>,
    disabled: bool,
}

impl SelectOption {
    fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            badge: None,
            disabled: false,
        }
    }
}

/// Pure-Rust Tailwind custom dropdown replacing native `<select>` so dark mode and light mode
/// always render with crisp contrast on Linux WebKit2GTK / XFCE.
#[component]
fn CustomSelect(
    options: Vec<SelectOption>,
    value: String,
    dark: bool,
    #[props(default = false)] disabled: bool,
    #[props(default = "Select an option…".to_string())] placeholder: String,
    on_change: EventHandler<String>,
) -> Element {
    let mut is_open = use_signal(|| false);

    let current_label = options
        .iter()
        .find(|o| o.value == value)
        .map(|o| o.label.clone())
        .unwrap_or_else(|| placeholder.clone());

    let btn_cls = if dark {
        "w-full flex items-center justify-between gap-2 rounded-xl border border-slate-700 bg-slate-950 hover:border-indigo-500 disabled:opacity-50 px-3.5 py-2.5 text-sm text-slate-100 text-left cursor-pointer transition"
    } else {
        "w-full flex items-center justify-between gap-2 rounded-xl border border-slate-300 bg-white hover:border-indigo-500 disabled:opacity-50 px-3.5 py-2.5 text-sm text-slate-900 text-left cursor-pointer transition"
    };

    let menu_cls = if dark {
        "absolute left-0 right-0 mt-1.5 z-50 max-h-64 overflow-y-auto rounded-xl border border-slate-700 bg-slate-900 py-1.5 shadow-2xl"
    } else {
        "absolute left-0 right-0 mt-1.5 z-50 max-h-64 overflow-y-auto rounded-xl border border-slate-200 bg-white py-1.5 shadow-xl"
    };

    rsx! {
        div { class: "relative w-full",
            button {
                r#type: "button",
                disabled: disabled,
                class: btn_cls,
                onclick: move |_| {
                    if !disabled {
                        is_open.set(!is_open());
                    }
                },
                span { class: "truncate", "{current_label}" }
                span {
                    class: if dark {
                        "shrink-0 text-xs text-slate-400"
                    } else {
                        "shrink-0 text-xs text-slate-500"
                    },
                    if is_open() { "▴" } else { "▾" }
                }
            }

            if is_open() {
                // Click-outside transparent backdrop
                div {
                    class: "fixed inset-0 z-40",
                    onclick: move |_| is_open.set(false),
                }
                div { class: menu_cls,
                    if options.is_empty() {
                        div {
                            class: if dark {
                                "px-3.5 py-2.5 text-xs text-slate-400"
                            } else {
                                "px-3.5 py-2.5 text-xs text-slate-500"
                            },
                            "No options available"
                        }
                    } else {
                        for opt in options {
                            {
                                let selected = opt.value == value;
                                let opt_val = opt.value.clone();
                                let opt_disabled = opt.disabled;
                                let item_cls = if opt_disabled {
                                    if dark {
                                        "w-full flex items-center justify-between gap-2 px-3.5 py-2 text-sm text-left text-slate-600 cursor-not-allowed"
                                    } else {
                                        "w-full flex items-center justify-between gap-2 px-3.5 py-2 text-sm text-left text-slate-400 cursor-not-allowed"
                                    }
                                } else if selected {
                                    if dark {
                                        "w-full flex items-center justify-between gap-2 px-3.5 py-2 text-sm text-left font-semibold bg-indigo-600/25 text-indigo-300 cursor-pointer"
                                    } else {
                                        "w-full flex items-center justify-between gap-2 px-3.5 py-2 text-sm text-left font-semibold bg-indigo-50 text-indigo-700 cursor-pointer"
                                    }
                                } else if dark {
                                    "w-full flex items-center justify-between gap-2 px-3.5 py-2 text-sm text-left text-slate-100 hover:bg-indigo-600 hover:text-white cursor-pointer transition"
                                } else {
                                    "w-full flex items-center justify-between gap-2 px-3.5 py-2 text-sm text-left text-slate-800 hover:bg-indigo-600 hover:text-white cursor-pointer transition"
                                };

                                rsx! {
                                    button {
                                        key: "{opt.value}",
                                        r#type: "button",
                                        disabled: opt_disabled,
                                        class: item_cls,
                                        onclick: move |_| {
                                            if !opt_disabled {
                                                is_open.set(false);
                                                on_change.call(opt_val.clone());
                                            }
                                        },
                                        span { class: "truncate", "{opt.label}" }
                                        span { class: "shrink-0 flex items-center gap-1.5 text-xs",
                                            if let Some(b) = &opt.badge {
                                                span { class: "rounded bg-slate-800/60 px-1.5 py-0.5 text-[10px] text-slate-300", "{b}" }
                                            }
                                            if selected {
                                                span { "✓" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

struct TrayMenuBindings {
    toggle_item: MenuItem,
    status_item: MenuItem,
    id_toggle: MenuId,
    id_show: MenuId,
    id_quit: MenuId,
    mic_item_ids: Vec<(MenuId, Option<String>)>,
    model_item_ids: Vec<(MenuId, String)>,
}

struct TrayHandles {
    tray: TrayIcon,
    idle_icon: TrayIconImage,
    active_icon: TrayIconImage,
    bindings: TrayMenuBindings,
}

fn build_tray_menu(
    cur_settings: &AppSettings,
    mics: &[MicDeviceInfo],
    models: &[ModelCatalogItem],
    is_writing: bool,
    status_label: &str,
) -> (Menu, TrayMenuBindings) {
    let menu = Menu::new();
    let status_item = MenuItem::new(status_label, false, None);
    let toggle_label = if is_writing {
        "■ Stop Writing (Dictating...)"
    } else {
        "● Start Writing in Any Program"
    };
    let toggle_item = MenuItem::new(toggle_label, true, None);
    let show_item = MenuItem::new("Open Settings & Studio", true, None);

    let mic_submenu = Submenu::new("Select Microphone", true);
    let mut mic_item_ids = Vec::new();
    let sys_default_label = if cur_settings.selected_mic.is_none() {
        "✓ System Default Microphone"
    } else {
        "System Default Microphone"
    };
    let sys_item = MenuItem::new(sys_default_label, true, None);
    mic_item_ids.push((sys_item.id().clone(), None));
    let _ = mic_submenu.append(&sys_item);
    for m in mics {
        let prefix = if cur_settings.selected_mic.as_deref() == Some(m.id.as_str()) {
            "✓ "
        } else {
            ""
        };
        let item = MenuItem::new(format!("{prefix}{}", m.label), true, None);
        mic_item_ids.push((item.id().clone(), Some(m.id.clone())));
        let _ = mic_submenu.append(&item);
    }

    let model_submenu = Submenu::new("Speech Model", true);
    let mut model_item_ids = Vec::new();
    let downloaded: Vec<&ModelCatalogItem> =
        models.iter().filter(|m| m.available_on_disk).collect();
    if downloaded.is_empty() {
        let none_item = MenuItem::new("No models downloaded yet (Open Studio)", false, None);
        let _ = model_submenu.append(&none_item);
    } else {
        for mdl in downloaded {
            let prefix = if cur_settings.model_file == mdl.file {
                "✓ "
            } else {
                ""
            };
            let item = MenuItem::new(format!("{prefix}{}", mdl.title), true, None);
            model_item_ids.push((item.id().clone(), mdl.file.clone()));
            let _ = model_submenu.append(&item);
        }
    }

    let quit_item = MenuItem::new("Quit TinyASR", true, None);

    let id_toggle = toggle_item.id().clone();
    let id_show = show_item.id().clone();
    let id_quit = quit_item.id().clone();

    let _ = menu.append(&status_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&toggle_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&mic_submenu);
    let _ = menu.append(&model_submenu);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&show_item);
    let _ = menu.append(&quit_item);

    (
        menu,
        TrayMenuBindings {
            toggle_item,
            status_item,
            id_toggle,
            id_show,
            id_quit,
            mic_item_ids,
            model_item_ids,
        },
    )
}

fn init_system_tray(
    initial_settings: &AppSettings,
    mics: &[MicDeviceInfo],
    models: &[ModelCatalogItem],
) -> Option<TrayHandles> {
    let idle_rgba = generate_rgba_icon(32, false);
    let active_rgba = generate_rgba_icon(32, true);
    let idle_icon = TrayIconImage::from_rgba(idle_rgba, 32, 32).ok()?;
    let active_icon = TrayIconImage::from_rgba(active_rgba, 32, 32).ok()?;

    let status_label = if initial_settings.has_selected_model_on_disk() {
        "TinyASR — Ready (Idle)"
    } else {
        "TinyASR — Download a Model First"
    };
    let (menu, bindings) = build_tray_menu(initial_settings, mics, models, false, status_label);

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("TinyASR — Voice to Text")
        .with_icon(idle_icon.clone())
        .build()
        .ok()?;

    Some(TrayHandles {
        tray,
        idle_icon,
        active_icon,
        bindings,
    })
}

/// Restores, unminimizes, and focuses the main GTK/X11 window reliably across async Tao ticks.
fn restore_main_window() {
    let w = window();
    w.set_visible(true);
    w.set_minimized(false);
    w.set_focus();
    spawn(async move {
        tokio::time::sleep(Duration::from_millis(55)).await;
        let w = window();
        w.set_visible(true);
        w.set_minimized(false);
        w.set_focus();
        tokio::time::sleep(Duration::from_millis(110)).await;
        window().set_focus();
    });
}

fn parse_preset_hotkey(hotkey: &str) -> (ModifiersState, KeyCode) {
    match hotkey.trim() {
        "Alt+Shift+D" => (ModifiersState::ALT | ModifiersState::SHIFT, KeyCode::D),
        "Ctrl+Alt+V" => (ModifiersState::CONTROL | ModifiersState::ALT, KeyCode::V),
        "F9" => (ModifiersState::empty(), KeyCode::F9),
        _ => (
            ModifiersState::CONTROL | ModifiersState::SHIFT,
            KeyCode::Space,
        ),
    }
}

#[component]
fn GlobalHotkeyBinding(hotkey: String) -> Element {
    let ctx = use_context::<AppProps>();
    let eng = ctx.engine.clone();
    let combo = parse_preset_hotkey(&hotkey);
    let _ = use_global_shortcut(combo, move |st| {
        if st == HotKeyState::Pressed {
            eng.send(EngineCommand::ToggleWriteExternal);
        }
    });
    rsx! {}
}

#[derive(Clone)]
pub struct AppProps {
    pub initial_settings: AppSettings,
    pub engine: EngineHandle,
}

#[component]
pub fn App() -> Element {
    let ctx = use_context::<AppProps>();
    let engine = ctx.engine.clone();

    let mut active_tab = use_signal(|| NavTab::Studio);
    let mut settings = use_signal(|| ctx.initial_settings.clone());
    let mut mics = use_signal(Vec::<MicDeviceInfo>::new);
    let mut models = use_signal(|| discover_models(&ctx.initial_settings.resolve_models_dir()));
    let mut snap = use_signal(|| ctx.engine.read_snapshot());
    let mut meter_db = use_signal(|| -80.0f32);
    let mut meter_pct = use_signal(|| 0.0f32);
    let mut scratchpad = use_signal(String::new);
    let mut toast_msg = use_signal(|| Option::<String>::None);
    let mut error_banner = use_signal(|| Option::<String>::None);

    // Active download state
    let mut dl_progress = use_signal(|| Option::<DownloadProgress>::None);
    let mut dl_cancel = use_signal(|| Option::<Arc<AtomicBool>>::None);

    // Initialize system tray once on the GTK/Tao main thread
    let tray_state = use_hook(|| {
        Rc::new(RefCell::new(init_system_tray(
            &settings.read(),
            &mics.read(),
            &models.read(),
        )))
    });

    // Helper to rebuild the tray menu when microphones, downloaded models, or active selections change
    let rebuild_tray = {
        let tray_cell = Rc::clone(&tray_state);
        move |cur_settings: &AppSettings,
              cur_mics: &[MicDeviceInfo],
              cur_models: &[ModelCatalogItem],
              is_writing: bool| {
            if let Ok(mut borrow) = tray_cell.try_borrow_mut()
                && let Some(handles) = borrow.as_mut()
            {
                let status_label = if is_writing {
                    "TinyASR — Writing Active"
                } else if cur_settings.has_selected_model_on_disk() {
                    "TinyASR — Ready (Idle)"
                } else {
                    "TinyASR — Download a Model First"
                };
                let (new_menu, new_bindings) =
                    build_tray_menu(cur_settings, cur_mics, cur_models, is_writing, status_label);
                handles.tray.set_menu(Some(Box::new(new_menu)));
                handles.bindings = new_bindings;
            }
        }
    };

    // Discover microphones asynchronously off the GTK render thread
    {
        let rebuild = rebuild_tray.clone();
        use_future(move || {
            let rebuild = rebuild.clone();
            async move {
                if let Ok(found) = tokio::task::spawn_blocking(list_microphones).await {
                    let s = settings.read().clone();
                    let mdls = models.read().clone();
                    let writing = snap.read().status.is_writing_external();
                    rebuild(&s, &found, &mdls, writing);
                    mics.set(found);
                }
            }
        });
    }

    // Shared menu click dispatcher wired to BOTH `use_muda_event_handler` and `use_tray_menu_event_handler`
    // (In Dioxus Desktop 0.7, `muda::MenuEvent`'s OnceCell dispatches tray menu clicks as `MudaMenuEvent`.)
    let dispatch_tray_menu = {
        let tray_cell = Rc::clone(&tray_state);
        let eng_menu = engine.clone();
        let rebuild = rebuild_tray.clone();
        Rc::new(RefCell::new(move |clicked_id: &MenuId| {
            enum Action {
                None,
                ToggleWrite,
                ShowWindow,
                Quit,
                SelectMic(Option<String>),
                SelectModel(String),
            }

            let action = if let Ok(borrow) = tray_cell.try_borrow()
                && let Some(h) = borrow.as_ref()
            {
                if *clicked_id == h.bindings.id_toggle {
                    Action::ToggleWrite
                } else if *clicked_id == h.bindings.id_show {
                    Action::ShowWindow
                } else if *clicked_id == h.bindings.id_quit {
                    Action::Quit
                } else if let Some((_, mic_choice)) = h
                    .bindings
                    .mic_item_ids
                    .iter()
                    .find(|(id, _)| id == clicked_id)
                {
                    Action::SelectMic(mic_choice.clone())
                } else if let Some((_, model_file)) = h
                    .bindings
                    .model_item_ids
                    .iter()
                    .find(|(id, _)| id == clicked_id)
                {
                    Action::SelectModel(model_file.clone())
                } else {
                    Action::None
                }
            } else {
                Action::None
            };

            match action {
                Action::None => {}
                Action::ToggleWrite => {
                    if settings.read().has_selected_model_on_disk() {
                        eng_menu.send(EngineCommand::ToggleWriteExternal);
                    } else {
                        active_tab.set(NavTab::Recognition);
                        toast_msg.set(Some(
                            "Please download a speech model first to start dictating.".into(),
                        ));
                        restore_main_window();
                    }
                }
                Action::ShowWindow => {
                    restore_main_window();
                }
                Action::Quit => {
                    let _ = settings.read().save();
                    eng_menu.send(EngineCommand::Shutdown);
                    if let Ok(mut borrow) = tray_cell.try_borrow_mut() {
                        let _ = borrow.take();
                    }
                    let w = window();
                    w.set_close_behavior(WindowCloseBehaviour::WindowCloses);
                    w.close();
                    std::process::exit(0);
                }
                Action::SelectMic(mic_choice) => {
                    let mut next = settings.read().clone();
                    next.selected_mic = mic_choice;
                    let _ = next.save();
                    eng_menu.send(EngineCommand::UpdateSettings(next.clone()));
                    let cur_mics = mics.read().clone();
                    let cur_models = models.read().clone();
                    let writing = snap.read().status.is_writing_external();
                    rebuild(&next, &cur_mics, &cur_models, writing);
                    settings.set(next);
                }
                Action::SelectModel(model_file) => {
                    let mut next = settings.read().clone();
                    next.model_file = model_file;
                    next.language = "auto".to_string();
                    let _ = next.save();
                    eng_menu.send(EngineCommand::UpdateSettings(next.clone()));
                    let cur_mics = mics.read().clone();
                    let cur_models = models.read().clone();
                    let writing = snap.read().status.is_writing_external();
                    rebuild(&next, &cur_mics, &cur_models, writing);
                    settings.set(next);
                }
            }
        }))
    };

    {
        let d1 = Rc::clone(&dispatch_tray_menu);
        use_muda_event_handler(move |event| {
            if let Ok(mut f) = d1.try_borrow_mut() {
                (f)(&event.id);
            }
        });
    }
    {
        let d2 = Rc::clone(&dispatch_tray_menu);
        use_tray_menu_event_handler(move |event| {
            if let Ok(mut f) = d2.try_borrow_mut() {
                (f)(&event.id);
            }
        });
    }

    // Direct left-click on tray icon restores the window
    use_tray_icon_event_handler(move |event| {
        if let TrayIconEvent::Click {
            button: dioxus::desktop::trayicon::MouseButton::Left,
            button_state: dioxus::desktop::trayicon::MouseButtonState::Up,
            ..
        } = event
        {
            restore_main_window();
        }
    });

    // Background UI refresh loop (~18 FPS) syncing engine snapshot, audio meter, and tray icon
    {
        let eng_poll = engine.clone();
        let tray_poll = Rc::clone(&tray_state);
        use_future(move || {
            let eng = eng_poll.clone();
            let tray = Rc::clone(&tray_poll);
            async move {
                let mut prev_writing: Option<bool> = None;
                let mut prev_status_str = String::new();
                loop {
                    tokio::time::sleep(Duration::from_millis(55)).await;
                    let latest = eng.read_snapshot();
                    let (db, pct) = if latest.status.is_listening() {
                        eng.current_rms_db()
                    } else {
                        (-80.0, 0.0)
                    };
                    meter_db.set(db);
                    meter_pct.set(pct);

                    let is_writing = latest.status.is_writing_external();
                    let status_text = match &latest.status {
                        EngineStatus::NoModelInstalled => {
                            "TinyASR — Download a Model First".to_string()
                        }
                        EngineStatus::Idle => "TinyASR — Ready (Idle)".to_string(),
                        EngineStatus::LoadingModel(m) => format!("TinyASR — Loading {m}…"),
                        EngineStatus::Listening(SessionMode::WriteExternal) => {
                            format!(
                                "TinyASR — Writing Active ({})",
                                if latest.active_lang.is_empty() {
                                    "auto"
                                } else {
                                    &latest.active_lang
                                }
                            )
                        }
                        EngineStatus::Listening(SessionMode::TestPreviewOnly) => {
                            "TinyASR — Mic Test Preview".to_string()
                        }
                        EngineStatus::Error(_) => "TinyASR — Check Settings".to_string(),
                    };

                    if let Ok(borrow) = tray.try_borrow()
                        && let Some(h) = borrow.as_ref()
                    {
                        if prev_writing != Some(is_writing) {
                            prev_writing = Some(is_writing);
                            let icon = if is_writing {
                                h.active_icon.clone()
                            } else {
                                h.idle_icon.clone()
                            };
                            let _ = h.tray.set_icon(Some(icon));
                            h.bindings.toggle_item.set_text(if is_writing {
                                "■ Stop Writing (Dictating...)"
                            } else {
                                "● Start Writing in Any Program"
                            });
                        }
                        if prev_status_str != status_text {
                            prev_status_str = status_text.clone();
                            h.bindings.status_item.set_text(&status_text);
                            let _ = h.tray.set_tooltip(Some(&status_text));
                        }
                    }

                    snap.set(latest);
                }
            }
        });
    }

    let cur_settings = settings.read().clone();
    let cur_snap: EngineSnapshot = snap.read().clone();
    let cur_models = models.read().clone();
    let dark = cur_settings.dark_mode;
    let has_model_ready = cur_settings.has_selected_model_on_disk();
    let downloaded_count = cur_models.iter().filter(|m| m.available_on_disk).count();

    let apply_settings = {
        let eng = engine.clone();
        let rebuild = rebuild_tray.clone();
        move |next: AppSettings| {
            window().set_close_behavior(if next.close_to_tray {
                WindowCloseBehaviour::WindowHides
            } else {
                WindowCloseBehaviour::WindowCloses
            });
            let _ = next.save();
            let refreshed_models = discover_models(&next.resolve_models_dir());
            let cur_mics = mics.read().clone();
            let writing = snap.read().status.is_writing_external();
            rebuild(&next, &cur_mics, &refreshed_models, writing);
            models.set(refreshed_models);
            eng.send(EngineCommand::UpdateSettings(next.clone()));
            settings.set(next);
        }
    };

    // Action closure to start downloading a model from GitHub (`https://github.com/dkaraush/tinyasr`)
    let start_model_download = {
        let apply = apply_settings.clone();
        move |model_file: String, size_mb: f32| {
            if dl_progress.read().is_some() {
                return;
            }
            error_banner.set(None);
            let s = settings.read().clone();
            let repo_url = s.repo_url.clone();
            let models_dir = s.resolve_models_dir();
            let cancel_flag = Arc::new(AtomicBool::new(false));
            dl_cancel.set(Some(Arc::clone(&cancel_flag)));
            dl_progress.set(Some(DownloadProgress {
                model_file: model_file.clone(),
                stage_label: format!("Connecting to {repo_url}…"),
                downloaded_bytes: 0,
                total_bytes: Some((size_mb * 1024.0 * 1024.0) as u64),
                speed_mb_s: 0.0,
            }));

            let mut apply_done = apply.clone();
            spawn(async move {
                let res = download_model_bundle(
                    &repo_url,
                    &models_dir,
                    &model_file,
                    size_mb,
                    cancel_flag,
                    |prog| {
                        dl_progress.set(Some(prog));
                    },
                )
                .await;

                dl_progress.set(None);
                dl_cancel.set(None);

                match res {
                    Ok(()) => {
                        let mut next = settings.read().clone();
                        next.model_file = model_file.clone();
                        next.language = "auto".to_string();
                        apply_done(next);
                        toast_msg.set(Some(format!(
                            "Downloaded and activated '{model_file}' successfully!"
                        )));
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        if !msg.contains("cancelled") {
                            error_banner.set(Some(msg));
                        } else {
                            toast_msg.set(Some("Model download cancelled.".into()));
                        }
                    }
                }
            });
        }
    };

    let shell_bg = if dark {
        "h-screen w-screen overflow-hidden flex bg-slate-950 text-slate-100 select-none font-sans"
    } else {
        "h-screen w-screen overflow-hidden flex bg-slate-50 text-slate-900 select-none font-sans"
    };

    let sidebar_cls = if dark {
        "w-64 shrink-0 border-r border-slate-800 bg-slate-900/80 flex flex-col justify-between p-4"
    } else {
        "w-64 shrink-0 border-r border-slate-200 bg-white flex flex-col justify-between p-4"
    };

    let card_cls = if dark {
        "rounded-2xl border border-slate-800 bg-slate-900/70 p-5 shadow-lg"
    } else {
        "rounded-2xl border border-slate-200 bg-white p-5 shadow-sm"
    };

    let input_cls = if dark {
        "w-full rounded-xl border border-slate-700 bg-slate-950 px-3.5 py-2.5 text-sm text-slate-100 focus:border-indigo-500 focus:outline-none"
    } else {
        "w-full rounded-xl border border-slate-300 bg-white px-3.5 py-2.5 text-sm text-slate-900 focus:border-indigo-600 focus:outline-none"
    };

    let muted_txt = if dark {
        "text-slate-400"
    } else {
        "text-slate-500"
    };
    let subtle_txt = if dark {
        "text-slate-500"
    } else {
        "text-slate-400"
    };

    let is_writing = cur_snap.status.is_writing_external();
    let is_testing = cur_snap.status == EngineStatus::Listening(SessionMode::TestPreviewOnly);
    let is_loading = matches!(cur_snap.status, EngineStatus::LoadingModel(_));
    let is_downloading = dl_progress.read().is_some();

    let model_langs: Vec<String> = if !cur_snap.model_langs.is_empty()
        && cur_snap.loaded_model_file.as_deref() == Some(cur_settings.model_file.as_str())
    {
        cur_snap.model_langs.clone()
    } else {
        cur_models
            .iter()
            .find(|m| m.file == cur_settings.model_file)
            .map(|m| m.langs.clone())
            .unwrap_or_default()
    };

    // Build options for CustomSelect dropdowns
    let mut mic_options = vec![SelectOption::new("", "System Default Input Microphone")];
    for m in mics.read().iter() {
        mic_options.push(SelectOption::new(&m.id, &m.label));
    }

    let mut lang_options = vec![SelectOption::new(
        "auto",
        if model_langs.is_empty() {
            "Auto-Detect Among Model Languages".to_string()
        } else {
            format!(
                "Auto-Detect Among Model Languages ({})",
                model_langs.join(", ")
            )
        },
    )];
    for code in &model_langs {
        lang_options.push(SelectOption::new(
            code,
            format!("{} [{code}]", language_display_name(code)),
        ));
    }

    let beam_options = vec![
        SelectOption::new("1", "1 — Greedy Search (Fastest)"),
        SelectOption::new("2", "2 — Fast Beam Search"),
        SelectOption::new("4", "4 — Default High Accuracy"),
        SelectOption::new("6", "6 — Extra Accuracy"),
    ];

    let typing_mode_options = vec![
        SelectOption::new("commit", TypingMode::CommittedPhrases.label()),
        SelectOption::new("live", TypingMode::LiveStreaming.label()),
    ];

    let injection_options = vec![
        SelectOption::new("keysym", InjectionMethod::UnicodeKeysym.label()),
        SelectOption::new("paste", InjectionMethod::ClipboardPaste.label()),
        SelectOption::new("clipboard", InjectionMethod::ClipboardOnly.label()),
    ];

    let hotkey_options = vec![
        SelectOption::new("Ctrl+Shift+Space", "Ctrl+Shift+Space"),
        SelectOption::new("Alt+Shift+D", "Alt+Shift+D"),
        SelectOption::new("Ctrl+Alt+V", "Ctrl+Alt+V"),
        SelectOption::new("F9", "F9"),
    ];

    rsx! {
        if cur_settings.global_hotkey_enabled && !cur_settings.global_hotkey.trim().is_empty() {
            GlobalHotkeyBinding {
                key: "{cur_settings.global_hotkey}",
                hotkey: cur_settings.global_hotkey.clone(),
            }
        }
        div { class: shell_bg,
            // Left Navigation Sidebar
            aside { class: sidebar_cls,
                div { class: "space-y-6",
                    div { class: "flex items-center gap-3 px-2 pt-1",
                        div {
                            class: if is_writing {
                                "h-10 w-10 rounded-xl bg-rose-600 flex items-center justify-center text-white font-bold shadow-lg shadow-rose-600/30 animate-pulse"
                            } else {
                                "h-10 w-10 rounded-xl bg-indigo-600 flex items-center justify-center text-white font-bold shadow-lg shadow-indigo-600/30"
                            },
                            "🎙"
                        }
                        div {
                            div { class: "text-base font-bold tracking-tight", "TinyASR Studio" }
                            div { class: "text-xs {muted_txt}", "On-Device Voice Typing" }
                        }
                    }

                    nav { class: "space-y-1.5",
                        for (tab, icon, label, badge) in [
                            (NavTab::Studio, "⚡", "Dictation Studio", if is_writing { Some("LIVE") } else { None }),
                            (NavTab::Recognition, "⬇", "Models & Languages", if downloaded_count == 0 { Some("SETUP") } else { None }),
                            (NavTab::Microphone, "🎤", "Microphone & Audio", None),
                            (NavTab::WritingAndTray, "⌨️", "Writing & System Tray", None),
                            (NavTab::About, "ℹ️", "About", None),
                        ] {
                            button {
                                key: "{label}",
                                class: if active_tab() == tab {
                                    "w-full flex items-center justify-between rounded-xl px-3.5 py-2.5 text-sm font-semibold bg-indigo-600 text-white shadow-md shadow-indigo-600/20 cursor-pointer transition"
                                } else if dark {
                                    "w-full flex items-center justify-between rounded-xl px-3.5 py-2.5 text-sm font-medium text-slate-300 hover:bg-slate-800/80 cursor-pointer transition"
                                } else {
                                    "w-full flex items-center justify-between rounded-xl px-3.5 py-2.5 text-sm font-medium text-slate-600 hover:bg-slate-100 cursor-pointer transition"
                                },
                                onclick: move |_| active_tab.set(tab),
                                span { class: "flex items-center gap-2.5",
                                    span { "{icon}" }
                                    span { "{label}" }
                                }
                                if let Some(b) = badge {
                                    span {
                                        class: if b == "LIVE" {
                                            "rounded-full bg-rose-500 px-2 py-0.5 text-[10px] font-bold text-white"
                                        } else {
                                            "rounded-full bg-amber-500 px-2 py-0.5 text-[10px] font-bold text-slate-950"
                                        },
                                        "{b}"
                                    }
                                }
                            }
                        }
                    }
                }

                // Bottom Status + Minimize to Tray + Theme Toggle + Quit
                div { class: "space-y-3 pt-4 border-t border-slate-800/50",
                    div {
                        class: if dark {
                            "rounded-xl bg-slate-950/80 border border-slate-800 p-3 space-y-1.5"
                        } else {
                            "rounded-xl bg-slate-100 border border-slate-200 p-3 space-y-1.5"
                        },
                        div { class: "flex items-center justify-between text-xs",
                            span { class: muted_txt, "Engine Status" }
                            span {
                                class: match &cur_snap.status {
                                    EngineStatus::NoModelInstalled => "font-semibold text-amber-400",
                                    EngineStatus::Idle => "font-semibold text-emerald-500",
                                    EngineStatus::LoadingModel(_) => "font-semibold text-amber-400",
                                    EngineStatus::Listening(SessionMode::WriteExternal) => "font-semibold text-rose-400",
                                    EngineStatus::Listening(SessionMode::TestPreviewOnly) => "font-semibold text-sky-400",
                                    EngineStatus::Error(_) => "font-semibold text-rose-500",
                                },
                                match &cur_snap.status {
                                    EngineStatus::NoModelInstalled => "No Model",
                                    EngineStatus::Idle => "Ready",
                                    EngineStatus::LoadingModel(_) => "Loading…",
                                    EngineStatus::Listening(SessionMode::WriteExternal) => "Writing Live",
                                    EngineStatus::Listening(SessionMode::TestPreviewOnly) => "Mic Preview",
                                    EngineStatus::Error(_) => "Error",
                                }
                            }
                        }
                        div { class: "text-[11px] truncate {subtle_txt}",
                            if cur_settings.model_file.is_empty() {
                                "Model: None downloaded yet"
                            } else {
                                "Model: {cur_settings.model_file}"
                            }
                        }
                        if cur_settings.global_hotkey_enabled {
                            div { class: "text-[11px] truncate {subtle_txt}",
                                "Hotkey: {cur_settings.global_hotkey}"
                            }
                        }
                    }

                    div { class: "flex gap-2",
                        button {
                            class: if dark {
                                "flex-1 rounded-xl border border-slate-700 bg-slate-800/70 hover:bg-slate-800 px-3 py-2 text-xs font-medium text-slate-200 cursor-pointer transition"
                            } else {
                                "flex-1 rounded-xl border border-slate-300 bg-white hover:bg-slate-100 px-3 py-2 text-xs font-medium text-slate-700 cursor-pointer transition"
                            },
                            onclick: move |_| {
                                window().set_visible(false);
                            },
                            "↘ Hide to Tray"
                        }
                        button {
                            class: if dark {
                                "rounded-xl border border-slate-700 bg-slate-800/70 hover:bg-slate-800 px-3 py-2 text-xs font-medium text-slate-200 cursor-pointer transition"
                            } else {
                                "rounded-xl border border-slate-300 bg-white hover:bg-slate-100 px-3 py-2 text-xs font-medium text-slate-700 cursor-pointer transition"
                            },
                            title: "Toggle Dark / Light Theme",
                            onclick: {
                                let mut apply = apply_settings.clone();
                                move |_| {
                                    let mut next = settings.read().clone();
                                    next.dark_mode = !next.dark_mode;
                                    apply(next);
                                }
                            },
                            if dark { "☀" } else { "🌙" }
                        }
                    }
                }
            }

            // Main Scrollable Workspace
            main { class: "flex-1 overflow-y-auto p-6 space-y-5",
                // Active Download Progress Banner (visible from every tab while downloading!)
                if let Some(prog) = dl_progress() {
                    div {
                        class: if dark {
                            "rounded-2xl border border-indigo-500/50 bg-indigo-950/40 p-4 space-y-2.5 shadow-lg"
                        } else {
                            "rounded-2xl border border-indigo-300 bg-indigo-50 p-4 space-y-2.5 shadow-sm"
                        },
                        div { class: "flex items-center justify-between gap-4",
                            div { class: "text-sm font-semibold",
                                "⬇ {prog.stage_label}"
                            }
                            div { class: "flex items-center gap-3",
                                span { class: "font-mono text-xs {muted_txt}",
                                    if let Some(total) = prog.total_bytes {
                                        "{(prog.downloaded_bytes as f32 / 1_048_576.0):.1} / {(total as f32 / 1_048_576.0):.1} MiB ({prog.percent():.0}%) · {prog.speed_mb_s:.1} MB/s"
                                    } else {
                                        "{(prog.downloaded_bytes as f32 / 1_048_576.0):.1} MiB · {prog.speed_mb_s:.1} MB/s"
                                    }
                                }
                                button {
                                    class: "rounded-lg bg-rose-500/20 hover:bg-rose-500/30 px-2.5 py-1 text-xs font-semibold text-rose-400 cursor-pointer",
                                    onclick: move |_| {
                                        if let Some(flag) = dl_cancel.read().as_ref() {
                                            flag.store(true, Ordering::Relaxed);
                                        }
                                    },
                                    "Cancel"
                                }
                            }
                        }
                        div {
                            class: if dark {
                                "h-2.5 w-full rounded-full bg-slate-800 overflow-hidden"
                            } else {
                                "h-2.5 w-full rounded-full bg-indigo-200 overflow-hidden"
                            },
                            div {
                                class: "h-full rounded-full bg-indigo-500 transition-all duration-100",
                                style: "width: {prog.percent():.1}%;",
                            }
                        }
                    }
                }

                // Error Banner (from Engine or Downloader)
                if let Some(err) = error_banner() {
                    div { class: "rounded-xl border border-rose-500/50 bg-rose-500/10 px-4 py-3 text-sm text-rose-400 flex items-center justify-between gap-3",
                        span { class: "select-text", "⚠ {err}" }
                        button {
                            class: "shrink-0 rounded-lg bg-rose-500/20 hover:bg-rose-500/30 px-2.5 py-1 text-xs font-semibold cursor-pointer",
                            onclick: move |_| error_banner.set(None),
                            "Dismiss"
                        }
                    }
                } else if let EngineStatus::Error(err) = &cur_snap.status {
                    div { class: "rounded-xl border border-rose-500/50 bg-rose-500/10 px-4 py-3 text-sm text-rose-400 flex items-center justify-between gap-3",
                        span { class: "select-text", "⚠ {err}" }
                        button {
                            class: "shrink-0 rounded-lg bg-rose-500/20 hover:bg-rose-500/30 px-2.5 py-1 text-xs font-semibold cursor-pointer",
                            onclick: {
                                let eng = engine.clone();
                                move |_| {
                                    eng.send(EngineCommand::PreloadModel);
                                }
                            },
                            "Retry"
                        }
                    }
                }

                if let Some(msg) = toast_msg() {
                    div { class: "rounded-xl border border-emerald-500/40 bg-emerald-500/10 px-4 py-2.5 text-xs font-medium text-emerald-400 flex items-center justify-between",
                        span { "✓ {msg}" }
                        button {
                            class: "text-emerald-300 hover:underline cursor-pointer",
                            onclick: move |_| toast_msg.set(None),
                            "Dismiss"
                        }
                    }
                }

                match active_tab() {
                    NavTab::Studio => rsx! {
                        // First-Time Setup Card when no speech model has been downloaded yet
                        if !has_model_ready {
                            div {
                                class: if dark {
                                    "rounded-2xl border border-amber-500/40 bg-amber-500/10 p-5 space-y-4"
                                } else {
                                    "rounded-2xl border border-amber-300 bg-amber-50 p-5 space-y-4"
                                },
                                div { class: "flex flex-wrap items-start justify-between gap-4",
                                    div { class: "space-y-1 max-w-xl",
                                        div { class: "text-xs font-bold uppercase tracking-wider text-amber-500",
                                            "First-Time Setup Required"
                                        }
                                        h2 { class: "text-lg font-bold",
                                            "Download a Speech Model to Begin"
                                        }
                                        p { class: "text-sm {muted_txt}",
                                            "TinyASR ships with zero pre-installed models so the app stays lightweight. Download any model from "
                                            span { class: "font-mono text-indigo-400 select-text", "{cur_settings.repo_url}" }
                                            " to unlock 100% offline voice typing."
                                        }
                                    }
                                    button {
                                        class: "rounded-xl bg-indigo-600 hover:bg-indigo-500 px-4 py-2.5 text-sm font-bold text-white shadow-md cursor-pointer transition",
                                        onclick: move |_| active_tab.set(NavTab::Recognition),
                                        "⬇ Open Model Downloader →"
                                    }
                                }

                                // Quick 1-Click Download shortcuts for common models
                                div { class: "grid grid-cols-1 md:grid-cols-3 gap-3 pt-1",
                                    for quick_file in ["en-fa.tzf", "en-ru-uk.tzf", "en-es-it-pt.tzf"] {
                                        if let Some(m) = cur_models.iter().find(|item| item.file == quick_file).cloned() {
                                            div {
                                                key: "{m.file}",
                                                class: if dark {
                                                    "rounded-xl border border-slate-800 bg-slate-900/90 p-3.5 flex flex-col justify-between gap-3"
                                                } else {
                                                    "rounded-xl border border-slate-200 bg-white p-3.5 flex flex-col justify-between gap-3"
                                                },
                                                div {
                                                    div { class: "text-sm font-semibold", "{m.title}" }
                                                    div { class: "text-xs {subtle_txt} mt-0.5", "{m.file} · {m.size_mb:.1} MiB" }
                                                }
                                                button {
                                                    disabled: is_downloading,
                                                    class: "w-full rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 px-3 py-2 text-xs font-bold text-white cursor-pointer transition",
                                                    onclick: {
                                                        let mut dl = start_model_download.clone();
                                                        let file = m.file.clone();
                                                        let mb = m.size_mb;
                                                        move |_| dl(file.clone(), mb)
                                                    },
                                                    "⬇ Download ({m.size_mb:.1} MiB)"
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        // Hero Action Card
                        div { class: card_cls,
                            div { class: "flex flex-wrap items-center justify-between gap-4",
                                div { class: "space-y-1",
                                    h1 { class: "text-xl font-bold tracking-tight",
                                        "Write with Your Voice in Any Program"
                                    }
                                    p { class: "text-sm {muted_txt}",
                                        "Click below or use the System Tray menu (\"● Start Writing in Any Program\") to dictate directly into any focused app."
                                    }
                                }

                                div { class: "flex items-center gap-3",
                                    button {
                                        disabled: is_loading,
                                        class: if is_writing {
                                            "rounded-xl bg-rose-600 hover:bg-rose-500 px-5 py-3 text-sm font-bold text-white shadow-lg shadow-rose-600/30 flex items-center gap-2 cursor-pointer transition"
                                        } else if !has_model_ready {
                                            "rounded-xl bg-amber-500 hover:bg-amber-400 px-5 py-3 text-sm font-bold text-slate-950 shadow-md flex items-center gap-2 cursor-pointer transition"
                                        } else {
                                            "rounded-xl bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 px-5 py-3 text-sm font-bold text-white shadow-lg shadow-indigo-600/30 flex items-center gap-2 cursor-pointer transition"
                                        },
                                        onclick: {
                                            let eng = engine.clone();
                                            move |_| {
                                                if is_writing {
                                                    eng.send(EngineCommand::Stop);
                                                } else if !has_model_ready {
                                                    active_tab.set(NavTab::Recognition);
                                                } else {
                                                    if settings.read().hide_on_start_writing {
                                                        window().set_visible(false);
                                                    }
                                                    eng.send(EngineCommand::Start(SessionMode::WriteExternal));
                                                }
                                            }
                                        },
                                        if is_writing {
                                            "■ Stop Writing"
                                        } else if is_loading {
                                            "⏳ Loading Speech Model…"
                                        } else if !has_model_ready {
                                            "⬇ Download Model First"
                                        } else {
                                            "● Start Writing in Any Program"
                                        }
                                    }

                                    button {
                                        disabled: is_loading || !has_model_ready,
                                        class: if is_testing {
                                            "rounded-xl border border-sky-500 bg-sky-500/20 px-4 py-3 text-sm font-semibold text-sky-300 cursor-pointer transition"
                                        } else if dark {
                                            "rounded-xl border border-slate-700 bg-slate-800 hover:bg-slate-700 disabled:opacity-45 px-4 py-3 text-sm font-semibold text-slate-200 cursor-pointer transition"
                                        } else {
                                            "rounded-xl border border-slate-300 bg-slate-100 hover:bg-slate-200 disabled:opacity-45 px-4 py-3 text-sm font-semibold text-slate-800 cursor-pointer transition"
                                        },
                                        onclick: {
                                            let eng = engine.clone();
                                            move |_| {
                                                if is_testing {
                                                    eng.send(EngineCommand::Stop);
                                                } else {
                                                    eng.send(EngineCommand::Start(SessionMode::TestPreviewOnly));
                                                }
                                            }
                                        },
                                        if is_testing { "■ Stop Mic Test" } else { "🎙 Test Mic Here" }
                                    }
                                }
                            }

                            // Live Audio Meter & Active Target Window Bar
                            div { class: "mt-5 pt-4 border-t border-slate-800/50 grid grid-cols-1 md:grid-cols-3 gap-4",
                                div { class: "space-y-1.5",
                                    div { class: "flex items-center justify-between text-xs",
                                        span { class: muted_txt, "Microphone Input Level" }
                                        span { class: "font-mono text-[11px] {muted_txt}",
                                            if cur_snap.status.is_listening() {
                                                "{meter_db():.0} dBFS"
                                            } else {
                                                "Idle"
                                            }
                                        }
                                    }
                                    div {
                                        class: if dark {
                                            "h-2.5 w-full rounded-full bg-slate-800 overflow-hidden"
                                        } else {
                                            "h-2.5 w-full rounded-full bg-slate-200 overflow-hidden"
                                        },
                                        div {
                                            class: if meter_pct() > 0.85 {
                                                "h-full rounded-full bg-rose-500 transition-all duration-75"
                                            } else if meter_pct() > 0.6 {
                                                "h-full rounded-full bg-amber-400 transition-all duration-75"
                                            } else {
                                                "h-full rounded-full bg-emerald-500 transition-all duration-75"
                                            },
                                            style: "width: {(meter_pct() * 100.0):.1}%;",
                                        }
                                    }
                                    div { class: "text-[11px] truncate {subtle_txt}",
                                        if !cur_snap.active_mic_name.is_empty() {
                                            "Input: {cur_snap.active_mic_name} ({cur_snap.active_mic_rate} Hz)"
                                        } else if let Some(sel) = &cur_settings.selected_mic {
                                            "Selected: {sel}"
                                        } else {
                                            "Selected: System Default Microphone"
                                        }
                                    }
                                }

                                div { class: "space-y-1",
                                    div { class: "text-xs {muted_txt}", "Active Language & Model" }
                                    div { class: "text-sm font-semibold truncate",
                                        if !has_model_ready {
                                            "No model downloaded yet"
                                        } else if !cur_snap.active_lang.is_empty() {
                                            "{language_display_name(&cur_snap.active_lang)}"
                                        } else {
                                            "{language_display_name(&cur_settings.language)}"
                                        }
                                    }
                                    div { class: "text-[11px] {subtle_txt}",
                                        if let Some(loaded) = &cur_snap.loaded_model_file {
                                            "Ready: {loaded} ({cur_snap.model_load_ms} ms)"
                                        } else if !has_model_ready {
                                            "Click 'Models & Languages' to download"
                                        } else {
                                            "Preparing {cur_settings.model_file}…"
                                        }
                                    }
                                }

                                div { class: "space-y-1",
                                    div { class: "text-xs {muted_txt}", "Active Target Window" }
                                    div { class: "text-sm font-semibold truncate",
                                        "{cur_snap.active_window.display_label()}"
                                    }
                                    div { class: "text-[11px] {subtle_txt}",
                                        "Words written this session: {cur_snap.words_written_count}"
                                    }
                                }
                            }
                        }

                        // Live Transcript Stream Card
                        div { class: card_cls,
                            div { class: "flex items-center justify-between mb-3",
                                div { class: "flex items-center gap-2.5",
                                    h2 { class: "text-sm font-bold uppercase tracking-wider {muted_txt}",
                                        "Live Recognition Transcript"
                                    }
                                    if let Some(eou) = cur_snap.last_eou_prob {
                                        span {
                                            class: if dark {
                                                "rounded-full bg-slate-800 px-2.5 py-0.5 text-[11px] text-slate-300 font-mono"
                                            } else {
                                                "rounded-full bg-slate-100 px-2.5 py-0.5 text-[11px] text-slate-600 font-mono"
                                            },
                                            "EOU: {(eou * 100.0):.0}%"
                                        }
                                    }
                                }
                                div { class: "flex items-center gap-2",
                                    button {
                                        class: if dark {
                                            "rounded-lg border border-slate-700 bg-slate-800/80 hover:bg-slate-700 px-3 py-1.5 text-xs font-medium text-slate-200 cursor-pointer"
                                        } else {
                                            "rounded-lg border border-slate-300 bg-slate-100 hover:bg-slate-200 px-3 py-1.5 text-xs font-medium text-slate-700 cursor-pointer"
                                        },
                                        onclick: {
                                            let segs = cur_snap.segments.clone();
                                            move |_| {
                                                let full: String = segs
                                                    .iter()
                                                    .map(|s| s.text.as_str())
                                                    .collect::<Vec<_>>()
                                                    .join(" ");
                                                if !full.is_empty()
                                                    && let Ok(mut cb) = arboard::Clipboard::new()
                                                    && cb.set_text(full).is_ok()
                                                {
                                                    toast_msg.set(Some("Copied transcript to clipboard".into()));
                                                }
                                            }
                                        },
                                        "Copy All"
                                    }
                                    button {
                                        class: if dark {
                                            "rounded-lg border border-slate-700 bg-slate-800/80 hover:bg-slate-700 px-3 py-1.5 text-xs font-medium text-slate-300 cursor-pointer"
                                        } else {
                                            "rounded-lg border border-slate-300 bg-slate-100 hover:bg-slate-200 px-3 py-1.5 text-xs font-medium text-slate-700 cursor-pointer"
                                        },
                                        onclick: {
                                            let eng = engine.clone();
                                            move |_| {
                                                eng.send(EngineCommand::ClearTranscript);
                                            }
                                        },
                                        "Clear"
                                    }
                                }
                            }

                            div {
                                dir: "auto",
                                class: if dark {
                                    "min-h-44 max-h-60 overflow-y-auto rounded-xl border border-slate-800 bg-slate-950 p-4 space-y-2.5 select-text text-base leading-relaxed"
                                } else {
                                    "min-h-44 max-h-60 overflow-y-auto rounded-xl border border-slate-200 bg-slate-50 p-4 space-y-2.5 select-text text-base leading-relaxed"
                                },
                                if cur_snap.segments.is_empty()
                                    && cur_snap.partial_open.is_empty()
                                    && cur_snap.partial_tail.is_empty()
                                {
                                    div { class: "h-32 flex flex-col items-center justify-center text-center {subtle_txt} text-sm",
                                        p { "No speech transcribed yet." }
                                        p { class: "text-xs mt-1",
                                            "Download a model, then click \"🎙 Test Mic Here\" or \"● Start Writing in Any Program\"."
                                        }
                                    }
                                } else {
                                    for (idx, seg) in cur_snap.segments.iter().enumerate() {
                                        div { key: "{idx}", class: "flex items-baseline gap-2.5",
                                            span { class: "shrink-0 font-mono text-[11px] px-1.5 py-0.5 rounded bg-indigo-500/15 text-indigo-400",
                                                "{seg.timestamp_label} · {seg.lang}"
                                            }
                                            span { dir: "auto", "{seg.text}" }
                                        }
                                    }
                                    if !cur_snap.partial_open.is_empty() || !cur_snap.partial_tail.is_empty() {
                                        div { class: "flex items-baseline gap-2.5 pt-1",
                                            span { class: "shrink-0 font-mono text-[11px] px-1.5 py-0.5 rounded bg-amber-500/20 text-amber-400",
                                                "LIVE"
                                            }
                                            span { dir: "auto",
                                                span { class: "font-medium text-indigo-400", "{cur_snap.partial_open}" }
                                                if !cur_snap.partial_open.is_empty() && !cur_snap.partial_tail.is_empty() {
                                                    span { " " }
                                                }
                                                span { class: muted_txt, "{cur_snap.partial_tail}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        // Scratchpad Card
                        div { class: card_cls,
                            div { class: "flex items-center justify-between mb-2",
                                label { class: "text-xs font-bold uppercase tracking-wider {muted_txt}",
                                    "Quick Notes / Scratchpad"
                                }
                                span { class: "text-xs {subtle_txt}",
                                    "Close window [×] at any time — reopen or quit from the System Tray menu"
                                }
                            }
                            textarea {
                                dir: "auto",
                                rows: "3",
                                placeholder: "Optional scratchpad for editing or testing text…",
                                class: "{input_cls} select-text resize-none",
                                value: "{scratchpad}",
                                oninput: move |ev| scratchpad.set(ev.value()),
                            }
                        }
                    },

                    NavTab::Microphone => rsx! {
                        div { class: card_cls,
                            div { class: "flex items-center justify-between mb-4",
                                div {
                                    h2 { class: "text-lg font-bold", "Microphone & Input Signal" }
                                    p { class: "text-sm {muted_txt}",
                                        "Choose which hardware or PipeWire/PulseAudio microphone TinyASR listens to."
                                    }
                                }
                                button {
                                    class: if dark {
                                        "rounded-xl border border-slate-700 bg-slate-800 hover:bg-slate-700 px-3.5 py-2 text-xs font-semibold text-slate-200 cursor-pointer"
                                    } else {
                                        "rounded-xl border border-slate-300 bg-slate-100 hover:bg-slate-200 px-3.5 py-2 text-xs font-semibold text-slate-800 cursor-pointer"
                                    },
                                    onclick: {
                                        let rebuild = rebuild_tray.clone();
                                        move |_| {
                                            let found = list_microphones();
                                            let s = settings.read().clone();
                                            let mdls = models.read().clone();
                                            let writing = snap.read().status.is_writing_external();
                                            rebuild(&s, &found, &mdls, writing);
                                            mics.set(found);
                                            toast_msg.set(Some("Refreshed microphone device list".into()));
                                        }
                                    },
                                    "↻ Refresh Microphones"
                                }
                            }

                            div { class: "space-y-5",
                                div { class: "space-y-2",
                                    label { class: "block text-sm font-semibold", "Input Microphone Device" }
                                    CustomSelect {
                                        options: mic_options,
                                        value: cur_settings.selected_mic.clone().unwrap_or_default(),
                                        dark: dark,
                                        on_change: {
                                            let mut apply = apply_settings.clone();
                                            move |val: String| {
                                                let mut next = settings.read().clone();
                                                next.selected_mic = if val.is_empty() { None } else { Some(val) };
                                                apply(next);
                                            }
                                        },
                                    }
                                }

                                div { class: "space-y-2",
                                    div { class: "flex items-center justify-between text-sm",
                                        label { class: "font-semibold", "Microphone Pre-Amp Gain" }
                                        span { class: "font-mono text-indigo-400 font-semibold",
                                            "{(cur_settings.mic_gain * 100.0):.0}% ({cur_settings.mic_gain:.2}×)"
                                        }
                                    }
                                    input {
                                        r#type: "range",
                                        min: "25",
                                        max: "400",
                                        step: "5",
                                        class: "w-full accent-indigo-500 cursor-pointer",
                                        value: "{(cur_settings.mic_gain * 100.0).round() as i32}",
                                        oninput: {
                                            let mut apply = apply_settings.clone();
                                            move |ev| {
                                                if let Ok(pct) = ev.value().parse::<f32>() {
                                                    let mut next = settings.read().clone();
                                                    next.mic_gain = (pct / 100.0).clamp(0.25, 4.0);
                                                    apply(next);
                                                }
                                            }
                                        },
                                    }
                                    p { class: "text-xs {subtle_txt}",
                                        "100% (1.00×) preserves raw microphone signal (recommended for Silero VAD). Raise if your mic is unusually quiet."
                                    }
                                }

                                div { class: "space-y-2",
                                    div { class: "flex items-center justify-between text-sm",
                                        label { class: "font-semibold", "Background Noise Floor Gate" }
                                        span { class: "font-mono text-indigo-400 font-semibold",
                                            if cur_settings.noise_gate_db <= -79.0 {
                                                "Off (-80 dB)"
                                            } else {
                                                "{cur_settings.noise_gate_db:.0} dBFS"
                                            }
                                        }
                                    }
                                    input {
                                        r#type: "range",
                                        min: "-80",
                                        max: "-30",
                                        step: "1",
                                        class: "w-full accent-indigo-500 cursor-pointer",
                                        value: "{cur_settings.noise_gate_db.round() as i32}",
                                        oninput: {
                                            let mut apply = apply_settings.clone();
                                            move |ev| {
                                                if let Ok(db) = ev.value().parse::<f32>() {
                                                    let mut next = settings.read().clone();
                                                    next.noise_gate_db = db.clamp(-80.0, -30.0);
                                                    apply(next);
                                                }
                                            }
                                        },
                                    }
                                    p { class: "text-xs {subtle_txt}",
                                        "TinyASR includes built-in neural Silero VAD. Gently raising this attenuates constant fan or room hum."
                                    }
                                }
                            }
                        }
                    },

                    NavTab::Recognition => rsx! {
                        // Model Downloader & Manager Card
                        div { class: card_cls,
                            div { class: "flex flex-wrap items-start justify-between gap-4 mb-4",
                                div {
                                    h2 { class: "text-lg font-bold", "Download & Manage Speech Models" }
                                    p { class: "text-sm {muted_txt}",
                                        "Models are downloaded directly from the official repository and stored in "
                                        span { class: "font-mono text-xs select-text", "{cur_settings.resolve_models_dir().display()}" }
                                    }
                                }
                                span {
                                    class: if dark {
                                        "rounded-full bg-slate-800 px-3 py-1 text-xs font-semibold text-slate-300"
                                    } else {
                                        "rounded-full bg-slate-100 px-3 py-1 text-xs font-semibold text-slate-700"
                                    },
                                    "{downloaded_count} / {cur_models.len()} Installed"
                                }
                            }

                            // Repository URL input
                            div { class: "mb-5 space-y-1.5",
                                label { class: "block text-xs font-bold uppercase tracking-wider {muted_txt}",
                                    "Model Repository URL"
                                }
                                div { class: "flex gap-2",
                                    input {
                                        r#type: "text",
                                        class: "{input_cls} font-mono text-xs select-text",
                                        value: "{cur_settings.repo_url}",
                                        onchange: {
                                            let mut apply = apply_settings.clone();
                                            move |ev| {
                                                let mut next = settings.read().clone();
                                                let v = ev.value();
                                                next.repo_url = if v.trim().is_empty() {
                                                    DEFAULT_REPO_URL.to_string()
                                                } else {
                                                    v.trim().to_string()
                                                };
                                                apply(next);
                                            }
                                        },
                                    }
                                    if cur_settings.repo_url != DEFAULT_REPO_URL {
                                        button {
                                            class: if dark {
                                                "shrink-0 rounded-xl border border-slate-700 bg-slate-800 hover:bg-slate-700 px-3 py-2 text-xs font-semibold cursor-pointer"
                                            } else {
                                                "shrink-0 rounded-xl border border-slate-300 bg-slate-100 hover:bg-slate-200 px-3 py-2 text-xs font-semibold cursor-pointer"
                                            },
                                            onclick: {
                                                let mut apply = apply_settings.clone();
                                                move |_| {
                                                    let mut next = settings.read().clone();
                                                    next.repo_url = DEFAULT_REPO_URL.to_string();
                                                    apply(next);
                                                }
                                            },
                                            "Reset"
                                        }
                                    }
                                }
                            }

                            // Grid of all 11 downloadable models
                            div { class: "grid grid-cols-1 md:grid-cols-2 gap-3",
                                for m in cur_models.iter() {
                                    {
                                        let is_selected = cur_settings.model_file == m.file && m.available_on_disk;
                                        let this_downloading = dl_progress
                                            .read()
                                            .as_ref()
                                            .is_some_and(|p| p.model_file == m.file);
                                        let card_border = if is_selected {
                                            if dark {
                                                "rounded-xl border-2 border-indigo-500 bg-indigo-950/25 p-4 flex flex-col justify-between gap-3"
                                            } else {
                                                "rounded-xl border-2 border-indigo-500 bg-indigo-50/50 p-4 flex flex-col justify-between gap-3"
                                            }
                                        } else if dark {
                                            "rounded-xl border border-slate-800 bg-slate-950/60 p-4 flex flex-col justify-between gap-3"
                                        } else {
                                            "rounded-xl border border-slate-200 bg-slate-50 p-4 flex flex-col justify-between gap-3"
                                        };

                                        rsx! {
                                            div { key: "{m.file}", class: card_border,
                                                div { class: "space-y-1",
                                                    div { class: "flex items-start justify-between gap-2",
                                                        div { class: "text-sm font-bold", "{m.title}" }
                                                        if m.available_on_disk {
                                                            span { class: "shrink-0 rounded-full bg-emerald-500/20 px-2 py-0.5 text-[10px] font-bold text-emerald-400",
                                                                "✓ Downloaded"
                                                            }
                                                        } else {
                                                            span { class: "shrink-0 font-mono text-xs {subtle_txt}",
                                                                "{m.size_mb:.1} MiB"
                                                            }
                                                        }
                                                    }
                                                    div { class: "text-xs font-mono {subtle_txt}",
                                                        "{m.file}.gz · Languages: {m.langs.join(\", \")}"
                                                    }
                                                }

                                                div { class: "flex items-center gap-2 pt-1",
                                                    if m.available_on_disk {
                                                        button {
                                                            disabled: is_selected,
                                                            class: if is_selected {
                                                                "flex-1 rounded-lg bg-emerald-600/25 border border-emerald-500/40 px-3 py-2 text-xs font-bold text-emerald-300 cursor-default"
                                                            } else {
                                                                "flex-1 rounded-lg bg-indigo-600 hover:bg-indigo-500 px-3 py-2 text-xs font-bold text-white cursor-pointer transition"
                                                            },
                                                            onclick: {
                                                                let mut apply = apply_settings.clone();
                                                                let file = m.file.clone();
                                                                move |_| {
                                                                    let mut next = settings.read().clone();
                                                                    next.model_file = file.clone();
                                                                    next.language = "auto".to_string();
                                                                    apply(next);
                                                                }
                                                            },
                                                            if is_selected { "✓ Active Model" } else { "Use This Model" }
                                                        }
                                                        button {
                                                            disabled: is_downloading,
                                                            class: if dark {
                                                                "rounded-lg border border-slate-700 bg-slate-900 hover:bg-rose-600/20 hover:border-rose-500/50 hover:text-rose-400 px-3 py-2 text-xs font-semibold text-slate-400 cursor-pointer transition"
                                                            } else {
                                                                "rounded-lg border border-slate-300 bg-white hover:bg-rose-50 hover:text-rose-600 px-3 py-2 text-xs font-semibold text-slate-600 cursor-pointer transition"
                                                            },
                                                            title: "Delete downloaded model from disk",
                                                            onclick: {
                                                                let mut apply = apply_settings.clone();
                                                                let file = m.file.clone();
                                                                move |_| {
                                                                    let cur = settings.read().clone();
                                                                    let dir = cur.resolve_models_dir();
                                                                    if let Err(e) = delete_model_from_disk(&dir, &file) {
                                                                        error_banner.set(Some(format!("Failed deleting {file}: {e}")));
                                                                        return;
                                                                    }
                                                                    let mut next = cur;
                                                                    if next.model_file == file {
                                                                        next.model_file = first_installed_model(&dir).unwrap_or_default();
                                                                        next.language = "auto".to_string();
                                                                    }
                                                                    apply(next);
                                                                    toast_msg.set(Some(format!("Removed '{file}' from disk.")));
                                                                }
                                                            },
                                                            "Delete"
                                                        }
                                                    } else {
                                                        button {
                                                            disabled: is_downloading,
                                                            class: if this_downloading {
                                                                "w-full rounded-lg bg-indigo-600/50 px-3 py-2 text-xs font-bold text-white cursor-wait"
                                                            } else {
                                                                "w-full rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-45 px-3 py-2 text-xs font-bold text-white cursor-pointer transition"
                                                            },
                                                            onclick: {
                                                                let mut dl = start_model_download.clone();
                                                                let file = m.file.clone();
                                                                let mb = m.size_mb;
                                                                move |_| dl(file.clone(), mb)
                                                            },
                                                            if this_downloading {
                                                                "⏳ Downloading…"
                                                            } else {
                                                                "⬇ Download Model ({m.size_mb:.1} MiB)"
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        // Decoder & Language Parameters Card
                        div { class: card_cls,
                            h3 { class: "text-base font-bold mb-4", "Recognition Language & Decoder Settings" }
                            div { class: "space-y-5",
                                div { class: "space-y-2",
                                    label { class: "block text-sm font-semibold", "Recognition Language" }
                                    CustomSelect {
                                        options: lang_options,
                                        value: cur_settings.language.clone(),
                                        dark: dark,
                                        disabled: !has_model_ready,
                                        placeholder: "Download a model first…".to_string(),
                                        on_change: {
                                            let mut apply = apply_settings.clone();
                                            move |val: String| {
                                                let mut next = settings.read().clone();
                                                next.language = val;
                                                apply(next);
                                            }
                                        },
                                    }
                                    p { class: "text-xs {subtle_txt}",
                                        "Selecting a single language skips multi-language comparison passes and runs fastest."
                                    }
                                }

                                div { class: "grid grid-cols-1 md:grid-cols-2 gap-4",
                                    div { class: "space-y-2",
                                        label { class: "block text-sm font-semibold", "Full-Context Beam Width" }
                                        CustomSelect {
                                            options: beam_options,
                                            value: cur_settings.beam_size.to_string(),
                                            dark: dark,
                                            on_change: {
                                                let mut apply = apply_settings.clone();
                                                move |val: String| {
                                                    if let Ok(b) = val.parse::<usize>() {
                                                        let mut next = settings.read().clone();
                                                        next.beam_size = b.clamp(1, 8);
                                                        apply(next);
                                                    }
                                                }
                                            },
                                        }
                                    }

                                    div { class: "space-y-2",
                                        div { class: "flex items-center justify-between text-sm",
                                            label { class: "font-semibold", "Inference CPU Threads" }
                                            span { class: "font-mono text-indigo-400 font-semibold",
                                                "{cur_settings.threads} threads"
                                            }
                                        }
                                        input {
                                            r#type: "range",
                                            min: "1",
                                            max: "12",
                                            step: "1",
                                            class: "w-full accent-indigo-500 cursor-pointer mt-2",
                                            value: "{cur_settings.threads}",
                                            oninput: {
                                                let mut apply = apply_settings.clone();
                                                move |ev| {
                                                    if let Ok(t) = ev.value().parse::<usize>() {
                                                        let mut next = settings.read().clone();
                                                        next.threads = t.clamp(1, 16);
                                                        apply(next);
                                                    }
                                                }
                                            },
                                        }
                                    }
                                }

                                label { class: "flex items-center justify-between rounded-xl border border-slate-800/60 p-3.5 cursor-pointer",
                                    div {
                                        div { class: "text-sm font-semibold", "Low-CPU Power Saver Mode" }
                                        div { class: "text-xs {muted_txt}",
                                            "Spaces out mid-sentence re-decodes and uses greedy search until sentence end."
                                        }
                                    }
                                    input {
                                        r#type: "checkbox",
                                        class: "h-4 w-4 accent-indigo-500 cursor-pointer",
                                        checked: cur_settings.low_cpu,
                                        onchange: {
                                            let mut apply = apply_settings.clone();
                                            move |ev| {
                                                let mut next = settings.read().clone();
                                                next.low_cpu = ev.checked();
                                                apply(next);
                                            }
                                        },
                                    }
                                }
                            }
                        }
                    },

                    NavTab::WritingAndTray => rsx! {
                        div { class: card_cls,
                            h2 { class: "text-lg font-bold mb-1", "Program Text Writing & System Tray" }
                            p { class: "text-sm {muted_txt} mb-5",
                                "Control how TinyASR types text into active applications and behaves when closed."
                            }

                            div { class: "space-y-4",
                                div { class: "space-y-2",
                                    label { class: "block text-sm font-semibold", "Dictation Typing Mode" }
                                    CustomSelect {
                                        options: typing_mode_options,
                                        value: match cur_settings.typing_mode {
                                            TypingMode::CommittedPhrases => "commit".to_string(),
                                            TypingMode::LiveStreaming => "live".to_string(),
                                        },
                                        dark: dark,
                                        on_change: {
                                            let mut apply = apply_settings.clone();
                                            move |val: String| {
                                                let mut next = settings.read().clone();
                                                next.typing_mode = if val == "live" {
                                                    TypingMode::LiveStreaming
                                                } else {
                                                    TypingMode::CommittedPhrases
                                                };
                                                apply(next);
                                            }
                                        },
                                    }
                                }

                                div { class: "space-y-2",
                                    label { class: "block text-sm font-semibold", "Text Injection Method" }
                                    CustomSelect {
                                        options: injection_options,
                                        value: match cur_settings.injection_method {
                                            InjectionMethod::UnicodeKeysym => "keysym".to_string(),
                                            InjectionMethod::ClipboardPaste => "paste".to_string(),
                                            InjectionMethod::ClipboardOnly => "clipboard".to_string(),
                                        },
                                        dark: dark,
                                        on_change: {
                                            let mut apply = apply_settings.clone();
                                            move |val: String| {
                                                let mut next = settings.read().clone();
                                                next.injection_method = match val.as_str() {
                                                    "paste" => InjectionMethod::ClipboardPaste,
                                                    "clipboard" => InjectionMethod::ClipboardOnly,
                                                    _ => InjectionMethod::UnicodeKeysym,
                                                };
                                                apply(next);
                                            }
                                        },
                                    }
                                }

                                div { class: "space-y-1.5",
                                    div { class: "flex items-center justify-between text-sm",
                                        label { class: "font-semibold", "Inter-Keystroke Pacing Delay" }
                                        span { class: "font-mono text-indigo-400 font-semibold",
                                            "{cur_settings.keystroke_delay_ms} ms"
                                        }
                                    }
                                    input {
                                        r#type: "range",
                                        min: "2",
                                        max: "25",
                                        step: "1",
                                        class: "w-full accent-indigo-500 cursor-pointer",
                                        value: "{cur_settings.keystroke_delay_ms}",
                                        oninput: {
                                            let mut apply = apply_settings.clone();
                                            move |ev| {
                                                if let Ok(ms) = ev.value().parse::<u64>() {
                                                    let mut next = settings.read().clone();
                                                    next.keystroke_delay_ms = ms.clamp(2, 30);
                                                    apply(next);
                                                }
                                            }
                                        },
                                    }
                                }

                                div { class: "grid grid-cols-1 md:grid-cols-2 gap-3 pt-1",
                                    label { class: "flex items-center justify-between rounded-xl border border-slate-800/60 p-3.5 cursor-pointer",
                                        div {
                                            div { class: "text-sm font-semibold", "Close Window to System Tray" }
                                            div { class: "text-xs {muted_txt}", "Keep TinyASR running in tray on [×] close" }
                                        }
                                        input {
                                            r#type: "checkbox",
                                            class: "h-4 w-4 accent-indigo-500 cursor-pointer",
                                            checked: cur_settings.close_to_tray,
                                            onchange: {
                                                let mut apply = apply_settings.clone();
                                                move |ev| {
                                                    let mut next = settings.read().clone();
                                                    next.close_to_tray = ev.checked();
                                                    apply(next);
                                                }
                                            }
                                        }
                                    }

                                    label { class: "flex items-center justify-between rounded-xl border border-slate-800/60 p-3.5 cursor-pointer",
                                        div {
                                            div { class: "text-sm font-semibold", "Hide Window When Starting Dictation" }
                                            div { class: "text-xs {muted_txt}", "Focus returns immediately to your active app" }
                                        }
                                        input {
                                            r#type: "checkbox",
                                            class: "h-4 w-4 accent-indigo-500 cursor-pointer",
                                            checked: cur_settings.hide_on_start_writing,
                                            onchange: {
                                                let mut apply = apply_settings.clone();
                                                move |ev| {
                                                    let mut next = settings.read().clone();
                                                    next.hide_on_start_writing = ev.checked();
                                                    apply(next);
                                                }
                                            }
                                        }
                                    }

                                    label { class: "flex items-center justify-between rounded-xl border border-slate-800/60 p-3.5 cursor-pointer",
                                        div {
                                            div { class: "text-sm font-semibold", "Append Space After Phrases" }
                                            div { class: "text-xs {muted_txt}", "Separates consecutive sentences naturally" }
                                        }
                                        input {
                                            r#type: "checkbox",
                                            class: "h-4 w-4 accent-indigo-500 cursor-pointer",
                                            checked: cur_settings.trailing_space,
                                            onchange: {
                                                let mut apply = apply_settings.clone();
                                                move |ev| {
                                                    let mut next = settings.read().clone();
                                                    next.trailing_space = ev.checked();
                                                    apply(next);
                                                }
                                            }
                                        }
                                    }

                                    label { class: "flex items-center justify-between rounded-xl border border-slate-800/60 p-3.5 cursor-pointer",
                                        div {
                                            div { class: "text-sm font-semibold", "Strip Trailing Period" }
                                            div { class: "text-xs {muted_txt}", "Handy for short commands or search fields" }
                                        }
                                        input {
                                            r#type: "checkbox",
                                            class: "h-4 w-4 accent-indigo-500 cursor-pointer",
                                            checked: cur_settings.strip_trailing_period,
                                            onchange: {
                                                let mut apply = apply_settings.clone();
                                                move |ev| {
                                                    let mut next = settings.read().clone();
                                                    next.strip_trailing_period = ev.checked();
                                                    apply(next);
                                                }
                                            }
                                        }
                                    }

                                    label { class: "flex items-center justify-between rounded-xl border border-slate-800/60 p-3.5 cursor-pointer",
                                        div {
                                            div { class: "text-sm font-semibold", "Start Minimized in Tray" }
                                            div { class: "text-xs {muted_txt}", "Launch silently into the system tray" }
                                        }
                                        input {
                                            r#type: "checkbox",
                                            class: "h-4 w-4 accent-indigo-500 cursor-pointer",
                                            checked: cur_settings.start_minimized,
                                            onchange: {
                                                let mut apply = apply_settings.clone();
                                                move |ev| {
                                                    let mut next = settings.read().clone();
                                                    next.start_minimized = ev.checked();
                                                    apply(next);
                                                }
                                            }
                                        }
                                    }

                                    label { class: "flex items-center justify-between rounded-xl border border-slate-800/60 p-3.5 cursor-pointer",
                                        div {
                                            div { class: "text-sm font-semibold", "Enable Global Hotkey" }
                                            div { class: "text-xs {muted_txt}", "Toggle writing anywhere with keyboard" }
                                        }
                                        input {
                                            r#type: "checkbox",
                                            class: "h-4 w-4 accent-indigo-500 cursor-pointer",
                                            checked: cur_settings.global_hotkey_enabled,
                                            onchange: {
                                                let mut apply = apply_settings.clone();
                                                move |ev| {
                                                    let mut next = settings.read().clone();
                                                    next.global_hotkey_enabled = ev.checked();
                                                    apply(next);
                                                }
                                            }
                                        }
                                    }
                                }

                                if cur_settings.global_hotkey_enabled {
                                    div { class: "space-y-2 pt-2",
                                        label { class: "block text-sm font-semibold", "Global Toggle Shortcut" }
                                        CustomSelect {
                                            options: hotkey_options,
                                            value: cur_settings.global_hotkey.clone(),
                                            dark: dark,
                                            on_change: {
                                                let mut apply = apply_settings.clone();
                                                move |val: String| {
                                                    let mut next = settings.read().clone();
                                                    next.global_hotkey = val;
                                                    apply(next);
                                                }
                                            },
                                        }
                                    }
                                }
                            }
                        }
                    },

                    NavTab::About => rsx! {
                        // App Identity Card
                        div { class: card_cls,
                            div { class: "flex flex-wrap items-center gap-4 pb-5 border-b border-slate-800/50",
                                div { class: "h-14 w-14 rounded-2xl bg-indigo-600 flex items-center justify-center text-2xl text-white font-bold shadow-lg shadow-indigo-600/30",
                                    "🎙"
                                }
                                div { class: "space-y-1",
                                    div { class: "flex items-center gap-2.5",
                                        h2 { class: "text-xl font-bold tracking-tight", "TinyASR Studio" }
                                        span { class: "rounded-full bg-indigo-500/20 px-2.5 py-0.5 text-xs font-mono font-semibold text-indigo-400",
                                            "v0.1.0 · Engine API v{tinyasr::version()}"
                                        }
                                    }
                                    p { class: "text-sm {muted_txt}",
                                        "On-device desktop voice-to-text & universal dictation powered by Rust and Tailwind CSS."
                                    }
                                }
                            }

                            p { class: "mt-4 text-sm leading-relaxed {muted_txt}",
                                "TinyASR Studio lets you dictate directly into any active desktop application with 100% offline privacy. "
                                "Audio never leaves your computer — speech models are downloaded on demand and executed locally on your CPU with quantized SIMD inference."
                            }
                        }

                        // GitHub Links Grid (Author + Upstream Core Engine)
                        div { class: "grid grid-cols-1 md:grid-cols-2 gap-4",
                            // Author GitHub Card
                            div { class: card_cls,
                                div { class: "flex flex-col justify-between h-full gap-4",
                                    div { class: "space-y-1.5",
                                        div { class: "text-xs font-bold uppercase tracking-wider text-indigo-400",
                                            "Application Author & Developer"
                                        }
                                        h3 { class: "text-lg font-bold", "Hr-ArshA" }
                                        p { class: "text-sm {muted_txt}",
                                            "Creator of TinyASR Studio GUI, system tray workflow, on-demand model downloader, and live program text injection."
                                        }
                                    }
                                    div { class: "pt-2",
                                        a {
                                            href: "https://github.com/Hr-ArshA",
                                            class: "inline-flex items-center justify-center gap-2 w-full rounded-xl bg-indigo-600 hover:bg-indigo-500 px-4 py-2.5 text-sm font-bold text-white shadow-md cursor-pointer transition",
                                            "GitHub · github.com/Hr-ArshA ↗"
                                        }
                                    }
                                }
                            }

                            // Core ASR Engine GitHub Card
                            div { class: card_cls,
                                div { class: "flex flex-col justify-between h-full gap-4",
                                    div { class: "space-y-1.5",
                                        div { class: "text-xs font-bold uppercase tracking-wider text-emerald-400",
                                            "Core ASR Engine & Models"
                                        }
                                        h3 { class: "text-lg font-bold", "dkaraush / tinyasr" }
                                        p { class: "text-sm {muted_txt}",
                                            "Zero-dependency Rust Zipformer2 RNN-T/TDT speech recognition library, Silero VAD integration, and quantized multilingual .tzf models."
                                        }
                                    }
                                    div { class: "pt-2",
                                        a {
                                            href: "https://github.com/dkaraush/tinyasr",
                                            class: if dark {
                                                "inline-flex items-center justify-center gap-2 w-full rounded-xl border border-slate-700 bg-slate-800 hover:bg-slate-700 px-4 py-2.5 text-sm font-bold text-slate-100 cursor-pointer transition"
                                            } else {
                                                "inline-flex items-center justify-center gap-2 w-full rounded-xl border border-slate-300 bg-slate-100 hover:bg-slate-200 px-4 py-2.5 text-sm font-bold text-slate-900 cursor-pointer transition"
                                            },
                                            "Upstream Engine · github.com/dkaraush/tinyasr ↗"
                                        }
                                    }
                                }
                            }
                        }

                        // Technology & License Card
                        div { class: card_cls,
                            h3 { class: "text-sm font-bold uppercase tracking-wider {muted_txt} mb-3",
                                "Technology Stack & License"
                            }
                            div { class: "grid grid-cols-1 md:grid-cols-2 gap-3 text-sm",
                                div {
                                    class: if dark {
                                        "rounded-xl border border-slate-800 bg-slate-950/60 p-3.5"
                                    } else {
                                        "rounded-xl border border-slate-200 bg-slate-50 p-3.5"
                                    },
                                    div { class: "font-semibold", "GUI & Styling" }
                                    div { class: "text-xs {muted_txt} mt-0.5", "Rust · Dioxus Desktop 0.7 · Pure-Rust Tailwind CSS (encre-css)" }
                                }
                                div {
                                    class: if dark {
                                        "rounded-xl border border-slate-800 bg-slate-950/60 p-3.5"
                                    } else {
                                        "rounded-xl border border-slate-200 bg-slate-50 p-3.5"
                                    },
                                    div { class: "font-semibold", "Audio & Input" }
                                    div { class: "text-xs {muted_txt} mt-0.5", "cpal 16 kHz Resampler · X11 XTest Unicode Keysyms · Clipboard Paste" }
                                }
                                div {
                                    class: if dark {
                                        "rounded-xl border border-slate-800 bg-slate-950/60 p-3.5 md:col-span-2"
                                    } else {
                                        "rounded-xl border border-slate-200 bg-slate-50 p-3.5 md:col-span-2"
                                    },
                                    div { class: "font-semibold", "Open-Source License" }
                                    div { class: "text-xs {muted_txt} mt-0.5",
                                        "Licensed under the GNU General Public License v3.0 or later (GPL-3.0-or-later)."
                                    }
                                }
                            }
                        }
                    },
                }
            }
        }
    }
}
