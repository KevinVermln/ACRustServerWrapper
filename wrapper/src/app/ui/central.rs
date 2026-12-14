//! Middenpaneel met de tabbladen van de geselecteerde server, plus het bevestigvenster.

use crate::app::{Action, CarPickTarget, PickTarget, ServerSlot, Tab, WrapperApp};
use crate::app::ui::entry_tab::{entry_tab, EntryCtx};
use crate::app::ui::log_tab::log_tab;
use crate::app::ui::server_tab::{server_tab, ServerTabCtx};
use crate::app::validate::{Issue, Level};
use crate::theme;
use eframe::egui::{self, Color32, RichText};
use std::path::PathBuf;

impl WrapperApp {
    pub(crate) fn central(&mut self, ctx: &egui::Context) {
        let mut action: Option<(usize, Action)> = None;
        let mut action_msg: Option<String> = None;
        let mut open_picker = false;
        let mut car_pick: Option<CarPickTarget> = None;
        let mut switch_tab: Option<Tab> = None;
        let mut plugin_msg: Option<(String, bool)> = None;
        let mut save_wrapper_settings = false;
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(egui::Margin::symmetric(24.0, 18.0)))
            .show(ctx, |ui| {
            let Some(i) = self.selected.filter(|&i| i < self.servers.len()) else {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("\u{EB15}").size(40.0));
                    ui.heading("Assetto Corsa Server Wrapper");
                    ui.label(theme::muted(t!("central.empty_hint")));
                });
                return;
            };
            let issues = self.issues(i);

            server_header(ui, &mut self.servers[i], i, &mut action, &mut action_msg);
            issues_panel(ui, &issues, i, &mut action);

            if let Some(err) = &self.servers[i].load_error {
                ui.add_space(8.0);
                ui.colored_label(Color32::from_rgb(230, 90, 90), err);
                return;
            }

            ui.add_space(10.0);
            let rb_on = self.servers[i]
                .files
                .as_ref()
                .map(|f| crate::server::plugins::is_enabled(f, crate::server::plugins::RUBBERBAND))
                .unwrap_or(false);
            let ai_label = if rb_on { format!("{} \u{EB15}", t!("central.tab.ai")) } else { t!("central.tab.ai").to_string() };
            theme::nav_tabs(
                ui,
                &mut self.tab,
                &[
                    (Tab::Server, "Server".to_string()),
                    (Tab::EntryList, "Entry list".to_string()),
                    (Tab::Ai, ai_label),
                    (Tab::Plugins, "Plugins".to_string()),
                    (Tab::Advanced, t!("central.tab.advanced").to_string()),
                    (Tab::Players, t!("central.tab.players").to_string()),
                    (Tab::Log, "Console".to_string()),
                ],
            );
            ui.add_space(8.0);

            let tab = self.tab;
            let ac = &mut self.ac;
            let bulk = &mut self.bulk;
            let thumbs = &mut self.thumbs;
            let advanced = &mut self.advanced;
            let entry_tiles = &mut self.entry_tiles;
            let slot_sel = &mut self.slot_sel;
            let template = PathBuf::from(&self.settings.template_folder);
            let share_cfg = self.settings.share.clone();
            let ai_character = &mut self.settings.ai_character;
            let server_sub = &mut self.server_sub;
            let slot = &mut self.servers[i];
            // Formulieren niet breder dan 1200: op brede schermen blijven velden en schuiven bij hun label.
            // Eigen kolom: set_max_width werkt niet als de waarschuwingen erboven al de volle breedte innamen.
            let w = if matches!(tab, Tab::Server | Tab::Ai | Tab::Plugins | Tab::Players) { ui.available_width().min(1200.0) } else { ui.available_width() };
            let changed = ui.allocate_ui_with_layout(egui::vec2(w, ui.available_height()), egui::Layout::top_down(egui::Align::Min), |ui| match tab {
                Tab::Plugins => {
                    let r = crate::server::plugins::plugins_tab(ui, slot.files.as_mut().unwrap(), &template);
                    if r.open_tab == Some(crate::server::plugins::RUBBERBAND) {
                        super::ai_tab::show_rubberband_advanced(ui.ctx());
                        switch_tab = Some(Tab::Ai);
                    }
                    if r.message.is_some() {
                        plugin_msg = r.message;
                    }
                    r.changed
                }
                Tab::Ai => {
                    let r = super::ai_tab::ai_main(ui, slot.files.as_mut().unwrap(), ac, &template, ai_character);
                    if r.message.is_some() {
                        plugin_msg = r.message;
                    }
                    save_wrapper_settings |= r.character_changed;
                    r.changed
                }
                Tab::Server => server_tab(
                    ui,
                    slot.files.as_mut().unwrap(),
                    ServerTabCtx {
                        params_form: &mut slot.params_form,
                        ac,
                        thumbs,
                        open_picker: &mut open_picker,
                        sub: server_sub,
                        share: &mut slot.share,
                        share_cfg: &share_cfg,
                        server_name: &slot.name,
                        goto: &mut switch_tab,
                    },
                ),
                Tab::EntryList => entry_tab(
                    ui,
                    slot.files.as_mut().unwrap(),
                    bulk,
                    entry_tiles,
                    EntryCtx { ac, thumbs, server_idx: i, pick: &mut car_pick, sel: slot_sel },
                ),
                Tab::Advanced => crate::server::advanced::advanced_tab(ui, slot.files.as_mut().unwrap(), advanced),
                Tab::Players => {
                    let running = slot.process.is_some();
                    crate::app::ui::players_tab::players_tab(ui, slot.files.as_mut().unwrap(), ac, running)
                }
                Tab::Log => {
                    log_tab(ui, &slot.log, slot.files.as_ref().unwrap(), ac);
                    false
                }
            }).inner;
            if changed {
                slot.dirty = true;
            }
        });
        if let Some(msg) = action_msg {
            self.ok(msg);
        }
        let share_port_req = ctx.data_mut(|d| d.remove_temp::<u16>(super::server_tab::share_port_request_id()));
        if let Some(port) = share_port_req {
            self.settings.share.port = port;
            save_wrapper_settings = true;
        }
        if save_wrapper_settings {
            self.save_settings();
        }
        if let Some(t) = switch_tab {
            self.tab = t;
        }
        match plugin_msg {
            Some((m, true)) => self.ok(m),
            Some((m, false)) => self.err(m),
            None => {}
        }
        if open_picker {
            if let Some(i) = self.selected {
                self.picker = Some(PickTarget::Server(i));
            }
        }
        if car_pick.is_some() {
            self.car_picker = car_pick;
        }
        if let Some((i, a)) = action {
            self.run_action(i, a);
        }
    }

    pub(crate) fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(i) = self.confirm_remove else { return };
        if i >= self.servers.len() {
            self.confirm_remove = None;
            return;
        }
        let mut close = false;
        let mut remove = false;
        egui::Window::new(t!("central.remove.title")).id(egui::Id::new("confirm_remove")).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(t!("central.remove.body", name = self.servers[i].name));
            ui.label(t!("central.remove.files_stay"));
            ui.horizontal(|ui| {
                if ui.button(t!("central.remove.confirm")).clicked() {
                    remove = true;
                }
                if ui.button(t!("common.cancel")).clicked() {
                    close = true;
                }
            });
        });
        if remove {
            self.servers.remove(i);
            self.selected = if self.servers.is_empty() { None } else { Some(i.min(self.servers.len() - 1)) };
            self.save_settings();
            close = true;
        }
        if close {
            self.confirm_remove = None;
        }
    }
}

/// Kop van de geselecteerde server: naam, status, actieknoppen en de deellink.
fn server_header(
    ui: &mut egui::Ui,
    slot: &mut ServerSlot,
    i: usize,
    action: &mut Option<(usize, Action)>,
    action_msg: &mut Option<String>,
) {
    let p = theme::palette();
    ui.horizontal(|ui| {
        ui.heading(slot.name.to_uppercase());
        if let Some(proc) = &slot.process {
            let secs = proc.started.elapsed().as_secs();
            theme::badge(ui, &t!("central.online", min = secs / 60, sec = secs % 60), p.success);
        } else {
            theme::badge(ui, t!("central.stopped"), p.muted_fg);
        }
        if let Some(f) = &slot.files {
            if f.ai.enable_ai {
                theme::badge(ui, t!("central.ai_on"), p.success);
            } else {
                theme::badge(ui, t!("central.ai_off"), p.muted_fg);
            }
        }
        if slot.dirty {
            theme::badge(ui, t!("central.unsaved"), p.warning);
        }
    });
    ui.horizontal(|ui| {
        ui.label(theme::muted(t!("central.list_name")).size(12.0));
        ui.add(egui::TextEdit::singleline(&mut slot.name).desired_width(180.0));
        ui.label(theme::muted(slot.folder.display().to_string()).size(12.0));
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        let running = slot.process.is_some();
        if running {
            if ui.add(theme::destructive_button(t!("central.stop"))).clicked() {
                *action = Some((i, Action::Stop));
            }
        } else if ui
            .add_enabled(slot.files.is_some(), theme::primary_button(t!("central.start")))
            .clicked()
        {
            *action = Some((i, Action::Start));
        }
        let save_label = if slot.dirty { t!("central.save_dirty") } else { t!("central.save") };
        if ui.add_enabled(slot.files.is_some(), egui::Button::new(save_label)).on_hover_text(t!("central.save_hover")).clicked() {
            *action = Some((i, Action::Save));
        }
        let more = format!("{} {}", theme::ph::DOTS_THREE, t!("central.more"));
        ui.menu_button(more, |ui| {
            if ui.button(t!("central.reload")).on_hover_text(t!("central.reload_hover")).clicked() {
                *action = Some((i, Action::Reload));
                ui.close_menu();
            }
            if ui.add_enabled(slot.files.is_some(), egui::Button::new(t!("central.sync"))).on_hover_text(t!("central.sync_hover")).clicked() {
                *action = Some((i, Action::Sync));
                ui.close_menu();
            }
            if ui.add_enabled(!running, egui::Button::new(t!("central.install_exe"))).on_hover_text(t!("central.install_exe_hover")).clicked() {
                *action = Some((i, Action::InstallBinaries));
                ui.close_menu();
            }
            if ui.button(t!("central.open_folder")).clicked() {
                *action = Some((i, Action::OpenFolder));
                ui.close_menu();
            }
            if ui.add_enabled(slot.files.is_some(), egui::Button::new(t!("central.duplicate_btn"))).on_hover_text(t!("central.duplicate_hover")).clicked() {
                *action = Some((i, Action::Duplicate));
                ui.close_menu();
            }
            if ui.add_enabled(!running, egui::Button::new(t!("central.remove_btn"))).clicked() {
                *action = Some((i, Action::Remove));
                ui.close_menu();
            }
        });
    });
    if slot.process.is_some() {
        ui.add_space(6.0);
        egui::Frame::none()
            .fill(p.muted)
            .rounding(theme::RADIUS)
            .inner_margin(egui::Margin::symmetric(12.0, 8.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t!("central.invite")).font(theme::semibold(13.0)));
                    match &slot.invite {
                        Some(link) => {
                            ui.hyperlink_to(RichText::new(link).monospace(), link);
                            if ui.add(theme::outline_button(t!("central.copy"))).clicked() {
                                ui.output_mut(|o| o.copied_text = link.clone());
                                *action_msg = Some(t!("central.invite_copied").to_string());
                            }
                            if slot.files.as_ref().map(|f| !f.settings.password.is_empty()).unwrap_or(false) {
                                ui.label(theme::muted(t!("central.invite_password")).size(12.0));
                            }
                        }
                        None => {
                            ui.label(theme::muted(t!("central.invite_pending")));
                        }
                    }
                });
                if slot.invite.is_some() {
                    ui.label(theme::muted(t!("central.invite_loopback")).size(12.0));
                }
            });
    }
}

/// Meldingen van de validatie, met een knop per snelle oplossing.
fn issues_panel(ui: &mut egui::Ui, issues: &[Issue], i: usize, action: &mut Option<(usize, Action)>) {
    if issues.is_empty() {
        return;
    }
        ui.add_space(8.0);
        let p = theme::palette();
        let has_error = issues.iter().any(|x| x.level == Level::Error);
        let edge = if has_error { p.destructive } else { p.warning };
        egui::Frame::none()
            .fill(edge.gamma_multiply(0.08))
            .stroke(egui::Stroke::new(1.0_f32, edge.gamma_multiply(0.5)))
            .rounding(theme::RADIUS)
            .inner_margin(egui::Margin::symmetric(12.0, 8.0))
            .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for is in issues {
                let (icon, color) = match is.level {
                    Level::Error => ("\u{EDDB}", p.destructive),
                    Level::Warning => ("\u{EDBF}", p.warning),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(icon).color(color));
                    ui.label(RichText::new(&is.msg).color(p.foreground));
                    if let Some(fix) = is.fix {
                        let b = ui.add(theme::outline_button(fix.label()).small());
                        if crate::app::demo::active() {
                            crate::app::demo::mark_resp(&format!("fix:{}", fix.id()), &b);
                        }
                        if b.clicked() {
                            *action = Some((i, Action::Fix(fix)));
                        }
                    }
                });
            }
        });
}

impl WrapperApp {
    pub(crate) fn duplicate_window(&mut self, ctx: &egui::Context) {
        let Some(form) = self.duplicate.as_mut() else { return };
        if form.source >= self.servers.len() {
            self.duplicate = None;
            return;
        }
        let src = &self.servers[form.source];
        let (src_name, dirty, ac_ok) = (src.name.clone(), src.dirty, self.ac.is_valid());
        let mut go = false;
        let mut close = false;
        egui::Window::new(t!("dup.title")).id(egui::Id::new("duplicate_server")).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(t!("dup.intro", name = src_name));
            ui.add_space(6.0);
            egui::Grid::new("dup_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(t!("dup.name"));
                ui.add(egui::TextEdit::singleline(&mut form.name).desired_width(300.0));
                ui.end_row();
                ui.label(t!("dup.parent"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut form.parent).desired_width(300.0));
                    if ui.small_button("\u{EB21}").clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_directory(&form.parent).pick_folder() {
                            form.parent = p.to_string_lossy().to_string();
                        }
                    }
                });
                ui.end_row();
            });
            ui.label(theme::muted(t!("dup.target", dir = std::path::Path::new(&form.parent).join(crate::server::provision::folder_name_for(&form.name)).display())).size(12.0));
            ui.add_space(4.0);
            ui.label(theme::muted(if ac_ok { t!("dup.what_sync") } else { t!("dup.what_copy") }).size(12.0));
            if dirty {
                ui.colored_label(theme::palette().warning, t!("dup.unsaved"));
            }
            if let Some(e) = &form.error {
                ui.colored_label(theme::palette().destructive, e);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add(theme::primary_button(t!("dup.go"))).clicked() {
                    go = true;
                }
                if ui.button(t!("common.cancel")).clicked() {
                    close = true;
                }
            });
        });
        if go {
            match self.duplicate_server() {
                Ok(()) => close = true,
                Err(e) => {
                    if let Some(f) = self.duplicate.as_mut() {
                        f.error = Some(e);
                    }
                }
            }
        }
        if close {
            self.duplicate = None;
        }
    }
}
