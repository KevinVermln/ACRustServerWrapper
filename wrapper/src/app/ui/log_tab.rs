//! Tab Log: console-output van de server.

use crate::server::process::SharedLog;
use eframe::egui::{self, Color32, RichText};

pub(crate) fn log_tab(ui: &mut egui::Ui, log: &SharedLog) {
    ui.horizontal(|ui| {
        if ui.button(t!("wid.log.clear")).clicked() {
            if let Ok(mut l) = log.lock() {
                l.clear();
            }
        }
        if ui.button(t!("wid.log.copy")).clicked() {
            if let Ok(l) = log.lock() {
                ui.output_mut(|o| o.copied_text = l.join("\n"));
            }
        }
    });
    ui.separator();
    let total = log.lock().map(|l| l.len()).unwrap_or(0);
    let row_h = ui.text_style_height(&egui::TextStyle::Monospace);
    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show_rows(ui, row_h, total, |ui, range| {
            let lines: Vec<String> = log
                .lock()
                .map(|l| l[range.start.min(l.len())..range.end.min(l.len())].to_vec())
                .unwrap_or_default();
            for line in &lines {
                let color = if line.contains("[ERR]") || line.contains("[FTL]") || line.starts_with("[stderr]") {
                    Some(Color32::from_rgb(230, 90, 90))
                } else if line.contains("[WRN]") {
                    Some(Color32::from_rgb(230, 180, 60))
                } else {
                    None
                };
                let mut text = RichText::new(line).monospace();
                if let Some(col) = color {
                    text = text.color(col);
                }
                ui.label(text);
            }
        });
}
