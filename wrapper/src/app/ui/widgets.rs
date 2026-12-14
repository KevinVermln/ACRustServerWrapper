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
        pill(ui, "data.acd \u{EA30}", GOOD).on_hover_text(t!("wid.acd_ok_hover"));
    } else {
        pill(ui, "data.acd \u{EDDB}", BAD).on_hover_text(
            t!("wid.acd_missing_hover"),
        );
    }
}

pub(crate) fn track_pills(ui: &mut egui::Ui, card: &TrackCard) {
    let _ = match card.spline {
        SplineStatus::Ok => pill(ui, "AI \u{EA30}", GOOD).on_hover_text(t!("wid.spline_ok_hover")),
        SplineStatus::InvalidAip => pill(ui, t!("wid.spline_invalid"), BAD)
            .on_hover_text(t!("wid.spline_invalid_hover")),
        SplineStatus::Missing => pill(ui, "AI \u{EDDB}", BAD).on_hover_text(t!("wid.spline_missing_hover")),
    };
    let _ = match card.params {
        ParamsSource::Geotags => pill(ui, "Params \u{EA30}", GOOD).on_hover_text(t!("wid.params_geotags_hover")),
        ParamsSource::Country => pill(ui, "Params ~", WARN)
            .on_hover_text(t!("wid.params_country_hover")),
        ParamsSource::None => pill(ui, "Params \u{EDDB}", BAD)
            .on_hover_text(t!("wid.params_none_hover")),
    };
    if let Some(p) = card.pitboxes {
        pill(ui, &t!("wid.pits", n = p), Color32::GRAY).on_hover_text(t!("wid.pits_hover"));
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
                Some(p) if thumbs.failed(p) => t!("wid.no_preview"),
                Some(_) => t!("wid.loading"),
                None => t!("wid.no_preview"),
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
                ui.label(RichText::new(t!("wid.no_track")).italics());
            }
            None => {
                ui.strong(track);
                ui.colored_label(WARN, t!("wid.track_not_found"));
            }
        });
    });
}

/// Knop die het gekozen automodel toont (naam + model) en de tegelkiezer opent.
pub(crate) fn car_button(ui: &mut egui::Ui, ac: &AcContent, model: &str, width: f32) -> egui::Response {
    let name = if model.is_empty() {
        t!("wid.choose_car").to_string()
    } else {
        ac.car_card(model).map(|c| c.name.clone()).unwrap_or_else(|| model.to_string())
    };
    let p = theme::palette();
    // Lange namen (mods als "- AiO.v2 - GravyGarage BMW E36 Touring") inkorten, anders wordt de knop
    // breder dan de tegel en schuift de rest van de tegel mee. De volledige naam staat in de hover.
    let padding = ui.spacing().button_padding.x * 2.0 + 4.0;
    let shown = fit_text(ui, &format!("\u{EA03}  {name}"), egui::TextStyle::Button, width - padding);
    let text = RichText::new(shown).color(if model.is_empty() { p.muted_fg } else { p.foreground });
    let hover = if model.is_empty() { t!("wid.choose_car_hover").to_string() } else { format!("{name}\n{}", t!("wid.change_car_hover", model = model)) };
    ui.add_sized([width, 28.0], egui::Button::new(text).wrap(false)).on_hover_text(hover)
}

/// Kort `text` in met "…" tot hij in `max_w` pixels past (in het lettertype van `style`).
pub(crate) fn fit_text(ui: &egui::Ui, text: &str, style: egui::TextStyle, max_w: f32) -> String {
    let font = style.resolve(ui.style());
    let width = |s: &str| ui.fonts(|f| f.layout_no_wrap(s.to_string(), font.clone(), egui::Color32::WHITE).size().x);
    if width(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    // Binair zoeken naar het langste begin dat met "…" erachter past.
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>().trim_end().to_string() + "…";
        if width(&candidate) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>().trim_end().to_string() + "…"
}

pub(crate) fn skin_combo(ui: &mut egui::Ui, id: impl std::hash::Hash, skin: &mut String, skins: &[String], width: f32) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_source(id)
        .selected_text(if skin.is_empty() { t!("wid.no_skin").to_string() } else { fit_text(ui, skin, egui::TextStyle::Button, width - 34.0) })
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

#[cfg(test)]
mod tests {
    use super::fit_text;
    use eframe::egui;

    #[test]
    fn fit_text_keeps_short_and_shortens_long_names() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                assert_eq!(fit_text(ui, "BMW M3", egui::TextStyle::Button, 200.0), "BMW M3");
                let long = "\u{EA03}  - AiO.v2 - GravyGarage BMW E36 Touring";
                let short = fit_text(ui, long, egui::TextStyle::Button, 150.0);
                assert!(short.ends_with('…'), "{short}");
                assert!(short.len() < long.len());
                let font = egui::TextStyle::Button.resolve(ui.style());
                let w = ui.fonts(|f| f.layout_no_wrap(short.clone(), font, egui::Color32::WHITE).size().x);
                assert!(w <= 150.0, "{short} is {w} px");
            });
        });
    }
}
