# iced for the GUI

The application must be a native GUI (no webview) that behaves the same on Linux and macOS. We chose `iced` because it is pure Rust, renders identically on both platforms, and its Elm-style `update` logic can be tested without opening a window. The cost is that the application has its own look rather than the platform's native one.

## Considered Options

- **Qt via `cxx-qt`**: native look on KDE and acceptable on macOS, but brings QML, C++ and a heavy build.
- **`gtk4-rs` with libadwaita**: mature, but GNOME-styled and awkward to package on macOS.
- **`egui`**: simple, but immediate-mode and visually closer to a debug tool.
- **Slint**: polished, but adds its own markup language and a GPL-or-commercial licence.
- **Tauri or any webview**: ruled out, the application must not be a web app.
