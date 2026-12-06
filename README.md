# TinyASR Studio (`tinyasr-gui`)

**TinyASR Studio** is a lightweight, 100% offline desktop **Voice-to-Text & Universal Dictation** application built in **Rust** using **Dioxus Desktop** and **Pure-Rust Tailwind CSS (`encre-css`)**, powered by the [`tinyasr`](https://github.com/dkaraush/tinyasr) on-device speech recognition engine.

Select your microphone, download quantized multilingual speech models on demand, minimize the app to your **System Tray**, and click **Start Writing in Any Program** to dictate text directly into any active desktop application (browsers, code editors, chat apps, terminals, and office suites).

---

## Features

- **100% On-Device Privacy**: No audio ever leaves your machine. Speech recognition runs locally on CPU with quantized `int4`/`int8` Zipformer2 SIMD inference and neural Silero VAD.
- **Zero Bundled Models on First Launch**: Ships without heavy model binaries in the repository. On first run, open **Models & Languages** and download any multilingual `.tzf.gz` model (plus Silero VAD) directly from [`dkaraush/tinyasr`](https://github.com/dkaraush/tinyasr) with live download progress, speed, and cancellation.
- **Write in Any Program**:
  - **Layout-Independent X11 Unicode Typing**: Types English, Persian (`فارسی`), Russian, Ukrainian, Arabic, Chinese, European languages, and punctuation directly into the active window regardless of your current OS keyboard layout.
  - **Clipboard Paste Mode**: Optional instant `Ctrl+V` (and automatic `Ctrl+Shift+V` detection for terminals) with automatic clipboard preservation.
  - **Two Dictation Modes**: Choose between **Finalized Phrases** (punctuated & capitalized at pauses) or **Live Streaming** (real-time words refined via smart `BackSpace` diffing).
- **System Tray Integration**:
  - Closing the window (`[×]`) keeps TinyASR Studio running quietly in the system tray.
  - Toggle **`● Start Writing in Any Program` / `■ Stop Writing`**, switch microphones or speech models, reopen settings, or quit directly from the tray menu.
  - Optional global keyboard shortcut (default `Ctrl+Shift+Space`).
- **Pure-Rust Tailwind UI**: Modern Dark & Light themes compiled at runtime via `encre-css` (no Node.js, npm, or external CSS build toolchain required).

---

## System Prerequisites (Linux / X11)

Make sure standard GTK3, WebKit2GTK 4.1, AppIndicator, ALSA, and OpenSSL development headers are installed:

- **Arch Linux / Manjaro**:
  ```bash
  sudo pacman -S webkit2gtk-4.1 gtk3 libayatana-appindicator alsa-lib openssl pkgconf
  ```
- **Ubuntu / Debian (24.04+)**:
  ```bash
  sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev libasound2-dev libssl-dev pkg-config build-essential
  ```
- **Fedora**:
  ```bash
  sudo dnf install webkit2gtk4.1-devel gtk3-devel libayatana-appindicator-gtk3-devel alsa-lib-devel openssl-devel pkgconf-pkg-config
  ```

---

## Building & Running

Cargo automatically fetches and links the core [`tinyasr`](https://github.com/dkaraush/tinyasr) library from GitHub:

```bash
# Clone this repository
git clone https://github.com/Hr-ArshA/tinyasr-gui.git
cd tinyasr-gui

# Run in development mode (tinyasr inference is pre-configured with opt-level = 3)
cargo run

# Or build an optimized release binary
cargo build --release
./target/release/tinyasr-gui
```

---

## Quick Start Guide

1. **Download a Model**: Launch `tinyasr-gui` and click **⬇ Download Model** on the welcome card (or inside the **Models & Languages** tab) to download a model such as `en-fa.tzf` (English & Persian) or `en-ru-uk.tzf` (English, Russian & Ukrainian). Models are stored locally in `~/.local/share/tinyasr-gui/models/`.
2. **Select Your Microphone**: Open **Microphone & Audio** to choose your input device and adjust pre-amp gain if needed. Use **🎙 Test Mic Here** in **Dictation Studio** to preview live audio levels and transcription.
3. **Dictate Anywhere**:
   - Close `[×]` or hide the window to the **System Tray**.
   - Focus any text field in any program and click **`● Start Writing in Any Program`** in the System Tray menu (or press `Ctrl+Shift+Space`) to start dictating text directly into that window.

Settings are saved automatically in `~/.config/tinyasr-gui/settings.json`.

---

## Credits & Links

- **GUI Application Author**: [**Hr-ArshA**](https://github.com/Hr-ArshA)
- **Core ASR Engine & Speech Models**: [**dkaraush/tinyasr**](https://github.com/dkaraush/tinyasr) (Zipformer2 transducer runtime & quantized `.tzf` models; Silero VAD)

This repository contains **only the GUI application**. The `tinyasr` engine source code is **not** vendored or copied here — it is referenced as a Git dependency in [`Cargo.toml`](Cargo.toml) and fetched from upstream by Cargo at build time. Please report engine/model issues to the [upstream project](https://github.com/dkaraush/tinyasr).

Both links are also available inside the app on the **ℹ️ About** page.

---

## License

**TinyASR Studio (`tinyasr-gui`)** is free and open-source software licensed under the **[GNU General Public License v3.0 or later (GPL-3.0-or-later)](LICENSE)**, matching the license of the upstream [`tinyasr`](https://github.com/dkaraush/tinyasr) engine and models.
