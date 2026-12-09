//! Model van één AssettoServer-installatie: de drie configbestanden in `cfg/`.

use crate::server::ini::{Ini, Section};
use crate::server::yaml_edit as yaml;
use std::path::{Path, PathBuf};

pub const SERVER_EXE: &str = "AssettoServer.exe";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiMode {
    None,
    Auto,
    Fixed,
}

impl AiMode {
    pub const ALL: [AiMode; 3] = [AiMode::None, AiMode::Auto, AiMode::Fixed];

    pub fn as_ini(self) -> &'static str {
        match self {
            AiMode::None => "none",
            AiMode::Auto => "auto",
            AiMode::Fixed => "fixed",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AiMode::None => t!("srv.ai_mode.none"),
            AiMode::Auto => t!("srv.ai_mode.auto"),
            AiMode::Fixed => t!("srv.ai_mode.fixed"),
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            AiMode::None => "none",
            AiMode::Auto => "auto",
            AiMode::Fixed => "fixed",
        }
    }

    fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => AiMode::Auto,
            "fixed" => AiMode::Fixed,
            _ => AiMode::None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct EntrySlot {
    pub model: String,
    pub skin: String,
    pub spectator_mode: bool,
    pub driver_name: String,
    pub team: String,
    pub guid: String,
    pub ballast: i32,
    pub restrictor: i32,
    pub ai: AiMode,
    /// Onbekende keys blijven bewaard.
    pub extra: Vec<(String, String)>,
    /// Oorspronkelijke tekst van een onleesbare BALLAST/RESTRICTOR; blijft staan zolang de waarde 0 blijft.
    pub ballast_raw: Option<String>,
    pub restrictor_raw: Option<String>,
}

impl EntrySlot {
    pub fn new(model: &str, skin: &str, ai: AiMode) -> Self {
        Self {
            model: model.to_string(),
            skin: skin.to_string(),
            spectator_mode: false,
            driver_name: String::new(),
            team: String::new(),
            guid: String::new(),
            ballast: 0,
            restrictor: 0,
            ai,
            extra: Vec::new(),
            ballast_raw: None,
            restrictor_raw: None,
        }
    }
}

/// Velden uit server_cfg.ini die in de UI te bewerken zijn.
/// Alle andere keys blijven ongewijzigd in `ServerFiles::server_ini`.
#[derive(Debug, Clone)]
pub struct ServerSettings {
    pub name: String,
    pub password: String,
    pub admin_password: String,
    pub max_clients: u32,
    pub udp_port: u16,
    pub tcp_port: u16,
    pub http_port: u16,
    pub register_to_lobby: bool,
    pub pickup_mode: bool,
    pub loop_mode: bool,
    pub locked_entry_list: bool,
    pub track: String,
    pub config_track: String,
    pub abs_allowed: u8,
    pub tc_allowed: u8,
    pub stability_allowed: bool,
    pub autoclutch_allowed: bool,
    pub tyre_blankets_allowed: bool,
    pub fuel_rate: i32,
    pub damage_multiplier: i32,
    pub tyre_wear_rate: i32,
    pub sun_angle: f32,
    pub time_of_day_mult: f32,
    pub weather_graphics: String,
    pub ambient_temp: i32,
    pub road_temp: i32,
    pub practice_minutes: u32,
    pub practice_open: bool,
}

#[derive(Debug, Clone)]
pub struct AiSettings {
    pub enable_ai: bool,
    pub max_player_count: u32,
    pub ai_per_player_target_count: u32,
    pub max_ai_target_count: u32,
    pub min_ai_safety_distance: f32,
    pub max_ai_safety_distance: f32,
    pub max_speed_kph: f32,
    pub right_lane_offset_kph: f32,
    pub traffic_density: f32,
    pub two_way_traffic: bool,
    pub hide_ai_cars: bool,
    pub name_prefix: String,
    pub ignore_missing_car_checksums: bool,
    pub ignore_missing_track_params: bool,
}

pub struct ServerFiles {
    pub folder: PathBuf,
    pub server_ini: Ini,
    pub settings: ServerSettings,
    pub entries: Vec<EntrySlot>,
    /// Secties in entry_list.ini die geen CAR_n zijn; komen bij opslaan na de CAR-secties terug.
    pub entry_other: Vec<Section>,
    /// Alleen het eerste YAML-document van extra_cfg.yml (de serverconfig).
    pub extra_text: String,
    /// Plugin-configs: alles vanaf de eerste `---` in extra_cfg.yml. Zie `plugins`.
    pub plugin_docs: String,
    pub ai: AiSettings,
    /// Automatische correcties bij het inlezen; nog niet opgeslagen.
    pub fixes: Vec<String>,
    /// Inhoud van het welkomstbericht (bestand uit `WELCOME_MESSAGE`).
    pub welcome: String,
    /// Welke slots AI waren toen AI uitging (`cfg/wrapper_ai_off.json`).
    pub ai_off: Option<crate::server::ai_switch::AiOffMemory>,
}

/// Standaardplek van het welkomstbericht, relatief aan de servermap (werkmap van de server).
const WELCOME_DEFAULT: &str = "cfg/welcome.txt";

fn welcome_path(folder: &Path, ini: &Ini) -> Option<PathBuf> {
    let p = ini.get("SERVER", "WELCOME_MESSAGE").unwrap_or("").trim();
    if p.is_empty() {
        None
    } else {
        Some(folder.join(p))
    }
}

/// Haalt het CM server-details-ID (` x:abc123` als los laatste woord) uit de naam.
/// Alleen een woord na witruimte dat met `x:` begint, met een id zonder witruimte tot het einde.
pub fn strip_server_details_id(name: &str) -> Option<String> {
    let (ws, c) = name.char_indices().rev().find(|(_, c)| c.is_whitespace())?;
    let id = name[ws + c.len_utf8()..].strip_prefix("x:")?;
    if id.is_empty() {
        return None;
    }
    Some(name[..ws].trim_end().to_string())
}

/// `true` als AssettoServer het einde van de naam als server-details-ID leest (regex `x:\w+$` in de exe)
/// en dan weigert te starten, ook zonder spatie ervoor ("Max:power").
pub fn assetto_reads_details_id(name: &str) -> bool {
    name.rfind("x:")
        .map(|idx| &name[idx + 2..])
        .is_some_and(|id| !id.is_empty() && id.chars().all(|c| c.is_alphanumeric() || c == '_'))
}

pub fn track_folder_name(track: &str) -> &str {
    // CSP-tracks hebben de vorm `csp/2144/../shuto_revival_project_beta`.
    track.rsplit('/').next().unwrap_or(track)
}

impl ServerFiles {
    pub fn cfg_dir(folder: &Path) -> PathBuf {
        folder.join("cfg")
    }

    pub fn exe_path(&self) -> PathBuf {
        self.folder.join(SERVER_EXE)
    }

    pub fn load(folder: &Path) -> Result<Self, String> {
        let cfg = Self::cfg_dir(folder);
        let server_path = cfg.join("server_cfg.ini");
        let server_text = std::fs::read_to_string(&server_path)
            .map_err(|e| t!("srv.err.read", path = server_path.display(), err = e))?;
        let entry_text = std::fs::read_to_string(cfg.join("entry_list.ini")).unwrap_or_default();
        let full_extra = std::fs::read_to_string(cfg.join("extra_cfg.yml"))
            .unwrap_or_else(|_| default_extra_cfg());
        let (extra_text, plugin_docs) = crate::server::plugins::split_extra_cfg(&full_extra);

        let server_ini = Ini::parse(&server_text);
        let mut settings = settings_from_ini(&server_ini);
        let mut fixes = Vec::new();
        if let Some(clean) = strip_server_details_id(&settings.name) {
            fixes.push(t!("srv.fix.details_id", old = settings.name, new = clean));
            settings.name = clean;
        }
        if settings.admin_password.trim().is_empty() {
            settings.admin_password = random_password();
            fixes.push(t!("srv.fix.admin_password").into());
        }
        let (entries, entry_other) = entries_from_ini(&Ini::parse(&entry_text));
        let ai = ai_from_yaml(&extra_text);
        let welcome = welcome_path(folder, &server_ini)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default();

        Ok(Self {
            welcome,
            ai_off: crate::server::ai_switch::load_memory(&cfg),
            folder: folder.to_path_buf(),
            server_ini,
            settings,
            entries,
            entry_other,
            extra_text,
            plugin_docs,
            ai,
            fixes,
        })
    }

    pub fn new_default(folder: &Path, name: &str, track: &str, layout: &str) -> Self {
        let server_ini = Ini::parse(DEFAULT_SERVER_CFG);
        let mut settings = settings_from_ini(&server_ini);
        settings.name = name.to_string();
        settings.track = track.to_string();
        settings.config_track = layout.to_string();
        settings.admin_password = random_password();
        let extra_text = default_extra_cfg();
        let ai = ai_from_yaml(&extra_text);
        Self {
            folder: folder.to_path_buf(),
            server_ini,
            settings,
            entries: Vec::new(),
            entry_other: Vec::new(),
            extra_text,
            plugin_docs: String::new(),
            ai,
            fixes: Vec::new(),
            welcome: String::new(),
            ai_off: None,
        }
    }

    /// Unieke automodellen in volgorde van de entry list (voor `CARS=`).
    pub fn car_models(&self) -> Vec<String> {
        let mut models: Vec<String> = Vec::new();
        for e in &self.entries {
            if !e.model.is_empty() && !models.iter().any(|m| m == &e.model) {
                models.push(e.model.clone());
            }
        }
        models
    }

    pub fn save(&mut self) -> Result<(), String> {
        let cfg = Self::cfg_dir(&self.folder);
        std::fs::create_dir_all(&cfg).map_err(|e| t!("srv.err.mkdir_cfg", err = e))?;

        let models = self.car_models();
        apply_settings_to_ini(&mut self.server_ini, &self.settings, &models);
        self.extra_text = apply_ai_to_yaml(&self.extra_text, &self.ai);

        // Welkomstbericht: alleen binnen de servermap schrijven, anders naar cfg/welcome.txt.
        let current = welcome_path(&self.folder, &self.server_ini);
        let inside = current.as_ref().map(|p| p.starts_with(&self.folder)).unwrap_or(false);
        if !self.welcome.trim().is_empty() || inside {
            if !inside {
                self.server_ini.set("SERVER", "WELCOME_MESSAGE", WELCOME_DEFAULT);
            }
            if let Some(p) = welcome_path(&self.folder, &self.server_ini) {
                write(&p, &self.welcome)?;
            }
        }

        write(&cfg.join("server_cfg.ini"), &self.server_ini.to_text())?;
        write(&cfg.join("entry_list.ini"), &entries_to_ini(&self.entries, &self.entry_other).to_text())?;
        write(
            &cfg.join("extra_cfg.yml"),
            &crate::server::plugins::join_extra_cfg(&self.extra_text, &self.plugin_docs),
        )?;
        if self.ai.enable_ai {
            self.ai_off = None;
        }
        crate::server::ai_switch::save_memory(&cfg, self.ai_off.as_ref())?;
        self.fixes.clear();
        Ok(())
    }

    pub fn track_content_dir(&self) -> PathBuf {
        self.folder
            .join("content")
            .join("tracks")
            .join(track_folder_name(&self.settings.track))
    }

    /// Map waar AssettoServer 0.0.54 `fast_lane.ai(p)` zoekt: altijd `<track>/ai/`,
    /// ook bij een layout. De sync zet de spline van de layout daar neer.
    pub fn ai_spline_dir(&self) -> PathBuf {
        self.track_content_dir().join("ai")
    }

    /// `true` als `<track>/ai/` nog niet de spline van de gekozen layout bevat.
    pub fn ai_spline_stale(&self) -> bool {
        crate::server::provision::layout_ai_mirror_stale(&self.track_content_dir(), &self.settings.config_track)
    }

    pub fn has_ai_spline(&self) -> bool {
        let dir = self.ai_spline_dir();
        let Ok(read) = std::fs::read_dir(&dir) else {
            return false;
        };
        read.flatten().any(|e| {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            n.starts_with("fast_lane") && (n.ends_with(".ai") || n.ends_with(".aip"))
        })
    }
}

/// Eenvoudig willekeurig wachtwoord; AssettoServer weigert een lege ADMIN_PASSWORD.
pub fn random_password() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut h = RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    format!("{:012x}", h.finish() & 0xffff_ffff_ffff)
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| t!("srv.err.write", path = path.display(), err = e))
}

pub fn settings_from_ini(ini: &Ini) -> ServerSettings {
    let s = "SERVER";
    ServerSettings {
        name: ini.get(s, "NAME").unwrap_or("AssettoServer").to_string(),
        password: ini.get(s, "PASSWORD").unwrap_or("").to_string(),
        admin_password: ini.get(s, "ADMIN_PASSWORD").unwrap_or("").to_string(),
        max_clients: ini.get_or(s, "MAX_CLIENTS", 24),
        udp_port: ini.get_or(s, "UDP_PORT", 9600),
        tcp_port: ini.get_or(s, "TCP_PORT", 9600),
        http_port: ini.get_or(s, "HTTP_PORT", 8081),
        register_to_lobby: ini.get_bool(s, "REGISTER_TO_LOBBY", false),
        pickup_mode: ini.get_bool(s, "PICKUP_MODE_ENABLED", true),
        loop_mode: ini.get_bool(s, "LOOP_MODE", true),
        locked_entry_list: ini.get_bool(s, "LOCKED_ENTRY_LIST", false),
        track: ini.get(s, "TRACK").unwrap_or("").to_string(),
        config_track: ini.get(s, "CONFIG_TRACK").unwrap_or("").to_string(),
        abs_allowed: ini.get_or(s, "ABS_ALLOWED", 1),
        tc_allowed: ini.get_or(s, "TC_ALLOWED", 1),
        stability_allowed: ini.get_bool(s, "STABILITY_ALLOWED", false),
        autoclutch_allowed: ini.get_bool(s, "AUTOCLUTCH_ALLOWED", false),
        tyre_blankets_allowed: ini.get_bool(s, "TYRE_BLANKETS_ALLOWED", false),
        fuel_rate: ini.get_or(s, "FUEL_RATE", 100),
        damage_multiplier: ini.get_or(s, "DAMAGE_MULTIPLIER", 100),
        tyre_wear_rate: ini.get_or(s, "TYRE_WEAR_RATE", 100),
        sun_angle: ini.get_or(s, "SUN_ANGLE", 0.0),
        time_of_day_mult: ini.get_or(s, "TIME_OF_DAY_MULT", 1.0),
        weather_graphics: ini.get("WEATHER_0", "GRAPHICS").unwrap_or("3_clear").to_string(),
        ambient_temp: ini.get_or("WEATHER_0", "BASE_TEMPERATURE_AMBIENT", 18),
        road_temp: ini.get_or("WEATHER_0", "BASE_TEMPERATURE_ROAD", 6),
        practice_minutes: ini.get_or("PRACTICE", "TIME", 120),
        practice_open: ini.get_bool("PRACTICE", "IS_OPEN", true),
    }
}

pub fn apply_settings_to_ini(ini: &mut Ini, st: &ServerSettings, cars: &[String]) {
    let s = "SERVER";
    ini.set(s, "NAME", st.name.clone());
    ini.set(s, "PASSWORD", st.password.clone());
    ini.set(s, "ADMIN_PASSWORD", st.admin_password.clone());
    ini.set(s, "MAX_CLIENTS", st.max_clients.to_string());
    ini.set(s, "UDP_PORT", st.udp_port.to_string());
    ini.set(s, "TCP_PORT", st.tcp_port.to_string());
    ini.set(s, "HTTP_PORT", st.http_port.to_string());
    ini.set_bool(s, "REGISTER_TO_LOBBY", st.register_to_lobby);
    ini.set_bool(s, "PICKUP_MODE_ENABLED", st.pickup_mode);
    ini.set_bool(s, "LOOP_MODE", st.loop_mode);
    ini.set_bool(s, "LOCKED_ENTRY_LIST", st.locked_entry_list);
    ini.set(s, "TRACK", st.track.clone());
    ini.set(s, "CONFIG_TRACK", st.config_track.clone());
    ini.set(s, "CARS", cars.join(";"));
    ini.set(s, "ABS_ALLOWED", st.abs_allowed.to_string());
    ini.set(s, "TC_ALLOWED", st.tc_allowed.to_string());
    ini.set_bool(s, "STABILITY_ALLOWED", st.stability_allowed);
    ini.set_bool(s, "AUTOCLUTCH_ALLOWED", st.autoclutch_allowed);
    ini.set_bool(s, "TYRE_BLANKETS_ALLOWED", st.tyre_blankets_allowed);
    ini.set(s, "FUEL_RATE", st.fuel_rate.to_string());
    ini.set(s, "DAMAGE_MULTIPLIER", st.damage_multiplier.to_string());
    ini.set(s, "TYRE_WEAR_RATE", st.tyre_wear_rate.to_string());
    ini.set(s, "SUN_ANGLE", format!("{}", st.sun_angle.round() as i32));
    ini.set(s, "TIME_OF_DAY_MULT", trim_float(st.time_of_day_mult));
    ini.set("WEATHER_0", "GRAPHICS", st.weather_graphics.clone());
    ini.set("WEATHER_0", "BASE_TEMPERATURE_AMBIENT", st.ambient_temp.to_string());
    ini.set("WEATHER_0", "BASE_TEMPERATURE_ROAD", st.road_temp.to_string());
    // Practice kan uitgezet zijn (sectie verwijderd); dan niet opnieuw aanmaken.
    if ini.has_section("PRACTICE") {
        ini.set("PRACTICE", "TIME", st.practice_minutes.to_string());
        ini.set_bool("PRACTICE", "IS_OPEN", st.practice_open);
    }
}

fn trim_float(v: f32) -> String {
    let s = format!("{:.3}", v);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Slots (gesorteerd op nummer) en de overige secties (in oorspronkelijke volgorde).
fn entries_from_ini(ini: &Ini) -> (Vec<EntrySlot>, Vec<Section>) {
    let mut indexed: Vec<(u32, EntrySlot)> = Vec::new();
    let mut other = Vec::new();
    for sec in &ini.sections {
        let idx: Option<u32> = sec.name.to_ascii_uppercase().strip_prefix("CAR_").and_then(|n| n.parse().ok());
        let Some(idx) = idx else {
            if !sec.name.is_empty() || !sec.entries.is_empty() {
                other.push(sec.clone());
            }
            continue;
        };
        let mut slot = EntrySlot::new("", "", AiMode::None);
        for (k, v) in &sec.entries {
            match k.to_ascii_uppercase().as_str() {
                "MODEL" => slot.model = v.clone(),
                "SKIN" => slot.skin = v.clone(),
                "SPECTATOR_MODE" => slot.spectator_mode = v.trim() == "1",
                "DRIVERNAME" => slot.driver_name = v.clone(),
                "TEAM" => slot.team = v.clone(),
                "GUID" => slot.guid = v.clone(),
                "BALLAST" => (slot.ballast, slot.ballast_raw) = parse_int_keep_raw(v),
                "RESTRICTOR" => (slot.restrictor, slot.restrictor_raw) = parse_int_keep_raw(v),
                "AI" => slot.ai = AiMode::parse(v),
                _ => slot.extra.push((k.clone(), v.clone())),
            }
        }
        indexed.push((idx, slot));
    }
    indexed.sort_by_key(|(i, _)| *i);
    (indexed.into_iter().map(|(_, s)| s).collect(), other)
}

/// Getal, of 0 plus de oorspronkelijke tekst als die geen getal is.
fn parse_int_keep_raw(v: &str) -> (i32, Option<String>) {
    match v.trim().parse() {
        Ok(n) => (n, None),
        Err(_) if v.trim().is_empty() => (0, None),
        Err(_) => (0, Some(v.to_string())),
    }
}

/// Waarde om weg te schrijven: de oorspronkelijke tekst zolang het getal niet aangepast is.
fn int_or_raw(n: i32, raw: &Option<String>) -> String {
    match raw {
        Some(r) if n == 0 => r.clone(),
        _ => n.to_string(),
    }
}

/// Schrijft de slots doorlopend genummerd weg (CAR_0..CAR_n, geen gaten), daarna de overige secties.
fn entries_to_ini(entries: &[EntrySlot], other: &[Section]) -> Ini {
    let mut ini = Ini::default();
    for (i, e) in entries.iter().enumerate() {
        let mut sec = Section::new(&format!("CAR_{i}"));
        sec.set("MODEL", e.model.clone());
        sec.set("SKIN", e.skin.clone());
        sec.set("SPECTATOR_MODE", if e.spectator_mode { "1" } else { "0" });
        sec.set("DRIVERNAME", e.driver_name.clone());
        sec.set("TEAM", e.team.clone());
        sec.set("GUID", e.guid.clone());
        sec.set("BALLAST", int_or_raw(e.ballast, &e.ballast_raw));
        sec.set("RESTRICTOR", int_or_raw(e.restrictor, &e.restrictor_raw));
        sec.set("AI", e.ai.as_ini());
        for (k, v) in &e.extra {
            sec.set(k, v.clone());
        }
        ini.sections.push(sec);
    }
    ini.sections.extend(other.iter().cloned());
    ini
}

pub fn ai_from_yaml(t: &str) -> AiSettings {
    AiSettings {
        enable_ai: yaml::get_bool(t, &["EnableAi"], false),
        max_player_count: yaml::get_parsed(t, &["AiParams", "MaxPlayerCount"], 0),
        ai_per_player_target_count: yaml::get_parsed(t, &["AiParams", "AiPerPlayerTargetCount"], 10),
        max_ai_target_count: yaml::get_parsed(t, &["AiParams", "MaxAiTargetCount"], 300),
        min_ai_safety_distance: yaml::get_parsed(t, &["AiParams", "MinAiSafetyDistanceMeters"], 20.0),
        max_ai_safety_distance: yaml::get_parsed(t, &["AiParams", "MaxAiSafetyDistanceMeters"], 70.0),
        max_speed_kph: yaml::get_parsed(t, &["AiParams", "MaxSpeedKph"], 80.0),
        right_lane_offset_kph: yaml::get_parsed(t, &["AiParams", "RightLaneOffsetKph"], 10.0),
        traffic_density: yaml::get_parsed(t, &["AiParams", "TrafficDensity"], 1.0),
        two_way_traffic: yaml::get_bool(t, &["AiParams", "TwoWayTraffic"], false),
        hide_ai_cars: yaml::get_bool(t, &["AiParams", "HideAiCars"], false),
        name_prefix: yaml::get(t, &["AiParams", "NamePrefix"]).unwrap_or_else(|| "Traffic".into()),
        ignore_missing_car_checksums: yaml::get_bool(
            t,
            &["IgnoreConfigurationErrors", "MissingCarChecksums"],
            false,
        ),
        ignore_missing_track_params: yaml::get_bool(
            t,
            &["IgnoreConfigurationErrors", "MissingTrackParams"],
            false,
        ),
    }
}

pub fn apply_ai_to_yaml(text: &str, ai: &AiSettings) -> String {
    let b = |v: bool| if v { "true" } else { "false" }.to_string();
    let f = trim_float;
    let mut t = text.to_string();
    t = yaml::set(&t, &["EnableAi"], &b(ai.enable_ai));
    t = yaml::set(&t, &["IgnoreConfigurationErrors", "MissingCarChecksums"], &b(ai.ignore_missing_car_checksums));
    t = yaml::set(&t, &["IgnoreConfigurationErrors", "MissingTrackParams"], &b(ai.ignore_missing_track_params));
    t = yaml::set(&t, &["AiParams", "MaxPlayerCount"], &ai.max_player_count.to_string());
    t = yaml::set(&t, &["AiParams", "AiPerPlayerTargetCount"], &ai.ai_per_player_target_count.to_string());
    t = yaml::set(&t, &["AiParams", "MaxAiTargetCount"], &ai.max_ai_target_count.to_string());
    t = yaml::set(&t, &["AiParams", "MinAiSafetyDistanceMeters"], &f(ai.min_ai_safety_distance));
    t = yaml::set(&t, &["AiParams", "MaxAiSafetyDistanceMeters"], &f(ai.max_ai_safety_distance));
    t = yaml::set(&t, &["AiParams", "MaxSpeedKph"], &f(ai.max_speed_kph));
    t = yaml::set(&t, &["AiParams", "RightLaneOffsetKph"], &f(ai.right_lane_offset_kph));
    t = yaml::set(&t, &["AiParams", "TrafficDensity"], &f(ai.traffic_density));
    t = yaml::set(&t, &["AiParams", "TwoWayTraffic"], &b(ai.two_way_traffic));
    t = yaml::set(&t, &["AiParams", "HideAiCars"], &b(ai.hide_ai_cars));
    t = yaml::set(&t, &["AiParams", "NamePrefix"], &ai.name_prefix);
    t
}

/// Volledige extra_cfg.yml met alle opties en uitleg (gegenereerd door AssettoServer).
/// Dient als standaard voor nieuwe servers en als schema voor de tab Geavanceerd.
pub const EXTRA_CFG_REFERENCE: &str = include_str!("../../assets/extra_cfg_reference.yml");

fn default_extra_cfg() -> String {
    EXTRA_CFG_REFERENCE.to_string()
}

const DEFAULT_SERVER_CFG: &str = "[SERVER]
NAME=AssettoServer
CARS=
CONFIG_TRACK=
TRACK=
SUN_ANGLE=0
PASSWORD=
ADMIN_PASSWORD=
UDP_PORT=9600
TCP_PORT=9600
HTTP_PORT=8081
MAX_BALLAST_KG=0
QUALIFY_MAX_WAIT_PERC=120
RACE_PIT_WINDOW_START=0
RACE_PIT_WINDOW_END=0
REVERSED_GRID_RACE_POSITIONS=0
LOCKED_ENTRY_LIST=0
PICKUP_MODE_ENABLED=1
LOOP_MODE=1
SLEEP_TIME=1
CLIENT_SEND_INTERVAL_HZ=18
SEND_BUFFER_SIZE=0
RECV_BUFFER_SIZE=0
RACE_OVER_TIME=60
KICK_QUORUM=85
VOTING_QUORUM=80
VOTE_DURATION=20
BLACKLIST_MODE=1
FUEL_RATE=0
DAMAGE_MULTIPLIER=0
TYRE_WEAR_RATE=0
ALLOWED_TYRES_OUT=-1
ABS_ALLOWED=1
TC_ALLOWED=1
START_RULE=0
RACE_GAS_PENALTY_DISABLED=1
TIME_OF_DAY_MULT=1
RESULT_SCREEN_TIME=60
MAX_CONTACTS_PER_KM=-1
STABILITY_ALLOWED=0
AUTOCLUTCH_ALLOWED=0
TYRE_BLANKETS_ALLOWED=0
FORCE_VIRTUAL_MIRROR=0
REGISTER_TO_LOBBY=0
MAX_CLIENTS=24
NUM_THREADS=3
UDP_PLUGIN_LOCAL_PORT=0
UDP_PLUGIN_ADDRESS=
AUTH_PLUGIN_ADDRESS=
LEGAL_TYRES=
WELCOME_MESSAGE=

[PRACTICE]
NAME=Practice
TIME=120
IS_OPEN=1

[DYNAMIC_TRACK]
SESSION_START=95
RANDOMNESS=2
SESSION_TRANSFER=90
LAP_GAIN=10

[WEATHER_0]
GRAPHICS=3_clear
BASE_TEMPERATURE_AMBIENT=18
BASE_TEMPERATURE_ROAD=6
VARIATION_AMBIENT=2
VARIATION_ROAD=1
WIND_BASE_SPEED_MIN=0
WIND_BASE_SPEED_MAX=0
WIND_BASE_DIRECTION=0
WIND_VARIATION_DIRECTION=0
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_details_id() {
        assert_eq!(strip_server_details_id("10. Mettet Trackday x:lZdkAD").as_deref(), Some("10. Mettet Trackday"));
        assert_eq!(strip_server_details_id("Max:power"), None);
        assert_eq!(strip_server_details_id("Normale naam"), None);
        assert_eq!(strip_server_details_id("Eindigt op x:"), None);
    }

    #[test]
    fn loads_and_saves_mettet_example() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../Mettet server AI");
        if !src.join("cfg/server_cfg.ini").exists() {
            return;
        }
        let tmp = std::env::temp_dir().join(format!("acwrap_test_{}", std::process::id()));
        std::fs::create_dir_all(tmp.join("cfg")).unwrap();
        for f in ["server_cfg.ini", "entry_list.ini", "extra_cfg.yml"] {
            std::fs::copy(src.join("cfg").join(f), tmp.join("cfg").join(f)).unwrap();
        }
        let mut files = ServerFiles::load(&tmp).unwrap();
        assert_eq!(files.entries.len(), 15);
        // CAR_14 stond vóór CAR_13 in het bestand; na sorteren klopt de volgorde.
        assert_eq!(files.entries[13].model, "ford_fiesta_st_PS340");
        assert_eq!(files.entries[14].model, "ks_alfa_romeo_155_v6");
        assert_eq!(files.settings.track, "circuit_jules_tacheny_mettet");
        assert_eq!(files.settings.name, "10. Mettet Trackday");
        assert!(!files.settings.admin_password.is_empty());

        files.ai.enable_ai = true;
        files.ai.max_player_count = 5;
        files.entries[0].ai = AiMode::Fixed;
        files.save().unwrap();

        let again = ServerFiles::load(&tmp).unwrap();
        assert!(again.fixes.is_empty());
        assert!(again.ai.enable_ai);
        assert_eq!(again.ai.max_player_count, 5);
        assert_eq!(again.entries[0].ai, AiMode::Fixed);
        assert_eq!(again.car_models().len(), 7);
        let yml = std::fs::read_to_string(tmp.join("cfg/extra_cfg.yml")).unwrap();
        assert!(yml.contains("# Enable AI traffic"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    use crate::test_util::{write as put, TempDir};

    const SERVER_CFG: &str = "; comment at top
[SERVER]
NAME=My Server x:abc_123
CARS=old
TRACK=csp/2144/../t
CONFIG_TRACK=lay
ADMIN_PASSWORD=
CUSTOM_KEY=keep me
SUN_ANGLE=12.6
TIME_OF_DAY_MULT=1.50
UDP_PORT=9700
TCP_PORT=9701
HTTP_PORT=8090

[PRACTICE]
NAME=Practice
TIME=30
IS_OPEN=0

[CUSTOM_SECTION]
FOO=bar
";

    const ENTRY_LIST: &str = "[CAR_1]
MODEL=b
SKIN=s2
AI=FIXED
CUSTOM=x
[CAR_0]
MODEL=a
SKIN=s1
SPECTATOR_MODE=1
BALLAST=50
RESTRICTOR=abc
AI=weird
[CAR_5]
MODEL=a
AI=auto
[OTHER]
X=1
";

    const MAIN_YML: &str = "# top comment\nEnableAi: true\nEnablePlugins: [RubberbandPlugin]\nAiParams:\n  # ai comment\n  MaxPlayerCount: 3\n  NamePrefix: Bot\nCustomTop: 5 # inline\n";
    const DOCS_YML: &str = "---\n!RubberbandConfiguration\nDifficulty: Hard\n\n# note\nCars: []\n---\n!OtherPluginConfiguration\nKey: 'v'\n";

    fn fixture() -> TempDir {
        let t = TempDir::new("srv");
        put(&t.join("cfg/server_cfg.ini"), SERVER_CFG);
        put(&t.join("cfg/entry_list.ini"), ENTRY_LIST);
        put(&t.join("cfg/extra_cfg.yml"), format!("{MAIN_YML}{DOCS_YML}"));
        t
    }

    fn read(p: &Path) -> String {
        std::fs::read_to_string(p).unwrap()
    }

    #[test]
    fn load_reads_all_three_files() {
        let t = fixture();
        let f = ServerFiles::load(t.path()).unwrap();
        assert_eq!(f.fixes.len(), 2, "{:?}", f.fixes);
        assert!(f.fixes[0].contains("'My Server x:abc_123' → 'My Server'"));
        assert!(f.fixes[1].starts_with("ADMIN_PASSWORD was leeg"));
        assert_eq!(f.settings.name, "My Server");
        assert_eq!(f.settings.admin_password.len(), 12);
        assert_eq!(f.settings.track, "csp/2144/../t");
        assert_eq!(f.settings.config_track, "lay");
        assert_eq!((f.settings.udp_port, f.settings.tcp_port, f.settings.http_port), (9700, 9701, 8090));
        assert_eq!(f.settings.sun_angle, 12.6);
        assert_eq!(f.settings.time_of_day_mult, 1.5);
        assert_eq!((f.settings.practice_minutes, f.settings.practice_open), (30, false));
        // Ontbrekende keys: standaardwaarden.
        assert_eq!(f.settings.max_clients, 24);
        assert!(f.settings.pickup_mode && f.settings.loop_mode && !f.settings.register_to_lobby);
        assert_eq!(f.settings.weather_graphics, "3_clear");
        // Entry list: gesorteerd op nummer; onbekende AI-waarde = none, onleesbare getallen = 0.
        let e = &f.entries;
        assert_eq!(e.iter().map(|x| x.model.as_str()).collect::<Vec<_>>(), vec!["a", "b", "a"]);
        assert!(e[0].spectator_mode);
        assert_eq!((e[0].ballast, e[0].restrictor, e[0].ai), (50, 0, AiMode::None));
        assert_eq!(e[0].restrictor_raw.as_deref(), Some("abc"));
        assert_eq!(e[0].ballast_raw, None);
        assert_eq!(f.entry_other.len(), 1);
        assert_eq!(f.entry_other[0].get("X"), Some("1"));
        assert_eq!(e[1].ai, AiMode::Fixed);
        assert_eq!(e[1].extra, vec![("CUSTOM".to_string(), "x".to_string())]);
        assert_eq!(e[2].ai, AiMode::Auto);
        assert_eq!(f.car_models(), vec!["a", "b"]);
        // extra_cfg.yml: hoofddocument en plugin-documenten apart.
        assert_eq!(f.extra_text, MAIN_YML);
        assert_eq!(f.plugin_docs, DOCS_YML);
        assert!(f.ai.enable_ai);
        assert_eq!(f.ai.max_player_count, 3);
        assert_eq!(f.ai.name_prefix, "Bot");
        assert_eq!(f.ai.ai_per_player_target_count, 10);
        assert_eq!(f.ai.max_speed_kph, 80.0);
        // CSP-track: map is het laatste deel.
        assert_eq!(f.track_content_dir(), t.path().join("content").join("tracks").join("t"));
        assert_eq!(f.ai_spline_dir(), f.track_content_dir().join("ai"));
        assert!(!f.has_ai_spline());
    }

    #[test]
    fn save_and_reload_roundtrip() {
        let t = fixture();
        let mut f = ServerFiles::load(t.path()).unwrap();
        let pw = f.settings.admin_password.clone();
        f.save().unwrap();
        assert!(f.fixes.is_empty());

        let ini = read(&t.join("cfg/server_cfg.ini"));
        // Commentaar in de ini blijft staan.
        assert!(ini.starts_with("; comment at top\n[SERVER]\nNAME=My Server\n"), "{ini}");
        assert!(ini.contains("CARS=a;b\n"));
        assert!(ini.contains(&format!("ADMIN_PASSWORD={pw}\n")));
        assert!(ini.contains("CUSTOM_KEY=keep me\n"));
        assert!(ini.contains("SUN_ANGLE=13\n"));
        assert!(ini.contains("TIME_OF_DAY_MULT=1.5\n"));
        assert!(ini.contains("[PRACTICE]\nNAME=Practice\nTIME=30\nIS_OPEN=0\n"));
        assert!(ini.contains("[CUSTOM_SECTION]\nFOO=bar\n"));

        let el = read(&t.join("cfg/entry_list.ini"));
        assert_eq!(
            el,
            "[CAR_0]\nMODEL=a\nSKIN=s1\nSPECTATOR_MODE=1\nDRIVERNAME=\nTEAM=\nGUID=\nBALLAST=50\nRESTRICTOR=abc\nAI=none\n\n\
             [CAR_1]\nMODEL=b\nSKIN=s2\nSPECTATOR_MODE=0\nDRIVERNAME=\nTEAM=\nGUID=\nBALLAST=0\nRESTRICTOR=0\nAI=fixed\nCUSTOM=x\n\n\
             [CAR_2]\nMODEL=a\nSKIN=\nSPECTATOR_MODE=0\nDRIVERNAME=\nTEAM=\nGUID=\nBALLAST=0\nRESTRICTOR=0\nAI=auto\n\n\
             [OTHER]\nX=1\n\n"
        );
        // Secties die geen CAR_n zijn ([OTHER]) blijven achter de CAR-secties staan; een onleesbare
        // RESTRICTOR blijft letterlijk staan zolang de waarde niet aangepast is.

        let yml = read(&t.join("cfg/extra_cfg.yml"));
        assert!(yml.ends_with(DOCS_YML), "plugin-documenten moeten letterlijk blijven:\n{yml}");
        assert!(yml.contains("\n---\n!RubberbandConfiguration\n"));
        for keep in ["# top comment\n", "  # ai comment\n", "CustomTop: 5 # inline\n", "EnablePlugins: [RubberbandPlugin]\n"] {
            assert!(yml.contains(keep), "{keep} ontbreekt:\n{yml}");
        }
        assert!(yml.contains("  MaxPlayerCount: 3\n"));
        assert!(yml.contains("IgnoreConfigurationErrors:\n  MissingCarChecksums: false\n  MissingTrackParams: false\n"));

        let again = ServerFiles::load(t.path()).unwrap();
        assert!(again.fixes.is_empty(), "{:?}", again.fixes);
        assert_eq!(again.settings.name, "My Server");
        assert_eq!(again.settings.admin_password, pw);
        assert_eq!(again.plugin_docs, DOCS_YML);
        assert_eq!(again.entries.len(), 3);
        assert_eq!(again.entries[1].extra, f.entries[1].extra);
        assert_eq!(again.ai.max_player_count, 3);

        // Nogmaals opslaan verandert niets meer.
        let before = crate::test_util::snapshot(t.path());
        let mut again = again;
        again.save().unwrap();
        assert_eq!(crate::test_util::snapshot(t.path()), before);
    }

    #[test]
    fn edits_end_up_in_files() {
        let t = fixture();
        let mut f = ServerFiles::load(t.path()).unwrap();
        f.settings.max_clients = 7;
        f.settings.register_to_lobby = true;
        f.settings.weather_graphics = "7_heavy_clouds".into();
        f.ai.enable_ai = false;
        f.ai.traffic_density = 0.75;
        f.ai.ignore_missing_car_checksums = true;
        f.entries.remove(1);
        f.entries[1].ai = AiMode::Fixed;
        f.server_ini.remove_section("PRACTICE");
        f.save().unwrap();
        let ini = read(&t.join("cfg/server_cfg.ini"));
        assert!(ini.contains("MAX_CLIENTS=7\n") && ini.contains("REGISTER_TO_LOBBY=1\n"));
        assert!(ini.contains("CARS=a\n"));
        assert!(ini.contains("[WEATHER_0]\nGRAPHICS=7_heavy_clouds\n"));
        // Practice uitgezet: niet opnieuw aangemaakt.
        assert!(!ini.contains("[PRACTICE]"));
        let yml = read(&t.join("cfg/extra_cfg.yml"));
        assert!(yml.contains("EnableAi: false\n"));
        assert!(yml.contains("  TrafficDensity: 0.75\n"));
        assert!(yml.contains("  MissingCarChecksums: true\n"));
        let el = read(&t.join("cfg/entry_list.ini"));
        assert!(el.contains("[CAR_1]\nMODEL=a\n") && !el.contains("[CAR_2]"));
        assert!(el.ends_with("[OTHER]\nX=1\n\n"));
        let again = ServerFiles::load(t.path()).unwrap();
        assert_eq!(again.entries[1].ai, AiMode::Fixed);
        assert_eq!(again.ai.traffic_density, 0.75);
        assert!(again.ai.ignore_missing_car_checksums);
    }

    #[test]
    fn edited_restrictor_replaces_raw_text() {
        let t = fixture();
        let mut f = ServerFiles::load(t.path()).unwrap();
        f.entries[0].restrictor = 20;
        f.save().unwrap();
        let el = read(&t.join("cfg/entry_list.ini"));
        assert!(el.contains("BALLAST=50\nRESTRICTOR=20\n"), "{el}");
    }

    #[test]
    fn missing_files_and_defaults() {
        let t = TempDir::new("srv_missing");
        assert!(ServerFiles::load(t.path()).err().unwrap().contains("server_cfg.ini"));
        put(&t.join("cfg/server_cfg.ini"), "[SERVER]\nADMIN_PASSWORD=x\n");
        let f = ServerFiles::load(t.path()).unwrap();
        assert!(f.fixes.is_empty());
        assert!(f.entries.is_empty());
        assert_eq!(f.settings.name, "AssettoServer");
        // Zonder extra_cfg.yml: de referentie van AssettoServer.
        assert_eq!(f.extra_text, EXTRA_CFG_REFERENCE);
        assert!(f.plugin_docs.is_empty());
        assert!(!f.ai.enable_ai);
    }

    #[test]
    fn reference_extra_cfg_survives_save_unchanged() {
        let t = TempDir::new("srv_ref");
        let mut f = ServerFiles::new_default(t.path(), "N", "trk", "");
        f.save().unwrap();
        // Gelijk aan de referentie, inclusief de regeleinden.
        assert_eq!(read(&t.join("cfg/extra_cfg.yml")), EXTRA_CFG_REFERENCE);
        let again = ServerFiles::load(t.path()).unwrap();
        assert!(again.fixes.is_empty());
        assert_eq!(again.settings.name, "N");
        assert_eq!(again.settings.track, "trk");
        assert_eq!(again.settings.admin_password, f.settings.admin_password);
        // Standaard-server_cfg: practice staat erin, CARS leeg.
        let ini = read(&t.join("cfg/server_cfg.ini"));
        assert!(ini.contains("[PRACTICE]\nNAME=Practice\nTIME=120\nIS_OPEN=1\n"));
        assert!(ini.contains("CARS=\n"));
    }

    #[test]
    fn welcome_message_file() {
        let t = TempDir::new("srv_welcome");
        let mut f = ServerFiles::new_default(t.path(), "N", "trk", "");
        f.welcome = "Hallo\nwereld".into();
        f.save().unwrap();
        assert_eq!(read(&t.join("cfg/welcome.txt")), "Hallo\nwereld");
        assert_eq!(f.server_ini.get("SERVER", "WELCOME_MESSAGE"), Some(WELCOME_DEFAULT));
        assert_eq!(ServerFiles::load(t.path()).unwrap().welcome, "Hallo\nwereld");

        // Pad buiten de servermap: met lege tekst blijft het staan en wordt niets geschreven.
        let outside = TempDir::new("srv_welcome_out");
        let other = outside.join("w.txt");
        f.server_ini.set("SERVER", "WELCOME_MESSAGE", other.to_string_lossy().to_string());
        f.welcome.clear();
        f.save().unwrap();
        assert!(!other.exists());
        assert_eq!(f.server_ini.get("SERVER", "WELCOME_MESSAGE"), Some(other.to_string_lossy().as_ref()));
        // Met tekst: terug naar cfg/welcome.txt binnen de servermap.
        f.welcome = "Nieuw".into();
        f.save().unwrap();
        assert!(!other.exists());
        assert_eq!(f.server_ini.get("SERVER", "WELCOME_MESSAGE"), Some(WELCOME_DEFAULT));
        assert_eq!(read(&t.join("cfg/welcome.txt")), "Nieuw");
    }

    #[test]
    fn details_id_edge_cases() {
        // Alleen een los laatste woord ` x:<id>` (witruimte ervoor, id tot het einde zonder witruimte).
        assert_eq!(strip_server_details_id("x:abc"), None);
        assert_eq!(strip_server_details_id("Server x:a-b").as_deref(), Some("Server"));
        assert_eq!(strip_server_details_id("Server\tx:ab_9").as_deref(), Some("Server"));
        assert_eq!(strip_server_details_id("Server  x:ab_9").as_deref(), Some("Server"));
        assert_eq!(strip_server_details_id("Box:1"), None);
        assert_eq!(strip_server_details_id("Track x: y"), None);
        assert_eq!(strip_server_details_id("Server x:abc "), None);
        // AssettoServer zelf (regex `x:\w+$`) weigert ook namen als "Max:power".
        assert!(assetto_reads_details_id("Max:power"));
        assert!(assetto_reads_details_id("Server x:ab_9"));
        assert!(!assetto_reads_details_id("Track x: y"));
        assert!(!assetto_reads_details_id("Server x:a-b"));
        assert!(!assetto_reads_details_id("Normale naam"));
    }

    #[test]
    fn ai_mode_and_helpers() {
        assert_eq!(AiMode::parse(" FIXED "), AiMode::Fixed);
        assert_eq!(AiMode::parse("Auto"), AiMode::Auto);
        assert_eq!(AiMode::parse(""), AiMode::None);
        for m in AiMode::ALL {
            assert_eq!(AiMode::parse(m.as_ini()), m);
        }
        assert_eq!(track_folder_name("csp/2144/../shuto"), "shuto");
        assert_eq!(track_folder_name("ks_vallelunga"), "ks_vallelunga");
        assert_eq!(trim_float(1.0), "1");
        assert_eq!(trim_float(0.125), "0.125");
        assert_eq!(trim_float(0.12345), "0.123");
        assert_eq!(trim_float(20.50), "20.5");
        let p = random_password();
        assert_eq!(p.len(), 12);
        assert!(p.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn has_ai_spline_checks_names() {
        let t = TempDir::new("srv_spline");
        let f = ServerFiles::new_default(t.path(), "N", "trk", "");
        put(&f.ai_spline_dir().join("pit_lane.ai"), "x");
        assert!(!f.has_ai_spline());
        put(&f.ai_spline_dir().join("FAST_LANE.AIP"), "x");
        assert!(f.has_ai_spline());
    }
}
