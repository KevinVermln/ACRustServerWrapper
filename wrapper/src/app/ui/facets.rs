//! Facetfilters voor de auto- en baankiezer: een kolom links met tellingen en chips boven de tegels.

use crate::theme;
use eframe::egui::{self, RichText};
use std::collections::{BTreeMap, BTreeSet};

/// Breedte van de filterkolom.
pub(crate) const FACET_W: f32 = 220.0;
/// Zoveel waarden per groep, daarna "Toon N meer".
const SHOW: usize = 8;

/// Alle waarden van een groep met hun aantal. `all` is elke waarde die bestaat (ook met 0 treffers),
/// `counts` wat er binnen de huidige zoekopdracht en de andere filters overblijft.
/// Volgorde: gekozen eerst, dan meeste treffers, dan naam.
pub(crate) fn ordered(all: &BTreeSet<String>, counts: &BTreeMap<String, usize>, sel: &BTreeSet<String>) -> Vec<(String, usize)> {
    let mut v: Vec<(String, usize)> = all.iter().map(|k| (k.clone(), counts.get(k).copied().unwrap_or(0))).collect();
    v.sort_by(|a, b| sel.contains(&b.0).cmp(&sel.contains(&a.0)).then(b.1.cmp(&a.1)).then(a.0.cmp(&b.0)));
    v
}

/// Eén filtergroep: titel, waarden met aantallen, maximaal 8 zichtbaar.
/// Waarden met 0 treffers blijven staan, grijs, zodat je ziet dat ze bestaan.
pub(crate) fn facet_group(ui: &mut egui::Ui, title: &str, demo_id: &str, hint: Option<&str>, values: &[(String, usize)], sel: &mut BTreeSet<String>) {
    if values.is_empty() {
        return;
    }
    let p = theme::palette();
    let head = ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(theme::semibold(13.0)));
        if !sel.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(theme::muted(t!("car.clear")).size(11.0)).frame(false)).clicked() {
                    sel.clear();
                }
            });
        }
    });
    crate::app::demo::mark_resp(&format!("facet:{demo_id}"), &head.response);
    if let Some(h) = hint {
        ui.label(theme::muted(h).size(11.0));
    }
    let more_id = ui.id().with(("facet_more", demo_id));
    let open: bool = ui.data(|d| d.get_temp(more_id)).unwrap_or(false);
    let shown = if open { values.len() } else { values.len().min(SHOW) };
    for (v, n) in &values[..shown] {
        let on = sel.contains(v);
        let resp = facet_row(ui, v, *n, on, &p);
        crate::app::demo::mark_resp(&format!("facet_val:{demo_id}:{v}"), &resp);
        if resp.clicked() {
            if on {
                sel.remove(v);
            } else {
                sel.insert(v.clone());
            }
        }
    }
    if values.len() > SHOW {
        let text = if open { t!("facet.show_less").to_string() } else { t!("facet.show_more", n = values.len() - SHOW) };
        if ui.add(egui::Button::new(RichText::new(text).size(12.0).color(p.primary)).frame(false)).clicked() {
            ui.data_mut(|d| d.insert_temp(more_id, !open));
        }
    }
    ui.add_space(12.0);
}

/// Eén regel: vinkvak, waarde (afgekapt) en het aantal rechts.
fn facet_row(ui: &mut egui::Ui, value: &str, n: usize, on: bool, p: &theme::Palette) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 24.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if resp.hovered() {
            painter.rect_filled(rect, 6.0, p.muted);
        }
        let dim = n == 0 && !on;
        let fg = if dim { p.muted_fg.gamma_multiply(0.6) } else { p.foreground };
        // Vinkvak
        let b = egui::Rect::from_center_size(egui::pos2(rect.left() + 12.0, rect.center().y), egui::vec2(14.0, 14.0));
        if on {
            painter.rect_filled(b, 3.0, p.primary);
            painter.text(b.center(), egui::Align2::CENTER_CENTER, theme::ph::CHECK, egui::FontId::proportional(11.0), p.primary_fg);
        } else {
            painter.rect_stroke(b, 3.0, egui::Stroke::new(1.0_f32, if dim { p.border } else { p.ring }));
        }
        // Aantal
        let count = painter.layout_no_wrap(n.to_string(), egui::FontId::monospace(11.0), p.muted_fg);
        let count_pos = egui::pos2(rect.right() - 6.0 - count.size().x, rect.center().y - count.size().y / 2.0);
        // Waarde, afgekapt met … vóór het aantal
        let max_w = (count_pos.x - 8.0) - (rect.left() + 26.0);
        let mut job = egui::text::LayoutJob::simple_singleline(value.to_string(), egui::FontId::proportional(13.0), fg);
        job.wrap = egui::text::TextWrapping { max_width: max_w.max(10.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
        let galley = ui.fonts(|f| f.layout_job(job));
        let painter = ui.painter();
        painter.galley(egui::pos2(rect.left() + 26.0, rect.center().y - galley.size().y / 2.0), galley, fg);
        painter.galley(count_pos, count, p.muted_fg);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Wat de gebruiker met de chips deed.
pub(crate) enum ChipAction {
    None,
    Remove(usize),
    ClearAll,
}

/// Actieve filters als chips, met "Alles wissen" erachter. Toont niets zonder filters.
pub(crate) fn filter_chips(ui: &mut egui::Ui, chips: &[String]) -> ChipAction {
    let mut act = ChipAction::None;
    if chips.is_empty() {
        return act;
    }
    let p = theme::palette();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        for (i, c) in chips.iter().enumerate() {
            let chip = egui::Button::new(RichText::new(format!("{c}  {}", theme::ph::X)).size(12.0))
                .fill(p.muted)
                .stroke(egui::Stroke::new(1.0_f32, p.border))
                .rounding(12.0);
            if ui.add(chip).on_hover_text(t!("car.remove_filter")).clicked() {
                act = ChipAction::Remove(i);
            }
        }
        if ui.add(egui::Button::new(RichText::new(t!("facet.clear_all")).size(12.0).color(p.primary)).frame(false)).clicked() {
            act = ChipAction::ClearAll;
        }
    });
    ui.add_space(4.0);
    act
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_keeps_zero_values_and_puts_selected_first() {
        let all: BTreeSet<String> = ["Audi", "BMW", "Ford"].iter().map(|s| s.to_string()).collect();
        let counts: BTreeMap<String, usize> = [("Audi".to_string(), 1), ("BMW".to_string(), 5)].into_iter().collect();
        let sel: BTreeSet<String> = ["Ford".to_string()].into_iter().collect();
        let v = ordered(&all, &counts, &sel);
        assert_eq!(v, vec![("Ford".into(), 0), ("BMW".into(), 5), ("Audi".into(), 1)]);
    }
}
