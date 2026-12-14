//! De egui-applicatie: serverlijst, wizard, tabbladen en acties.

mod actions;
pub(crate) mod demo;
pub(crate) mod helpers;
mod settings;
mod ui;
mod validate;

use crate::content::ac_content::AcContent;
use crate::app::ui::car_picker::CarFilters;
use crate::app::settings::{AppSettings, ServerRef};
use crate::app::validate::{Issue, Fix};
use crate::server::process::{push, RunningServer, SharedLog};
use crate::server::provision;
use crate::server::{AiMode, ServerFiles};
use crate::theme;
use eframe::egui::{self, RichText};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct ServerSlot {
    name: String,
    folder: PathBuf,
    files: Option<ServerFiles>,
    load_error: Option<String>,
    dirty: bool,
    process: Option<RunningServer>,
    log: SharedLog,
    /// Content Manager-deellink van de huidige run.
    invite: Option<String>,
    /// Logregel waar de huidige run begint.
    log_start: usize,
    params_form: Option<ParamsForm>,
    /// Content delen (cm_content); wordt geladen bij het openen van dat tabblad.
    share: Option<crate::content::content_share::ShareState>,
    /// Na het opstarten via RCON `setweather n` sturen (poort, wachtwoord, n), voor een eigen datum.
    set_weather: Option<(u16, String, usize)>,
}

impl ServerSlot {
    fn open(r: &ServerRef) -> Self {
        let folder = PathBuf::from(&r.folder);
        let mut slot = Self {
            name: r.name.clone(),
            folder,
            files: None,
            load_error: None,
            dirty: false,
            process: None,
            log: Arc::new(Mutex::new(Vec::new())),
            invite: None,
            log_start: 0,
            params_form: None,
            share: None,
            set_weather: None,
        };
        slot.reload();
        slot
    }

    fn reload(&mut self) {
        match ServerFiles::load(&self.folder) {
            Ok(f) => {
                for fix in &f.fixes {
                    push(&self.log, format!("[config] {fix}"));
                }
                // Correcties moeten nog weggeschreven worden; Start slaat eerst op.
                self.dirty = !f.fixes.is_empty();
                self.files = Some(f);
                self.load_error = None;
                self.params_form = None;
            }
            Err(e) => self.load_error = Some(e),
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Server,
    EntryList,
    Ai,
    Plugins,
    Advanced,
    Players,
    Log,
}

/// Voor welk formulier de trackkiezer open staat.
#[derive(Clone, Copy, PartialEq)]
enum PickTarget {
    Wizard,
    Server(usize),
}

/// Bewerkbare track params op de tab Server.
struct ParamsForm {
    track: String,
    layout: String,
    params: crate::content::track_params::TrackParams,
    exists: bool,
    source: crate::content::track_params::ParamsSource,
    msg: Option<(String, bool)>,
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Save,
    Reload,
    Sync,
    InstallBinaries,
    Start,
    Stop,
    OpenFolder,
    Duplicate,
    Remove,
    Fix(Fix),
}

/// Venster "Server dupliceren".
pub(crate) struct DuplicateForm {
    pub(crate) source: usize,
    pub(crate) name: String,
    pub(crate) parent: String,
    pub(crate) error: Option<String>,
}

struct Wizard {
    name: String,
    parent: String,
    track: String,
    layout: String,
    player_slots: u32,
    player_model: String,
    ai_slots: u32,
    ai_model: String,
    ai_mode: AiMode,
    error: Option<String>,
}

struct BulkAdd {
    count: u32,
    /// Een of meer auto's; elk krijgt `count` slots.
    models: Vec<String>,
    ai: AiMode,
}

pub struct WrapperApp {
    settings: AppSettings,
    settings_path: PathBuf,
    ac: AcContent,
    servers: Vec<ServerSlot>,
    selected: Option<usize>,
    tab: Tab,
    wizard: Option<Wizard>,
    bulk: BulkAdd,
    status: Option<(String, bool)>,
    show_settings: bool,
    show_changelog: bool,
    confirm_remove: Option<usize>,
    duplicate: Option<DuplicateForm>,
    thumbs: crate::content::thumbs::Thumbs,
    picker: Option<PickTarget>,
    picker_filter: String,
    pub(crate) track_filters: crate::app::ui::track_picker::TrackFilters,
    advanced: crate::server::advanced::AdvancedState,
    car_picker: Option<CarPickTarget>,
    car_filter: String,
    car_only_acd: bool,
    car_filters: CarFilters,
    entry_tiles: bool,
    globe: crate::content::geo::Globe,
    show_map: bool,
    map_pick: Option<usize>,
    map_tracks: Option<Vec<String>>,
    last_picker_filter: String,
    /// Geselecteerde slots in de entry list van de actieve server.
    slot_sel: std::collections::BTreeSet<usize>,
    server_sub: crate::server::cm_forms::ServerSub,
    /// Lopende Dropbox-koppeling (PKCE) en de geplakte code.
    dropbox_pkce: Option<crate::content::content_share::Pkce>,
    dropbox_code: String,
    dropbox_msg: Option<(String, bool)>,
    /// Downloadserver voor directe content-downloads.
    file_host: crate::content::file_host::FileHost,
    /// Inlezen van de AC-installatie op de achtergrond; zolang dit loopt staat het laadscherm in beeld.
    loading: Option<Loading>,
    /// Validatie van de geselecteerde server, kort bewaard (die leest bestanden en plugin-dll's).
    issues_cache: Option<(usize, std::time::Instant, Vec<Issue>)>,
    /// Precheck voor hardlinks: (gecontroleerde AC-map + doelmappen, uitkomst).
    link_check: Option<(String, crate::server::provision::LinkCheck)>,
    link_msg: Option<(String, bool)>,
    /// Demomodus voor de productvideo (`WRAPPER_DEMO=1`); standaard `None`.
    /// Welkomstscherm zolang AssettoServer ontbreekt.
    onboarding: Option<ui::Onboarding>,
    demo: Option<Box<demo::Demo>>,
    /// Zoeken naar en installeren van een nieuwere wrapper.
    updater: crate::updater::Shared,
    /// "Later" gekozen: de updatebalk blijft deze sessie weg.
    update_dismissed: bool,
}

struct Loading {
    progress: Arc<crate::content::ac_content::ScanProgress>,
    handle: Option<std::thread::JoinHandle<AcContent>>,
    started: std::time::Instant,
}

/// Waarvoor de autokiezer open staat.
#[derive(Clone, Copy, PartialEq)]
enum CarPickTarget {
    Bulk,
    Row(usize, usize),
    /// Alle geselecteerde slots van deze server.
    Selection(usize),
    WizardPlayer,
    WizardAi,
}

impl eframe::App for WrapperApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.loading_screen(ctx) {
            self.draw(ctx);
        }
        if let Some(mut d) = self.demo.take() {
            d.frame(self, ctx);
            self.demo = Some(d);
        }
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(d) = &mut self.demo {
            d.input_hook(raw_input);
        }
    }
}

impl WrapperApp {
    fn draw(&mut self, ctx: &egui::Context) {
        self.poll_processes();
        self.thumbs.poll(ctx);
        let jobs = self
            .servers
            .iter()
            .any(|s| s.share.as_ref().map(|sh| !sh.jobs.is_empty()).unwrap_or(false));
        if jobs || self.servers.iter().any(|s| s.process.is_some()) {
            ctx.request_repaint_after(Duration::from_millis(300));
        }
        self.update_banner(ctx);
        self.left_panel(ctx);
        self.status_bar(ctx);
        self.central(ctx);
        self.settings_window(ctx);
        self.changelog_window(ctx);
        self.wizard_window(ctx);
        self.picker_window(ctx);
        self.car_picker_window(ctx);
        self.confirm_window(ctx);
        self.duplicate_window(ctx);
        self.onboarding_window(ctx);
    }
}

impl WrapperApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let settings_path = exe_dir.join("wrapper_settings.json");
        let thumbs = crate::content::thumbs::Thumbs::new(cc.egui_ctx.clone(), exe_dir.join("thumb_cache"));
        theme::install_fonts(&cc.egui_ctx);
        let (settings, settings_warning) = AppSettings::load(&settings_path);
        theme::apply(&cc.egui_ctx, settings.dark_mode);
        // Het demoscript zoekt knoppen, tabs en kaarten op hun Nederlandse tekst.
        crate::i18n::set(if demo::active() { demo::lang() } else { settings.language });
        let servers: Vec<ServerSlot> = settings.servers.iter().map(ServerSlot::open).collect();
        // Oude kopieën van AssettoServer.exe (~100 MB per server) omzetten naar hardlinks naar de bronmap.
        for s in &servers {
            crate::server::provision::relink_binaries(Path::new(&settings.template_folder), &s.folder);
        }
        let selected = if servers.is_empty() { None } else { Some(0) };
        let mut app = Self {
            settings,
            settings_path,
            ac: AcContent::default(),
            servers,
            selected,
            tab: Tab::Server,
            wizard: None,
            bulk: BulkAdd {
                count: 1,
                models: Vec::new(),
                ai: AiMode::Fixed,
            },
            status: None,
            show_settings: false,
            show_changelog: false,
            confirm_remove: None,
            duplicate: None,
            thumbs,
            picker: None,
            picker_filter: String::new(),
            track_filters: Default::default(),
            advanced: Default::default(),
            car_picker: None,
            car_filter: String::new(),
            car_only_acd: false,
            car_filters: Default::default(),
            entry_tiles: true,
            globe: Default::default(),
            show_map: true,
            map_pick: None,
            map_tracks: None,
            last_picker_filter: String::new(),
            slot_sel: Default::default(),
            server_sub: Default::default(),
            dropbox_pkce: None,
            dropbox_code: String::new(),
            dropbox_msg: None,
            file_host: Default::default(),
            loading: None,
            issues_cache: None,
            link_check: None,
            link_msg: None,
            demo: demo::Demo::from_env(),
            onboarding: None,
            updater: Default::default(),
            update_dismissed: false,
        };
        if let Ok(exe) = std::env::current_exe() {
            crate::updater::cleanup(&exe);
        }
        if app.settings.check_updates && app.demo.is_none() {
            let c = cc.egui_ctx.clone();
            crate::updater::start_check(&app.updater, move || c.request_repaint());
        }
        if let Some(w) = settings_warning {
            log::warn!("{w}");
            app.err(w);
        }
        app.start_scan(cc.egui_ctx.clone());
        app
    }

    /// Start het inlezen van de AC-installatie (banen en auto's) op een achtergrondthread.
    fn start_scan(&mut self, ctx: egui::Context) {
        let progress = Arc::new(crate::content::ac_content::ScanProgress::default());
        let root = PathBuf::from(&self.settings.ac_folder);
        let p = progress.clone();
        let handle = std::thread::spawn(move || {
            let ac = AcContent::scan_with(&root, &p, true);
            ctx.request_repaint();
            ac
        });
        self.loading = Some(Loading { progress, handle: Some(handle), started: std::time::Instant::now() });
        self.issues_cache = None;
    }

    /// Laadscherm; geeft true zolang er nog geladen wordt.
    fn loading_screen(&mut self, ctx: &egui::Context) -> bool {
        let Some(l) = &mut self.loading else { return false };
        if l.handle.as_ref().map(|h| h.is_finished()).unwrap_or(true) {
            let took = l.started.elapsed();
            match l.handle.take().map(|h| h.join()) {
                Some(Ok(ac)) => self.ac = ac,
                _ => self.err(t!("act.scan_failed")),
            }
            self.loading = None;
            log::info!("AC-installatie ingelezen in {took:?}");
            if !provision::is_valid_template(&self.template()) && self.demo.is_none() {
                // Eerste start (of AssettoServer weg): eerst het welkomstscherm, daarna de instellingen.
                self.onboarding = Some(Default::default());
            } else if !self.ac.is_valid() {
                self.show_settings = true;
            }
            return false;
        }
        let (step, done, total) = l.progress.get();
        let secs = l.started.elapsed().as_secs_f32();
        egui::CentralPanel::default().show(ctx, |ui| {
            let h = ui.available_height();
            ui.add_space((h / 2.0 - 90.0).max(20.0));
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("\u{EB15}").size(40.0));
                ui.heading("Assetto Corsa Server Wrapper");
                ui.add_space(14.0);
                let frac = if total > 0 { done as f32 / total as f32 } else { 0.0 };
                let text = if total > 0 { format!("{step}  {done} / {total}") } else { format!("{step}…") };
                ui.add(egui::ProgressBar::new(frac).desired_width(420.0).animate(total == 0).text(text));
                ui.add_space(6.0);
                ui.label(theme::muted(t!(
                    "act.loading.ac_folder",
                    dir = if self.settings.ac_folder.is_empty() { t!("act.loading.not_set") } else { &self.settings.ac_folder },
                    secs = format!("{secs:.1}")
                )));
            });
        });
        ctx.request_repaint_after(Duration::from_millis(50));
        true
    }

    /// Validatie van server `i`, maximaal 1 s oud. Elke frame opnieuw valideren las steeds de plugin-dll's in.
    fn issues(&mut self, i: usize) -> Vec<Issue> {
        if let Some((ci, at, list)) = &self.issues_cache {
            if *ci == i && at.elapsed() < Duration::from_millis(300) {
                return list.clone();
            }
        }
        let list = self.validate(i);
        self.issues_cache = Some((i, std::time::Instant::now(), list.clone()));
        list
    }

    fn ok(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), false));
    }

    fn err(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), true));
    }

    fn template(&self) -> PathBuf {
        PathBuf::from(&self.settings.template_folder)
    }

    fn poll_processes(&mut self) {
        for slot in &mut self.servers {
            if let Some(p) = &mut slot.process {
                if let Some(status) = p.poll() {
                    push(&slot.log, t!("act.log.server_exited", status = status));
                    slot.process = None;
                    slot.invite = None;
                } else if slot.invite.is_none() {
                    slot.invite = crate::server::process::find_invite_link(&slot.log, slot.log_start);
                }
                // Server is online (invite-link staat in de log): nu pas blijft een eigen datum staan.
                if slot.invite.is_some() {
                    if let Some((port, pw, n)) = slot.set_weather.take() {
                        let log = slot.log.clone();
                        std::thread::spawn(move || {
                            let msg = match crate::server::rcon::exec(port, &pw, &format!("setweather {n}")) {
                                Ok(_) => t!("act.log.date_set", n = n).to_string(),
                                Err(e) => t!("act.log.date_failed", err = e).to_string(),
                            };
                            push(&log, msg);
                        });
                    }
                }
            }
        }
        let mut msgs = Vec::new();
        for slot in &mut self.servers {
            if let Some(sh) = &mut slot.share {
                for (m, ok) in sh.poll() {
                    push(&slot.log, format!("[content] {m}"));
                    sh.msg = Some((m.clone(), ok));
                    msgs.push((m, ok));
                }
            }
        }
        if let Some((m, ok)) = msgs.pop() {
            if ok {
                self.ok(m);
            } else {
                self.err(m);
            }
        }
    }
}

/// Ontwikkelmodus: debug-build of `WRAPPER_DEV=1`. Toont experimentele onderdelen (AI extend)
/// die in releases verborgen zijn.
pub(crate) fn dev_mode() -> bool {
    static DEV: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DEV.get_or_init(|| {
        cfg!(debug_assertions) || std::env::var("WRAPPER_DEV").map(|v| v.trim() == "1").unwrap_or(false)
    })
}
