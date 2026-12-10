// Hide the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod altgr;
mod app;
mod chrome;
mod config;
mod editor;
mod file_tree;
mod find;
mod fonts;
mod icons;
mod palette;
mod session;
mod settings;
mod tabs;
mod theme;
mod watcher;
mod window_frame;

use eframe::egui;

fn main() -> eframe::Result {
    let config = config::Config::load();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Code Pad")
            // On Windows the icon comes from the .exe at every size (see
            // window_frame.rs); an empty one here stops eframe from setting its own.
            .with_icon(std::sync::Arc::new(if cfg!(windows) { egui::IconData::default() } else { icons::app_icon() }))
            .with_inner_size([1200.0, 780.0])
            .with_min_inner_size([640.0, 400.0])
            // Code Pad draws its own title bar (tabs and window buttons live there).
            .with_decorations(false),
        ..Default::default()
    };

    eframe::run_native(
        "Code Pad",
        options,
        Box::new(|cc| Ok(Box::new(app::CodePad::new(cc, config)))),
    )
}
