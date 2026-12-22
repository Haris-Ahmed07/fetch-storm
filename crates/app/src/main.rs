//! Desktop download manager: window setup and entry point.

mod clipboard;
mod diagnostics;
mod folder_picker;
mod format;
mod notify;
mod reveal;
mod services;
mod single_instance;
mod torrent_picker;
mod tray;
mod ui;

use dioxus::desktop::{Config, LogicalSize, WindowBuilder};

const WINDOW_TITLE: &str = "FetchStorm";
const WINDOW_SIZE: (f64, f64) = (1280.0, 800.0);
const WINDOW_MIN_SIZE: (f64, f64) = (720.0, 480.0);
/// Matches `--bg-app` in main.css so the webview never flashes white.
const BACKGROUND_RGBA: (u8, u8, u8, u8) = (12, 13, 17, 255);
const STYLESHEET: &str = concat!(
    include_str!("../assets/main.css"),
    "\n",
    include_str!("../assets/about.css"),
    "\n",
    include_str!("../assets/extension_helper.css"),
    "\n",
    include_str!("../assets/scheduler.css"),
    "\n",
    include_str!("../assets/update_banner.css"),
);

/// Opens the window and starts the UI.
fn main() {
    // The guard holds the lock until the app ends. A second launch exits here.
    let _instance = match single_instance::start() {
        single_instance::Startup::Run(guard) => guard,
        single_instance::Startup::Exit => return,
    };
    let window = WindowBuilder::new()
        .with_title(WINDOW_TITLE)
        .with_inner_size(LogicalSize::new(WINDOW_SIZE.0, WINDOW_SIZE.1))
        .with_min_inner_size(LogicalSize::new(WINDOW_MIN_SIZE.0, WINDOW_MIN_SIZE.1));

    // Inline the CSS so plain `cargo run` works without the `dx` CLI.
    let config = Config::new()
        .with_window(window)
        // The framework's default menu bar holds only developer items (dev tools,
        // float on top). Users never need them.
        .with_menu(None)
        .with_background_color(BACKGROUND_RGBA)
        .with_custom_head(format!("<style>{STYLESHEET}</style>"));

    dioxus::LaunchBuilder::desktop()
        .with_cfg(config)
        .launch(ui::App);
}
