//! Venster Instellingen: mappen, hardlinks en content delen.

use crate::app::ui::widgets::{GOOD, WARN};
use crate::app::WrapperApp;
use crate::server::provision;
use crate::theme;
use eframe::egui::{self, Color32, RichText};
use std::path::{Path, PathBuf};

impl WrapperApp {
    pub(crate) fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let mut open = true;
        let mut rescan = false;
        let mut changed = false;
        let mut share_changed = false;
        egui::Window::new("Instellingen").open(&mut open).default_width(780.0).show(ctx, |ui| {
            egui::Grid::new("settings_grid").num_columns(3).spacing([8.0, 8.0]).show(ui, |ui| {
                ui.label("Assetto Corsa-map:");
                changed |= ui.add(egui::TextEdit::singleline(&mut self.settings.ac_folder).desired_width(520.0)).lost_focus();
                if ui.button("Bladeren…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        self.settings.ac_folder = p.to_string_lossy().to_string();
                        changed = true;
                    }
                }
                ui.end_row();
                ui.label("");
                if self.ac.is_valid() {
                    ui.label(format!("✔ {} auto's, {} tracks gevonden", self.ac.cars.len(), self.ac.track_count));
                } else {
                    ui.colored_label(Color32::from_rgb(230, 90, 90), "✖ Geen content/cars gevonden in deze map");
                }
                if ui.button("Opnieuw scannen").clicked() {
                    rescan = true;
                }
                ui.end_row();

                ui.label("Bronmap AssettoServer:");
                changed |= ui.add(egui::TextEdit::singleline(&mut self.settings.template_folder).desired_width(520.0)).lost_focus();
                if ui.button("Bladeren…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        self.settings.template_folder = p.to_string_lossy().to_string();
                        changed = true;
                    }
                }
                ui.end_row();
                ui.label("");
                if provision::is_valid_template(&self.template()) {
                    ui.label("✔ AssettoServer.exe gevonden. Deze map wordt naar elke nieuwe server gekopieerd.");
                } else {
                    ui.colored_label(Color32::from_rgb(230, 90, 90), "✖ Geen AssettoServer.exe in deze map");
                }
                ui.end_row();

                ui.label("Standaardmap voor servers:");
                changed |= ui.add(egui::TextEdit::singleline(&mut self.settings.servers_root).desired_width(520.0)).lost_focus();
                if ui.button("Bladeren…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        self.settings.servers_root = p.to_string_lossy().to_string();
                        changed = true;
                    }
                }
                ui.end_row();
            });
            ui.add_space(6.0);
            changed |= ui
                .checkbox(&mut self.settings.copy_track_kn5, "Track-kn5 meekopiëren (grotere map, wel anti-cheat checksums op de track)")
                .changed();
            ui.add_space(6.0);
            changed |= self.link_settings_ui(ui);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Thema:");
                let mut dark = self.settings.dark_mode;
                if ui.selectable_value(&mut dark, true, "🌙 Donker").clicked() || ui.selectable_value(&mut dark, false, "☀ Licht").clicked() {
                    self.settings.dark_mode = dark;
                    theme::apply(ui.ctx(), dark);
                    changed = true;
                }
            });
            ui.add_space(10.0);
            ui.separator();
            share_changed = self.share_settings_ui(ui);
            ui.add_space(6.0);
            ui.label(RichText::new("Tip: zet servers niet in de AC-hoofdmap; AC en AssettoServer gebruiken een andere steam_api64.dll.").weak());
        });
        // Alleen opnieuw inlezen als de AC-map echt anders (en geldig) is, niet bij elk ander veld of het thema.
        let new_root = PathBuf::from(&self.settings.ac_folder);
        let other_valid_root = new_root != self.ac.root && new_root.join("content").join("cars").is_dir();
        if rescan || (changed && other_valid_root) {
            self.start_scan(ctx.clone());
        }
        if changed || share_changed {
            self.save_settings();
        }
        if !open {
            self.show_settings = false;
            self.save_settings();
        }
    }

    /// Doelmappen voor de hardlink-precheck: de standaardmap voor servers en elke bestaande server.
    fn link_targets(&self) -> Vec<(String, PathBuf)> {
        let mut t = Vec::new();
        if !self.settings.servers_root.is_empty() {
            t.push(("Standaardmap servers".to_string(), PathBuf::from(&self.settings.servers_root)));
        }
        for s in &self.servers {
            t.push((format!("Server '{}'", s.name), s.folder.clone()));
        }
        t
    }

    /// Instelling "content delen via hardlinks", met precheck. Geeft true als de instelling veranderde.
    fn link_settings_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let targets = self.link_targets();
        let key = format!("{}|{:?}", self.settings.ac_folder, targets);
        if self.link_check.as_ref().map(|(k, _)| k != &key).unwrap_or(true) {
            let check = provision::check_hardlinks(Path::new(&self.settings.ac_folder), &targets);
            self.link_check = Some((key, check));
        }
        let (_, check) = self.link_check.as_ref().unwrap();
        let any_ok = check.lines.iter().any(|(ok, _)| *ok);
        let mut changed = false;
        theme::card(ui, "Schijfruimte: content delen via hardlinks", |ui| {
            ui.label(theme::muted(
                "Banen en auto's worden dan niet gekopieerd, maar gedeeld met de AC-installatie. Ze staan maar één keer op schijf. \
                 De wrapper schrijft nooit in een gedeeld bestand: bij een wijziging komt er eerst een eigen bestand voor in de plaats. \
                 Werkt alleen als de servermap op dezelfde NTFS-schijf staat als AC. Lukt een link niet, dan wordt er gewoon gekopieerd.",
            ));
            ui.add_space(4.0);
            ui.label(RichText::new("Precheck").strong());
            for (ok, line) in &check.lines {
                ui.colored_label(if *ok { GOOD } else { WARN }, format!("{} {line}", if *ok { "✔" } else { "✖" }));
            }
            ui.add_space(4.0);
            let resp = ui.add_enabled(
                any_ok || self.settings.link_content,
                egui::Checkbox::new(&mut self.settings.link_content, "Content via hardlinks delen (geen dubbele bestanden)"),
            );
            crate::app::demo::mark_resp("set_hardlinks", &resp);
            if !any_ok {
                resp.on_disabled_hover_text("De precheck slaagt voor geen enkele map; zet de servers op dezelfde schijf als AC.");
            } else if resp.changed() {
                changed = true;
            }
            if self.settings.link_content && any_ok {
                ui.horizontal(|ui| {
                    if ui
                        .button("Bestaande kopieën omzetten")
                        .on_hover_text("Vervangt in alle servers kopieën die gelijk zijn aan het origineel in AC door een hardlink. Eigen bestanden (gegenereerde rijlijnen e.d.) blijven staan.")
                        .clicked()
                    {
                        let ac = PathBuf::from(&self.settings.ac_folder);
                        let mut total = provision::RelinkReport::default();
                        for s in &self.servers {
                            if s.process.is_some() {
                                continue;
                            }
                            let r = provision::relink_server(&ac, &s.folder);
                            total.files += r.files;
                            total.bytes += r.bytes;
                            total.failed += r.failed;
                        }
                        let skipped = self.servers.iter().filter(|s| s.process.is_some()).count();
                        let mut m = format!(
                            "{} bestanden ({:.0} MB) gedeeld met de AC-installatie.",
                            total.files,
                            total.bytes as f64 / 1_048_576.0
                        );
                        if total.failed > 0 {
                            m.push_str(&format!(" {} bestanden lukten niet (in gebruik?).", total.failed));
                        }
                        if skipped > 0 {
                            m.push_str(&format!(" {skipped} draaiende server(s) overgeslagen."));
                        }
                        self.link_msg = Some((m, total.failed > 0));
                    }
                });
            }
            if let Some((m, warn)) = &self.link_msg {
                ui.colored_label(if *warn { WARN } else { GOOD }, m);
            }
        });
        changed
    }

    /// Instellingen voor uploads van content (downloadlinks voor spelers).
    fn share_settings_ui(&mut self, ui: &mut egui::Ui) -> bool {
        use crate::content::content_share::{self as cs, Provider};
        let mut changed = false;
        let p = theme::palette();
        ui.label(RichText::new("Content delen").font(theme::semibold(15.0)));
        ui.label(theme::muted(
            "Spelers die een auto of track missen, kunnen die via Content Manager downloaden. \
             'Direct via de wrapper' (per server in te stellen) is gratis en heeft geen account nodig: \
             de wrapper biedt de zips zelf aan.",
        ));
        ui.add_space(4.0);
        let sh = &mut self.settings.share;
        egui::Grid::new("share_direct").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label("Downloadpoort (TCP):");
            let mut port = sh.port();
            ui.horizontal(|ui| {
                if ui.add(egui::DragValue::new(&mut port).clamp_range(1024..=65535)).changed() {
                    sh.port = port;
                    changed = true;
                }
                ui.label(theme::muted("doorsturen in je router, net als de serverpoorten"));
            });
            ui.end_row();
            ui.label("Publiek adres:");
            ui.horizontal(|ui| {
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut sh.public_host).hint_text("leeg = automatisch (publiek IP)").desired_width(260.0))
                    .lost_focus();
                ui.label(theme::muted("of een vaste DDNS-naam"));
            });
            ui.end_row();
        });
        ui.add_space(6.0);
        ui.label("Uploaddienst voor downloadlinks:");
        for prov in [Provider::None, Provider::Catbox, Provider::Dropbox] {
            if ui.radio_value(&mut sh.provider, prov, prov.label()).changed() {
                changed = true;
            }
        }
        ui.add_space(4.0);
        match sh.provider {
            Provider::None => {}
            Provider::Catbox => {
                ui.label(theme::muted(
                    "Uploads zonder account blijven staan, maar je kunt ze niet meer verwijderen. \
                     Met een (gratis) catbox-account en je userhash kan dat wel.",
                ));
                ui.horizontal(|ui| {
                    ui.label("Userhash (optioneel):");
                    changed |= ui
                        .add(egui::TextEdit::singleline(&mut sh.catbox_userhash).password(true).desired_width(260.0))
                        .lost_focus();
                });
            }
            Provider::Dropbox => {
                ui.label(theme::muted(
                    "Eenmalig: maak op dropbox.com/developers/apps een app (Scoped access, App folder) met de rechten \
                     files.content.write en sharing.write, en vul hier de App key in.",
                ));
                ui.horizontal(|ui| {
                    ui.label("App key:");
                    changed |= ui
                        .add(egui::TextEdit::singleline(&mut sh.dropbox_app_key).desired_width(220.0))
                        .lost_focus();
                    ui.hyperlink_to("App aanmaken ↗", "https://www.dropbox.com/developers/apps");
                });
                let linked = !sh.dropbox_refresh_token.is_empty();
                ui.horizontal(|ui| {
                    if linked {
                        ui.colored_label(p.success, "✔ Gekoppeld");
                        if ui.small_button("Ontkoppelen").clicked() {
                            sh.dropbox_refresh_token.clear();
                            changed = true;
                        }
                    } else {
                        ui.colored_label(p.warning, "Nog niet gekoppeld");
                    }
                });
                if !sh.dropbox_app_key.trim().is_empty() {
                    if self.dropbox_pkce.is_none()
                        && ui.button(if linked { "Opnieuw koppelen…" } else { "Koppelen met Dropbox…" }).clicked()
                    {
                        self.dropbox_pkce = Some(cs::pkce());
                        self.dropbox_code.clear();
                        self.dropbox_msg = None;
                    }
                    let mut cancel = false;
                    if let Some(pk) = &self.dropbox_pkce {
                        let url = cs::dropbox_auth_url(&sh.dropbox_app_key, &pk.challenge);
                        ui.horizontal_wrapped(|ui| {
                            ui.label("1.");
                            ui.hyperlink_to("Open Dropbox en geef toestemming ↗", url);
                        });
                        ui.horizontal(|ui| {
                            ui.label("2. Plak de code:");
                            ui.add(egui::TextEdit::singleline(&mut self.dropbox_code).desired_width(300.0));
                            if ui.add_enabled(!self.dropbox_code.trim().is_empty(), egui::Button::new("Koppelen")).clicked() {
                                match cs::dropbox_exchange(&sh.dropbox_app_key, &self.dropbox_code, &pk.verifier) {
                                    Ok(token) => {
                                        sh.dropbox_refresh_token = token;
                                        self.dropbox_msg = Some(("Dropbox gekoppeld".into(), true));
                                        changed = true;
                                    }
                                    Err(e) => self.dropbox_msg = Some((e, false)),
                                }
                            }
                            if ui.small_button("Annuleren").clicked() {
                                cancel = true;
                            }
                        });
                    }
                    let linked_now = matches!(self.dropbox_msg, Some((_, true)));
                    if cancel || linked_now {
                        self.dropbox_pkce = None;
                        self.dropbox_code.clear();
                    }
                }
                if let Some((m, ok)) = &self.dropbox_msg {
                    ui.colored_label(if *ok { p.success } else { p.destructive }, m);
                }
            }
        }
        ui.label(theme::muted(
            "Google Drive, MEGA of OneDrive: upload zelf en plak de deellink per item; CM kan die links zelf downloaden.",
        ));
        changed
    }
}
