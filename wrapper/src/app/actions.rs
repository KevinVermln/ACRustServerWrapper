//! Acties op servers zonder tekenwerk: opslaan, synchroniseren, installeren, starten, aanmaken.

use crate::app::settings::ServerRef;
use crate::app::{ServerSlot, Tab, Action, Wizard, WrapperApp};
use crate::app::helpers::{first_free_port, add_slots};
use crate::app::validate::{Level, Fix};
use crate::server::process::{push, RunningServer};
use crate::server::provision;
use crate::server::{AiMode, ServerFiles};
use std::path::PathBuf;

impl WrapperApp {
    pub(crate) fn run_action(&mut self, i: usize, action: Action) {
        self.issues_cache = None;
        match action {
            Action::Save => self.save_server(i, true),
            Action::Reload => {
                self.servers[i].reload();
                self.ok(t!("act.reloaded"));
            }
            Action::Sync => self.sync_content(i),
            Action::InstallBinaries => self.install_binaries(i),
            Action::Start => self.start_server(i),
            Action::Stop => {
                self.servers[i].invite = None;
                if let Some(mut p) = self.servers[i].process.take() {
                    p.stop();
                    push(&self.servers[i].log, t!("act.log.stopped_by_user").into());
                }
                self.ok(t!("act.stopped"));
            }
            Action::OpenFolder => {
                let _ = std::process::Command::new("explorer").arg(&self.servers[i].folder).spawn();
            }
            Action::Duplicate => self.open_duplicate(i),
            Action::Remove => self.confirm_remove = Some(i),
            Action::Fix(fix) => self.apply_fix(i, fix),
        }
    }

    /// Kopieert ontbrekende en verouderde ingeschakelde plugins uit de bronmap. `false` bij een fout.
    fn install_plugins(&mut self, i: usize) -> bool {
        let template = self.template();
        let Some(f) = self.servers[i].files.as_ref() else { return false };
        let folder = f.folder.clone();
        let todo = crate::server::plugins::needs_install(f, &template);
        if todo.is_empty() {
            return true;
        }
        let mut msgs = Vec::new();
        for p in todo {
            match crate::server::plugins::install(&template, &folder, &p) {
                Ok(n) => msgs.push(t!("act.plugin_files", plugin = p, n = n)),
                Err(e) => {
                    self.err(e);
                    return false;
                }
            }
        }
        push(&self.servers[i].log, t!("act.log.plugins_updated", list = msgs.join(", ")));
        self.ok(t!("act.plugins_updated", list = msgs.join(", ")));
        true
    }

    fn apply_fix(&mut self, i: usize, fix: Fix) {
        match fix {
            Fix::Sync => self.sync_content(i),
            Fix::InstallPlugins => {
                self.install_plugins(i);
            }
            Fix::EditTrackParams => {
                self.tab = Tab::Server;
                self.ok(t!("act.fill_params"));
            }
            Fix::TurnOnAi => {
                let slot = &mut self.servers[i];
                if let Some(f) = slot.files.as_mut() {
                    crate::server::ai_switch::turn_on(f);
                    slot.dirty = true;
                }
                self.save_server(i, false);
            }
            Fix::IgnoreCarChecksums | Fix::MaxClientsToSlots => {
                let slot = &mut self.servers[i];
                if let Some(f) = slot.files.as_mut() {
                    match fix {
                        Fix::IgnoreCarChecksums => f.ai.ignore_missing_car_checksums = true,
                        _ => f.settings.max_clients = f.entries.len().max(1) as u32,
                    }
                    slot.dirty = true;
                }
                self.save_server(i, false);
            }
        }
    }

    fn save_server(&mut self, i: usize, sync: bool) {
        let slot = &mut self.servers[i];
        let Some(files) = slot.files.as_mut() else { return };
        if let Err(e) = files.save() {
            self.err(e);
            return;
        }
        slot.dirty = false;
        if sync && self.ac.is_valid() {
            self.sync_content(i);
        } else {
            self.ok(t!("act.saved"));
        }
    }

    pub(crate) fn sync_content(&mut self, i: usize) {
        if !self.ac.is_valid() {
            self.err(t!("act.no_ac_folder"));
            return;
        }
        let slot = &self.servers[i];
        let Some(files) = &slot.files else { return };
        let result = provision::sync_content(
            &self.ac.root,
            &slot.folder,
            &files.settings.track,
            &files.settings.config_track,
            &files.car_models(),
            self.settings.copy_track_kn5,
            self.settings.link_content,
        );
        match result {
            Ok(r) => {
                let log = slot.log.clone();
                for n in &r.notes {
                    push(&log, format!("[content] {n}"));
                }
                for w in &r.warnings {
                    push(&log, format!("[content] {w}"));
                }
                let how = if self.settings.link_content && r.copied > 0 {
                    let fallback = if r.linked < r.copied {
                        t!("act.sync.fallback", n = r.copied - r.linked)
                    } else {
                        String::new()
                    };
                    let s = t!(
                        "act.sync.linked",
                        copied = r.copied,
                        linked = r.linked,
                        mb = format!("{:.0}", r.linked_bytes as f64 / 1_048_576.0),
                        fallback = fallback
                    );
                    push(&log, format!("[content] {s}"));
                    s
                } else {
                    t!("act.sync.copied", n = r.copied)
                };
                if r.warnings.is_empty() {
                    self.ok(t!("act.sync.done", how = how));
                } else {
                    self.err(t!("act.sync.done_warnings", how = how, warnings = r.warnings.join(" | ")));
                }
            }
            Err(e) => self.err(e),
        }
    }

    fn install_binaries(&mut self, i: usize) {
        let folder = self.servers[i].folder.clone();
        match provision::install_server_binaries(&self.template(), &folder) {
            Ok(n) => {
                push(&self.servers[i].log, t!("act.log.binaries_copied", n = n, dir = self.settings.template_folder));
                self.ok(t!("act.binaries_installed", n = n));
            }
            Err(e) => self.err(e),
        }
    }

    pub(crate) fn start_server(&mut self, i: usize) {
        if self.servers[i].process.is_some() {
            return;
        }
        if self.servers[i].files.is_none() {
            self.err(t!("act.config_not_loaded"));
            return;
        }
        // Globaal AI-karakter (wrapper_settings.json) in de plugin-config zetten, ook als de tab niet open was.
        {
            let character = &self.settings.ai_character;
            let slot = &mut self.servers[i];
            if crate::ai::rubberband::sync_character(slot.files.as_mut().unwrap(), character) {
                slot.dirty = true;
            }
        }
        if self.servers[i].dirty {
            self.save_server(i, false);
        }
        // Exe ontbreekt? Dan nu uit de bronmap kopiëren.
        let exe = self.servers[i].files.as_ref().unwrap().exe_path();
        if !exe.is_file() {
            self.install_binaries(i);
            if !exe.is_file() {
                return;
            }
        }
        // Ontbrekende of verouderde plugins bijwerken (oude dll + nieuwe config = crash).
        if !self.install_plugins(i) {
            return;
        }
        // Content ontbreekt? Dan eerst synchroniseren.
        let needs_content = {
            let f = self.servers[i].files.as_ref().unwrap();
            !f.track_content_dir().is_dir()
                || (f.ai.enable_ai && (!f.has_ai_spline() || f.ai_spline_stale()))
                || (!f.ai.ignore_missing_track_params
                    && !crate::content::track_params::has_params(&f.folder, &f.settings.track))
        };
        if needs_content && self.ac.is_valid() {
            self.sync_content(i);
        }

        let errors: Vec<String> = self
            .validate(i)
            .into_iter()
            .filter(|x| x.level == Level::Error)
            .map(|x| x.msg)
            .collect();
        if !errors.is_empty() {
            self.err(t!("act.not_started", errors = errors.join(" | ")));
            return;
        }

        self.prepare_downloads(i);

        // Kunos-AI-hints (data/ai_hints.ini) als baanposities voor de RubberbandPlugin.
        {
            let slot = &self.servers[i];
            let f = slot.files.as_ref().unwrap();
            if crate::server::plugins::is_enabled(f, crate::server::plugins::RUBBERBAND) {
                // Inhaalstroken aangezet toen de rijlijn nog niet in de servermap stond: nu alsnog maken.
                let rb = crate::ai::rubberband::RubberbandSettings::load(f);
                let track_dir = f.track_content_dir();
                if rb.extra_lanes > 0 && crate::ai::ai_lanes::existing_lanes(&track_dir) == 0 {
                    let msg = match crate::ai::ai_lanes::generate(&track_dir, &f.settings.config_track, rb.extra_lanes as usize, rb.lane_spacing_m) {
                        Ok(m) => format!("[lanes] {m}"),
                        Err(e) => format!("[lanes] {e}"),
                    };
                    push(&slot.log, msg);
                }
                let msg = match crate::content::track_hints::write_for_server(&f.folder, &f.track_content_dir(), &f.settings.config_track) {
                    Ok(s) => format!("[hints] {s}"),
                    Err(e) => t!("act.log.hints_failed", err = e),
                };
                push(&slot.log, msg);                let msg = match crate::content::track_hints::write_room_for_server(&f.folder, &f.track_content_dir(), &f.settings.config_track) {
                    Ok(s) => t!("act.log.room_ok", msg = s),
                    Err(e) => t!("act.log.room_failed", err = e),
                };
                push(&slot.log, msg);
            }
        }

        let slot = &mut self.servers[i];
        slot.invite = None;
        slot.log_start = slot.log.lock().map(|l| l.len()).unwrap_or(0);
        // Eigen datum: AssettoServer 0.0.54 zet bij het opstarten de datum op vandaag; setweather daarna via RCON.
        slot.set_weather = None;
        let f = slot.files.as_ref().unwrap();
        if let Some(n) = crate::server::weather_fx::first_custom_date(&f.server_ini) {
            let port = crate::app::ui::players_tab::rcon_port(f);
            let pw = f.settings.admin_password.clone();
            if port != 0 && !pw.trim().is_empty() {
                slot.set_weather = Some((port, pw, n));
            } else {
                push(&slot.log, t!("act.log.date_needs_rcon").to_string());
            }
        }
        match RunningServer::spawn(&slot.folder, &exe, slot.log.clone()) {
            Ok(p) => {
                slot.process = Some(p);
                self.tab = Tab::Log;
                self.ok(t!("act.started"));
            }
            Err(e) => self.err(t!("act.start_failed", err = e)),
        }
    }

    /// Directe content-downloads klaarzetten: downloadserver starten, publiek adres
    /// bepalen en de links in content.json bijwerken. Fouten stoppen de start niet.
    fn prepare_downloads(&mut self, i: usize) {
        let cfg = self.settings.share.clone();
        let slot = &mut self.servers[i];
        let st = slot
            .share
            .get_or_insert_with(|| crate::content::content_share::ShareState::load(&slot.folder));
        if !st.has_direct() {
            return;
        }
        let log = slot.log.clone();
        let host = if cfg.public_host.trim().is_empty() {
            match crate::content::file_host::detect_public_ip() {
                Ok(ip) => ip,
                Err(e) => {
                    push(&log, t!("act.log.no_public_ip", err = e));
                    return;
                }
            }
        } else {
            cfg.public_host.trim().to_string()
        };
        if let Err(e) = self.file_host.ensure_started(cfg.port()) {
            push(&log, format!("[content] {e}"));
            return;
        }
        let slot = &mut self.servers[i];
        let st = slot.share.as_mut().unwrap();
        let base = format!(
            "http://{host}:{}/{}",
            self.file_host.port(),
            crate::content::content_share::server_slug(&slot.folder)
        );
        st.direct_base = Some(base.clone());
        if let Err(e) = st.save() {
            push(&log, format!("[content] {e}"));
        }
        let limit = st.speed_limit();
        let files = st.direct_files();
        for (path, file) in &files {
            self.file_host.publish(path, file.clone(), limit);
        }
        push(
            &log,
            t!("act.log.downloads_ready", n = files.len(), base = base, port = self.file_host.port()),
        );
    }

    pub(crate) fn add_existing(&mut self) {
        let Some(folder) = rfd::FileDialog::new().pick_folder() else { return };
        if self.servers.iter().any(|s| s.folder == folder) {
            self.err(t!("act.already_listed"));
            return;
        }
        if !folder.join("cfg").join("server_cfg.ini").is_file() {
            self.err(t!("act.no_server_cfg"));
            return;
        }
        let name = folder
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Server".into());
        let slot = ServerSlot::open(&ServerRef {
            name,
            folder: folder.to_string_lossy().to_string(),
        });
        self.servers.push(slot);
        self.selected = Some(self.servers.len() - 1);
        self.save_settings();
        self.ok(t!("act.existing_added"));
    }

    pub(crate) fn open_wizard(&mut self) {
        let first_car = self.ac.cars.first().cloned().unwrap_or_default();
        self.wizard = Some(Wizard {
            name: t!("act.wizard.default_name").into(),
            parent: self.settings.servers_root.clone(),
            track: String::new(),
            layout: String::new(),
            player_slots: 10,
            player_model: first_car.clone(),
            ai_slots: 10,
            ai_model: first_car,
            ai_mode: AiMode::Fixed,
            error: None,
        });
    }

    pub(crate) fn create_from_wizard(&mut self) -> Result<(), String> {
        let wz = self.wizard.as_ref().ok_or("Geen wizard")?;
        if wz.name.trim().is_empty() {
            return Err(t!("act.wizard.no_name").into());
        }
        if wz.parent.trim().is_empty() {
            return Err(t!("act.wizard.no_parent").into());
        }
        if wz.track.is_empty() {
            return Err(t!("act.wizard.no_track").into());
        }
        if wz.player_slots + wz.ai_slots == 0 {
            return Err(t!("act.wizard.no_slots").into());
        }
        if (wz.player_slots > 0 && wz.player_model.is_empty()) || (wz.ai_slots > 0 && wz.ai_model.is_empty()) {
            return Err(t!("act.wizard.no_model").into());
        }
        let template = self.template();
        if !provision::is_valid_template(&template) {
            return Err(t!("act.wizard.no_template").into());
        }
        let target = PathBuf::from(&wz.parent).join(provision::folder_name_for(&wz.name));
        if target.join("cfg").join("server_cfg.ini").exists() {
            return Err(t!("act.wizard.exists", dir = target.display()));
        }

        let (name, track, layout) = (wz.name.trim().to_string(), wz.track.clone(), wz.layout.clone());
        let (player_slots, player_model) = (wz.player_slots, wz.player_model.clone());
        let (ai_slots, ai_model, ai_mode) = (wz.ai_slots, wz.ai_model.clone(), wz.ai_mode);

        provision::install_server_binaries(&template, &target)?;

        let mut files = ServerFiles::new_default(&target, &name, &track, &layout);
        add_slots(&mut files.entries, &mut self.ac, &player_model, player_slots, AiMode::None);
        add_slots(&mut files.entries, &mut self.ac, &ai_model, ai_slots, ai_mode);
        files.settings.max_clients = files.entries.len() as u32;
        files.ai.enable_ai = ai_slots > 0;
        if ai_mode == AiMode::Auto && ai_slots > 0 {
            files.ai.max_player_count = player_slots.max(1);
        }
        files.settings.tcp_port = self.free_port(|s| s.tcp_port, 9600);
        files.settings.udp_port = files.settings.tcp_port;
        files.settings.http_port = self.free_port(|s| s.http_port, 8081);
        files.save()?;

        let slot = ServerSlot::open(&ServerRef {
            name,
            folder: target.to_string_lossy().to_string(),
        });
        self.servers.push(slot);
        let i = self.servers.len() - 1;
        self.selected = Some(i);
        self.tab = Tab::Server;
        self.save_settings();
        if self.ac.is_valid() {
            self.sync_content(i);
        }
        Ok(())
    }

    pub(crate) fn open_duplicate(&mut self, i: usize) {
        let s = &self.servers[i];
        let parent = s.folder.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| self.settings.servers_root.clone());
        let mut name = t!("dup.default_name", name = s.name).to_string();
        // Bestaat de map al, dan "(kopie 2)", "(kopie 3)"...
        let mut n = 2;
        while PathBuf::from(&parent).join(provision::folder_name_for(&name)).exists() {
            name = t!("dup.default_name_n", name = s.name, n = n).to_string();
            n += 1;
        }
        self.duplicate = Some(crate::app::DuplicateForm { source: i, name, parent, error: None });
    }

    /// Alle poorten die de servers in de lijst gebruiken (TCP, UDP, HTTP en RCON).
    fn used_ports(&self) -> Vec<u16> {
        self.servers
            .iter()
            .filter_map(|s| s.files.as_ref())
            .flat_map(|f| [f.settings.tcp_port, f.settings.udp_port, f.settings.http_port, crate::app::ui::players_tab::rcon_port(f)])
            .filter(|p| *p != 0)
            .collect()
    }

    /// Kopieert server `i` naar een nieuwe map met eigen naam en vrije poorten, en zet hem in de lijst.
    pub(crate) fn duplicate_server(&mut self) -> Result<(), String> {
        let form = self.duplicate.as_ref().ok_or("no form")?;
        let (i, name, parent) = (form.source, form.name.trim().to_string(), form.parent.trim().to_string());
        if name.is_empty() {
            return Err(t!("act.wizard.no_name").into());
        }
        if parent.is_empty() {
            return Err(t!("act.wizard.no_parent").into());
        }
        if i >= self.servers.len() {
            return Err("server gone".into());
        }
        // Niet-opgeslagen wijzigingen gaan mee: eerst opslaan.
        if self.servers[i].dirty {
            self.save_server(i, false);
            if self.servers[i].dirty {
                return Err(t!("dup.err_save").into());
            }
        }
        let target = PathBuf::from(&parent).join(provision::folder_name_for(&name));
        let copy_content = !self.ac.is_valid();
        let n = provision::duplicate_folder(&self.servers[i].folder, &target, copy_content)?;

        let mut files = ServerFiles::load(&target)?;
        let mut used = self.used_ports();
        let tcp = first_free_port(&used, 9600);
        used.push(tcp);
        let http = first_free_port(&used, 8081);
        used.push(http);
        files.settings.name = name.clone();
        files.settings.tcp_port = tcp;
        files.settings.udp_port = tcp;
        files.settings.http_port = http;
        if crate::app::ui::players_tab::rcon_port(&files) != 0 {
            let rcon = first_free_port(&used, tcp.saturating_add(200));
            files.extra_text = crate::server::yaml_edit::set(&files.extra_text, &["RconPort"], &rcon.to_string());
        }
        files.save()?;

        let slot = ServerSlot::open(&ServerRef { name: name.clone(), folder: target.to_string_lossy().to_string() });
        push(&slot.log, t!("dup.log", n = n, from = self.servers[i].folder.display(), tcp = tcp, http = http));
        self.servers.push(slot);
        let new = self.servers.len() - 1;
        self.selected = Some(new);
        self.tab = Tab::Server;
        self.save_settings();
        if !copy_content {
            self.sync_content(new);
        }
        self.ok(t!("dup.done", name = name, tcp = tcp, http = http));
        Ok(())
    }

    fn free_port(&self, get: impl Fn(&crate::server::ServerSettings) -> u16, start: u16) -> u16 {
        let used: Vec<u16> = self
            .servers
            .iter()
            .filter_map(|s| s.files.as_ref().map(|f| get(&f.settings)))
            .collect();
        first_free_port(&used, start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wizard_target_folder_name() {
        // create_from_wizard: <parent>/<folder_name_for(naam)>
        let target = PathBuf::from("C:\\servers").join(provision::folder_name_for("  Mijn: server/1  "));
        assert_eq!(target, PathBuf::from("C:\\servers\\Mijn_ server_1"));
    }
}
