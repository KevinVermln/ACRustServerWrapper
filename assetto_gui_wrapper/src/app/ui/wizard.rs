//! Wizard voor een nieuwe server.

use crate::content::ac_content::SplineStatus;
use crate::app::{PickTarget, WrapperApp, CarPickTarget};
use crate::app::ui::widgets::{WARN, ai_combo, acd_pill, track_summary, car_button};
use crate::server::provision;
use eframe::egui::{self, Color32, RichText};
use std::path::PathBuf;

impl WrapperApp {
    pub(crate) fn wizard_window(&mut self, ctx: &egui::Context) {
        let Some(mut wz) = self.wizard.take() else { return };
        let mut open = true;
        let mut create = false;
        let mut pick = false;
        let mut wiz_car_pick: Option<CarPickTarget> = None;
        egui::Window::new("Nieuwe server").open(&mut open).default_width(680.0).collapsible(false).show(ctx, |ui| {
            egui::Grid::new("wizard_grid").num_columns(2).spacing([8.0, 8.0]).show(ui, |ui| {
                ui.label("Naam:");
                ui.text_edit_singleline(&mut wz.name);
                ui.end_row();

                ui.label("Hier komt de server:");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut wz.parent).desired_width(420.0));
                    if ui.button("Bladeren…").clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_folder() {
                            wz.parent = p.to_string_lossy().to_string();
                        }
                    }
                });
                ui.end_row();
                ui.label("");
                let target = PathBuf::from(&wz.parent).join(provision::folder_name_for(&wz.name));
                ui.label(RichText::new(format!("→ {}", target.display())).weak());
                ui.end_row();

                ui.label("Track:");
                ui.vertical(|ui| {
                    let card = self.ac.card(&wz.track, &wz.layout);
                    track_summary(ui, card, &wz.track, &mut self.thumbs);
                    if ui.button("🗺 Track kiezen…").clicked() {
                        pick = true;
                    }
                });
                ui.end_row();

                ui.label("Speler-slots:");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut wz.player_slots).clamp_range(0..=200));
                    if car_button(ui, &self.ac, &wz.player_model, 260.0).clicked() {
                        wiz_car_pick = Some(CarPickTarget::WizardPlayer);
                    }
                    if wz.player_slots > 0 {
                        acd_pill(ui, &self.ac, &wz.player_model);
                    }
                });
                ui.end_row();

                ui.label("AI-slots:");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut wz.ai_slots).clamp_range(0..=200));
                    if car_button(ui, &self.ac, &wz.ai_model, 260.0).clicked() {
                        wiz_car_pick = Some(CarPickTarget::WizardAi);
                    }
                    ai_combo(ui, "wz_aimode", &mut wz.ai_mode, false);
                    if wz.ai_slots > 0 {
                        acd_pill(ui, &self.ac, &wz.ai_model);
                    }
                });
                ui.end_row();
            });
            if let Some(card) = self.ac.card(&wz.track, &wz.layout) {
                let total = wz.player_slots + wz.ai_slots;
                if let Some(p) = card.pitboxes.filter(|p| total > *p) {
                    ui.colored_label(WARN, format!("⚠ {total} slots, maar deze layout heeft {p} pitboxen."));
                }
                if wz.ai_slots > 0 && card.spline != SplineStatus::Ok {
                    ui.colored_label(WARN, "⚠ Deze layout heeft geen bruikbare AI-spline; AI-verkeer werkt dan niet.");
                }
            }
            ui.add_space(4.0);
            ui.label(RichText::new("Bij aanmaken: AssettoServer.exe + dll's + plugins worden gekopieerd, cfg/ wordt gegenereerd en track- en autodata komen uit je AC-installatie.").weak());
            if let Some(e) = &wz.error {
                ui.colored_label(Color32::from_rgb(230, 90, 90), e);
            }
            ui.add_space(4.0);
            if ui.button(RichText::new("Server aanmaken").strong()).clicked() {
                create = true;
            }
        });
        if !open {
            return;
        }
        self.wizard = Some(wz);
        if pick {
            self.picker = Some(PickTarget::Wizard);
        }
        if wiz_car_pick.is_some() {
            self.car_picker = wiz_car_pick;
        }
        if create {
            if let Err(e) = self.create_from_wizard() {
                if let Some(w) = self.wizard.as_mut() {
                    w.error = Some(e);
                }
            } else {
                self.wizard = None;
            }
        }
    }
}
