#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
mod i18n;
mod ai;
mod app;
mod content;
mod server;
#[cfg(test)]
mod test_util;
mod theme;
mod updater;
#[cfg(test)]
mod testset;

use eframe::egui;

fn main() -> eframe::Result<()> {
    env_logger::init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Assetto Corsa Server Wrapper")
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Assetto Corsa Server Wrapper",
        options,
        Box::new(|cc| Box::new(app::WrapperApp::new(cc))),
    )
}
