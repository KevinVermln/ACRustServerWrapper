//! Middenpaneel met de tabbladen van de geselecteerde server, plus het bevestigvenster.

use crate::app::{Action, CarPickTarget, PickTarget, ServerSlot, Tab, WrapperApp};
use crate::app::ui::ai_tab::ai_tab;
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
                    ui.label(RichText::new("🏁").size(40.0));
                    ui.heading("Assetto Corsa Server Wrapper");
                    ui.label(theme::muted("Maak links een nieuwe server aan of voeg een bestaande servermap toe."));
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
            let rb_label = if rb_on { "🏁 Rubberband AI ●" } else { "🏁 Rubberband AI" };
            theme::tabs(
                ui,
                &mut self.tab,
                &[
                    (Tab::Server, "Server".to_string()),
                    (Tab::EntryList, "Entry list".to_string()),
                    (Tab::Ai, "AI-verkeer".to_string()),
                    (Tab::Plugins, "Plugins".to_string()),
                    (Tab::Rubberband, rb_label.to_string()),
                    (Tab::Advanced, "Geavanceerd".to_string()),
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
            let changed = match tab {
                Tab::Plugins => {
                    let r = crate::server::plugins::plugins_tab(ui, slot.files.as_mut().unwrap(), &template);
                    if r.open_tab == Some(crate::server::plugins::RUBBERBAND) {
                        switch_tab = Some(Tab::Rubberband);
                    }
                    if r.message.is_some() {
                        plugin_msg = r.message;
                    }
                    r.changed
                }
                Tab::Rubberband => {
                    let r = crate::ai::rubberband::rubberband_tab(ui, slot.files.as_mut().unwrap(), ac, &template, ai_character);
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
                    },
                ),
                Tab::EntryList => entry_tab(
                    ui,
                    slot.files.as_mut().unwrap(),
                    bulk,
                    entry_tiles,
                    EntryCtx { ac, thumbs, server_idx: i, pick: &mut car_pick, sel: slot_sel },
                ),
                Tab::Ai => ai_tab(ui, slot.files.as_mut().unwrap()),
                Tab::Advanced => crate::server::advanced::advanced_tab(ui, slot.files.as_mut().unwrap(), advanced),
                Tab::Log => {
                    log_tab(ui, &slot.log);
                    false
                }
            };
            if changed {
                slot.dirty = true;
            }
        });
        if let Some(msg) = action_msg {
            self.ok(msg);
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
        egui::Window::new("Server uit lijst halen?").collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(format!("'{}' verdwijnt uit de wrapper.", self.servers[i].name));
            ui.label("De bestanden in de servermap blijven staan.");
            ui.horizontal(|ui| {
                if ui.button("Uit lijst halen").clicked() {
                    remove = true;
                }
                if ui.button("Annuleren").clicked() {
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
        ui.heading(&slot.name);
        if let Some(proc) = &slot.process {
            let secs = proc.started.elapsed().as_secs();
            theme::badge(ui, &format!("● Online · {}m {}s", secs / 60, secs % 60), p.success);
        } else {
            theme::badge(ui, "Gestopt", p.muted_fg);
        }
        if slot.dirty {
            theme::badge(ui, "Niet opgeslagen", p.warning);
        }
    });
    ui.horizontal(|ui| {
        ui.label(theme::muted("Naam in lijst").size(12.0));
        ui.add(egui::TextEdit::singleline(&mut slot.name).desired_width(180.0));
        ui.label(theme::muted(slot.folder.display().to_string()).size(12.0));
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        let running = slot.process.is_some();
        if running {
            if ui.add(theme::destructive_button("⏹  Stop server")).clicked() {
                *action = Some((i, Action::Stop));
            }
        } else if ui
            .add_enabled(slot.files.is_some(), theme::primary_button("▶  Start server"))
            .clicked()
        {
            *action = Some((i, Action::Start));
        }
        let save_label = if slot.dirty { "💾 Opslaan *" } else { "💾 Opslaan" };
        if ui.add_enabled(slot.files.is_some(), egui::Button::new(save_label)).on_hover_text("Schrijft cfg/ en kopieert ontbrekende content").clicked() {
            *action = Some((i, Action::Save));
        }
        if ui.button("↻ Herladen").on_hover_text("Lees cfg/ opnieuw in (wijzigingen gaan verloren)").clicked() {
            *action = Some((i, Action::Reload));
        }
        if ui.add_enabled(slot.files.is_some(), egui::Button::new("📦 Content synchroniseren")).on_hover_text("Kopieert track- en autodata uit je AC-installatie").clicked() {
            *action = Some((i, Action::Sync));
        }
        if ui.add_enabled(!running, egui::Button::new("⬇ Exe installeren/updaten")).on_hover_text("Kopieert AssettoServer.exe, dll's en plugins uit de bronmap").clicked() {
            *action = Some((i, Action::InstallBinaries));
        }
        if ui.button("📁 Map openen").clicked() {
            *action = Some((i, Action::OpenFolder));
        }
        if ui.add_enabled(!running, egui::Button::new("🗑 Uit lijst")).clicked() {
            *action = Some((i, Action::Remove));
        }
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
                    ui.label(RichText::new("Deellink").font(theme::semibold(13.0)));
                    match &slot.invite {
                        Some(link) => {
                            ui.hyperlink_to(RichText::new(link).monospace(), link);
                            if ui.add(theme::outline_button("📋 Kopieer")).clicked() {
                                ui.output_mut(|o| o.copied_text = link.clone());
                                *action_msg = Some("Deellink gekopieerd".to_string());
                            }
                            if slot.files.as_ref().map(|f| !f.settings.password.is_empty()).unwrap_or(false) {
                                ui.label(theme::muted("server heeft een wachtwoord; deel dat apart").size(12.0));
                            }
                        }
                        None => {
                            ui.label(theme::muted("verschijnt zodra de server online is…"));
                        }
                    }
                });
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
                    Level::Error => ("✖", p.destructive),
                    Level::Warning => ("⚠", p.warning),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(icon).color(color));
                    ui.label(RichText::new(&is.msg).color(p.foreground));
                    if let Some(fix) = is.fix {
                        let b = ui.add(theme::outline_button(fix.label()).small());
                        if crate::app::demo::active() {
                            crate::app::demo::mark_resp(&format!("fix:{}", fix.label()), &b);
                        }
                        if b.clicked() {
                            *action = Some((i, Action::Fix(fix)));
                        }
                    }
                });
            }
        });
}
