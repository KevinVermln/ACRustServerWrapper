//! Trackkiezer met tegels en kaart.

use crate::content::ac_content::{SplineStatus, TrackCard};
use crate::app::{PickTarget, WrapperApp};
use crate::app::ui::widgets::{GOOD, track_pills, thumb_or_placeholder};
use crate::server::track_folder_name;
use crate::theme;
use crate::content::track_params::ParamsSource;
use crate::app::ui::facets;
use eframe::egui::{self, RichText};
use std::collections::{BTreeMap, BTreeSet};

/// Filters in de baankiezer. Binnen een filter "één van", tussen filters "en".
#[derive(Clone, Copy, PartialEq)]
enum TFacet {
    Country,
    Ai,
    Params,
    Pits,
    Source,
}

impl TFacet {
    const ALL: [TFacet; 5] = [TFacet::Ai, TFacet::Country, TFacet::Pits, TFacet::Source, TFacet::Params];

    fn label(self) -> &'static str {
        match self {
            TFacet::Country => t!("car.facet_country"),
            TFacet::Ai => t!("track.f.ai"),
            TFacet::Params => t!("track.f.params"),
            TFacet::Pits => t!("track.f.pits"),
            TFacet::Source => t!("track.f.source"),
        }
    }

    fn id(self) -> &'static str {
        match self {
            TFacet::Country => "Land",
            TFacet::Ai => "AI",
            TFacet::Params => "Params",
            TFacet::Pits => "Pits",
            TFacet::Source => "Bron",
        }
    }

    fn value(self, c: &TrackCard) -> String {
        match self {
            TFacet::Country => c.country.clone().unwrap_or_else(|| t!("car.unknown").into()),
            TFacet::Ai => match c.spline {
                SplineStatus::Ok => t!("track.f.ai_ok"),
                SplineStatus::InvalidAip => t!("track.f.ai_invalid"),
                SplineStatus::Missing => t!("track.f.ai_missing"),
            }
            .into(),
            TFacet::Params => match c.params {
                ParamsSource::Geotags => t!("track.f.params_geo"),
                ParamsSource::Country => t!("track.f.params_country"),
                ParamsSource::None => t!("track.f.params_none"),
            }
            .into(),
            TFacet::Pits => match c.pitboxes {
                None => t!("car.unknown").into(),
                Some(n) if n <= 12 => "1 – 12".into(),
                Some(n) if n <= 24 => "13 – 24".into(),
                Some(n) if n <= 40 => "25 – 40".into(),
                Some(_) => "41+".into(),
            },
            TFacet::Source => if crate::content::ac_content::is_kunos_track(&c.track) { "Kunos" } else { "Mod" }.into(),
        }
    }
}

#[derive(Default)]
pub(crate) struct TrackFilters {
    sel: [BTreeSet<String>; 5],
}

impl TrackFilters {
    fn idx(f: TFacet) -> usize {
        TFacet::ALL.iter().position(|x| *x == f).unwrap()
    }

    /// Voldoet de baan aan alle filters, behalve `skip` (voor de aantallen in dat filter).
    fn matches(&self, c: &TrackCard, skip: Option<TFacet>) -> bool {
        TFacet::ALL.iter().all(|&f| {
            let s = &self.sel[Self::idx(f)];
            Some(f) == skip || s.is_empty() || s.contains(&f.value(c))
        })
    }
}

fn track_facets(ui: &mut egui::Ui, filters: &mut TrackFilters, all: &[TrackCard], base: &[&TrackCard]) {
    for f in TFacet::ALL {
        let universe: BTreeSet<String> = all.iter().map(|c| f.value(c)).collect();
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for c in base.iter().filter(|c| filters.matches(c, Some(f))) {
            *counts.entry(f.value(c)).or_default() += 1;
        }
        let sel = &mut filters.sel[TrackFilters::idx(f)];
        let mut vals = facets::ordered(&universe, &counts, sel);
        if f == TFacet::Pits {
            // Bereiken op volgorde van klein naar groot, onbekend achteraan.
            const ORDER: [&str; 4] = ["1 – 12", "13 – 24", "25 – 40", "41+"];
            vals.sort_by_key(|(v, _)| ORDER.iter().position(|o| o == v).unwrap_or(ORDER.len()));
        }
        facets::facet_group(ui, f.label(), f.id(), None, &vals, sel);
    }
}

fn track_chips(ui: &mut egui::Ui, filters: &mut TrackFilters) {
    let items: Vec<(TFacet, String)> =
        TFacet::ALL.iter().flat_map(|&f| filters.sel[TrackFilters::idx(f)].iter().map(move |v| (f, v.clone()))).collect();
    let labels: Vec<String> = items.iter().map(|(f, v)| format!("{}: {v}", f.label())).collect();
    match facets::filter_chips(ui, &labels) {
        facets::ChipAction::Remove(i) => {
            let (f, v) = &items[i];
            filters.sel[TrackFilters::idx(*f)].remove(v);
        }
        facets::ChipAction::ClearAll => filters.sel.iter_mut().for_each(|s| s.clear()),
        facets::ChipAction::None => {}
    }
}

/// Eén tegel in de trackkiezer.
fn track_card(
    ui: &mut egui::Ui,
    card: &TrackCard,
    selected: bool,
    thumbs: &mut crate::content::thumbs::Thumbs,
    w: f32,
    h: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let v = ui.visuals();
        let stroke = if selected {
            egui::Stroke::new(2.0_f32, v.selection.stroke.color)
        } else if resp.hovered() {
            egui::Stroke::new(1.5_f32, v.widgets.hovered.fg_stroke.color)
        } else {
            v.widgets.noninteractive.bg_stroke
        };
        let fill = if selected { v.selection.bg_fill.gamma_multiply(0.35) } else { v.faint_bg_color };
        ui.painter().rect(rect, 6.0, fill, stroke);
        let mut child = ui.child_ui(rect.shrink(8.0), egui::Layout::top_down(egui::Align::Min));
        let img_w = w - 16.0;
        thumb_or_placeholder(&mut child, card.preview.as_ref(), thumbs, egui::vec2(img_w, img_w * 9.0 / 16.0));
        child.add(egui::Label::new(RichText::new(&card.title).strong()).truncate(true));
        let sub = if card.layout.is_empty() { card.track.clone() } else { format!("{} / {}", card.track, card.layout) };
        child.add(egui::Label::new(RichText::new(sub).small().weak()).truncate(true));
        child.horizontal_wrapped(|ui| track_pills(ui, card));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl WrapperApp {
    pub(crate) fn picker_window(&mut self, ctx: &egui::Context) {
        let Some(target) = self.picker else { return };
        let (cur_track, cur_layout) = match target {
            PickTarget::Wizard => self
                .wizard
                .as_ref()
                .map(|w| (w.track.clone(), w.layout.clone()))
                .unwrap_or_default(),
            PickTarget::Server(i) => self
                .servers
                .get(i)
                .and_then(|s| s.files.as_ref())
                .map(|f| (track_folder_name(&f.settings.track).to_string(), f.settings.config_track.clone()))
                .unwrap_or_default(),
        };
        let mut open = true;
        let mut chosen: Option<(String, String)> = None;
        egui::Window::new(t!("track.title"))
            .id(egui::Id::new("track_picker"))
            .open(&mut open)
            .default_size([1200.0, 820.0])
            .min_width(1000.0)
            .min_height(600.0)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(t!("track.search"));
                    let search = ui.add(egui::TextEdit::singleline(&mut self.picker_filter).desired_width(240.0).hint_text(t!("track.search_hint")));
                    crate::app::demo::mark_resp("track_search", &search);
                    ui.checkbox(&mut self.show_map, t!("track.show_globe"));
                });
                ui.add_space(8.0);

                let needle = self.picker_filter.to_lowercase();
                let text_ok = |c: &TrackCard| {
                    needle.is_empty()
                        || c.title.to_lowercase().contains(&needle)
                        || c.track.to_lowercase().contains(&needle)
                        || c.layout.to_lowercase().contains(&needle)
                        || c.country.as_deref().unwrap_or("").to_lowercase().contains(&needle)
                };
                let tf = &self.track_filters;
                let matches = |c: &TrackCard| text_ok(c) && tf.matches(c, None);

                // Pins: één per locatie (tracks met dezelfde coördinaten samen).
                let mut groups: std::collections::BTreeMap<(i32, i32), Vec<&TrackCard>> = Default::default();
                for c in &self.ac.cards {
                    if let Some((lat, lon)) = c.coords {
                        groups.entry(((lat * 10.0).round() as i32, (lon * 10.0).round() as i32)).or_default().push(c);
                    }
                }
                let mut pin_tracks: Vec<Vec<String>> = Vec::new();
                let mut pins: Vec<crate::content::geo::Pin> = Vec::new();
                for cs in groups.values() {
                    let mut tracks: Vec<String> = cs.iter().map(|c| c.track.clone()).collect();
                    tracks.dedup();
                    let estimated = cs.iter().all(|c| c.params == ParamsSource::Country);
                    let any_ai = cs.iter().any(|c| c.spline == SplineStatus::Ok);
                    let label = if tracks.len() == 1 {
                        cs[0].title.clone()
                    } else {
                        t!("track.pin_n_tracks", place = cs[0].country.clone().unwrap_or_else(|| t!("track.location").into()), n = tracks.len())
                    };
                    let mut detail = tracks.iter().take(6).cloned().collect::<Vec<_>>().join(", ");
                    if tracks.len() > 6 {
                        detail.push_str(&format!(" … (+{})", tracks.len() - 6));
                    }
                    if estimated {
                        detail.push('\n');
                        detail.push_str(t!("track.pin_estimated"));
                    }
                    detail.push('\n');
                    detail.push_str(&if any_ai { t!("track.pin_n_layouts_ai", n = cs.len()) } else { t!("track.pin_n_layouts", n = cs.len()) });
                    pins.push(crate::content::geo::Pin {
                        lat: cs[0].coords.unwrap().0,
                        lon: cs[0].coords.unwrap().1,
                        label,
                        detail,
                        color: if any_ai { GOOD } else { theme::palette().muted_fg },
                        dimmed: !cs.iter().any(|c| matches(c)),
                    });
                    pin_tracks.push(tracks);
                }

                // Zoeken: draai de bol naar de eerste plek die past.
                if needle != self.last_picker_filter {
                    self.last_picker_filter = needle.clone();
                    if !needle.is_empty() {
                        if let Some(pin) = pins.iter().find(|p| !p.dimmed) {
                            self.globe.fly_to(pin.lat, pin.lon);
                        }
                    }
                }

                let base: Vec<&TrackCard> = self.ac.cards.iter().filter(|c| text_ok(c)).collect();
                let filters = &mut self.track_filters;
                let all = &self.ac.cards;
                ui.horizontal_top(|ui| {
                let h = ui.available_height();
                ui.allocate_ui_with_layout(egui::vec2(facets::FACET_W, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                        egui::ScrollArea::vertical().id_source("track_facet_scroll").auto_shrink([false, false]).show(ui, |ui| {
                            track_facets(ui, filters, all, &base);
                        });
                });
                ui.separator();
                ui.vertical(|ui| {
                track_chips(ui, filters);
                if let Some(tracks) = self.map_tracks.clone() {
                    ui.horizontal(|ui| {
                        if ui.add(theme::outline_button(t!("track.clear_map_filter")).small()).clicked() {
                            self.map_tracks = None;
                            self.map_pick = None;
                        }
                        ui.add(egui::Label::new(theme::muted(t!("track.map_filter", tracks = tracks.join(", ")))).truncate(true));
                    });
                }
                if self.show_map {
                    ui.horizontal(|ui| {
                        let side = 380.0_f32.min(ui.available_width() * 0.55);
                        crate::app::demo::mark(ui.ctx(), "globe", egui::Rect::from_min_size(ui.cursor().min, egui::vec2(side, side)));
                        if let Some(i) = self.globe.show(ui, egui::vec2(side, side), &pins, self.map_pick) {
                            self.map_pick = Some(i);
                            self.map_tracks = Some(pin_tracks[i].clone());
                            self.globe.fly_to(pins[i].lat, pins[i].lon);
                        }
                        ui.vertical(|ui| {
                            theme::card(ui, "", |ui| match self.map_pick.filter(|&i| i < pins.len()) {
                                Some(i) => {
                                    ui.label(RichText::new(&pins[i].label).font(theme::semibold(16.0)));
                                    ui.label(theme::muted(pins[i].detail.replace('\n', " · ")).size(12.0));
                                    ui.add_space(6.0);
                                    for t in pin_tracks[i].clone() {
                                        let n = self.ac.cards.iter().filter(|c| c.track == t).count();
                                        if ui.add(theme::outline_button(format!("{t}  ({n})"))).clicked() {
                                            self.map_tracks = Some(vec![t.clone()]);
                                        }
                                    }
                                }
                                None => {
                                    ui.label(RichText::new(t!("track.map_title")).font(theme::semibold(16.0)));
                                    ui.label(theme::muted(t!("track.map_help")));
                                    ui.add_space(6.0);
                                    ui.label(theme::muted(t!("track.map_counts", places = pins.len(), tracks = pin_tracks.iter().map(|t| t.len()).sum::<usize>())).size(12.0));
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }

                let map_filter = self.map_tracks.clone();
                let tf = &*filters;
                let cards: Vec<&TrackCard> = base
                    .iter()
                    .copied()
                    .filter(|c| tf.matches(c, None))
                    .filter(|c| map_filter.as_ref().map(|t| t.contains(&c.track)).unwrap_or(true))
                    .collect();
                ui.label(theme::muted(t!("track.n_layouts", n = cards.len())).size(12.0));

                let (card_w, card_h) = (240.0, 236.0);
                let gap = ui.spacing().item_spacing.x;
                let cols = ((ui.available_width() + gap) / (card_w + gap)).floor().max(1.0) as usize;
                let rows = cards.len().div_ceil(cols);
                let thumbs = &mut self.thumbs;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, card_h, rows, |ui, range| {
                        for r in range {
                            ui.horizontal(|ui| {
                                for c in cards.iter().skip(r * cols).take(cols) {
                                    let selected = c.track.eq_ignore_ascii_case(&cur_track)
                                        && c.layout.eq_ignore_ascii_case(&cur_layout);
                                    if track_card(ui, c, selected, thumbs, card_w, card_h).clicked() {
                                        chosen = Some((c.track.clone(), c.layout.clone()));
                                    }
                                }
                            });
                        }
                    });
                });
                });
            });

        if let Some((track, layout)) = chosen {
            match target {
                PickTarget::Wizard => {
                    if let Some(w) = self.wizard.as_mut() {
                        w.track = track;
                        w.layout = layout;
                    }
                }
                PickTarget::Server(i) => {
                    if let Some(slot) = self.servers.get_mut(i) {
                        if let Some(f) = slot.files.as_mut() {
                            f.settings.track = track;
                            f.settings.config_track = layout;
                            slot.dirty = true;
                        }
                    }
                }
            }
            self.picker = None;
        } else if !open {
            self.picker = None;
        }
    }
}
