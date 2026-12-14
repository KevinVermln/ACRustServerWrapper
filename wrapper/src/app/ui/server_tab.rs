//! Tab Server: hoofdinstellingen, track en track params, plus de CM-formulieren.

use crate::content::ac_content::AcContent;
use crate::app::helpers::{split_csp, yaml_quote};
use crate::app::ParamsForm;
use crate::app::ui::widgets::{GOOD, WARN, BAD, pill, thumb_or_placeholder};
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
    ui.horizontal(|ui| {
        if p.exists {
            pill(ui, t!("srv.params.saved_in_server"), GOOD);
        } else {
            match p.source {
                ParamsSource::Geotags => pill(ui, t!("srv.params.from_geotags"), WARN),
                ParamsSource::Country => pill(ui, t!("srv.params.by_country"), WARN),
                ParamsSource::None => pill(ui, t!("srv.params.missing"), BAD),
            };
        }
        ui.label(theme::muted(t!("srv.params.purpose")).size(12.0));
    });
    ui.horizontal(|ui| {
        ui.label("Lat");
        ui.add(egui::DragValue::new(&mut p.params.lat).clamp_range(-90.0..=90.0).speed(0.01).min_decimals(4).max_decimals(6));
        ui.label("Lon");
        ui.add(egui::DragValue::new(&mut p.params.lon).clamp_range(-180.0..=180.0).speed(0.01).min_decimals(4).max_decimals(6));
        ui.label(t!("srv.params.timezone"));
        ui.add(egui::TextEdit::singleline(&mut p.params.timezone).desired_width(170.0).hint_text(t!("srv.params.timezone_hint")));
        if ui.button(t!("srv.params.save")).clicked() {
            match crate::content::track_params::write_params(folder, track, &p.params) {
                Ok(()) => {
                    p.exists = true;
                    p.msg = Some((t!("srv.params.saved").into(), false));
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
    /// Gevraagde hoofdtab na een klik op een samenvattingstegel.
    pub(crate) goto: &'a mut Option<crate::app::Tab>,
}

pub(crate) fn server_tab(ui: &mut egui::Ui, f: &mut ServerFiles, cx: ServerTabCtx<'_>) -> bool {
    let ServerTabCtx { params_form, ac, thumbs, open_picker, sub, share, share_cfg, server_name, goto } = cx;
    use crate::server::cm_forms::{self, ServerSub};
    theme::tabs(ui, sub, &ServerSub::items());
    ui.add_space(8.0);
    // server_cfg.ini is de bron voor de subtabbladen; eerst de formulierwaarden erin zetten.
    let models = f.car_models();
    crate::server::apply_settings_to_ini(&mut f.server_ini, &f.settings, &models);
    let _ = ac.car_cards();
    if *sub == ServerSub::Main {
        summary_strip(ui, f, ac, sub, open_picker, goto);
        ui.add_space(12.0);
        return main_section(ui, f, params_form, ac, thumbs, open_picker, share_cfg.port());
    }
    let weathers = cm_forms::weather_names(&ac.root);
    let mut ini_changed = false;
    let mut other_changed = false;
    egui::ScrollArea::vertical()
        .id_source(("srv_sub", *sub as u8))
        .auto_shrink([false, false])
        .show(ui, |ui| match *sub {
            ServerSub::Rules => ini_changed = cm_forms::rules(ui, &mut f.server_ini),
            ServerSub::Conditions => ini_changed = cm_forms::conditions(ui, &mut f.server_ini, &mut f.extra_text, &weathers),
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
    share_port: u16,
) -> bool {
    let mut c = false;
    let folder = f.folder.clone();
    let slots = f.entries.len() as u32;
    let models = f.car_models();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        c |= ai_switch_card(ui, f);
        ui.add_space(8.0);
        let pits = ac
            .card(track_folder_name(&f.settings.track), &f.settings.config_track)
            .and_then(|c| c.pitboxes);
        crate::server::cm_forms::two_cols(ui, |ui, col| {
            if col == 0 {
            let s = &mut f.settings;
            theme::card(ui, t!("srv.general"), |ui| {
            egui::Grid::new("srv_general").num_columns(2).min_col_width(150.0).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label(t!("srv.name"));
                c |= ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(320.0)).changed();
                ui.end_row();
                ui.label(t!("srv.capacity")).on_hover_text("MAX_CLIENTS");
                ui.vertical(|ui| {
                    let max = pits.unwrap_or(64).max(slots).max(1);
                    c |= ui.add(egui::Slider::new(&mut s.max_clients, 1..=max)).changed();
                    let mut hint = t!("srv.capacity_entries", slots = slots);
                    if let Some(p) = pits {
                        hint += &format!(" {}", t!("srv.capacity_pits", pits = p));
                    }
                    ui.label(theme::muted(hint).size(12.0));
                });
                ui.end_row();
                ui.label(t!("srv.password"));
                c |= ui.add(egui::TextEdit::singleline(&mut s.password).hint_text(t!("srv.password_hint")).desired_width(240.0)).changed();
                ui.end_row();
                ui.label(t!("srv.admin_password"));
                ui.horizontal(|ui| {
                    c |= ui.add(egui::TextEdit::singleline(&mut s.admin_password).desired_width(240.0)).changed();
                    if ui.small_button(t!("srv.generate")).clicked() {
                        s.admin_password = crate::server::random_password();
                        c = true;
                    }
                });
                ui.end_row();
                ui.label("");
                c |= ui.checkbox(&mut s.register_to_lobby, t!("srv.public")).changed();
                ui.end_row();
            });
            });

            } else {
            theme::card(ui, t!("srv.network"), |ui| {
            egui::Grid::new("srv_net").num_columns(2).min_col_width(150.0).spacing([12.0, 8.0]).show(ui, |ui| {
                let s = &mut f.settings;
                ui.label(t!("srv.udp_port"));
                c |= ui.add(egui::DragValue::new(&mut s.udp_port).clamp_range(1..=65535)).changed();
                ui.end_row();
                ui.label(t!("srv.tcp_port"));
                c |= ui.add(egui::DragValue::new(&mut s.tcp_port).clamp_range(1..=65535)).changed();
                ui.end_row();
                ui.label(t!("srv.http_port")).on_hover_text(t!("srv.http_port_hover"));
                c |= ui.add(egui::DragValue::new(&mut s.http_port).clamp_range(1..=65535)).changed();
                ui.end_row();
                ui.spacing_mut().slider_width = 200.0;
                cm_forms_label(ui, t!("form.net.packets"), "CLIENT_SEND_INTERVAL_HZ");
                c |= crate::server::cm_forms::num(ui, &mut f.server_ini, "SERVER", "CLIENT_SEND_INTERVAL_HZ", 18, 10..=60, " Hz");
                ui.end_row();
                cm_forms_label(ui, t!("form.net.threads"), "NUM_THREADS");
                c |= crate::server::cm_forms::num(ui, &mut f.server_ini, "SERVER", "NUM_THREADS", 2, 1..=16, "");
                ui.end_row();
            });
            ui.add_space(6.0);
            ui.separator();
            c |= port_check_ui(ui, f, share_port);
            ui.add_space(6.0);
            upnp_ui(ui, f, share_port);
            });
            }
        });

        ui.add_space(10.0);
        theme::card(ui, t!("srv.cars"), |ui| {
            if models.is_empty() {
                ui.label(theme::muted(t!("srv.no_cars")));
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
        theme::card(ui, t!("srv.track"), |ui| {
        let s = &mut f.settings;
        let card = ac.card(track_folder_name(&s.track), &s.config_track);
        // Kop: grote preview, naam en kenmerken, met de kiesknop eronder.
        ui.horizontal_top(|ui| {
            thumb_or_placeholder(ui, card.and_then(|c| c.preview.as_ref()), thumbs, egui::vec2(208.0, 117.0));
            ui.add_space(8.0);
            ui.vertical(|ui| {
                match card {
                    Some(c) => {
                        ui.label(RichText::new(&c.title).font(theme::semibold(16.0)));
                        let sub = if c.layout.is_empty() { c.track.clone() } else { format!("{} / {}", c.track, c.layout) };
                        ui.label(RichText::new(sub).monospace().size(11.0).color(theme::palette().muted_fg));
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| crate::app::ui::widgets::track_pills(ui, c));
                    }
                    None if s.track.is_empty() => {
                        ui.label(theme::muted(t!("wid.no_track")));
                    }
                    None => {
                        ui.label(RichText::new(&s.track).font(theme::semibold(16.0)));
                        ui.colored_label(WARN, t!("wid.track_not_found"));
                    }
                }
                ui.add_space(6.0);
                let pick = ui.add(theme::outline_button(t!("srv.pick_track")));
                crate::app::demo::mark_resp("pick_track", &pick);
                if pick.clicked() {
                    *open_picker = true;
                }
            });
        });

        ui.add_space(12.0);
        // Details in een raster met vaste labelkolom.
        egui::Grid::new("track_details").striped(false).num_columns(2).spacing([16.0, 10.0]).min_col_width(150.0).show(ui, |ui| {
            ui.label(theme::muted(t!("srv.params.label").trim_end_matches(':')));
            ui.vertical(|ui| params_editor(ui, &folder, &s.track, &s.config_track, ac, params_form));
            ui.end_row();

            ui.label(theme::muted("Custom Shaders Patch"));
            let (ver, base) = split_csp(&s.track);
            let mut require = ver.is_some();
            let mut min = ver.unwrap_or(2144);
            ui.horizontal(|ui| {
                let mut changed = ui
                    .checkbox(&mut require, t!("srv.csp_required"))
                    .on_hover_text(t!("srv.csp_required_hover"))
                    .changed();
                if require {
                    ui.label(t!("srv.csp_min_version"));
                    changed |= ui
                        .add(egui::DragValue::new(&mut min).clamp_range(1000..=9999))
                        .on_hover_text(t!("srv.csp_min_version_hover"))
                        .changed();
                }
                if changed {
                    s.track = if require { format!("csp/{min}/../{base}") } else { base.clone() };
                    c = true;
                }
            });
            ui.end_row();

            ui.label(theme::muted(t!("srv.manual").trim_end_matches(':')));
            egui::CollapsingHeader::new(theme::muted(t!("srv.manual_toggle")).size(13.0)).id_source("track_manual").show(ui, |ui| {
                ui.horizontal(|ui| {
                    c |= ui.add(egui::TextEdit::singleline(&mut s.track).desired_width(240.0).hint_text(t!("srv.manual_track_hint"))).changed();
                    c |= ui.add(egui::TextEdit::singleline(&mut s.config_track).desired_width(140.0).hint_text("layout")).changed();
                });
            });
            ui.end_row();
        });
        });

        ui.add_space(10.0);
        theme::card(ui, t!("srv.welcome_card"), |ui| {
            ui.label(t!("srv.welcome"));
            c |= ui
                .add(
                    egui::TextEdit::multiline(&mut f.welcome)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY)
                        .hint_text(t!("srv.welcome_hint")),
                )
                .changed();
            ui.add_space(6.0);
            ui.label(t!("srv.description"))
                .on_hover_text(t!("srv.description_hover"));
            let mut desc = crate::server::yaml_edit::get(&f.extra_text, &["ServerDescription"]).unwrap_or_default();
            if ui
                .add(
                    egui::TextEdit::multiline(&mut desc)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY)
                        .hint_text(t!("srv.description_hint")),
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

/// Kaart bovenaan Main: alleen spelers of spelers met AI, met het aantal AI-auto's en de stand van de AI.
fn ai_switch_card(ui: &mut egui::Ui, f: &mut ServerFiles) -> bool {
    use crate::server::ai_switch;
    use crate::server::plugins::{self, RUBBERBAND};
    let mut c = false;
    let p = theme::palette();
    theme::card(ui, t!("srv.ai_switch.title"), |ui| {
        let mut on = f.ai.enable_ai;
        if theme::tabs(ui, &mut on, &[(false, t!("srv.ai_switch.players").to_string()), (true, t!("srv.ai_switch.with_ai").to_string())]) {
            if on {
                ai_switch::turn_on(f);
            } else {
                ai_switch::turn_off(f);
            }
            c = true;
        }
        ui.add_space(4.0);
        if !f.ai.enable_ai {
            ui.label(theme::muted(t!("srv.ai_switch.players_explain")));
            return;
        }
        let total = f.entries.len();
        if total == 0 {
            ui.colored_label(WARN, t!("srv.ai_switch.no_slots"));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("srv.ai_switch.count"));
            let mut n = ai_switch::ai_count(f);
            if ui.add(egui::DragValue::new(&mut n).clamp_range(0..=total)).changed() {
                ai_switch::set_ai_count(f, n);
                c = true;
            }
            let ai = ai_switch::ai_count(f);
            ui.label(theme::muted(t!("srv.ai_switch.count_of", n = total, players = total - ai)));
        });
        ui.horizontal_wrapped(|ui| {
            if plugins::is_enabled(f, RUBBERBAND) {
                theme::badge(ui, t!("srv.ai_switch.mode_race"), p.success);
            } else {
                theme::badge(ui, t!("srv.ai_switch.mode_traffic"), p.muted_fg);
            }
            if !f.settings.track.is_empty() {
                if f.has_ai_spline() && !f.ai_spline_stale() {
                    theme::badge(ui, t!("srv.ai_switch.spline_ok"), p.success);
                } else {
                    theme::badge(ui, t!("srv.ai_switch.spline_missing"), p.warning);
                }
            }
            if ai_switch::ai_count(f) == 0 {
                theme::badge(ui, t!("srv.ai_switch.zero"), p.warning);
            }
        });
        ui.label(theme::muted(t!("srv.ai_switch.hint")).size(12.0));
    });
    c
}

/// Gevraagde nieuwe downloadpoort voor content delen; central.rs zet hem in de wrapperinstellingen.
pub(crate) fn share_port_request_id() -> egui::Id {
    egui::Id::new("share_port_request")
}

/// Poortcheck in de kaart Netwerk: per poort lokaal bezet of vrij, en van buitenaf open of dicht.
/// Bij dichte poorten kan hij een poort zoeken die wel open staat en die met één klik overnemen.
fn port_check_ui(ui: &mut egui::Ui, f: &mut ServerFiles, share_port: u16) -> bool {
    use crate::server::port_check::{self, Job, Local, Outside, Proto, Role};
    let p = theme::palette();
    let mut changed = false;
    let id = egui::Id::new(("port_check", f.folder.clone()));
    let job: port_check::Shared = ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<port_check::Shared>(id).clone());
    let running = matches!(*job.lock().unwrap_or_else(|e| e.into_inner()), Job::Running);
    ui.horizontal_wrapped(|ui| {
        let btn = ui.add_enabled(!running, egui::Button::new(t!("pc.button"))).on_hover_text(t!("pc.button_hover"));
        if btn.clicked() {
            let sharing = crate::content::content_share::content_json_path(&f.folder).is_file();
            let s = &f.settings;
            let specs = port_check::specs_for(s.udp_port, s.tcp_port, s.http_port, share_port, sharing);
            let ctx = ui.ctx().clone();
            port_check::start(&job, specs, move || ctx.request_repaint());
        }
        if running {
            ui.spinner();
            ui.label(theme::muted(t!("pc.running")).size(12.0));
        }
    });
    let mut guard = job.lock().unwrap_or_else(|e| e.into_inner());
    let Job::Done(report) = &mut *guard else {
        ui.label(theme::muted(t!("pc.intro")).size(12.0));
        return false;
    };
    let mut any_closed = false;
    egui::Grid::new(("pc_grid", f.folder.clone())).num_columns(3).spacing([10.0, 6.0]).show(ui, |ui| {
        for r in &report.results {
            ui.label(egui::RichText::new(format!("{} {}", r.spec.proto.as_str(), r.spec.port)).monospace());
            match &r.outside {
                Outside::Open => theme::badge(ui, t!("pc.open"), p.success),
                Outside::Closed if r.spec.optional => theme::badge(ui, t!("pc.closed"), p.muted_fg),
                Outside::Closed => {
                    any_closed = true;
                    theme::badge(ui, t!("pc.closed"), p.destructive)
                }
                Outside::NotTestable => theme::badge(ui, t!("pc.not_testable"), p.muted_fg),
                Outside::Failed(e) => theme::badge(ui, t!("pc.failed"), p.warning).on_hover_text(e.as_str()),
            };
            let local = match (&r.local, r.spec.proto) {
                (Local::InUse, _) => t!("pc.local_in_use"),
                (Local::Free, Proto::Tcp) => t!("pc.local_held"),
                (Local::Free, Proto::Udp) => t!("pc.local_free"),
            };
            let mut text = format!("{} · {}", r.spec.purpose, local);
            if r.spec.optional {
                text += &format!(" · {}", t!("pc.optional"));
            }
            ui.label(theme::muted(text).size(12.0));
            ui.end_row();
        }
    });
    if let Some(ip) = &report.public_ip {
        ui.label(theme::muted(t!("pc.public_ip", ip = ip)).size(12.0));
    }
    if any_closed {
        ui.colored_label(p.destructive, t!("pc.fix_closed"));
        ui.add_space(4.0);
        if !report.searched {
            let btn = ui
                .add_enabled(!running, theme::outline_button(t!("pc.search")))
                .on_hover_text(t!("pc.search_hover", n = port_check::MAX_CANDIDATES));
            if btn.clicked() {
                let r = report.clone();
                let ctx = ui.ctx().clone();
                drop(guard);
                port_check::start_search(&job, r, move || ctx.request_repaint());
                return false;
            }
        } else if report.suggestions.is_empty() {
            ui.colored_label(p.warning, t!("pc.search_none", n = report.tried));
        } else {
            ui.label(egui::RichText::new(t!("pc.search_found")).font(theme::semibold(13.0)));
            let mut applied = None;
            for (i, s) in report.suggestions.iter().enumerate() {
                let purpose = report.results.iter().find(|r| r.spec.role == s.role && r.spec.port == s.from).map(|r| r.spec.purpose.clone()).unwrap_or_default();
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(format!("TCP {} → {}", s.from, s.to)).monospace());
                    ui.label(theme::muted(&purpose).size(12.0));
                    if ui.add(theme::outline_button(t!("pc.use_port", port = s.to)).small()).clicked() {
                        applied = Some(i);
                    }
                });
            }
            if let Some(i) = applied {
                let s = report.suggestions.remove(i);
                match s.role {
                    Role::Tcp => f.settings.tcp_port = s.to,
                    Role::Http => f.settings.http_port = s.to,
                    Role::Udp => f.settings.udp_port = s.to,
                    Role::Share => ui.ctx().data_mut(|d| d.insert_temp(share_port_request_id(), s.to)),
                }
                changed = s.role != Role::Share;
                report.applied = true;
            }
            ui.label(theme::muted(t!("pc.search_note")).size(12.0));
        }
        if report.applied {
            ui.colored_label(p.success, t!("pc.applied"));
        }
    }
    ui.label(theme::muted(t!("pc.udp_note")).size(12.0));
    ui.label(theme::muted(t!("pc.privacy")).size(11.0));
    changed
}

/// Poorten openzetten via UPnP en zien of de router zelf op internet zit (of achter CGNAT / een tweede router).
fn upnp_ui(ui: &mut egui::Ui, f: &ServerFiles, share_port: u16) {
    use crate::server::upnp::{self, Job, Nat};
    let p = theme::palette();
    let id = egui::Id::new(("upnp", f.folder.clone()));
    let job: upnp::Shared = ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<upnp::Shared>(id).clone());
    let running = matches!(*job.lock().unwrap_or_else(|e| e.into_inner()), Job::Running);
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(!running, theme::outline_button(t!("upnp.button"))).on_hover_text(t!("upnp.button_hover")).clicked() {
            let sharing = crate::content::content_share::content_json_path(&f.folder).is_file();
            let s = &f.settings;
            let specs = crate::server::port_check::specs_for(s.udp_port, s.tcp_port, s.http_port, share_port, sharing);
            // Publiek IP uit een eerdere poortcheck, dan hoeft het niet opnieuw opgevraagd te worden.
            let pc_id = egui::Id::new(("port_check", f.folder.clone()));
            let known = ui.ctx().data_mut(|d| d.get_temp::<crate::server::port_check::Shared>(pc_id)).and_then(|j| {
                match &*j.lock().unwrap_or_else(|e| e.into_inner()) {
                    crate::server::port_check::Job::Done(r) => r.public_ip.as_deref().and_then(|ip| ip.parse().ok()),
                    _ => None,
                }
            });
            let ctx = ui.ctx().clone();
            upnp::start(&job, specs, known, move || ctx.request_repaint());
        }
        if running {
            ui.spinner();
        }
    });
    let guard = job.lock().unwrap_or_else(|e| e.into_inner());
    let Job::Done(out) = &*guard else { return };
    if let Some(e) = &out.error {
        ui.colored_label(p.warning, t!("upnp.no_router")).on_hover_text(e.as_str());
        return;
    }
    for (port, proto, r) in &out.mapped {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(format!("{} {port}", proto.as_str())).monospace());
            match r {
                Ok(()) => theme::badge(ui, t!("upnp.mapped"), p.success),
                Err(e) => theme::badge(ui, t!("upnp.refused"), p.destructive).on_hover_text(e.as_str()),
            };
        });
    }
    let wan = out.wan_ip.map(|w| w.to_string()).unwrap_or_else(|| "?".into());
    match out.nat() {
        Nat::Direct => ui.colored_label(p.success, t!("upnp.direct", wan = wan)),
        Nat::Cgnat => ui.colored_label(p.destructive, t!("upnp.cgnat", wan = wan)),
        Nat::Double => ui.colored_label(p.warning, t!("upnp.double_nat", wan = wan)),
        Nat::Unknown => ui.label(theme::muted(t!("upnp.unknown")).size(12.0)),
    };
    if out.mapped.iter().any(|(_, _, r)| r.is_ok()) {
        ui.label(theme::muted(t!("upnp.check_again")).size(12.0));
    }
}

/// Strook bovenaan Main: per onderdeel de huidige keuze in één tegel; een klik opent het juiste scherm.
fn summary_strip(
    ui: &mut egui::Ui,
    f: &ServerFiles,
    ac: &AcContent,
    sub: &mut crate::server::cm_forms::ServerSub,
    open_picker: &mut bool,
    goto: &mut Option<crate::app::Tab>,
) {
    use crate::app::Tab;
    use crate::server::cm_forms::ServerSub;
    let ini = &f.server_ini;
    let models = f.car_models();
    let car_value = match models.len() {
        0 => t!("srv.sum.none").to_string(),
        1 => ac.car_card(&models[0]).map(|c| c.name.clone()).unwrap_or_else(|| models[0].clone()),
        n => t!("srv.sum.models", n = n).to_string(),
    };
    let card = ac.card(track_folder_name(&f.settings.track), &f.settings.config_track);
    let (track_value, track_detail) = match card {
        Some(c) => {
            let mut d: Vec<String> = Vec::new();
            if !c.layout.is_empty() {
                d.push(c.layout.clone());
            }
            d.extend(c.country.clone());
            if let Some(p) = c.pitboxes {
                d.push(t!("srv.sum.pits", n = p).to_string());
            }
            (c.title.clone(), d.join(" · "))
        }
        None if f.settings.track.is_empty() => (t!("srv.sum.none").to_string(), String::new()),
        None => (f.settings.track.clone(), t!("wid.track_not_found").to_string()),
    };
    let sun: f64 = ini.get_or("SERVER", "SUN_ANGLE", 0.0);
    let mins = ((sun / 16.0 + 13.0) * 60.0).round() as i64;
    let weathers = (0..16).filter(|n| ini.has_section(&format!("WEATHER_{n}"))).count();
    let weather = crate::server::weather_fx::display_name(ini, "WEATHER_0");
    let weather_detail = if weathers > 1 { t!("srv.sum.weather_more", w = weather, n = weathers - 1).to_string() } else { weather };
    let mut sessions = Vec::new();
    for (sec, key) in [("PRACTICE", "srv.sum.practice"), ("QUALIFY", "srv.sum.qualify")] {
        if ini.has_section(sec) {
            sessions.push(format!("{} {}", crate::i18n::tr(key), t!("srv.sum.min", n = ini.get_or(sec, "TIME", 10_i64))));
        }
    }
    if ini.has_section("RACE") {
        let laps: i64 = ini.get_or("RACE", "LAPS", 0);
        let v = if laps > 0 { t!("srv.sum.laps", n = laps) } else { t!("srv.sum.min", n = ini.get_or("RACE", "TIME", 0_i64)) };
        sessions.push(format!("{} {v}", t!("srv.sum.race")));
    }
    let session_value = if sessions.is_empty() { t!("srv.sum.none").to_string() } else { sessions.join(" · ") };
    let ai_n = crate::server::ai_switch::ai_count(f);
    let (ai_value, ai_detail) = if !f.ai.enable_ai {
        (t!("srv.sum.ai_off").to_string(), t!("srv.ai_switch.players").to_string())
    } else if crate::server::plugins::is_enabled(f, crate::server::plugins::RUBBERBAND) {
        (t!("srv.sum.ai_race").to_string(), t!("srv.sum.ai_cars", n = ai_n).to_string())
    } else {
        (t!("srv.sum.ai_traffic").to_string(), t!("srv.sum.ai_cars", n = ai_n).to_string())
    };

    let gap = 8.0;
    let avail = ui.available_width();
    let cols = (((avail + gap) / (190.0 + gap)).floor() as usize).clamp(1, 5);
    let w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor() - 1.0;
    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
    ui.horizontal_wrapped(|ui| {
        if theme::summary_tile(ui, w, theme::ph::CAR, t!("srv.cars"), &car_value, &t!("srv.sum.slots", n = f.entries.len())).clicked() {
            *goto = Some(Tab::EntryList);
        }
        if theme::summary_tile(ui, w, theme::ph::FLAG_CHECKERED, t!("srv.track"), &track_value, &track_detail).clicked() {
            *open_picker = true;
        }
        let time = format!("{:02}:{:02}", (mins / 60).rem_euclid(24), mins.rem_euclid(60));
        if theme::summary_tile(ui, w, theme::ph::SUN, t!("srv.sum.conditions"), &time, &weather_detail).clicked() {
            *sub = ServerSub::Conditions;
        }
        if theme::summary_tile(ui, w, theme::ph::TIMER, t!("form.tab.sessions"), &session_value, t!("srv.sum.sessions_hint")).clicked() {
            *sub = ServerSub::Sessions;
        }
        if theme::summary_tile(ui, w, theme::ph::ROBOT, "AI", &ai_value, &ai_detail).clicked() {
            *goto = Some(Tab::Ai);
        }
    });
}
