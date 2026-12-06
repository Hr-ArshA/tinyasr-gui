mod audio;
mod downloader;
mod engine;
mod icon;
mod settings;
mod typer;
mod ui;

use crate::engine::EngineHandle;
use crate::icon::generate_rgba_icon;
use crate::settings::AppSettings;
use crate::ui::AppProps;
use dioxus::LaunchBuilder;
use dioxus::desktop::tao::window::Icon as WindowIcon;
use dioxus::desktop::{Config, LogicalSize, WindowBuilder, WindowCloseBehaviour};

fn build_tailwind_head() -> String {
    let sources = [include_str!("ui.rs"), include_str!("main.rs")];
    let tailwind_css = encre_css::generate(sources, &encre_css::Config::default());
    let custom_css = r#"
        html, body, #main {
            margin: 0;
            padding: 0;
            width: 100%;
            height: 100%;
            overflow: hidden;
        }
        select, option, optgroup {
            background-color: #0f172a;
            color: #f8fafc;
        }
        ::-webkit-scrollbar {
            width: 7px;
            height: 7px;
        }
        ::-webkit-scrollbar-track {
            background: transparent;
        }
        ::-webkit-scrollbar-thumb {
            background: rgba(100, 116, 139, 0.35);
            border-radius: 9999px;
        }
        ::-webkit-scrollbar-thumb:hover {
            background: rgba(100, 116, 139, 0.6);
        }
    "#;
    format!("<style>{tailwind_css}\n{custom_css}</style>")
}

fn configure_linux_webkit_env() {
    #[cfg(target_os = "linux")]
    {
        // Dioxus Desktop only sets WEBKIT_DISABLE_DMABUF_RENDERER=1 on Wayland,
        // but WebKit2GTK 4.1 also renders a blank window on X11 with NVIDIA drivers
        // (and certain Mesa/EGL configs) unless DMA-BUF / hardware compositing is disabled
        // before GTK & WebKit initialize.
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            // SAFETY: called at the very start of `main` before any threads are spawned.
            unsafe {
                std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
            }
        }
        if std::path::Path::new("/proc/driver/nvidia/version").exists()
            && std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none()
        {
            // SAFETY: called at the very start of `main` before any threads are spawned.
            unsafe {
                std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
            }
        }
    }
}

fn main() {
    configure_linux_webkit_env();

    let initial_settings = AppSettings::load();
    let engine = EngineHandle::spawn(initial_settings.clone());

    let win_rgba = generate_rgba_icon(64, false);
    let win_icon = WindowIcon::from_rgba(win_rgba, 64, 64).ok();

    let mut win_builder = WindowBuilder::new()
        .with_title("TinyASR Studio — Voice to Text")
        .with_inner_size(LogicalSize::new(1000.0, 700.0))
        .with_min_inner_size(LogicalSize::new(780.0, 540.0))
        .with_visible(!initial_settings.start_minimized);

    if let Some(ref ic) = win_icon {
        win_builder = win_builder.with_window_icon(Some(ic.clone()));
    }

    let close_behaviour = if initial_settings.close_to_tray {
        WindowCloseBehaviour::WindowHides
    } else {
        WindowCloseBehaviour::WindowCloses
    };

    let mut desktop_cfg = Config::new()
        .with_window(win_builder)
        .with_menu(None)
        .with_tray_icon_show_window_on_click(true)
        .with_close_behaviour(close_behaviour)
        .with_custom_head(build_tailwind_head());

    if let Some(ic) = win_icon {
        desktop_cfg = desktop_cfg.with_icon(ic);
    }

    LaunchBuilder::desktop()
        .with_cfg(desktop_cfg)
        .with_context(AppProps {
            initial_settings,
            engine,
        })
        .launch(ui::App);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{EngineCommand, EngineStatus};
    use crate::settings::discover_models;

    #[test]
    fn tailwind_css_generator_emits_expected_utilities() {
        let head = build_tailwind_head();
        assert!(head.contains("<style>"));
        assert!(head.contains(".bg-indigo-600"));
        assert!(head.contains(".bg-slate-950"));
        assert!(head.contains(".rounded-2xl"));
    }

    #[test]
    fn starts_with_zero_models_in_fresh_app_dir() {
        let empty_dir = std::env::temp_dir().join(format!("tinyasr-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&empty_dir);
        let s_empty = AppSettings {
            custom_models_dir: empty_dir.to_string_lossy().to_string(),
            ..AppSettings::default()
        };
        assert!(!s_empty.has_selected_model_on_disk());
        let empty_catalog = discover_models(&s_empty.resolve_models_dir());
        assert!(empty_catalog.iter().all(|m| !m.available_on_disk));

        let engine = EngineHandle::spawn(s_empty);
        assert_eq!(engine.read_snapshot().status, EngineStatus::NoModelInstalled);
        engine.send(EngineCommand::Shutdown);
    }
}
