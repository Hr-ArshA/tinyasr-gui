# TinyASR Studio (`tinyasr-gui`)

**TinyASR Studio** is an offline desktop voice-to-text and universal dictation application built in Rust using Dioxus Desktop and `encre-css`, powered by the [`tinyasr`](https://github.com/dkaraush/tinyasr) speech recognition engine.

**استودیو TinyASR** یک نرم‌افزار دسکتاپ کاملاً آفلاین برای تبدیل گفتار به نوشتار و تایپ صوتی در تمامی برنامه‌ها است که از رابط دوزبانه **فارسی و انگلیسی** و بارگذاری مستقیم مدل‌های محلی (`.tzf` و `.tzf.gz`) پشتیبانی می‌کند.

---

## Key Capabilities

- **100% On-Device Inference**: Speech recognition runs locally on CPU using quantized `int4`/`int8` Zipformer2 SIMD inference and neural Silero VAD. No audio leaves your machine.
- **Bilingual Interface (English & فارسی)**: Instant switch between English (`LTR`) and Persian (`RTL`) across the workspace and system tray menu.
- **Local & Remote Models (`.tzf` & `.tzf.gz`)**:
  - Load your own local `.tzf` or `.tzf.gz` model files (plus local `silero_vad.onnx` / `.onnx.gz` or custom model directories) directly from disk with header validation and automatic language metadata detection.
  - Or download quantized multilingual models on demand from [`dkaraush/tinyasr`](https://github.com/dkaraush/tinyasr) with live progress and cancellation.
- **Write in Active Applications**:
  - Direct layout-independent Unicode typing (X11 `XTest`, Wayland `wtype` fallback, Win32 `SendInput`) or instant clipboard paste (`Ctrl+V` / `Ctrl+Shift+V` in terminals, `Cmd+V` on macOS) with clipboard restoration.
  - Supports both **Finalized Phrases** (committed at pauses) and **Live Streaming** (incremental words refined via `BackSpace` diffing).
- **System Tray & Global Shortcut**: Keep TinyASR running quietly in the tray, switch microphones or models from the tray menu, and toggle dictation anywhere via keyboard shortcut (`Ctrl+Shift+Space`).

---

## System Prerequisites (Linux)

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
- *Optional on native Wayland*: install `wtype` for direct Wayland virtual-keyboard text injection alongside XWayland/clipboard modes.

---

## Building & Testing

```bash
git clone https://github.com/Hr-ArshA/tinyasr-gui.git
cd tinyasr-gui

# Run in development mode
cargo run

# Run unit tests & lints
cargo test
cargo clippy --all-targets -- -D warnings

# Build optimized release binary
cargo build --release
./target/release/tinyasr-gui
```

Settings are stored in `~/.config/tinyasr-gui/settings.json` and managed models default to `~/.local/share/tinyasr-gui/models/`.

---

## Continuous Integration & Releases

- [`.github/workflows/ci.yml`](.github/workflows/ci.yml): Runs `rustfmt`, `clippy`, and `cargo test` across Linux (`xvfb`), Windows, and macOS on pushes and pull requests.
- [`.github/workflows/release.yml`](.github/workflows/release.yml): Builds release artifacts for Linux (`x86_64` & `aarch64` `.tar.gz` + `.deb`), Windows (`x86_64` `.zip`), and macOS (`aarch64` & `x86_64` `.app` / `.dmg` / `.tar.gz`) on `v*` tags or manual dispatch.

---

## Credits & License

- **GUI Application Author**: [Hr-ArshA](https://github.com/Hr-ArshA)
- **Speech Recognition Engine & Models**: [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr)

Licensed under the **[GNU General Public License v3.0 or later (GPL-3.0-or-later)](LICENSE)**.
