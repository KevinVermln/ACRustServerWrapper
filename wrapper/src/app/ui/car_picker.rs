//! Autokiezer met tegels en filters.

use crate::app::{WrapperApp, CarPickTarget};
use crate::app::helpers::spread_skins;
use crate::app::ui::widgets::{BAD, pill, thumb_or_placeholder};
use crate::theme;
use crate::app::ui::facets;
use crate::content::ac_content::CarCard;
use eframe::egui::{self, RichText};
use std::collections::{BTreeMap, BTreeSet};

/// Filters in de autokiezer. Binnen een filter geldt "één van" (tags: "allemaal"), tussen filters "en".
#[derive(Clone, Copy, PartialEq)]
enum Facet {
    Class,
    Source,
    Brand,
    Country,
    Tags,
}

impl Facet {
    const ALL: [Facet; 5] = [Facet::Class, Facet::Source, Facet::Brand, Facet::Country, Facet::Tags];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Facet::Class => t!("car.facet_class"),
            Facet::Source => t!("car.facet_source"),
            Facet::Brand => t!("car.facet_brand"),
            Facet::Country => t!("car.facet_country"),
            Facet::Tags => t!("car.facet_tags"),
        }
    }

    /// Vaste naam (niet vertaald) voor de demo-markeringen.
    fn id(self) -> &'static str {
        match self {
            Facet::Class => "Klasse",
            Facet::Source => "DLC / bron",
            Facet::Brand => "Merk",
            Facet::Country => "Land",
            Facet::Tags => "Tags",
        }
    }

    pub(crate) fn values(self, c: &crate::content::ac_content::CarCard) -> Vec<String> {
        let one = |v: &Option<String>| vec![v.clone().unwrap_or_else(|| t!("car.unknown").into())];
        match self {
            Facet::Class => one(&c.class),
            Facet::Source => vec![c.source.clone()],
            Facet::Brand => one(&c.brand),
            Facet::Country => one(&c.country),
            Facet::Tags => c.tags.clone(),
        }
    }
}

#[derive(Default)]
pub(crate) struct CarFilters {
    sel: [BTreeSet<String>; 5],
}

impl CarFilters {
    fn idx(f: Facet) -> usize {
        Facet::ALL.iter().position(|x| *x == f).unwrap()
    }

    fn set(&self, f: Facet) -> &BTreeSet<String> {
        &self.sel[Self::idx(f)]
    }

    /// Voldoet de auto aan alle filters, behalve `skip` (voor de aantallen in dat filter).
    fn matches(&self, c: &crate::content::ac_content::CarCard, skip: Option<Facet>) -> bool {
        Facet::ALL.iter().all(|&f| {
            let s = self.set(f);
            if Some(f) == skip || s.is_empty() {
                return true;
            }
            let vals = f.values(c);
            if f == Facet::Tags {
                s.iter().all(|t| vals.contains(t))
            } else {
                vals.iter().any(|v| s.contains(v))
            }
        })
    }
}

/// Filterkolom: per filter alle waarden met hun aantal binnen de andere filters, zoals in Content Manager.
fn car_facets(ui: &mut egui::Ui, filters: &mut CarFilters, all: &[CarCard], base: &[&CarCard]) {
    for f in Facet::ALL {
        let universe: BTreeSet<String> = all.iter().flat_map(|c| f.values(c)).collect();
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for c in base.iter().filter(|c| filters.matches(c, Some(f))) {
            for v in f.values(c) {
                *counts.entry(v).or_default() += 1;
            }
        }
        let sel = &mut filters.sel[CarFilters::idx(f)];
        let vals = facets::ordered(&universe, &counts, sel);
        let hint = (f == Facet::Tags).then(|| t!("car.tags_all_hint"));
        facets::facet_group(ui, f.label(), f.id(), hint, &vals, sel);
    }
}

/// De actieve filters als chips boven de tegels.
fn car_chips(ui: &mut egui::Ui, filters: &mut CarFilters) {
    let items: Vec<(Facet, String)> = Facet::ALL.iter().flat_map(|&f| filters.set(f).iter().map(move |v| (f, v.clone()))).collect();
    let labels: Vec<String> = items.iter().map(|(f, v)| format!("{}: {v}", f.label())).collect();
    match facets::filter_chips(ui, &labels) {
        facets::ChipAction::Remove(i) => {
            let (f, v) = &items[i];
            filters.sel[CarFilters::idx(*f)].remove(v);
        }
        facets::ChipAction::ClearAll => filters.sel.iter_mut().for_each(|s| s.clear()),
        facets::ChipAction::None => {}
    }
}

/// Eén tegel in de autokiezer.
fn car_tile(
    ui: &mut egui::Ui,
    card: &crate::content::ac_content::CarCard,
    selected: bool,
    thumbs: &mut crate::content::thumbs::Thumbs,
    w: f32,
    h: f32,
) -> egui::Response {
    let p = theme::palette();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let stroke = if selected {
            egui::Stroke::new(2.0_f32, p.primary)
        } else if resp.hovered() {
            egui::Stroke::new(1.0_f32, p.ring)
        } else {
            egui::Stroke::new(1.0_f32, p.border)
        };
        ui.painter().rect(rect, theme::RADIUS, p.card, stroke);
        let mut child = ui.child_ui(rect.shrink(10.0), egui::Layout::top_down(egui::Align::Min));
        child.spacing_mut().item_spacing.y = 4.0;
        let img_w = w - 20.0;
        thumb_or_placeholder(&mut child, card.preview.as_ref(), thumbs, egui::vec2(img_w, img_w * 9.0 / 16.0));
        child.add(egui::Label::new(RichText::new(&card.name).font(theme::semibold(14.0))).truncate(true));
        let sub = format!("{} · {}", card.model, t!("car.n_skins", n = card.skins));
        child.add(egui::Label::new(theme::muted(sub).size(12.0)).truncate(true));
        // Klasse als label; data.acd alleen als hij ontbreekt (dan kan de server niet checken).
        child.horizontal(|ui| {
            if let Some(cl) = &card.class {
                let short: String = cl.to_uppercase().chars().take(16).collect();
                pill(ui, &short, p.signal);
            }
            if !card.has_acd {
                pill(ui, "data.acd \u{EDDB}", BAD).on_hover_text(t!("car.check.no_acd"));
            }
        });
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl WrapperApp {
    pub(crate) fn car_picker_window(&mut self, ctx: &egui::Context) {
        let Some(target) = self.car_picker else { return };
        let current = match target {
            CarPickTarget::Bulk => String::new(),
            CarPickTarget::Row(si, row) => self
                .servers
                .get(si)
                .and_then(|s| s.files.as_ref())
                .and_then(|f| f.entries.get(row))
                .map(|e| e.model.clone())
                .unwrap_or_default(),
            CarPickTarget::WizardPlayer => self.wizard.as_ref().map(|w| w.player_model.clone()).unwrap_or_default(),
            CarPickTarget::WizardAi => self.wizard.as_ref().map(|w| w.ai_model.clone()).unwrap_or_default(),
            CarPickTarget::Selection(_) => String::new(),
        };
        self.ac.car_cards();
        let mut open = true;
        let mut chosen: Option<String> = None;
        let mut done = false;
        let title = match target {
            CarPickTarget::Bulk => t!("car.title_multi").to_string(),
            CarPickTarget::Row(_, row) => t!("car.title_row", row = row),
            CarPickTarget::Selection(_) => t!("car.title_selection", n = self.slot_sel.len()),
            _ => t!("car.title").to_string(),
        };
        egui::Window::new(title)
            .id(egui::Id::new("car_picker"))
            .open(&mut open)
            .default_size([1120.0, 720.0])
            // Panelen binnen een venster laten het venster anders krimpen tot de inhoud.
            .min_width(960.0)
            .min_height(560.0)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(t!("car.search"));
                    let search = ui.add(egui::TextEdit::singleline(&mut self.car_filter).desired_width(240.0).hint_text(t!("car.search_hint")));
                    crate::app::demo::mark_resp("car_search", &search);
                    ui.checkbox(&mut self.car_only_acd, t!("car.only_acd"));
                });
                let needle = self.car_filter.to_lowercase();
                let only_acd = self.car_only_acd;
                // Eerst zoeken en data.acd; de filters werken daarbovenop (en tellen daarbinnen).
                let base: Vec<&crate::content::ac_content::CarCard> = self
                    .ac
                    .car_cards
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .filter(|c| !only_acd || c.has_acd)
                    .filter(|c| {
                        needle.is_empty()
                            || c.name.to_lowercase().contains(&needle)
                            || c.model.to_lowercase().contains(&needle)
                            || c.brand.as_deref().unwrap_or("").to_lowercase().contains(&needle)
                            || c.class.as_deref().unwrap_or("").contains(&needle)
                            || c.tags.iter().any(|t| t.contains(&needle))
                    })
                    .collect();
                ui.add_space(8.0);
                let all = self.ac.car_cards.as_deref().unwrap_or_default();
                let filters = &mut self.car_filters;
                ui.horizontal_top(|ui| {
                let h = ui.available_height();
                ui.allocate_ui_with_layout(egui::vec2(facets::FACET_W, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                        egui::ScrollArea::vertical().id_source("car_facet_scroll").auto_shrink([false, false]).show(ui, |ui| {
                            car_facets(ui, filters, all, &base);
                        });
                });
                ui.separator();
                ui.vertical(|ui| {
                car_chips(ui, filters);
                let filters = &*filters;
                let cards: Vec<&CarCard> = base.iter().copied().filter(|c| filters.matches(c, None)).collect();
                let multi = target == CarPickTarget::Bulk;
                if multi {
                    let picked = &mut self.bulk.models;
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(t!("car.n_cars", n = cards.len())).weak());
                        ui.separator();
                        ui.label(RichText::new(t!("car.n_chosen", n = picked.len())).strong());
                        let all = ui.small_button(t!("car.pick_visible"));
                        crate::app::demo::mark_resp("car_pick_all", &all);
                        if all.on_hover_text(t!("car.pick_visible_hover")).clicked() {
                            for c in &cards {
                                if !picked.contains(&c.model) {
                                    picked.push(c.model.clone());
                                }
                            }
                        }
                        if ui.small_button(t!("car.unpick_visible")).clicked() {
                            picked.retain(|m| !cards.iter().any(|c| &c.model == m));
                        }
                        if !picked.is_empty() && ui.small_button(t!("car.clear_choice")).clicked() {
                            picked.clear();
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let ready = ui.add_enabled(!picked.is_empty(), theme::primary_button(t!("car.done", n = picked.len())));
                            crate::app::demo::mark_resp("car_pick_done", &ready);
                            if ready.clicked() {
                                done = true;
                            }
                        });
                    });
                    ui.label(theme::muted(t!("car.multi_hint")).size(12.0));
                } else {
                    ui.label(RichText::new(t!("car.n_cars", n = cards.len())).weak());
                }
                let (card_w, card_h) = (200.0, 196.0);
                let gap = ui.spacing().item_spacing.x;
                let cols = ((ui.available_width() + gap) / (card_w + gap)).floor().max(1.0) as usize;
                let rows = cards.len().div_ceil(cols);
                let thumbs = &mut self.thumbs;
                let picked = &mut self.bulk.models;
                egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, card_h, rows, |ui, range| {
                    for r in range {
                        ui.horizontal(|ui| {
                            for c in cards.iter().skip(r * cols).take(cols) {
                                let on = if multi { picked.contains(&c.model) } else { c.model == current };
                                let resp = car_tile(ui, c, on, thumbs, card_w, card_h);
                                if crate::app::demo::active() {
                                    crate::app::demo::mark_resp(&format!("car:{}", c.model), &resp);
                                }
                                if multi && on {
                                    // Vinkje rechtsboven op gekozen tegels.
                                    let p = theme::palette();
                                    let center = resp.rect.right_top() + egui::vec2(-18.0, 18.0);
                                    ui.painter().circle_filled(center, 11.0, p.primary);
                                    ui.painter().text(center, egui::Align2::CENTER_CENTER, "\u{EA30}", egui::FontId::proportional(13.0), p.background);
                                }
                                if resp.clicked() {
                                    if multi {
                                        if on {
                                            picked.retain(|m| m != &c.model);
                                        } else {
                                            picked.push(c.model.clone());
                                        }
                                    } else {
                                        chosen = Some(c.model.clone());
                                    }
                                }
                            }
                        });
                    }
                });
                });
                });
            });

        if let Some(model) = chosen {
            let first_skin = self.ac.skins(&model).first().cloned().unwrap_or_default();
            match target {
                CarPickTarget::Bulk => {} // meerkeuze: zie de knop "Klaar"
                CarPickTarget::Row(si, row) => {
                    if let Some(slot) = self.servers.get_mut(si) {
                        if let Some(e) = slot.files.as_mut().and_then(|f| f.entries.get_mut(row)) {
                            if e.model != model {
                                e.model = model;
                                e.skin = first_skin;
                                slot.dirty = true;
                            }
                        }
                    }
                }
                CarPickTarget::Selection(si) => {
                    let idx: Vec<usize> = self.slot_sel.iter().copied().collect();
                    if let Some(slot) = self.servers.get_mut(si) {
                        if let Some(f) = slot.files.as_mut() {
                            for &i in &idx {
                                if let Some(e) = f.entries.get_mut(i) {
                                    e.model = model.clone();
                                }
                            }
                            spread_skins(f, &mut self.ac, &idx);
                            slot.dirty = true;
                        }
                    }
                }
                CarPickTarget::WizardPlayer => {
                    if let Some(w) = self.wizard.as_mut() {
                        w.player_model = model;
                    }
                }
                CarPickTarget::WizardAi => {
                    if let Some(w) = self.wizard.as_mut() {
                        w.ai_model = model;
                    }
                }
            }
            self.car_picker = None;
        } else if !open || done {
            self.car_picker = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::ac_content::CarCard;

    fn car_card(class: Option<&str>, source: &str, brand: Option<&str>, tags: &[&str]) -> CarCard {
        CarCard {
            model: "m".into(),
            name: "M".into(),
            brand: brand.map(Into::into),
            class: class.map(Into::into),
            preview: None,
            skins: 0,
            has_acd: true,
            tags: tags.iter().map(|t| t.to_string()).collect(),
            country: None,
            source: source.into(),
        }
    }

    #[test]
    fn facet_values() {
        let c = car_card(Some("race"), "Mod", None, &["gt3", "rwd"]);
        assert_eq!(Facet::Class.values(&c), vec!["race"]);
        assert_eq!(Facet::Source.values(&c), vec!["Mod"]);
        assert_eq!(Facet::Brand.values(&c), vec!["(onbekend)"]);
        assert_eq!(Facet::Country.values(&c), vec!["(onbekend)"]);
        assert_eq!(Facet::Tags.values(&c), vec!["gt3", "rwd"]);
    }

    #[test]
    fn car_filters_match() {
        let c = car_card(Some("race"), "Mod", Some("BMW"), &["gt3", "rwd"]);
        let mut fl = CarFilters::default();
        assert!(fl.sel.iter().all(|s| s.is_empty()));
        assert!(fl.matches(&c, None));
        // Binnen een filter: één van.
        fl.sel[CarFilters::idx(Facet::Brand)].extend(["Audi".to_string(), "BMW".to_string()]);
        assert!(fl.sel.iter().any(|s| !s.is_empty()));
        assert!(fl.matches(&c, None));
        // Tussen filters: en.
        fl.sel[CarFilters::idx(Facet::Class)].insert("street".into());
        assert!(!fl.matches(&c, None));
        assert!(fl.matches(&c, Some(Facet::Class)));
        fl.sel[CarFilters::idx(Facet::Class)].clear();
        // Tags: allemaal.
        fl.sel[CarFilters::idx(Facet::Tags)].extend(["gt3".to_string(), "rwd".to_string()]);
        assert!(fl.matches(&c, None));
        fl.sel[CarFilters::idx(Facet::Tags)].insert("awd".into());
        assert!(!fl.matches(&c, None));
        assert!(fl.matches(&c, Some(Facet::Tags)));
        // "(onbekend)" is een kiesbare waarde.
        let mut fl = CarFilters::default();
        fl.sel[CarFilters::idx(Facet::Country)].insert("(onbekend)".into());
        assert!(fl.matches(&c, None));
    }
}
