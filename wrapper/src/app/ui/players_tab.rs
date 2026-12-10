//! Tab Spelers: wie er online is, met kick, ban en chat via RCON, en de banlijst.

use crate::content::ac_content::AcContent;
use crate::server::join_doctor::End;
use crate::server::rcon::{self, Last};
use crate::server::{yaml_edit, ServerFiles};
use crate::theme;
use eframe::egui::{self, RichText};

/// Invoer en bevestigingen per server, bewaard in egui-tijdelijke data.
#[derive(Clone, Default)]
struct UiState {
    reason: String,
    chat: String,
    /// Slot waarvoor "Ban" één keer geklikt is.
    confirm_ban: Option<u8>,
    msg: Option<(String, bool)>,
}

/// RconPort uit extra_cfg.yml (0 of leeg = uit).
pub(crate) fn rcon_port(f: &ServerFiles) -> u16 {
    yaml_edit::get(&f.extra_text, &["RconPort"]).and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

/// Vrije poort voor RCON: de TCP-poort + 200, tenzij die al door de server gebruikt wordt.
fn suggest_rcon_port(f: &ServerFiles) -> u16 {
    let s = &f.settings;
    let used = [s.tcp_port, s.udp_port, s.http_port];
    (s.tcp_port.saturating_add(200)..u16::MAX).find(|p| !used.contains(p)).unwrap_or(9800)
}

/// Geeft `true` terug als de serverconfig is aangepast.
pub(crate) fn players_tab(ui: &mut egui::Ui, f: &mut ServerFiles, ac: &AcContent, running: bool) -> bool {
    let p = theme::palette();
    let mut changed = false;
    let sid = egui::Id::new(("players_tab", f.folder.clone()));
    let mut st: UiState = ui.ctx().data(|d| d.get_temp(sid)).unwrap_or_default();
    let rcon_state: rcon::Shared = ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<rcon::Shared>(sid.with("rcon")).clone());
    let port = rcon_port(f);
    let password = f.settings.admin_password.clone();
    let ready = running && port != 0 && !password.trim().is_empty();
    let view = super::log_tab::server_log_view(ui, &f.folder);

    // ---- Afstandsbediening
    theme::card(ui, t!("pl.rcon_title"), |ui| {
        if password.trim().is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(p.warning, t!("pl.no_password"));
                if ui.add(theme::outline_button(t!("pl.make_password")).small()).clicked() {
                    f.settings.admin_password = crate::server::random_password();
                    changed = true;
                }
            });
        }
        if port == 0 {
            ui.label(t!("pl.rcon_off"));
            if ui.add(theme::primary_button(t!("pl.rcon_enable"))).on_hover_text(t!("pl.rcon_enable_hover")).clicked() {
                let new_port = suggest_rcon_port(f);
                f.extra_text = yaml_edit::set(&f.extra_text, &["RconPort"], &new_port.to_string());
                changed = true;
            }
        } else {
            ui.horizontal_wrapped(|ui| {
                theme::badge(ui, &t!("pl.rcon_on", port = port), if ready { p.success } else { p.muted_fg });
                if !running {
                    ui.label(theme::muted(t!("pl.not_running")).size(12.0));
                }
            });
            ui.label(theme::muted(t!("pl.rcon_note")).size(12.0));
        }
        match &*rcon_state.lock().unwrap_or_else(|e| e.into_inner()) {
            Last::None => {}
            Last::Busy(label) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(label);
                });
            }
            Last::Ok(label, answer) => {
                ui.colored_label(p.success, format!("{label}: {}", answer.trim()));
            }
            Last::Err(label, e) => {
                ui.colored_label(p.destructive, format!("{label}: {e}"));
            }
        }
    });

    let send = |cmd: String, label: String, ui: &egui::Ui| {
        let ctx = ui.ctx().clone();
        rcon::start(&rcon_state, port, password.clone(), cmd, label, move || ctx.request_repaint());
    };

    // ---- Online
    ui.add_space(10.0);
    let online: Vec<_> = view.attempts.iter().filter(|a| running && a.end == End::Open && a.connected_at.is_some()).collect();
    theme::card(ui, &t!("pl.online_title", n = online.len()), |ui| {
        if !running {
            ui.label(theme::muted(t!("pl.not_running")));
            return;
        }
        if online.is_empty() {
            ui.label(theme::muted(t!("pl.nobody")));
            return;
        }
        ui.horizontal(|ui| {
            ui.label(t!("pl.reason"));
            ui.add(egui::TextEdit::singleline(&mut st.reason).desired_width(320.0).hint_text(t!("pl.reason_hint")));
        });
        ui.add_space(4.0);
        egui::Grid::new(("pl_grid", f.folder.clone())).num_columns(6).spacing([12.0, 6.0]).striped(true).show(ui, |ui| {
            for h in [t!("pl.col_slot"), t!("pl.col_name"), t!("pl.col_car"), t!("pl.col_time"), "CSP", ""] {
                ui.label(theme::muted(h).size(12.0));
            }
            ui.end_row();
            for a in &online {
                let slot_txt = a.slot.map(|s| s.to_string()).unwrap_or_else(|| "?".into());
                ui.label(RichText::new(slot_txt).monospace());
                ui.label(RichText::new(&a.name).strong());
                let car = ac.car_card(&a.car).map(|c| c.name.clone()).unwrap_or_else(|| a.car.clone());
                ui.label(car);
                let mins = a.secs() / 60;
                ui.label(if a.in_game { t!("pl.driving_for", m = mins) } else { t!("pl.online_for", m = mins) });
                ui.label(a.csp.clone().unwrap_or_default());
                ui.horizontal(|ui| {
                    let Some(slot) = a.slot else {
                        ui.label(theme::muted(t!("pl.no_slot")).size(12.0));
                        return;
                    };
                    if ui.add_enabled(ready, theme::outline_button(t!("pl.kick")).small()).on_disabled_hover_text(t!("pl.need_rcon")).clicked() {
                        send(rcon::kick(slot, &st.reason), t!("pl.kicking", name = a.name), ui);
                    }
                    if st.confirm_ban == Some(slot) {
                        if ui.add(theme::destructive_button(t!("pl.ban_confirm", name = a.name)).small()).clicked() {
                            send(rcon::ban(slot, &st.reason), t!("pl.banning", name = a.name), ui);
                            st.confirm_ban = None;
                        }
                        if ui.small_button(t!("common.cancel")).clicked() {
                            st.confirm_ban = None;
                        }
                    } else if ui.add_enabled(ready, theme::outline_button(t!("pl.ban")).small()).on_disabled_hover_text(t!("pl.need_rcon")).clicked() {
                        st.confirm_ban = Some(slot);
                    }
                    if let Some(id) = &a.steam_id {
                        ui.hyperlink_to("Steam", format!("https://steamcommunity.com/profiles/{id}"));
                    }
                });
                ui.end_row();
            }
        });
    });

    // ---- Chat
    ui.add_space(10.0);
    theme::card(ui, t!("pl.chat_title"), |ui| {
        egui::ScrollArea::vertical()
            .id_source(("pl_chat", f.folder.clone()))
            .max_height(220.0)
            .stick_to_bottom(true)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if view.chat.is_empty() {
                    ui.label(theme::muted(t!("pl.chat_empty")));
                }
                for c in view.chat.iter().rev().take(150).rev() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(theme::muted(&c.time).size(12.0));
                        let name = RichText::new(format!("{}:", c.name)).strong();
                        ui.label(if c.name == "Server" { name.color(p.primary) } else { name });
                        ui.label(&c.text);
                    });
                }
            });
        ui.horizontal(|ui| {
            let resp = ui.add_enabled(
                ready,
                egui::TextEdit::singleline(&mut st.chat).desired_width(420.0).hint_text(t!("pl.chat_hint")),
            );
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clicked = ui.add_enabled(ready && !st.chat.trim().is_empty(), theme::primary_button(t!("pl.send"))).clicked();
            if (enter || clicked) && !st.chat.trim().is_empty() {
                send(rcon::say(&st.chat), t!("pl.sent").to_string(), ui);
                st.chat.clear();
                resp.request_focus();
            }
        });
        if !ready {
            ui.label(theme::muted(t!("pl.need_rcon")).size(12.0));
        }
    });

    // ---- Banlijst
    ui.add_space(10.0);
    let banned = rcon::banned_ids(&f.folder);
    theme::card(ui, &t!("pl.banned_title", n = banned.len()), |ui| {
        if banned.is_empty() {
            ui.label(theme::muted(t!("pl.banned_empty")));
        }
        for id in &banned {
            ui.horizontal(|ui| {
                ui.label(RichText::new(id).monospace());
                let name = view.attempts.iter().rev().find(|a| a.steam_id.as_deref() == Some(id.as_str())).map(|a| a.name.clone());
                if let Some(n) = name {
                    ui.label(RichText::new(n).strong());
                }
                ui.hyperlink_to("Steam", format!("https://steamcommunity.com/profiles/{id}"));
                if ui.add(theme::outline_button(t!("pl.unban")).small()).clicked() {
                    st.msg = Some(match rcon::unban(&f.folder, id) {
                        Ok(()) => (t!("pl.unbanned", id = id), true),
                        Err(e) => (t!("pl.unban_failed", err = e), false),
                    });
                }
            });
        }
        ui.label(theme::muted(t!("pl.banned_note")).size(12.0));
        if let Some((m, ok)) = &st.msg {
            ui.colored_label(if *ok { p.success } else { p.destructive }, m);
        }
    });

    ui.ctx().data_mut(|d| d.insert_temp(sid, st));
    changed
}
