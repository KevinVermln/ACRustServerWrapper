//! Balk bovenin als er een nieuwere wrapper is: bijwerken in de huidige map en herstarten.

use crate::app::WrapperApp;
use crate::theme;
use crate::updater::{self, State};
use eframe::egui;

impl WrapperApp {
    /// Reden waarom bijwerken of herstarten nu niet kan (servers draaien, niet opgeslagen wijzigingen).
    fn update_blocker(&self) -> Option<String> {
        if self.servers.iter().any(|s| s.process.is_some()) {
            Some(t!("upd.stop_servers").to_string())
        } else if self.servers.iter().any(|s| s.dirty) {
            Some(t!("upd.save_first").to_string())
        } else {
            None
        }
    }

    pub(crate) fn update_banner(&mut self, ctx: &egui::Context) {
        let p = theme::palette();
        let blocker = self.update_blocker();
        let mut install: Option<updater::Release> = None;
        let mut restart = false;
        let mut skip: Option<String> = None;
        {
            let st = updater::lock(&self.updater);
            let show = match &*st {
                State::Available(r) => !self.update_dismissed && r.version != self.settings.skipped_version,
                State::Installing(..) | State::Installed(..) | State::InstallFailed(..) => true,
                _ => false,
            };
            if !show {
                return;
            }
            egui::TopBottomPanel::top("update_banner")
                .frame(
                    egui::Frame::none()
                        .fill(p.card)
                        .inner_margin(egui::Margin::symmetric(14.0, 8.0))
                        .stroke(egui::Stroke::new(1.0_f32, p.primary)),
                )
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| match &*st {
                        State::Available(r) => {
                            ui.label(
                                egui::RichText::new(t!("upd.available", new = r.version, cur = updater::current()))
                                    .font(theme::semibold(14.0)),
                            );
                            let btn = ui.add_enabled(blocker.is_none(), theme::primary_button(t!("upd.install")));
                            let btn = match &blocker {
                                Some(b) => btn.on_disabled_hover_text(b),
                                None => btn.on_hover_text(t!("upd.install_hover")),
                            };
                            if btn.clicked() {
                                install = Some(r.clone());
                            }
                            if !r.page.is_empty() {
                                ui.hyperlink_to(t!("upd.whats_new"), &r.page);
                            }
                            if ui.small_button(t!("upd.skip")).on_hover_text(t!("upd.skip_hover")).clicked() {
                                skip = Some(r.version.clone());
                            }
                            if ui.small_button(t!("upd.later")).clicked() {
                                self.update_dismissed = true;
                            }
                        }
                        State::Installing(r, prog) => {
                            ui.label(t!("upd.installing", new = r.version));
                            ui.add(egui::ProgressBar::new(prog.fraction()).desired_width(260.0).show_percentage());
                            ctx.request_repaint_after(std::time::Duration::from_millis(100));
                        }
                        State::Installed(r, skipped) => {
                            ui.colored_label(p.success, t!("upd.installed", new = r.version));
                            if !skipped.is_empty() {
                                ui.colored_label(p.warning, t!("upd.skipped_files", files = skipped.join(", ")));
                            }
                            let btn = ui.add_enabled(blocker.is_none(), theme::primary_button(t!("upd.restart")));
                            let btn = match &blocker {
                                Some(b) => btn.on_disabled_hover_text(b),
                                None => btn,
                            };
                            if btn.clicked() {
                                restart = true;
                            }
                        }
                        State::InstallFailed(r, e) => {
                            ui.colored_label(p.destructive, t!("upd.failed", new = r.version, err = e));
                            if ui.add_enabled(blocker.is_none(), theme::outline_button(t!("upd.retry"))).clicked() {
                                install = Some(r.clone());
                            }
                            if !r.page.is_empty() {
                                ui.hyperlink_to(t!("upd.manual"), &r.page);
                            }
                        }
                        _ => {}
                    });
                });
        }
        if let Some(v) = skip {
            self.settings.skipped_version = v;
            self.save_settings();
        }
        if let Some(r) = install {
            match std::env::current_exe() {
                Ok(exe) => {
                    let c = ctx.clone();
                    updater::start_install(&self.updater, r, exe, move || c.request_repaint());
                }
                Err(e) => self.err(e.to_string()),
            }
        }
        if restart {
            let res = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| updater::restart(&exe));
            match res {
                Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Err(e) => self.err(t!("upd.restart_failed", err = e).to_string()),
            }
        }
    }

    /// Regel in Instellingen: automatisch checken, nu checken en de uitkomst.
    pub(crate) fn update_settings_row(&mut self, ui: &mut egui::Ui) -> bool {
        let p = theme::palette();
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            changed |= ui.checkbox(&mut self.settings.check_updates, t!("upd.auto_check")).changed();
            let busy = matches!(*updater::lock(&self.updater), State::Checking | State::Installing(..));
            if ui.add_enabled(!busy, egui::Button::new(t!("upd.check_now"))).clicked() {
                self.update_dismissed = false;
                self.settings.skipped_version.clear();
                changed = true;
                let c = ui.ctx().clone();
                updater::start_check(&self.updater, move || c.request_repaint());
            }
            match &*updater::lock(&self.updater) {
                State::Checking => {
                    ui.spinner();
                }
                State::UpToDate => {
                    ui.colored_label(p.success, t!("upd.up_to_date", cur = updater::current()));
                }
                State::Available(r) => {
                    ui.colored_label(p.primary, t!("upd.available_short", new = r.version));
                }
                State::CheckFailed(e) => {
                    ui.colored_label(p.warning, e);
                }
                _ => {
                    ui.label(theme::muted(t!("upd.version", cur = updater::current())));
                }
            }
        });
        changed
    }
}
