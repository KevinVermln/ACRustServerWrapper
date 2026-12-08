//! Kleine herbruikbare UI-onderdelen.

use crate::content::ac_content::{AcContent, SplineStatus, TrackCard};
use crate::server::AiMode;
use crate::theme;
use crate::content::track_params::ParamsSource;
use eframe::egui::{self, Color32, RichText};
use std::path::PathBuf;

pub(crate) const GOOD: Color32 = theme::DARK.success;
pub(crate) const WARN: Color32 = theme::DARK.warning;
pub(crate) const BAD: Color32 = Color32::from_rgb(0xef, 0x44, 0x44);

pub(crate) fn ai_combo(ui: &mut egui::Ui, id: impl std::hash::Hash, mode: &mut AiMode, short: bool) -> bool {
    let mut changed = false;
    let text = if short { mode.short() } else { mode.label() };
    egui::ComboBox::from_id_source(id).selected_text(text).show_ui(ui, |ui| {
        for m in AiMode::ALL {
            if ui.selectable_label(*mode == m, m.label()).clicked() {
                *mode = m;
                changed = true;
            }
        }
    });
    changed
}

/// Gekleurd label met afgeronde achtergrond.
pub(crate) fn pill(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let color = if color == Color32::GRAY { theme::palette().muted_fg } else { color };
    theme::badge(ui, text, color)
}

pub(crate) fn acd_pill(ui: &mut egui::Ui, ac: &AcContent, model: &str) {
    if model.is_empty() {
        return;
    }
    if ac.car_dir(model).join("data.acd").is_file() {
        pill(ui, "data.acd ✔", GOOD).on_hover_text("Ingepakte data.acd aanwezig; anti-cheat checksums werken.");
    } else {
        pill(ui, "data.acd ✖", BAD).on_hover_text(
            "Geen ingepakte data.acd (alleen een data-map). AssettoServer start dan alleen met 'Checksums negeren'. Inpakken kan in Content Manager.",
        );
    }
}

pub(crate) fn track_pills(ui: &mut egui::Ui, card: &TrackCard) {
    let _ = match card.spline {
        SplineStatus::Ok => pill(ui, "AI ✔", GOOD).on_hover_text("fast_lane AI-spline aanwezig"),
        SplineStatus::InvalidAip => pill(ui, "AI ✖ (.aip kapot)", BAD)
            .on_hover_text("Alleen een ongeldige fast_lane.aip; AI-verkeer werkt niet"),
        SplineStatus::Missing => pill(ui, "AI ✖", BAD).on_hover_text("Geen fast_lane.ai(p); AI-verkeer werkt niet"),
    };
    let _ = match card.params {
        ParamsSource::Geotags => pill(ui, "Params ✔", GOOD).on_hover_text("Coördinaten uit de geotags in ui_track.json"),
        ParamsSource::Country => pill(ui, "Params ~", WARN)
            .on_hover_text("Geen geotags; coördinaten en tijdzone worden geschat op het land"),
        ParamsSource::None => pill(ui, "Params ✖", BAD)
            .on_hover_text("Geen geotags en geen bekend land; params moet je zelf invullen"),
    };
    if let Some(p) = card.pitboxes {
        pill(ui, &format!("{p} pits"), Color32::GRAY).on_hover_text("Aantal pitboxen: maximaal aantal slots");
    }
}

pub(crate) fn thumb_or_placeholder(ui: &mut egui::Ui, preview: Option<&PathBuf>, thumbs: &mut crate::content::thumbs::Thumbs, size: egui::Vec2) {
    let tex = preview.and_then(|p| thumbs.get(p)).map(|t| t.id());
    match tex {
        Some(id) => {
            ui.add(egui::Image::new(egui::load::SizedTexture::new(id, size)).rounding(4.0));
        }
        None => {
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            ui.painter().rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
            let text = match preview {
                Some(p) if thumbs.failed(p) => "geen preview",
                Some(_) => "laden…",
                None => "geen preview",
            };
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(12.0),
                ui.visuals().weak_text_color(),
            );
        }
    }
}

/// Compacte weergave van de gekozen track met preview en pillen.
pub(crate) fn track_summary(ui: &mut egui::Ui, card: Option<&TrackCard>, track: &str, thumbs: &mut crate::content::thumbs::Thumbs) {
    ui.horizontal(|ui| {
        thumb_or_placeholder(ui, card.and_then(|c| c.preview.as_ref()), thumbs, egui::vec2(160.0, 90.0));
        ui.vertical(|ui| match card {
            Some(c) => {
                ui.strong(&c.title);
                let sub = if c.layout.is_empty() { c.track.clone() } else { format!("{} / {}", c.track, c.layout) };
                ui.label(RichText::new(sub).small().weak());
                ui.horizontal_wrapped(|ui| track_pills(ui, c));
            }
            None if track.is_empty() => {
                ui.label(RichText::new("Nog geen track gekozen").italics());
            }
            None => {
                ui.strong(track);
                ui.colored_label(WARN, "Niet gevonden in de AC-installatie");
            }
        });
    });
}

/// Knop die het gekozen automodel toont (naam + model) en de tegelkiezer opent.
pub(crate) fn car_button(ui: &mut egui::Ui, ac: &AcContent, model: &str, width: f32) -> egui::Response {
    let name = if model.is_empty() {
        "Kies een auto…".to_string()
    } else {
        ac.car_card(model).map(|c| c.name.clone()).unwrap_or_else(|| model.to_string())
    };
    let p = theme::palette();
    let text = RichText::new(format!("🚗  {name}")).color(if model.is_empty() { p.muted_fg } else { p.foreground });
    ui.add_sized([width, 28.0], egui::Button::new(text).wrap(false))
        .on_hover_text(if model.is_empty() { "Auto kiezen met tegels".to_string() } else { format!("{model}\nKlik om een andere auto te kiezen") })
}

pub(crate) fn skin_combo(ui: &mut egui::Ui, id: impl std::hash::Hash, skin: &mut String, skins: &[String], width: f32) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_source(id)
        .selected_text(if skin.is_empty() { "(geen skin)".to_string() } else { skin.clone() })
        .width(width)
        .show_ui(ui, |ui| {
            for s in skins {
                if ui.selectable_label(skin == s, s).clicked() {
                    *skin = s.clone();
                    changed = true;
                }
            }
        });
    changed
}
