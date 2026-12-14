//! Tab AI: presets, de belangrijkste instellingen, lege plekken opvullen, spline-check met kaart,
//! en onder "Geavanceerd" elke AiParams-optie plus instellingen per automodel.

use crate::content::ac_content::AcContent;
use crate::server::advanced::{self, AiPreset};
use crate::server::ai_overrides::{self, CarOverride};
use crate::server::{AiMode, ServerFiles};
use crate::theme;
use eframe::egui::{self, RichText};
use std::sync::Arc;

#[derive(Clone, Default)]
struct UiState {
    filter: String,
    only_changed: bool,
    add_model: String,
}

pub(crate) fn ai_tab(ui: &mut egui::Ui, f: &mut ServerFiles, ac: &AcContent) -> bool {
    let mut c = false;
    let p = theme::palette();
    let sid = egui::Id::new(("ai_tab", f.folder.clone()));
    let mut st: UiState = ui.ctx().data(|d| d.get_temp(sid)).unwrap_or_default();
    // Race-modus: Rubberband AI stuurt snelheid, spawnen en (met auto-fysica) optrekken, remmen en bochten.
    let race = crate::server::plugins::is_enabled(f, crate::server::plugins::RUBBERBAND);
    let physics = race && crate::ai::rubberband::RubberbandSettings::load(f).adjust_car_physics;

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        c |= ui.checkbox(&mut f.ai.enable_ai, RichText::new(t!("ai.enable")).strong()).changed();
        let spline_dir = f.ai_spline_dir();
        if f.has_ai_spline() {
            ui.label(t!("ai.spline_found", dir = spline_dir.display()));
        } else {
            ui.colored_label(p.warning, t!("ai.spline_missing", dir = spline_dir.display()));
        }
        ui.add_space(8.0);

        // ---- Soort AI
        theme::card(ui, t!("ai.kind_title"), |ui| {
            if race {
                theme::badge(ui, t!("ai.kind_race"), p.success);
                ui.label(t!("ai.kind_race_explain"));
            } else {
                theme::badge(ui, t!("ai.kind_traffic"), p.info);
                ui.label(t!("ai.kind_traffic_explain"));
            }
            if ui.add(theme::outline_button(t!("ai.kind_open_rb"))).clicked() {
                show_rubberband_advanced(ui.ctx());
            }
        });

        // ---- Presets (alleen verkeer; racen is de race-modus van Rubberband AI)
        ui.add_space(10.0);
        if !race {
        theme::card(ui, t!("ai.preset_title"), |ui| {
            let active = advanced::active_preset(f);
            ui.horizontal_wrapped(|ui| {
                for preset in AiPreset::ALL {
                    let (label, hover) = advanced::preset_text(preset);
                    let btn = if active == Some(preset) { theme::primary_button(label) } else { theme::outline_button(label) };
                    if ui.add(btn).on_hover_text(hover).clicked() {
                        advanced::apply_preset(f, preset);
                        c = true;
                    }
                }
            });
            let now: String = match active {
                Some(a) => t!("ai.preset_active", name = advanced::preset_text(a).0),
                None => t!("ai.preset_custom").to_string(),
            };
            ui.label(theme::muted(now).size(12.0));
        });
        }

        // ---- Basis
        ui.add_space(10.0);
        theme::card(ui, t!("ai.basics_title"), |ui| {
            let a = &mut f.ai;
            egui::Grid::new(("ai_grid", sid)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label(t!("ai.per_player"));
                c |= ui.add(egui::DragValue::new(&mut a.ai_per_player_target_count).clamp_range(0..=100)).changed();
                ui.end_row();
                ui.label(t!("ai.max_total"));
                c |= ui.add(egui::DragValue::new(&mut a.max_ai_target_count).clamp_range(0..=2000)).changed();
                ui.end_row();
                ui.label(t!("ai.safety_distance"));
                ui.horizontal(|ui| {
                    c |= ui.add(egui::DragValue::new(&mut a.min_ai_safety_distance).clamp_range(0.0..=500.0).speed(0.5)).changed();
                    c |= ui.add(egui::DragValue::new(&mut a.max_ai_safety_distance).clamp_range(0.0..=500.0).speed(0.5)).changed();
                });
                ui.end_row();
                ui.label(t!("ai.max_speed"));
                c |= ui.add_enabled(!race, egui::DragValue::new(&mut a.max_speed_kph).clamp_range(0.0..=400.0)).on_disabled_hover_text(t!("ai.rb_managed")).changed();
                ui.end_row();
                ui.label(t!("ai.right_lane_offset"));
                c |= ui.add_enabled(!race, egui::DragValue::new(&mut a.right_lane_offset_kph).clamp_range(0.0..=200.0)).on_disabled_hover_text(t!("ai.rb_managed")).changed();
                ui.end_row();
                ui.label(t!("ai.traffic_density"));
                c |= ui.add(egui::DragValue::new(&mut a.traffic_density).clamp_range(0.0..=2.0).speed(0.05)).changed();
                ui.end_row();
                ui.label(t!("ai.name_prefix"));
                c |= ui.text_edit_singleline(&mut a.name_prefix).changed();
                ui.end_row();
                ui.label(t!("ai.options"));
                ui.vertical(|ui| {
                    c |= ui.checkbox(&mut a.two_way_traffic, t!("ai.two_way")).changed();
                    c |= ui.checkbox(&mut a.hide_ai_cars, t!("ai.hide_ai")).changed();
                    c |= ui.checkbox(&mut a.ignore_missing_car_checksums, t!("ai.ignore_checksums")).changed();
                    c |= ui.checkbox(&mut a.ignore_missing_track_params, t!("ai.ignore_track_params")).changed();
                });
                ui.end_row();
            });
        });

        // ---- Lege plekken
        ui.add_space(10.0);
        c |= seats_card(ui, f);

        // ---- Spline-check
        ui.add_space(10.0);
        spline_card(ui, f, ac);

        // ---- Geavanceerd
        ui.add_space(10.0);
        egui::CollapsingHeader::new(RichText::new(t!("ai.adv_title")).font(theme::semibold(15.0)))
            .id_source(("ai_adv", sid))
            .show(ui, |ui| c |= advanced_all(ui, f, &mut st, race, physics));
        egui::CollapsingHeader::new(RichText::new(t!("ai.cars_title")).font(theme::semibold(15.0)))
            .id_source(("ai_cars", sid))
            .show(ui, |ui| c |= car_overrides(ui, f, &mut st));
    });

    ui.ctx().data_mut(|d| d.insert_temp(sid, st));
    c
}

/// AI die lege plekken opvult: `auto`-slots zijn AI tot een speler ze neemt.
fn seats_card(ui: &mut egui::Ui, f: &mut ServerFiles) -> bool {
    let mut c = false;
    let count = |m: AiMode, f: &ServerFiles| f.entries.iter().filter(|e| e.ai == m).count();
    theme::card(ui, t!("ai.seats_title"), |ui| {
        let (players, auto, fixed) = (count(AiMode::None, f), count(AiMode::Auto, f), count(AiMode::Fixed, f));
        ui.label(t!("ai.seats_counts", players = players, auto = auto, fixed = fixed));
        ui.label(theme::muted(t!("ai.seats_help")).size(12.0));
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(players > 0, theme::primary_button(t!("ai.seats_fill"))).on_hover_text(t!("ai.seats_fill_hover")).clicked() {
                for e in f.entries.iter_mut().filter(|e| e.ai == AiMode::None) {
                    e.ai = AiMode::Auto;
                }
                f.ai.enable_ai = true;
                c = true;
            }
            if ui.add_enabled(fixed > 0, theme::outline_button(t!("ai.seats_fixed_to_auto"))).on_hover_text(t!("ai.seats_fixed_to_auto_hover")).clicked() {
                for e in f.entries.iter_mut().filter(|e| e.ai == AiMode::Fixed) {
                    e.ai = AiMode::Auto;
                }
                c = true;
            }
            if ui.add_enabled(auto > 0, theme::outline_button(t!("ai.seats_players_only"))).on_hover_text(t!("ai.seats_players_only_hover")).clicked() {
                for e in f.entries.iter_mut().filter(|e| e.ai == AiMode::Auto) {
                    e.ai = AiMode::None;
                }
                c = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label(t!("ai.max_players"));
            c |= ui.add(egui::DragValue::new(&mut f.ai.max_player_count).clamp_range(0..=255)).on_hover_text(t!("ai.max_player_count_hover")).changed();
            let total = f.entries.len() as u32;
            let mp = f.ai.max_player_count;
            let text: String = if mp == 0 || mp >= total { t!("ai.max_players_off").into() } else { t!("ai.max_players_on", n = total - mp) };
            ui.label(theme::muted(text).size(12.0));
        });
    });
    c
}

/// Resultaat van de spline-check, per server bewaard.
#[derive(Clone)]
struct SplineCheck {
    result: Result<Arc<crate::content::spline_map::SplineMap>, String>,
    texture: Option<egui::TextureHandle>,
    layout_dir: std::path::PathBuf,
    prep: Option<Arc<crate::app::ui::track3d::Prepared>>,
}

fn spline_card(ui: &mut egui::Ui, f: &ServerFiles, ac: &AcContent) {
    use crate::content::spline_map;
    let p = theme::palette();
    let id = egui::Id::new(("spline_check", f.folder.clone()));
    theme::card(ui, t!("aim.title"), |ui| {
        ui.label(theme::muted(t!("aim.intro")).size(12.0));
        let mut check: Option<SplineCheck> = ui.ctx().data(|d| d.get_temp(id));
        let label = if check.is_some() { t!("aim.again") } else { t!("aim.check") };
        let check_btn = ui.add_enabled(f.has_ai_spline(), theme::primary_button(label));
        crate::app::demo::mark_resp("spline_check", &check_btn);
        if check_btn.clicked() {
            let layout_dir = spline_map::layout_dir(&ac.track_dir(&f.settings.track), &f.settings.config_track);
            let spline = crate::ai::ai_lanes::base_spline(&f.ai_spline_dir());
            let result = spline_map::load(&spline, &layout_dir).map(Arc::new);
            let texture = result.as_ref().ok().and_then(|m| m.image.as_ref()).map(|(w, h, px)| {
                ui.ctx().load_texture(format!("spline_map_{}", f.folder.display()), egui::ColorImage::from_rgba_unmultiplied([*w, *h], px), Default::default())
            });
            let prep = result.as_ref().ok().and_then(|m| crate::app::ui::track3d::prepare(&m.world)).map(Arc::new);
            check = Some(SplineCheck { result, texture, layout_dir, prep });
            ui.ctx().data_mut(|d| d.insert_temp(id, check.clone().unwrap()));
        }
        let Some(check) = check else { return };
        let m = match &check.result {
            Ok(m) => m.clone(),
            Err(e) => {
                ui.colored_label(p.destructive, e);
                return;
            }
        };
        ui.label(t!("aim.stats", km = format!("{:.2}", m.length_m / 1000.0), n = m.points.len()));
        if m.gap_m > 50.0 {
            ui.label(theme::muted(t!("aim.open_line", m = format!("{:.0}", m.gap_m))).size(12.0));
        }
        match (m.fit, m.coverage) {
            (Some(fit), Some(cov)) => {
                let (fit_pct, cov_pct) = ((fit * 100.0).round(), (cov * 100.0).round());
                if fit < 0.97 {
                    ui.colored_label(p.destructive, t!("aim.mismatch", fit = fit_pct, cov = cov_pct));
                } else if cov < 0.93 {
                    ui.colored_label(p.warning, t!("aim.partial", fit = fit_pct, cov = cov_pct));
                } else {
                    ui.colored_label(p.success, t!("aim.good", fit = fit_pct, cov = cov_pct));
                }
            }
            _ => {
                ui.colored_label(p.warning, t!("aim.no_map", dir = check.layout_dir.display()));
            }
        }
        // Kaart of 3D, met het hoogteprofiel eronder.
        let view_id = id.with("show_3d");
        let mut show_3d: bool = ui.ctx().data(|d| d.get_temp(view_id)).unwrap_or(false);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut show_3d, false, t!("t3d.map"));
            let r = ui.selectable_value(&mut show_3d, true, t!("t3d.view"));
            crate::app::demo::mark_resp("t3d_toggle", &r);
        });
        ui.ctx().data_mut(|d| d.insert_temp(view_id, show_3d));
        match (&check.prep, show_3d) {
            (Some(prep), true) => crate::app::ui::track3d::track_view(ui, id, prep, 420.0),
            _ => draw_map(ui, &m, check.texture.as_ref()),
        }
        if let Some(prep) = &check.prep {
            ui.add_space(8.0);
            let (up, down) = crate::app::ui::track3d::steepest(prep);
            ui.label(
                RichText::new(t!("t3d.profile", m = format!("{:.0}", prep.range()), up = format!("{up:.0}"), down = format!("{down:.0}")))
                    .font(theme::semibold(13.0)),
            );
            crate::app::ui::track3d::elevation_profile(ui, id, prep, m.length_m);
        }
    });
}

fn draw_map(ui: &mut egui::Ui, m: &crate::content::spline_map::SplineMap, tex: Option<&egui::TextureHandle>) {
    let p = theme::palette();
    // Gebied van de tekening: het plaatje, of de omhullende van de spline.
    let (w, h, origin) = match &m.image {
        Some((w, h, _)) => (*w as f32, *h as f32, [0.0, 0.0]),
        None => {
            let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
            for q in &m.points {
                for i in 0..2 {
                    lo[i] = lo[i].min(q[i]);
                    hi[i] = hi[i].max(q[i]);
                }
            }
            ((hi[0] - lo[0]).max(1.0), (hi[1] - lo[1]).max(1.0), lo)
        }
    };
    let max_w = ui.available_width().min(680.0);
    let scale = (max_w / w).min(460.0 / h);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w * scale, h * scale), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    // Altijd donker: de baan op map.png is wit op transparant.
    painter.rect_filled(rect, 6.0, egui::Color32::from_gray(28));
    if let Some(t) = tex {
        painter.image(t.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::from_white_alpha(140));
    }
    let to_screen = |q: &[f32; 2]| rect.min + egui::vec2((q[0] - origin[0]) * scale, (q[1] - origin[1]) * scale);
    let step = (m.points.len() / 3000).max(1);
    let line: Vec<egui::Pos2> = m.points.iter().step_by(step).map(to_screen).collect();
    painter.add(egui::Shape::line(line, egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(255, 140, 40))));
    if let Some(first) = m.points.first() {
        painter.circle_filled(to_screen(first), 5.0, p.success);
    }
    ui.label(theme::muted(t!("aim.legend")).size(12.0));
}

/// Alle losse AiParams-opties, gegroepeerd, met uitleg en reset.
fn advanced_all(ui: &mut egui::Ui, f: &mut ServerFiles, st: &mut UiState, race: bool, physics: bool) -> bool {
    use crate::server::yaml_edit as yaml;
    let mut c = false;
    f.extra_text = crate::server::apply_ai_to_yaml(&f.extra_text, &f.ai);
    ui.label(theme::muted(t!("ai.adv_intro")).size(12.0));
    if race {
        ui.colored_label(theme::palette().info, t!("ai.adv_rb_note"));
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(t!("adv.search"));
        ui.add(egui::TextEdit::singleline(&mut st.filter).desired_width(200.0).hint_text(t!("adv.search_hint")));
        ui.checkbox(&mut st.only_changed, t!("adv.only_changed"));
        if ui.add(theme::outline_button(t!("ai.adv_reset_all"))).on_hover_text(t!("ai.adv_reset_all_hover")).clicked() {
            for fl in advanced::ai_fields() {
                let path: Vec<&str> = fl.path.iter().map(String::as_str).collect();
                f.extra_text = yaml::set(&f.extra_text, &path, &fl.default);
            }
            c = true;
        }
    });
    let needle = st.filter.to_lowercase();
    for group in advanced::AI_FIELD_GROUPS {
        let fields: Vec<_> = advanced::ai_fields()
            .filter(|fl| advanced::ai_field_group(&fl.path[1]) == group)
            .filter(|fl| needle.is_empty() || fl.key().to_lowercase().contains(&needle) || fl.help.to_lowercase().contains(&needle))
            .filter(|fl| {
                let path: Vec<&str> = fl.path.iter().map(String::as_str).collect();
                !st.only_changed || yaml::get(&f.extra_text, &path).is_some_and(|v| v != fl.default.trim_matches('\''))
            })
            .collect();
        if fields.is_empty() {
            continue;
        }
        ui.add_space(6.0);
        ui.label(RichText::new(format!("{} ({})", group_label(group), fields.len())).strong());
        advanced::field_grid(("ai_adv_grid", group, f.folder.clone())).num_columns(4).show(ui, |ui| {
            for fl in fields {
                if race && advanced::rubberband_manages(&fl.path[1], physics) {
                    ui.label(RichText::new("\u{EB15}").color(theme::palette().info)).on_hover_text(t!("ai.rb_managed"));
                } else {
                    ui.label("");
                }
                c |= advanced::yaml_field_row(ui, f, fl);
                ui.end_row();
            }
        });
    }
    if c {
        f.ai = crate::server::ai_from_yaml(&f.extra_text);
    }
    c
}

fn group_label(g: &str) -> String {
    match g {
        "driving" => t!("ai.grp_driving"),
        "amount" => t!("ai.grp_amount"),
        "distance" => t!("ai.grp_distance"),
        "spawn" => t!("ai.grp_spawn"),
        _ => t!("ai.grp_other"),
    }
    .to_string()
}

/// Instellingen per automodel (`CarSpecificOverrides`).
fn car_overrides(ui: &mut egui::Ui, f: &mut ServerFiles, st: &mut UiState) -> bool {
    let p = theme::palette();
    let mut list = ai_overrides::read(&f.extra_text);
    let before = list.clone();
    let models = f.car_models();
    ui.label(theme::muted(t!("ai.cars_intro")).size(12.0));

    let mut remove: Option<usize> = None;
    for (i, o) in list.iter_mut().enumerate() {
        ui.add_space(6.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&o.model).strong());
                if !models.iter().any(|m| m.eq_ignore_ascii_case(&o.model)) {
                    ui.label(theme::muted(t!("ai.cars_not_in_server")).size(12.0));
                }
                if ui.small_button("\u{ED8A}").on_hover_text(t!("ai.cars_remove")).clicked() {
                    remove = Some(i);
                }
            });
            override_editor(ui, o, i);
        });
    }
    if let Some(i) = remove {
        list.remove(i);
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let free: Vec<&String> = models.iter().filter(|m| !list.iter().any(|o| o.model.eq_ignore_ascii_case(m))).collect();
        if !free.iter().any(|m| **m == st.add_model) {
            st.add_model = free.first().map(|m| m.to_string()).unwrap_or_default();
        }
        egui::ComboBox::from_id_source(("ai_add_override", f.folder.clone())).selected_text(st.add_model.clone()).show_ui(ui, |ui| {
            for m in &free {
                ui.selectable_value(&mut st.add_model, m.to_string(), m.as_str());
            }
        });
        if ui.add_enabled(!st.add_model.is_empty(), theme::outline_button(t!("ai.cars_add"))).clicked() {
            list.push(CarOverride { model: st.add_model.clone(), values: Vec::new(), lanes: None });
        }
    });
    if list.iter().any(|o| o.model.trim().is_empty()) {
        ui.colored_label(p.warning, t!("ai.cars_empty_model"));
    }

    if list != before {
        f.extra_text = ai_overrides::write(&f.extra_text, &list);
        return true;
    }
    false
}

fn override_editor(ui: &mut egui::Ui, o: &mut CarOverride, i: usize) {
    let p = theme::palette();
    let keys = ai_overrides::known_keys();
    let mut drop: Option<usize> = None;
    egui::Grid::new(("ai_override", i, o.model.clone())).num_columns(3).spacing([10.0, 4.0]).show(ui, |ui| {
        for (j, (k, v)) in o.values.iter_mut().enumerate() {
            let help = keys.iter().find(|(kk, _, _)| kk == k).map(|(_, _, h)| h.as_str()).unwrap_or("");
            ui.label(k.as_str()).on_hover_text(help);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(v).desired_width(80.0));
                if v.trim().parse::<f64>().is_err() {
                    ui.colored_label(p.destructive, t!("adv.not_a_number"));
                }
            });
            ui.horizontal(|ui| {
                if ui.small_button("\u{EDDB}").on_hover_text(t!("ai.cars_unset")).clicked() {
                    drop = Some(j);
                }
                ui.add(egui::Label::new(theme::muted(help).size(12.0)).wrap(true));
            });
            ui.end_row();
        }
    });
    if let Some(j) = drop {
        o.values.remove(j);
    }
    // Rijstroken
    ui.horizontal(|ui| {
        let mut limited = o.lanes.is_some();
        if ui.checkbox(&mut limited, t!("ai.cars_lanes")).changed() {
            o.lanes = limited.then(|| vec!["Left".into(), "Middle".into(), "Right".into()]);
        }
        if let Some(lanes) = &mut o.lanes {
            for lane in ["Left", "Middle", "Right"] {
                let mut on = lanes.iter().any(|l| l.eq_ignore_ascii_case(lane));
                if ui.checkbox(&mut on, lane).changed() {
                    lanes.retain(|l| !l.eq_ignore_ascii_case(lane));
                    if on {
                        lanes.push(lane.into());
                    }
                }
            }
        }
    });
    // Instelling toevoegen
    let missing: Vec<&(String, String, String)> = keys.iter().filter(|(k, _, _)| !o.values.iter().any(|(v, _)| v == k)).collect();
    if !missing.is_empty() {
        egui::ComboBox::from_id_source(("ai_override_add", i, o.model.clone())).selected_text(t!("ai.cars_add_setting")).show_ui(ui, |ui| {
            for (k, def, help) in missing {
                if ui.selectable_label(false, k.as_str()).on_hover_text(help.as_str()).clicked() {
                    o.values.push((k.clone(), def.clone()));
                }
            }
        });
    }
}

const VIEW_ID: &str = "ai_view_advanced";
const SUB_ID: &str = "ai_sub_rubberband";

/// Open de tab AI op Geavanceerd > Rubberband (vanuit de tab Plugins of de kaart Soort AI).
pub(crate) fn show_rubberband_advanced(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.insert_persisted(egui::Id::new(VIEW_ID), true);
        d.insert_persisted(egui::Id::new(SUB_ID), true);
    });
}

/// De tab AI: Eenvoudig (één kaart) of Geavanceerd (Verkeer en plekken, en Rubberband).
/// Beide keuzes blijven bewaard.
pub(crate) fn ai_main(
    ui: &mut egui::Ui,
    f: &mut ServerFiles,
    ac: &AcContent,
    template: &std::path::Path,
    character: &mut crate::ai::character::AiCharacter,
) -> crate::ai::rubberband::TabOut {
    let view_id = egui::Id::new(VIEW_ID);
    let sub_id = egui::Id::new(SUB_ID);
    let mut advanced = ui.ctx().data_mut(|d| *d.get_persisted_mut_or(view_id, false));
    if theme::tabs(ui, &mut advanced, &[(false, t!("rb.view.easy").to_string()), (true, t!("rb.view.advanced").to_string())]) {
        ui.ctx().data_mut(|d| d.insert_persisted(view_id, advanced));
    }
    ui.add_space(8.0);
    if !advanced {
        return crate::ai::rubberband::rubberband_tab(ui, f, ac, template, character, true);
    }
    let mut rubberband = ui.ctx().data_mut(|d| *d.get_persisted_mut_or(sub_id, false));
    let rb_label = if crate::server::plugins::is_enabled(f, crate::server::plugins::RUBBERBAND) { "\u{EB15} Rubberband ●" } else { "\u{EB15} Rubberband" };
    if theme::tabs(ui, &mut rubberband, &[(false, t!("ai.sub_traffic").to_string()), (true, rb_label.to_string())]) {
        ui.ctx().data_mut(|d| d.insert_persisted(sub_id, rubberband));
    }
    ui.add_space(8.0);
    if rubberband {
        crate::ai::rubberband::rubberband_tab(ui, f, ac, template, character, false)
    } else {
        crate::ai::rubberband::TabOut { changed: ai_tab(ui, f, ac), message: None, character_changed: false }
    }
}
