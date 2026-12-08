//! Tab Server: hoofdinstellingen, track en track params, plus de CM-formulieren.

use crate::content::ac_content::AcContent;
use crate::app::helpers::{split_csp, yaml_quote};
use crate::app::ParamsForm;
use crate::app::ui::widgets::{GOOD, WARN, BAD, pill, thumb_or_placeholder, track_summary};
use crate::server::{track_folder_name, ServerFiles};
use crate::theme;
use crate::content::track_params::{ParamsSource, TrackParams};
use eframe::egui::{self, RichText};
use std::path::Path;

/// Track params bekijken en aanpassen; schrijft direct naar cfg/data_track_params.ini.
fn params_editor(
    ui: &mut egui::Ui,
    folder: &Path,
    track: &str,
    layout: &str,
    ac: &AcContent,
    form: &mut Option<ParamsForm>,
) {
    if track.is_empty() {
        return;
    }
    let stale = form.as_ref().map(|p| p.track != track || p.layout != layout).unwrap_or(true);
    if stale {
        let existing = crate::content::track_params::read_params(folder, track);
        let (suggestion, source) =
            crate::content::track_params::suggest(&ac.track_dir(track_folder_name(track)), track, layout);
        let exists = existing.is_some();
        let params = existing.or(suggestion).unwrap_or_else(|| TrackParams {
            name: track_folder_name(track).to_string(),
            lat: 0.0,
            lon: 0.0,
            timezone: "UTC".into(),
        });
        *form = Some(ParamsForm {
            track: track.to_string(),
            layout: layout.to_string(),
            params,
            exists,
            source,
            msg: None,
        });
    }
    let p = form.as_mut().unwrap();
    ui.horizontal_wrapped(|ui| {
        ui.label("Track params:");
        if p.exists {
            pill(ui, "opgeslagen in server", GOOD);
        } else {
            match p.source {
                ParamsSource::Geotags => pill(ui, "voorstel uit geotags", WARN),
                ParamsSource::Country => pill(ui, "schatting op land", WARN),
                ParamsSource::None => pill(ui, "ontbreekt", BAD),
            };
        }
        ui.label(RichText::new("bepaalt zonnestand en tijdzone").weak());
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Lat");
        ui.add(egui::DragValue::new(&mut p.params.lat).clamp_range(-90.0..=90.0).speed(0.01).min_decimals(4).max_decimals(6));
        ui.label("Lon");
        ui.add(egui::DragValue::new(&mut p.params.lon).clamp_range(-180.0..=180.0).speed(0.01).min_decimals(4).max_decimals(6));
        ui.label("Tijdzone");
        ui.add(egui::TextEdit::singleline(&mut p.params.timezone).desired_width(170.0).hint_text("bijv. Asia/Tokyo"));
        if ui.button("Params opslaan").clicked() {
            match crate::content::track_params::write_params(folder, track, &p.params) {
                Ok(()) => {
                    p.exists = true;
                    p.msg = Some(("Opgeslagen in cfg/data_track_params.ini".into(), false));
                }
                Err(e) => p.msg = Some((e, true)),
            }
        }
    });
    if let Some((m, err)) = &p.msg {
        ui.colored_label(if *err { BAD } else { GOOD }, m);
    }
}

/// Wat de tab Server naast de serverbestanden van de app gebruikt.
pub(crate) struct ServerTabCtx<'a> {
    pub(crate) params_form: &'a mut Option<ParamsForm>,
    pub(crate) ac: &'a mut AcContent,
    pub(crate) thumbs: &'a mut crate::content::thumbs::Thumbs,
    /// Wordt true als de trackkiezer open moet.
    pub(crate) open_picker: &'a mut bool,
    pub(crate) sub: &'a mut crate::server::cm_forms::ServerSub,
    pub(crate) share: &'a mut Option<crate::content::content_share::ShareState>,
    pub(crate) share_cfg: &'a crate::content::content_share::ShareSettings,
    pub(crate) server_name: &'a str,
}

pub(crate) fn server_tab(ui: &mut egui::Ui, f: &mut ServerFiles, cx: ServerTabCtx<'_>) -> bool {
    let ServerTabCtx { params_form, ac, thumbs, open_picker, sub, share, share_cfg, server_name } = cx;
    use crate::server::cm_forms::{self, ServerSub};
    theme::tabs(ui, sub, &ServerSub::items());
    ui.add_space(8.0);
    // server_cfg.ini is de bron voor de subtabbladen; eerst de formulierwaarden erin zetten.
    let models = f.car_models();
    crate::server::apply_settings_to_ini(&mut f.server_ini, &f.settings, &models);
    let _ = ac.car_cards();
    if *sub == ServerSub::Main {
        return main_section(ui, f, params_form, ac, thumbs, open_picker);
    }
    let weathers = cm_forms::weather_names(&ac.root);
    let mut ini_changed = false;
    let mut other_changed = false;
    egui::ScrollArea::vertical()
        .id_source(("srv_sub", *sub as u8))
        .auto_shrink([false, false])
        .show(ui, |ui| match *sub {
            ServerSub::Rules => ini_changed = cm_forms::rules(ui, &mut f.server_ini),
            ServerSub::Conditions => ini_changed = cm_forms::conditions(ui, &mut f.server_ini, &weathers),
            ServerSub::Sessions => ini_changed = cm_forms::sessions(ui, &mut f.server_ini),
            ServerSub::Other => ini_changed = cm_forms::other(ui, &mut f.server_ini),
            ServerSub::Content => {
                let st = share.get_or_insert_with(|| crate::content::content_share::ShareState::load(&f.folder));
                other_changed = crate::content::content_share::tab(ui, st, f, ac, share_cfg, server_name);
            }
            ServerSub::Main => {}
        });
    if ini_changed {
        f.settings = crate::server::settings_from_ini(&f.server_ini);
    }
    ini_changed || other_changed
}

fn main_section(
    ui: &mut egui::Ui,
    f: &mut ServerFiles,
    params_form: &mut Option<ParamsForm>,
    ac: &AcContent,
    thumbs: &mut crate::content::thumbs::Thumbs,
    open_picker: &mut bool,
) -> bool {
    let mut c = false;
    let folder = f.folder.clone();
    let slots = f.entries.len() as u32;
    let models = f.car_models();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let pits = ac
            .card(track_folder_name(&f.settings.track), &f.settings.config_track)
            .and_then(|c| c.pitboxes);
        crate::server::cm_forms::two_cols(ui, |ui, col| {
            if col == 0 {
            let s = &mut f.settings;
            theme::card(ui, "Algemeen", |ui| {
            egui::Grid::new("srv_general").num_columns(2).min_col_width(150.0).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("Servernaam:");
                c |= ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(320.0)).changed();
                ui.end_row();
                ui.label("Capaciteit:").on_hover_text("MAX_CLIENTS");
                ui.vertical(|ui| {
                    let max = pits.unwrap_or(64).max(slots).max(1);
                    c |= ui.add(egui::Slider::new(&mut s.max_clients, 1..=max)).changed();
                    let mut hint = format!("entry list: {slots} slots");
                    if let Some(p) = pits {
                        hint += &format!(" · track: {p} pits");
                    }
                    ui.label(theme::muted(hint).size(12.0));
                });
                ui.end_row();
                ui.label("Wachtwoord:");
                c |= ui.add(egui::TextEdit::singleline(&mut s.password).hint_text("leeg = open server").desired_width(240.0)).changed();
                ui.end_row();
                ui.label("Admin-wachtwoord:");
                ui.horizontal(|ui| {
                    c |= ui.add(egui::TextEdit::singleline(&mut s.admin_password).desired_width(240.0)).changed();
                    if ui.small_button("Genereer").clicked() {
                        s.admin_password = crate::server::random_password();
                        c = true;
                    }
                });
                ui.end_row();
                ui.label("");
                c |= ui.checkbox(&mut s.register_to_lobby, "Openbaar (zichtbaar in de lobby)").changed();
                ui.end_row();
            });
            });

            } else {
            theme::card(ui, "Netwerk", |ui| {
            egui::Grid::new("srv_net").num_columns(2).min_col_width(150.0).spacing([12.0, 8.0]).show(ui, |ui| {
                let s = &mut f.settings;
                ui.label("UDP-poort:");
                c |= ui.add(egui::DragValue::new(&mut s.udp_port).clamp_range(1..=65535)).changed();
                ui.end_row();
                ui.label("TCP-poort:");
                c |= ui.add(egui::DragValue::new(&mut s.tcp_port).clamp_range(1..=65535)).changed();
                ui.end_row();
                ui.label("HTTP-poort:").on_hover_text("Ook gebruikt voor directe content-downloads");
                c |= ui.add(egui::DragValue::new(&mut s.http_port).clamp_range(1..=65535)).changed();
                ui.end_row();
                ui.spacing_mut().slider_width = 200.0;
                cm_forms_label(ui, "Pakketten:", "CLIENT_SEND_INTERVAL_HZ");
                c |= crate::server::cm_forms::num(ui, &mut f.server_ini, "SERVER", "CLIENT_SEND_INTERVAL_HZ", 18, 10..=60, " Hz");
                ui.end_row();
                cm_forms_label(ui, "Threads:", "NUM_THREADS");
                c |= crate::server::cm_forms::num(ui, &mut f.server_ini, "SERVER", "NUM_THREADS", 2, 1..=16, "");
                ui.end_row();
            });
            });
            }
        });

        ui.add_space(10.0);
        theme::card(ui, "Auto's", |ui| {
            if models.is_empty() {
                ui.label(theme::muted("Nog geen auto's; voeg ze toe op het tabblad Entry list."));
            }
            ui.horizontal_wrapped(|ui| {
                for m in &models {
                    let card = ac.car_card(m);
                    let n = f.entries.iter().filter(|e| &e.model == m).count();
                    ui.vertical(|ui| {
                        ui.set_width(150.0);
                        thumb_or_placeholder(ui, card.and_then(|c| c.preview.as_ref()), thumbs, egui::vec2(150.0, 84.0));
                        let name = card.map(|c| c.name.clone()).unwrap_or_else(|| m.clone());
                        ui.add(egui::Label::new(RichText::new(name).size(12.0)).truncate(true));
                        ui.label(theme::muted(format!("{n}×")).size(11.0));
                    });
                }
            });
        });

        ui.add_space(10.0);
        theme::card(ui, "Track", |ui| {
        let s = &mut f.settings;
        ui.horizontal(|ui| {
            let card = ac.card(track_folder_name(&s.track), &s.config_track);
            track_summary(ui, card, &s.track, thumbs);
            ui.vertical(|ui| {
                let pick = ui.button("🗺 Track kiezen…");
                crate::app::demo::mark_resp("pick_track", &pick);
                if pick.clicked() {
                    *open_picker = true;
                }
                ui.horizontal(|ui| {
                    ui.label("Handmatig:");
                    c |= ui.add(egui::TextEdit::singleline(&mut s.track).desired_width(200.0).hint_text("track (of csp/…)")).changed();
                    c |= ui.add(egui::TextEdit::singleline(&mut s.config_track).desired_width(120.0).hint_text("layout")).changed();
                });
            });
        });
        ui.add_space(4.0);
        params_editor(ui, &folder, &s.track, &s.config_track, ac, params_form);

        ui.add_space(6.0);
        ui.separator();
        ui.label(RichText::new("Custom Shaders Patch").font(theme::semibold(14.0)));
        let (ver, base) = split_csp(&s.track);
        let mut require = ver.is_some();
        let mut min = ver.unwrap_or(2144);
        ui.horizontal(|ui| {
            let mut changed = ui
                .checkbox(&mut require, "CSP verplicht om te joinen")
                .on_hover_text("Zet de track als csp/<versie>/../<track>; spelers zonder (of met oudere) CSP kunnen niet joinen")
                .changed();
            if require {
                ui.label("Minimale versie:");
                changed |= ui
                    .add(egui::DragValue::new(&mut min).clamp_range(1000..=9999))
                    .on_hover_text("CSP-buildnummer, bijv. 2144 = 0.1.79")
                    .changed();
            }
            if changed {
                s.track = if require { format!("csp/{min}/../{base}") } else { base.clone() };
                c = true;
            }
        });
        });

        ui.add_space(10.0);
        theme::card(ui, "Welkomstbericht en beschrijving", |ui| {
            ui.label("Welkomstbericht (verschijnt na het joinen):");
            c |= ui
                .add(
                    egui::TextEdit::multiline(&mut f.welcome)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY)
                        .hint_text("Welkom! Regels: …"),
                )
                .changed();
            ui.add_space(6.0);
            ui.label("Beschrijving in Content Manager (BB-codes en emoji mogen):")
                .on_hover_text("ServerDescription in extra_cfg.yml; EnableServerDetails moet aan staan");
            let mut desc = crate::server::yaml_edit::get(&f.extra_text, &["ServerDescription"]).unwrap_or_default();
            if ui
                .add(
                    egui::TextEdit::multiline(&mut desc)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY)
                        .hint_text("Bijv. [b]Mettet[/b] met AI-verkeer, open voor iedereen"),
                )
                .changed()
            {
                f.extra_text = crate::server::yaml_edit::set(&f.extra_text, &["ServerDescription"], &yaml_quote(&desc));
                c = true;
            }
        });
    });
    c
}

fn cm_forms_label(ui: &mut egui::Ui, text: &str, help: &str) {
    crate::server::cm_forms::label(ui, text, help);
}
