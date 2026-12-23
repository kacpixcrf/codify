# Codify

[![Rust](https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![egui](https://img.shields.io/badge/egui-1A8FFF?style=for-the-badge&logoColor=white)](https://github.com/emilk/egui)
[![GPL-3.0](https://img.shields.io/badge/GPL--3.0-00FF00?style=for-the-badge)](https://www.gnu.org/licenses/gpl-3.0.html)

**Codify** is a lightweight native code editor built with Rust and egui. The goal was simple - open files fast, stay responsive, and keep the interface clean without dragging a whole browser engine along.

![Codify](preview/codify.png)

This project has about **35k** lines of code btw.

---

## About

Most modern editors run inside Electron or a WebView and eat way more RAM than a text editor should. Codify goes the native route with Rust, a rope-based text buffer, and egui rendering so editing stays snappy and out of your way.

- Built with Rust + egui for native speed and low memory usage
- File explorer, tabs, quick open, find/replace, and live markdown preview
- Syntax highlighting via syntect with dark and light themes
- Settings modal for appearance, editor behavior, and notifications
- Optional OpenAI-compatible Agent sidebar with auto model fallback and natural typing
- Cross-platform packaging for Linux (AppImage), Windows (NSIS), and macOS (ARM64 and x64 DMG)

---

## Downloads

Download the installer for your system from the **[Releases](https://github.com/kacpixcrf/codify/releases)** page.

---

## License

This project is licensed under **[GPL-3.0](https://www.gnu.org/licenses/gpl-3.0.html)**. See [LICENSE](LICENSE) for details.

---

*[kacpixcrf](https://github.com/kacpixcrf)*