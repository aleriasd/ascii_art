#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod ascii;
mod renderer;
mod theme;
mod video;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("AsciiLab")
            .with_inner_size([1320.0, 820.0])
            .with_min_inner_size([920.0, 600.0])
            .with_drag_and_drop(true),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "AsciiLab",
        options,
        Box::new(|cc| Ok(Box::new(app::AsciiLabApp::new(cc)))),
    )
}
