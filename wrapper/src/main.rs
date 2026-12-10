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

/// Venstericoon (titelbalk, taakbalk, Alt-Tab); hetzelfde ontwerp als assets/icon.ico in de exe.
fn app_icon() -> egui::IconData {
    let img = image::load_from_memory(include_bytes!("../assets/icon-256.png")).map(|i| i.to_rgba8());
    match img {
        Ok(i) => egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() },
        Err(_) => egui::IconData::default(),
    }
}

fn main() -> eframe::Result<()> {
    env_logger::init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Assetto Corsa Server Wrapper")
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([900.0, 600.0])
            .with_icon(app_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "Assetto Corsa Server Wrapper",
        options,
        Box::new(|cc| Box::new(app::WrapperApp::new(cc))),
    )
}
