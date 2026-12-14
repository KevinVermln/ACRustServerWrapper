//! Serverlijst links en de statusbalk.

use crate::app::{Action, WrapperApp};
use crate::theme;
use eframe::egui::{self, Color32, RichText};

impl WrapperApp {
    pub(crate) fn left_panel(&mut self, ctx: &egui::Context) {
        let p = theme::palette();
        egui::SidePanel::left("servers")
            .default_width(260.0)
            .resizable(true)
            .frame(egui::Frame::none().fill(p.card).inner_margin(egui::Margin::same(14.0)).stroke(egui::Stroke::new(1.0_f32, p.border)))
            .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("\u{EB15}").size(20.0));
                ui.vertical(|ui| {
                    ui.label(RichText::new("AC Server Wrapper").font(theme::semibold(16.0)));
                    ui.label(theme::muted(t!("sidebar.subtitle")).size(12.0));
                });
            });
            ui.add_space(10.0);
            let new_btn = ui.add_sized([ui.available_width(), 32.0], theme::primary_button(t!("sidebar.new_server")));
            crate::app::demo::mark_resp("new_server", &new_btn);
            if new_btn.clicked() {
                self.open_wizard();
            }
            ui.add_space(10.0);
            ui.label(theme::muted(t!("sidebar.servers")).size(11.0));
            ui.add_space(2.0);
            let mut clicked = None;
            let mut copied = false;
            egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(ui.available_height() - 130.0).show(ui, |ui| {
                for (i, s) in self.servers.iter().enumerate() {
                    let color = if s.process.is_some() {
                        p.success
                    } else if s.files.is_none() {
                        p.destructive
                    } else {
                        p.ring
                    };
                    let selected = self.selected == Some(i);
                    let ports = s
                        .files
                        .as_ref()
                        .map(|f| format!("TCP {} · HTTP {}", f.settings.tcp_port, f.settings.http_port))
                        .unwrap_or_else(|| t!("sidebar.config_not_loaded").into());
                    let frame = egui::Frame::none()
                        .fill(if selected { p.muted } else { Color32::TRANSPARENT })
                        .rounding(theme::RADIUS)
                        .inner_margin(egui::Margin::symmetric(8.0, 6.0));
                    let resp = frame
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                theme::dot(ui, color);
                                ui.vertical(|ui| {
                                    let name = if s.dirty { format!("{} •", s.name) } else { s.name.clone() };
                                    ui.add(egui::Label::new(RichText::new(name).font(theme::semibold(14.0))).truncate(true));
                                    ui.label(theme::muted(ports).size(12.0));
                                });
                                if let Some(link) = &s.invite {
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("\u{EBC2}").on_hover_text(t!("sidebar.copy_invite")).clicked() {
                                            ui.output_mut(|o| o.copied_text = link.clone());
                                            copied = true;
                                        }
                                    });
                                }
                            });
                        })
                        .response
                        .interact(egui::Sense::click());
                    if crate::app::demo::active() {
                        crate::app::demo::mark_resp(&format!("server:{i}"), &resp);
                    }
                    if resp.hovered() && !selected {
                        ui.painter().rect_stroke(resp.rect, theme::RADIUS, egui::Stroke::new(1.0_f32, p.border));
                    }
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                }
                if self.servers.is_empty() {
                    ui.label(theme::muted(t!("sidebar.no_servers")));
                }
            });
            if let Some(i) = clicked {
                if self.selected != Some(i) {
                    self.slot_sel.clear();
                }
                self.selected = Some(i);
            }
            if copied {
                self.ok(t!("sidebar.invite_copied"));
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                let link = ui
                    .link(theme::muted(t!("sidebar.changelog", version = env!("CARGO_PKG_VERSION"))))
                    .on_hover_text(t!("sidebar.changelog_hover"));
                crate::app::demo::mark_resp("changelog_link", &link);
                if link.clicked() {
                    self.show_changelog = true;
                }
                let settings_btn = ui.add_sized([ui.available_width(), 28.0], theme::outline_button(t!("sidebar.settings")));
                crate::app::demo::mark_resp("settings_btn", &settings_btn);
                if settings_btn.clicked() {
                    self.show_settings = true;
                }
                if ui.add_sized([ui.available_width(), 28.0], theme::outline_button(t!("sidebar.add_existing"))).clicked() {
                    self.add_existing();
                }
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.servers.is_empty(), theme::outline_button(t!("sidebar.start_all"))).clicked() {
                    for i in 0..self.servers.len() {
                        if self.servers[i].process.is_none() && self.servers[i].files.is_some() {
                            self.start_server(i);
                        }
                    }
                    let n = self.servers.iter().filter(|s| s.process.is_some()).count();
                    if self.status.as_ref().map(|s| !s.1).unwrap_or(true) {
                        self.ok(t!("sidebar.n_running_servers", n = n));
                    }
                }
                let any_running = self.servers.iter().any(|s| s.process.is_some());
                if ui.add_enabled(any_running, theme::outline_button(t!("sidebar.stop_all"))).clicked() {
                    for i in 0..self.servers.len() {
                        if self.servers[i].process.is_some() {
                            self.run_action(i, Action::Stop);
                        }
                    }
                    self.ok(t!("sidebar.all_stopped"));
                }
            });
            });
        });
    }

    pub(crate) fn status_bar(&mut self, ctx: &egui::Context) {
        let p = theme::palette();
        egui::TopBottomPanel::bottom("status")
            .frame(egui::Frame::none().fill(p.card).inner_margin(egui::Margin::symmetric(14.0, 6.0)).stroke(egui::Stroke::new(1.0_f32, p.border)))
            .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let running = self.servers.iter().filter(|s| s.process.is_some()).count();
                theme::dot(ui, if running > 0 { p.success } else { p.ring });
                ui.label(theme::muted(t!("status.n_running", n = running)).size(12.0));
                ui.separator();
                if let Some((msg, is_err)) = &self.status {
                    let color = if *is_err { p.destructive } else { p.muted_fg };
                    ui.label(RichText::new(msg).size(12.0).color(color));
                }
            });
        });
    }
}
