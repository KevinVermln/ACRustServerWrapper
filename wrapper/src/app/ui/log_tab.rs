//! Tab Log: console-output van de server.

use crate::content::ac_content::AcContent;
use crate::server::process::SharedLog;
use crate::server::ServerFiles;
use eframe::egui::{self, Color32, RichText};

pub(crate) fn log_tab(ui: &mut egui::Ui, log: &SharedLog, f: &ServerFiles, ac: &AcContent) {
    join_doctor_card(ui, f, ac);
    ui.add_space(8.0);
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
    // Uitleg als de Rubberband-AI meldt dat hij niets doet (anders lijkt de baan zonder reden leeg).
    let hint = log.lock().ok().and_then(|l| crate::server::join_doctor::rubberband_hint(&l));
    if let Some(h) = hint {
        use crate::server::join_doctor::AiHint;
        let text = match h {
            AiHint::AiOff => t!("log.hint_ai_off"),
            AiHint::NoActiveAi => t!("log.hint_no_ai"),
        };
        ui.colored_label(Color32::from_rgb(230, 180, 60), text);
    }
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

/// Resultaat van de join-dokter per server, met het logbestand waarop het gebaseerd is.
pub(crate) struct ServerLogView {
    pub(crate) attempts: std::sync::Arc<Vec<crate::server::join_doctor::Attempt>>,
    pub(crate) chat: std::sync::Arc<Vec<crate::server::join_doctor::Chat>>,
}

#[derive(Clone)]
struct DoctorCache {
    checked: std::time::Instant,
    /// (pad, grootte, wijzigtijd) van het gelezen logbestand.
    sig: Option<(std::path::PathBuf, u64, std::time::SystemTime)>,
    attempts: std::sync::Arc<Vec<crate::server::join_doctor::Attempt>>,
    chat: std::sync::Arc<Vec<crate::server::join_doctor::Chat>>,
}

/// Leest het logbestand opnieuw als het veranderd is, hooguit elke 2 seconden.
pub(crate) fn server_log_view(ui: &egui::Ui, folder: &std::path::Path) -> ServerLogView {
    use crate::server::join_doctor as jd;
    let id = egui::Id::new(("join_doctor", folder.to_path_buf()));
    let now = std::time::Instant::now();
    let old: Option<DoctorCache> = ui.ctx().data(|d| d.get_temp(id));
    if let Some(c) = &old {
        if now.duration_since(c.checked) < std::time::Duration::from_secs(2) {
            return ServerLogView { attempts: c.attempts.clone(), chat: c.chat.clone() };
        }
    }
    let sig = jd::latest_log(folder).and_then(|p| {
        let m = std::fs::metadata(&p).ok()?;
        Some((p, m.len(), m.modified().ok()?))
    });
    let (attempts, chat) = match (&old, &sig) {
        (Some(c), _) if c.sig == sig => (c.attempts.clone(), c.chat.clone()),
        (_, Some((p, _, _))) => {
            let text = jd::read_tail(p, 8 << 20).unwrap_or_default();
            (std::sync::Arc::new(jd::parse(&text)), std::sync::Arc::new(jd::parse_chat(&text)))
        }
        (_, None) => Default::default(),
    };
    ui.ctx().data_mut(|d| d.insert_temp(id, DoctorCache { checked: now, sig, attempts: attempts.clone(), chat: chat.clone() }));
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(2));
    ServerLogView { attempts, chat }
}

/// Kaart boven de console: elke join-poging met uitkomst en, bij een probleem, de oorzaak.
fn join_doctor_card(ui: &mut egui::Ui, f: &ServerFiles, ac: &AcContent) {
    use crate::server::join_doctor::End;
    use crate::theme;
    let p = theme::palette();
    let attempts = server_log_view(ui, &f.folder).attempts;
    let problems = attempts.iter().filter(|a| a.is_problem()).count();
    let title: String = if problems > 0 { t!("jd.title_problems", n = problems) } else { t!("jd.title").to_string() };
    egui::CollapsingHeader::new(RichText::new(title).font(theme::semibold(15.0)))
        .id_source(("jd_card", f.folder.clone()))
        .default_open(problems > 0)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(theme::muted(t!("jd.intro")).size(12.0));
                if ui.add(theme::outline_button(t!("jd.copy_needs")).small()).on_hover_text(t!("jd.copy_needs_hover")).clicked() {
                    ui.output_mut(|o| o.copied_text = player_needs_text(f, ac));
                }
            });
            if attempts.is_empty() {
                ui.label(theme::muted(t!("jd.none")));
                return;
            }
            egui::ScrollArea::vertical().max_height(260.0).id_source(("jd_scroll", f.folder.clone())).show(ui, |ui| {
                for a in attempts.iter().rev().take(30) {
                    let car = ac.car_card(&a.car).map(|c| c.name.clone()).unwrap_or_else(|| a.car.clone());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&a.time).monospace());
                        ui.label(RichText::new(&a.name).strong());
                        ui.label(theme::muted(&car).size(12.0));
                        let (text, color) = match &a.end {
                            End::Open if a.connected_at.is_none() => (t!("jd.b_joining"), p.muted_fg),
                            End::Open if a.in_game => (t!("jd.b_driving"), p.success),
                            End::Open => (t!("jd.b_online"), p.success),
                            End::CleanExit => (t!("jd.b_left"), p.muted_fg),
                            End::ServerStopped => (t!("jd.b_server_stopped"), p.muted_fg),
                            End::Dropped if a.dropped_while_loading() => (t!("jd.b_load_fail"), p.destructive),
                            End::Dropped => (t!("jd.b_dropped"), p.warning),
                            End::Checksum(_) => (t!("jd.b_checksum"), p.destructive),
                            End::MissingDlc(_) => (t!("jd.b_dlc"), p.destructive),
                            End::SteamAuth(_) => (t!("jd.b_steam"), p.destructive),
                            End::Kicked(_) => (t!("jd.b_kicked"), p.warning),
                            End::Banned(_) => (t!("jd.b_banned"), p.destructive),
                            End::SpawnTimeout => (t!("jd.b_spawn"), p.destructive),
                            End::PingTimeout => (t!("jd.b_ping"), p.warning),
                            End::InvalidPosition => (t!("jd.b_position"), p.warning),
                            End::Rejected => (t!("jd.b_rejected"), p.destructive),
                        };
                        theme::badge(ui, text, color);
                        if a.connected_at.is_some() {
                            ui.label(theme::muted(t!("jd.after", s = a.secs())).size(12.0));
                        }
                        if let Some(v) = &a.csp {
                            ui.label(theme::muted(format!("CSP {v}")).size(12.0));
                        }
                    });
                    if let Some(advice) = advice(a, f, ac) {
                        ui.indent(("jd_adv", a.at, a.name.clone()), |ui| {
                            ui.label(RichText::new(advice).size(12.5));
                        });
                    }
                    ui.add_space(2.0);
                }
            });
        });
}

/// Uitleg en wat te doen, alleen bij een probleem.
fn advice(a: &crate::server::join_doctor::Attempt, f: &ServerFiles, ac: &AcContent) -> Option<String> {
    use crate::server::join_doctor::{self as jd, End};
    Some(match &a.end {
        End::Dropped if a.dropped_while_loading() => {
            let extra = not_for_everyone(f, ac);
            let mut s = t!("jd.a_load_fail", s = a.secs()).to_string();
            if !extra.is_empty() {
                s += "\n";
                s += &t!("jd.a_load_fail_content", list = extra.join(", "));
            }
            s
        }
        End::Dropped => t!("jd.a_dropped").into(),
        End::Checksum(file) => {
            let item = jd::checksum_item(file).unwrap_or_else(|| file.clone());
            t!("jd.a_checksum", file = file, item = item)
        }
        End::MissingDlc(id) => {
            let name = crate::content::ac_content::dlc_name(id).unwrap_or("DLC");
            t!("jd.a_dlc", name = name, id = id)
        }
        End::SteamAuth(d) => t!("jd.a_steam", detail = d),
        End::Kicked(r) => t!("jd.a_kicked", reason = r),
        End::Banned(r) => t!("jd.a_banned", reason = r),
        End::SpawnTimeout => t!("jd.a_spawn").into(),
        End::PingTimeout => t!("jd.a_ping").into(),
        End::InvalidPosition => t!("jd.a_position").into(),
        End::Rejected => t!("jd.a_rejected").into(),
        End::Open | End::CleanExit | End::ServerStopped => return None,
    })
}

/// Baan en auto's van deze sessie die geen basisspel zijn (DLC of mod), met "(AI)" voor auto's die alleen AI rijdt.
fn not_for_everyone(f: &ServerFiles, ac: &AcContent) -> Vec<String> {
    needs(f, ac)
        .into_iter()
        .filter(|n| n.source != t!("car.source_base_game"))
        .map(|n| format!("{} ({}{})", n.name, n.source, if n.ai_only { ", AI" } else { "" }))
        .collect()
}

struct Need {
    name: String,
    id: String,
    source: String,
    ai_only: bool,
    track: bool,
}

/// Alles wat een speler voor deze server nodig heeft: de baan en elke auto in de entry list, ook die van AI.
fn needs(f: &ServerFiles, ac: &AcContent) -> Vec<Need> {
    use crate::content::ac_content::{car_source, track_source};
    use crate::server::AiMode;
    let track = crate::server::track_folder_name(&f.settings.track).to_string();
    let mut out = vec![Need {
        name: ac.card(&track, &f.settings.config_track).map(|c| c.title.clone()).unwrap_or_else(|| track.clone()),
        source: track_source(&ac.track_dir(&track), &track),
        id: track,
        ai_only: false,
        track: true,
    }];
    for model in f.car_models() {
        let ai_only = f.entries.iter().filter(|e| e.model == model).all(|e| e.ai != AiMode::None);
        out.push(Need {
            name: ac.car_card(&model).map(|c| c.name.clone()).unwrap_or_else(|| model.clone()),
            source: car_source(&ac.car_dir(&model), &model),
            id: model,
            ai_only,
            track: false,
        });
    }
    out
}

/// Tekst om in Discord te plakken: wat een speler moet hebben om te kunnen joinen.
fn player_needs_text(f: &ServerFiles, ac: &AcContent) -> String {
    let mut s = t!("jd.needs_head", server = f.settings.name).to_string();
    s += "\n";
    for n in needs(f, ac) {
        let kind = if n.track { t!("jd.needs_track") } else { t!("jd.needs_car") };
        let ai = if n.ai_only { format!(" · {}", t!("jd.needs_ai")) } else { String::new() };
        s += &format!("- {kind}: {} ({}) · {}{ai}\n", n.name, n.id, n.source);
    }
    // Een te oude CSP geeft bij joinen geen duidelijke foutmelding; zeg het daarom vooraf.
    if let (Some(min), _) = crate::app::helpers::split_csp(&f.settings.track) {
        s += &format!("- {}\n", t!("jd.needs_csp", min = min));
    }
    s += t!("jd.needs_foot");
    s
}
