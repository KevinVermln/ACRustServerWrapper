//! Tab "Geavanceerd": alle opties uit extra_cfg.yml en server_cfg.ini, gegroepeerd.
//! Het schema (keys, standaardwaarden en uitleg) komt uit de referentie-extra_cfg.yml
//! die AssettoServer zelf genereert; de uitleg staat daar als commentaar boven elke key.

use crate::server::ini::Section;
use crate::server::{self, ServerFiles};
use crate::server::yaml_edit as yaml;
use eframe::egui::{self, RichText};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Number,
    Text,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub path: Vec<String>,
    pub help: String,
    pub default: String,
    pub kind: Kind,
}

impl Field {
    pub fn key(&self) -> String {
        self.path.join(".")
    }
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Leest alle scalar-opties (niveau 0 en 1) uit de referentie.
fn parse_schema(text: &str) -> Vec<Field> {
    let lines: Vec<&str> = text.lines().collect();
    let mut fields = Vec::new();
    let mut comment: Vec<String> = Vec::new();
    let mut parent: Option<String> = None;

    for (i, raw) in lines.iter().enumerate() {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(c) = t.strip_prefix('#') {
            comment.push(c.trim().to_string());
            continue;
        }
        let ind = indent_of(raw);
        if t.starts_with('-') || ind > 2 {
            comment.clear();
            continue;
        }
        let Some((k, v)) = t.split_once(':') else {
            comment.clear();
            continue;
        };
        let (k, v) = (k.trim().to_string(), v.trim().to_string());
        // Heeft deze key een blok met kinderen eronder?
        let has_children = lines[i + 1..]
            .iter()
            .find(|l| {
                let lt = l.trim();
                !lt.is_empty() && !lt.starts_with('#')
            })
            .map(|l| indent_of(l) > ind || (indent_of(l) == ind && l.trim_start().starts_with('-')))
            .unwrap_or(false);

        if ind == 0 {
            parent = None;
            if v.is_empty() && has_children {
                parent = Some(k);
                comment.clear();
                continue;
            }
            fields.push(make_field(vec![k], &v, &comment));
        } else if let Some(p) = &parent {
            if !(v.is_empty() && has_children) {
                fields.push(make_field(vec![p.clone(), k], &v, &comment));
            }
        }
        comment.clear();
    }
    fields
}

fn make_field(path: Vec<String>, value: &str, comment: &[String]) -> Field {
    let kind = if value == "true" || value == "false" {
        Kind::Bool
    } else if !value.is_empty() && value.parse::<f64>().is_ok() {
        Kind::Number
    } else {
        Kind::Text
    };
    Field {
        path,
        help: comment.join(" "),
        default: value.to_string(),
        kind,
    }
}

pub fn schema() -> &'static [Field] {
    static SCHEMA: OnceLock<Vec<Field>> = OnceLock::new();
    SCHEMA.get_or_init(|| parse_schema(server::EXTRA_CFG_REFERENCE))
}

/// Groep voor een extra_cfg-optie.
fn yaml_group(f: &Field) -> &'static str {
    let top = f.path[0].as_str();
    if top == "AiParams" {
        let k = f.path[1].as_str();
        return if k.contains("Spawn") || k.contains("Overbooking") || k.contains("TargetCount") || k == "MaxPlayerCount" || k.contains("Density") {
            "AI: aantal en spawnen"
        } else if k.contains("Speed") || k.contains("Cornering") || k.contains("Acceleration") || k.contains("Deceleration") || k.contains("Rpm") {
            "AI: snelheid en rijgedrag"
        } else if k.contains("Distance") || k.contains("Radius") || k.contains("Offset") || k.contains("Lane") || k.contains("Camber") {
            "AI: afstanden en rijstroken"
        } else if k.contains("Collision") || k.contains("Obstacle") || k.contains("Afk") {
            "AI: botsingen en obstakels"
        } else {
            "AI: overig"
        };
    }
    if top == "IgnoreConfigurationErrors" {
        return "Configuratiefouten negeren";
    }
    if top == "UserGroups" {
        return "Beveiliging en toegang";
    }
    match top {
        "UseSteamAuth" | "ValidateDlcOwnership" | "MandatoryClientSecurityLevel" | "BlacklistUserGroup"
        | "WhitelistUserGroup" | "AdminUserGroup" | "UserGroupCommandPermissions" | "CorsAllowedOrigins"
        | "EnableAlternativeCarChecksums" => "Beveiliging en toegang",
        "EnableAntiAfk" | "MaxAfkTimeMinutes" | "AfkKickBehavior" | "MaxPing" | "MaxPingSeconds"
        | "PlayerLoadingTimeoutMinutes" | "PlayerChecksumTimeoutSeconds" => "Spelers, AFK en ping",
        "EnableRealTime" | "EnableWeatherFx" | "LockServerDate" | "RainTrackGripReductionPercent" | "ForceLights" => {
            "Weer, tijd en licht"
        }
        "NetworkBubbleDistance" | "OutsideNetworkBubbleRefreshRateHz" | "EnableUPnP" | "RconPort"
        | "EnableLegacyPluginInterface" | "EnableCustomUpdate" | "EnableUdpClientMessages" => "Netwerk",
        "EnableClientMessages" | "DebugClientMessages" | "ForceServerTrackParams" | "LoadingImageUrl"
        | "DebugWelcomeMessage" => "CSP en client",
        "EnableServerDetails" | "ServerDescription" => "Serverinfo in Content Manager",
        "EnablePlugins" => "Plugins",
        "EnableAi" => "AI: aan/uit",
        _ => "Overig",
    }
}

/// Schermnaam van een groep. De groepsnamen zelf (NL) zijn vaste id's voor volgorde en egui-id's.
fn group_label(group: &str) -> &'static str {
    match group {
        "Serverinfo in Content Manager" => t!("adv.group.server_info"),
        "Spelers, AFK en ping" => t!("adv.group.players"),
        "Beveiliging en toegang" => t!("adv.group.security"),
        "Weer, tijd en licht" => t!("adv.group.weather"),
        "Netwerk" => t!("adv.group.network"),
        "CSP en client" => t!("adv.group.csp"),
        "Plugins" => t!("adv.group.plugins"),
        "Configuratiefouten negeren" => t!("adv.group.ignore_errors"),
        "AI: aan/uit" => t!("adv.group.ai_onoff"),
        "AI: aantal en spawnen" => t!("adv.group.ai_spawn"),
        "AI: snelheid en rijgedrag" => t!("adv.group.ai_speed"),
        "AI: afstanden en rijstroken" => t!("adv.group.ai_distance"),
        "AI: botsingen en obstakels" => t!("adv.group.ai_collision"),
        "AI: overig" => t!("adv.group.ai_other"),
        "Algemeen" => t!("adv.group.general"),
        "Track en auto's" => t!("adv.group.track_cars"),
        "Regels en rijhulp" => t!("adv.group.rules"),
        "Stemmen en kicks" => t!("adv.group.voting"),
        "Tijd" => t!("adv.group.time"),
        "Sessies" => t!("adv.group.sessions"),
        _ => t!("adv.group.other"),
    }
}

const YAML_GROUP_ORDER: &[&str] = &[
    "Serverinfo in Content Manager",
    "Spelers, AFK en ping",
    "Beveiliging en toegang",
    "Weer, tijd en licht",
    "Netwerk",
    "CSP en client",
    "Plugins",
    "Configuratiefouten negeren",
    "AI: aan/uit",
    "AI: aantal en spawnen",
    "AI: snelheid en rijgedrag",
    "AI: afstanden en rijstroken",
    "AI: botsingen en obstakels",
    "AI: overig",
    "Overig",
];

/// Groep + korte uitleg voor keys in [SERVER] van server_cfg.ini.
fn server_key_info(key: &str) -> (&'static str, &'static str) {
    match key.to_ascii_uppercase().as_str() {
        "NAME" => ("Algemeen", t!("adv.key.name")),
        "PASSWORD" => ("Algemeen", t!("adv.key.password")),
        "ADMIN_PASSWORD" => ("Algemeen", t!("adv.key.admin_password")),
        "WELCOME_MESSAGE" => ("Algemeen", t!("adv.key.welcome_message")),
        "REGISTER_TO_LOBBY" => ("Algemeen", t!("adv.key.register_to_lobby")),
        "MAX_CLIENTS" => ("Algemeen", t!("adv.key.max_clients")),
        "TRACK" | "CONFIG_TRACK" | "CARS" => ("Track en auto's", t!("adv.key.managed")),
        "UDP_PORT" => ("Netwerk", t!("adv.key.udp_port")),
        "TCP_PORT" => ("Netwerk", t!("adv.key.tcp_port")),
        "HTTP_PORT" => ("Netwerk", t!("adv.key.http_port")),
        "CLIENT_SEND_INTERVAL_HZ" => ("Netwerk", t!("adv.key.send_interval")),
        "NUM_THREADS" => ("Netwerk", t!("adv.key.num_threads")),
        "SEND_BUFFER_SIZE" | "RECV_BUFFER_SIZE" => ("Netwerk", t!("adv.key.buffer")),
        "UDP_PLUGIN_LOCAL_PORT" | "UDP_PLUGIN_ADDRESS" | "AUTH_PLUGIN_ADDRESS" => {
            ("Netwerk", t!("adv.key.legacy_plugin"))
        }
        "ABS_ALLOWED" | "TC_ALLOWED" => ("Regels en rijhulp", t!("adv.key.abs_tc")),
        "STABILITY_ALLOWED" | "AUTOCLUTCH_ALLOWED" | "TYRE_BLANKETS_ALLOWED" | "FORCE_VIRTUAL_MIRROR" => {
            ("Regels en rijhulp", t!("adv.key.allowed"))
        }
        "FUEL_RATE" | "DAMAGE_MULTIPLIER" | "TYRE_WEAR_RATE" => ("Regels en rijhulp", t!("adv.key.percentage")),
        "ALLOWED_TYRES_OUT" => ("Regels en rijhulp", t!("adv.key.tyres_out")),
        "MAX_BALLAST_KG" => ("Regels en rijhulp", t!("adv.key.ballast")),
        "LEGAL_TYRES" => ("Regels en rijhulp", t!("adv.key.legal_tyres")),
        "MAX_CONTACTS_PER_KM" => ("Regels en rijhulp", t!("adv.key.contacts")),
        "START_RULE" => ("Regels en rijhulp", t!("adv.key.start_rule")),
        "RACE_GAS_PENALTY_DISABLED" => ("Regels en rijhulp", t!("adv.key.gas_penalty")),
        "KICK_QUORUM" | "VOTING_QUORUM" | "VOTE_DURATION" | "BLACKLIST_MODE" => {
            ("Stemmen en kicks", t!("adv.key.voting"))
        }
        "SUN_ANGLE" | "TIME_OF_DAY_MULT" => ("Tijd", t!("adv.key.sun")),
        _ => ("Sessies", t!("adv.key.session")),
    }
}

const SERVER_GROUP_ORDER: &[&str] = &["Algemeen", "Netwerk", "Track en auto's", "Regels en rijhulp", "Stemmen en kicks", "Tijd", "Sessies"];

fn is_safe_plain(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with([' ', '!', '&', '*', '|', '>', '\'', '"', '%', '@', '`', '#', ','])
        && !s.contains(": ")
        && !s.contains(" #")
        && !s.ends_with(' ')
}

fn format_text(s: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        return String::new();
    }
    // Flow-lijsten/maps zoals [A, B] of {} letterlijk laten.
    if (t.starts_with('[') && t.ends_with(']')) || (t.starts_with('{') && t.ends_with('}')) || is_safe_plain(t) {
        return t.to_string();
    }
    format!("'{}'", t.replace('\'', "''"))
}

/// Houdt de getypte formulieren (Server/AI) en de ruwe bestanden gelijk.
fn sync_forms_into_raw(f: &mut ServerFiles) {
    let models = f.car_models();
    server::apply_settings_to_ini(&mut f.server_ini, &f.settings, &models);
    f.extra_text = server::apply_ai_to_yaml(&f.extra_text, &f.ai);
}

fn sync_raw_into_forms(f: &mut ServerFiles) {
    f.settings = server::settings_from_ini(&f.server_ini);
    f.ai = server::ai_from_yaml(&f.extra_text);
}

/// "Race-achtig": sneller, later remmen, spawnt dichter vóór de speler en blijft langer in de buurt.
/// AssettoServer-AI blijft verkeer op een spline; echte rubberbanding kan niet met instellingen.
pub const RACE_PRESET: &[(&str, &str)] = &[
    ("MaxSpeedKph", "160"),
    ("RightLaneOffsetKph", "0"),
    ("MaxSpeedVariationPercent", "0.1"),
    ("CorneringSpeedFactor", "1"),
    ("CorneringBrakeDistanceFactor", "1.5"),
    ("CorneringBrakeForceFactor", "1"),
    ("DefaultAcceleration", "5"),
    ("DefaultDeceleration", "10"),
    ("MinAiSafetyDistanceMeters", "12"),
    ("MaxAiSafetyDistanceMeters", "25"),
    ("MinSpawnDistancePoints", "50"),
    ("MaxSpawnDistancePoints", "200"),
    ("SpawnSafetyDistanceToPlayerMeters", "60"),
    ("PlayerRadiusMeters", "400"),
    ("PlayerPositionOffsetMeters", "0"),
    ("MinCollisionStopTimeSeconds", "0"),
    ("MaxCollisionStopTimeSeconds", "1"),
    // Racen: een stilstaande auto niet na 5 s "door" rijden. Inhalen via een buurlijn lost een opstopping op.
    ("IgnoreObstaclesAfterSeconds", "20"),
];

/// Zet alle AiParams uit de preset (of alle standaardwaarden als `race` false is).
pub fn apply_ai_preset(f: &mut ServerFiles, race: bool) {
    f.extra_text = server::apply_ai_to_yaml(&f.extra_text, &f.ai);
    let keys: Vec<&str> = RACE_PRESET.iter().map(|(k, _)| *k).collect();
    for fl in schema().iter().filter(|fl| fl.path.len() == 2 && fl.path[0] == "AiParams") {
        let k = fl.path[1].as_str();
        if !keys.contains(&k) {
            continue;
        }
        let value = if race {
            RACE_PRESET.iter().find(|(pk, _)| *pk == k).map(|(_, v)| v.to_string()).unwrap()
        } else {
            fl.default.clone()
        };
        f.extra_text = yaml::set(&f.extra_text, &["AiParams", k], &value);
    }
    f.ai = server::ai_from_yaml(&f.extra_text);
}


/// Kant-en-klare AI-instellingen voor de tab AI. Elke preset zet alle `PRESET_KEYS`:
/// eerst de standaardwaarde, daarna de eigen waarden. Overige AiParams blijven staan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiPreset {
    Quiet,
    Busy,
    Chaos,
}

impl AiPreset {
    /// Racen zit niet bij de presets: dat is de race-modus van Rubberband AI (die zet `RACE_PRESET`).
    pub const ALL: [AiPreset; 3] = [AiPreset::Quiet, AiPreset::Busy, AiPreset::Chaos];

    pub fn values(self) -> &'static [(&'static str, &'static str)] {
        match self {
            AiPreset::Quiet => &[("AiPerPlayerTargetCount", "6"), ("TrafficDensity", "0.7"), ("MinAiSafetyDistanceMeters", "30"), ("MaxAiSafetyDistanceMeters", "90")],
            AiPreset::Busy => &[
                ("AiPerPlayerTargetCount", "20"),
                ("MaxSpeedKph", "100"),
                ("MinAiSafetyDistanceMeters", "15"),
                ("MaxAiSafetyDistanceMeters", "40"),
                ("MinSpawnDistancePoints", "60"),
                ("MaxSpawnDistancePoints", "300"),
                ("SpawnSafetyDistanceToPlayerMeters", "100"),
            ],
            AiPreset::Chaos => &[
                ("AiPerPlayerTargetCount", "25"),
                ("MaxSpeedKph", "170"),
                ("RightLaneOffsetKph", "0"),
                ("MaxSpeedVariationPercent", "0.3"),
                ("CorneringSpeedFactor", "1.1"),
                ("CorneringBrakeDistanceFactor", "1.2"),
                ("CorneringBrakeForceFactor", "1"),
                ("DefaultAcceleration", "6"),
                ("DefaultDeceleration", "10"),
                ("MinAiSafetyDistanceMeters", "6"),
                ("MaxAiSafetyDistanceMeters", "14"),
                ("MinSpawnDistancePoints", "40"),
                ("MaxSpawnDistancePoints", "160"),
                ("SpawnSafetyDistanceToPlayerMeters", "50"),
                ("PlayerRadiusMeters", "400"),
                ("PlayerPositionOffsetMeters", "0"),
                ("MinCollisionStopTimeSeconds", "0"),
                ("MaxCollisionStopTimeSeconds", "0"),
                ("IgnoreObstaclesAfterSeconds", "3"),
            ],
        }
    }
}

/// Alle keys die een preset aanraakt.
pub fn preset_keys() -> Vec<&'static str> {
    let mut keys: Vec<&str> = AiPreset::ALL.iter().flat_map(|p| p.values().iter().map(|(k, _)| *k)).collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

fn default_of(key: &str) -> String {
    ai_fields().find(|fl| fl.path[1] == key).map(|fl| fl.default.clone()).unwrap_or_default()
}

fn preset_value(p: AiPreset, key: &str) -> String {
    p.values().iter().find(|(k, _)| *k == key).map(|(_, v)| v.to_string()).unwrap_or_else(|| default_of(key))
}
/// Knoptekst en uitleg van een preset.
pub fn preset_text(p: AiPreset) -> (String, String) {
    match p {
        AiPreset::Quiet => (t!("ai.preset_quiet").into(), t!("ai.preset_quiet_hover").into()),
        AiPreset::Busy => (t!("ai.preset_busy").into(), t!("ai.preset_busy_hover").into()),
        AiPreset::Chaos => (t!("ai.preset_chaos").into(), t!("ai.preset_chaos_hover").into()),
    }
}


pub fn apply_preset(f: &mut ServerFiles, p: AiPreset) {
    f.extra_text = server::apply_ai_to_yaml(&f.extra_text, &f.ai);
    for k in preset_keys() {
        f.extra_text = yaml::set(&f.extra_text, &["AiParams", k], &preset_value(p, k));
    }
    f.ai = server::ai_from_yaml(&f.extra_text);
}

/// Welke preset nu precies geldt, als er een is.
pub fn active_preset(f: &ServerFiles) -> Option<AiPreset> {
    let text = server::apply_ai_to_yaml(&f.extra_text, &f.ai);
    let same = |a: &str, b: &str| match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(x), Ok(y)) => (x - y).abs() < 1e-9,
        _ => a.trim() == b.trim(),
    };
    AiPreset::ALL.into_iter().find(|p| {
        preset_keys().iter().all(|k| {
            let want = preset_value(*p, k);
            let have = yaml::get(&text, &["AiParams", k]).filter(|v| !v.trim().is_empty()).unwrap_or_else(|| default_of(k));
            same(&have, &want)
        })
    })
}

/// AiParams-velden voor de tab AI, in groepen. Velden die het formulier al toont, zitten er ook in.
pub fn ai_field_group(key: &str) -> &'static str {
    match key {
        "MaxSpeedKph" | "RightLaneOffsetKph" | "MaxSpeedVariationPercent" | "CorneringSpeedFactor" | "CorneringBrakeDistanceFactor"
        | "CorneringBrakeForceFactor" | "DefaultAcceleration" | "DefaultDeceleration" => "driving",
        "AiPerPlayerTargetCount" | "MaxAiTargetCount" | "TrafficDensity" | "HourlyTrafficDensity" | "MaxPlayerCount" | "TwoWayTraffic"
        | "WrongWayTraffic" | "LaneWidthMeters" => "amount",
        "MinAiSafetyDistanceMeters" | "MaxAiSafetyDistanceMeters" | "MinCollisionStopTimeSeconds" | "MaxCollisionStopTimeSeconds"
        | "IgnoreObstaclesAfterSeconds" | "IgnorePlayerObstacleSpheres" => "distance",
        "PlayerRadiusMeters" | "PlayerPositionOffsetMeters" | "PlayerAfkTimeoutSeconds" | "MaxPlayerDistanceToAiSplineMeters"
        | "MinSpawnDistancePoints" | "MaxSpawnDistancePoints" | "StateSpawnDistanceMeters" | "MinStateDistanceMeters"
        | "SpawnSafetyDistanceToPlayerMeters" | "MinSpawnProtectionTimeSeconds" | "MaxSpawnProtectionTimeSeconds" | "AiBehaviorUpdateIntervalHz" => "spawn",
        _ => "other",
    }
}

pub const AI_FIELD_GROUPS: [&str; 5] = ["driving", "amount", "distance", "spawn", "other"];

/// Alle losse AiParams-opties uit het schema.
/// AiParams die Rubberband AI in race-modus zelf zet of per auto overschrijft.
/// `physics`: of "auto-fysica aanpassen" aan staat (dan ook optrekken, remmen en bochten).
pub fn rubberband_manages(key: &str, physics: bool) -> bool {
    match key {
        "MaxSpeedKph" | "RightLaneOffsetKph" | "MaxSpeedVariationPercent" | "MinSpawnDistancePoints" | "MaxSpawnDistancePoints"
        | "SpawnSafetyDistanceToPlayerMeters" | "PlayerRadiusMeters" | "PlayerPositionOffsetMeters" | "IgnoreObstaclesAfterSeconds" | "LaneWidthMeters" => true,
        "DefaultAcceleration" | "DefaultDeceleration" | "CorneringSpeedFactor" | "CorneringBrakeDistanceFactor" | "CorneringBrakeForceFactor" => physics,
        _ => false,
    }
}

pub fn ai_fields() -> impl Iterator<Item = &'static Field> {
    schema().iter().filter(|fl| fl.path.len() == 2 && fl.path[0] == "AiParams" && fl.path[1] != "LaneCountSpecificOverrides")
}

#[derive(Default)]
pub struct AdvancedState {
    pub filter: String,
    pub only_changed: bool,
    /// Gekozen categorie links, bv. "yaml:Netwerk", "srv:Netwerk" of "sections".
    pub cat: String,
    /// Na een klik links tijdens zoeken: naar die kop scrollen.
    pub jump: bool,
}

/// Een categorie in de linkerkolom van de instellingenpagina.
#[derive(Clone, Copy, PartialEq)]
enum Cat {
    Yaml(&'static str),
    Srv(&'static str),
    Sections,
}

impl Cat {
    fn id(self) -> String {
        match self {
            Cat::Yaml(g) => format!("yaml:{g}"),
            Cat::Srv(g) => format!("srv:{g}"),
            Cat::Sections => "sections".into(),
        }
    }
    fn label(self) -> &'static str {
        match self {
            Cat::Yaml(g) | Cat::Srv(g) => group_label(g),
            Cat::Sections => t!("adv.cat.sections"),
        }
    }
    fn file(self) -> &'static str {
        match self {
            Cat::Yaml(_) => "extra_cfg.yml",
            Cat::Srv(_) => "server_cfg.ini [SERVER]",
            Cat::Sections => "server_cfg.ini",
        }
    }
}

/// Maakt van een sleutel een leesbare titel: "MaxAfkTimeMinutes" en "MAX_AFK" worden "Max AFK …".
fn humanize(key: &str) -> String {
    let key = key.replace("UPnP", "Upnp");
    let words: Vec<String> = if key.contains('_') || !key.chars().any(|c| c.is_lowercase()) {
        key.split('_').filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
    } else {
        let chars: Vec<char> = key.chars().collect();
        let mut words = Vec::new();
        let mut cur = String::new();
        for (i, &c) in chars.iter().enumerate() {
            if i > 0 && c.is_uppercase() {
                let prev = chars[i - 1];
                let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
                if (prev.is_lowercase() || prev.is_ascii_digit() || (prev.is_uppercase() && next_lower)) && !cur.is_empty() {
                    words.push(std::mem::take(&mut cur).to_lowercase());
                }
            }
            cur.push(c);
        }
        if !cur.is_empty() {
            words.push(cur.to_lowercase());
        }
        words
    };
    let words: Vec<String> = words
        .into_iter()
        .map(|w| match w.as_str() {
            "ai" | "csp" | "dlc" | "afk" | "udp" | "tcp" | "http" | "rcon" | "cors" | "url" | "abs" | "tc" | "id" | "cm" => w.to_uppercase(),
            "upnp" => "UPnP".into(),
            "hz" => "Hz".into(),
            _ => w,
        })
        .collect();
    let s = words.join(" ");
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

fn yaml_path(fl: &Field) -> Vec<&str> {
    fl.path.iter().map(String::as_str).collect()
}

/// Wijkt de waarde in extra_cfg.yml af van de standaard?
fn yaml_changed(f: &ServerFiles, fl: &Field) -> bool {
    yaml::get(&f.extra_text, &yaml_path(fl)).map(|v| v != fl.default.trim_matches('\'')).unwrap_or(false)
}

fn yaml_matches(f: &ServerFiles, fl: &Field, needle: &str, only_changed: bool) -> bool {
    (needle.is_empty()
        || fl.key().to_lowercase().contains(needle)
        || humanize(fl.path.last().unwrap()).to_lowercase().contains(needle)
        || fl.help.to_lowercase().contains(needle))
        && (!only_changed || yaml_changed(f, fl))
}

fn srv_keys(f: &ServerFiles) -> Vec<(String, String)> {
    f.server_ini.section("SERVER").map(|s| s.entries.clone()).unwrap_or_default()
}

fn srv_matches(k: &str, needle: &str) -> bool {
    needle.is_empty()
        || k.to_lowercase().contains(needle)
        || humanize(k).to_lowercase().contains(needle)
        || server_key_info(k).1.to_lowercase().contains(needle)
}

fn section_names(f: &ServerFiles) -> Vec<String> {
    f.server_ini
        .sections
        .iter()
        .map(|s| s.name.clone())
        .filter(|n| !n.eq_ignore_ascii_case("SERVER") && !n.is_empty())
        .collect()
}

fn section_matches(f: &ServerFiles, name: &str, needle: &str) -> bool {
    needle.is_empty()
        || name.to_lowercase().contains(needle)
        || f.server_ini.section(name).is_some_and(|s| s.entries.iter().any(|(k, _)| k.to_lowercase().contains(needle)))
}

const NAV_W: f32 = 220.0;
const CONTROL_W: f32 = 300.0;

pub fn advanced_tab(ui: &mut egui::Ui, f: &mut ServerFiles, st: &mut AdvancedState) -> bool {
    use crate::theme::{self, ph};
    sync_forms_into_raw(f);
    let mut changed = false;
    let p = theme::palette();
    let n_changed = schema().iter().filter(|fl| yaml_changed(f, fl)).count();

    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut st.filter)
                .desired_width(280.0)
                .hint_text(format!("{} {}", ph::MAGNIFYING_GLASS, t!("adv.search_hint"))),
        );
        ui.toggle_value(&mut st.only_changed, t!("adv.only_changed_n", n = n_changed))
            .on_hover_text(t!("adv.only_changed_hover"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let cfg = f.folder.join("cfg");
            for file in ["extra_cfg.yml", "entry_list.ini", "server_cfg.ini"] {
                if ui.small_button(format!("{} {file}", ph::NOTE_PENCIL)).on_hover_text(t!("adv.open_notepad")).clicked() {
                    let _ = std::process::Command::new("notepad").arg(cfg.join(file)).spawn();
                }
            }
        });
    });
    ui.label(theme::muted(t!("adv.intro")).size(12.0));
    ui.add_space(8.0);

    let needle = st.filter.trim().to_lowercase();
    let only = st.only_changed;
    let filtering = !needle.is_empty() || only;

    // (categorie, totaal, treffers, gewijzigd)
    let mut cats: Vec<(Cat, usize, usize, usize)> = Vec::new();
    for g in YAML_GROUP_ORDER {
        let all: Vec<&Field> = schema().iter().filter(|fl| yaml_group(fl) == *g).collect();
        if all.is_empty() {
            continue;
        }
        let hits = all.iter().filter(|fl| yaml_matches(f, fl, &needle, only)).count();
        let ch = all.iter().filter(|fl| yaml_changed(f, fl)).count();
        cats.push((Cat::Yaml(g), all.len(), hits, ch));
    }
    let keys = srv_keys(f);
    for g in SERVER_GROUP_ORDER {
        let all: Vec<&(String, String)> = keys.iter().filter(|(k, _)| server_key_info(k).0 == *g).collect();
        if all.is_empty() {
            continue;
        }
        let hits = if only { 0 } else { all.iter().filter(|(k, _)| srv_matches(k, &needle)).count() };
        cats.push((Cat::Srv(g), all.len(), hits, 0));
    }
    let secs = section_names(f);
    let hits = if only { 0 } else { secs.iter().filter(|n| section_matches(f, n, &needle)).count() };
    cats.push((Cat::Sections, secs.len(), hits, 0));
    if !cats.iter().any(|c| c.0.id() == st.cat) {
        st.cat = cats[0].0.id();
    }

    let height = ui.available_height();
    ui.horizontal_top(|ui| {
        // Linkerkolom: categorieën met het aantal opties (of treffers tijdens zoeken).
        ui.allocate_ui_with_layout(egui::vec2(NAV_W, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(NAV_W);
            egui::ScrollArea::vertical().id_source("adv_nav").auto_shrink([false, false]).show(ui, |ui| {
                let mut last_file = "";
                for (cat, total, hits, ch) in &cats {
                    let file = cat.file().split(' ').next().unwrap_or("");
                    if file != last_file {
                        if !last_file.is_empty() {
                            ui.add_space(8.0);
                        }
                        ui.label(RichText::new(file).monospace().size(11.0).color(p.muted_fg));
                        last_file = file;
                    }
                    let count = if filtering { *hits } else { *total };
                    let dim = filtering && *hits == 0;
                    if nav_item(ui, cat.label(), count, *ch > 0, st.cat == cat.id(), dim) {
                        st.cat = cat.id();
                        st.jump = filtering;
                    }
                }
            });
        });
        ui.add_space(16.0);
        // Rechts: de opties van de gekozen categorie, of alle treffers tijdens zoeken.
        // Eigen verticale laag: anders erft de scroll de horizontale rij en staan de opties naast elkaar.
        ui.vertical(|ui| {
        egui::ScrollArea::vertical().id_source("adv_body").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(1000.0));
            let show: Vec<Cat> = if filtering {
                cats.iter().filter(|c| c.2 > 0).map(|c| c.0).collect()
            } else {
                cats.iter().filter(|c| c.0.id() == st.cat).map(|c| c.0).collect()
            };
            if show.is_empty() {
                ui.add_space(16.0);
                ui.label(theme::muted(t!("adv.no_results")));
            }
            for cat in show {
                let h = ui.label(RichText::new(cat.label().to_uppercase()).font(theme::display(22.0)).color(p.foreground));
                if st.jump && cat.id() == st.cat {
                    h.scroll_to_me(Some(egui::Align::TOP));
                }
                ui.label(RichText::new(cat.file()).monospace().size(11.0).color(p.muted_fg));
                ui.add_space(4.0);
                changed |= match cat {
                    Cat::Yaml(g) => yaml_rows(ui, f, g, &needle, only),
                    Cat::Srv(g) => srv_rows(ui, f, g, &needle),
                    Cat::Sections => sections_body(ui, f, &needle),
                };
                ui.add_space(24.0);
            }
            st.jump = false;
        });
        });
    });

    if changed {
        sync_raw_into_forms(f);
    }
    changed
}

/// Regel in de linkerkolom: naam, aantal rechts, blauw bolletje als er iets gewijzigd is.
fn nav_item(ui: &mut egui::Ui, label: &str, count: usize, has_changes: bool, selected: bool, dim: bool) -> bool {
    let p = crate::theme::palette();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, crate::theme::RADIUS, p.muted);
        painter.rect_filled(egui::Rect::from_min_size(rect.min + egui::vec2(0.0, 7.0), egui::vec2(2.0, 16.0)), 1.0, p.signal);
    } else if resp.hovered() {
        painter.rect_filled(rect, crate::theme::RADIUS, p.muted.gamma_multiply(0.5));
    }
    let color = if dim { p.muted_fg.gamma_multiply(0.5) } else if selected { p.foreground } else { p.muted_fg };
    let text_rect = rect.shrink2(egui::vec2(12.0, 0.0));
    // Lange namen afknippen vóór het aantal.
    let label_clip = egui::Rect::from_min_max(text_rect.min, egui::pos2(text_rect.right() - 34.0, text_rect.max.y));
    painter.with_clip_rect(label_clip).text(text_rect.left_center(), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(13.0), color);
    painter.text(text_rect.right_center(), egui::Align2::RIGHT_CENTER, count.to_string(), egui::FontId::monospace(11.0), color);
    if has_changes {
        let w = painter.layout_no_wrap(count.to_string(), egui::FontId::monospace(11.0), color).size().x;
        painter.circle_filled(egui::pos2(text_rect.right() - w - 8.0, rect.center().y), 3.0, p.signal);
    }
    resp.clicked()
}

/// Eén instelling: titel met de sleutel klein ernaast, uitleg eronder, invoer rechts.
/// Een gewijzigde waarde krijgt een blauwe streep links; elke rij eindigt met een haarlijn.
fn setting_row(ui: &mut egui::Ui, title: &str, key: &str, help: &str, changed: bool, control: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    let p = crate::theme::palette();
    let mut out = false;
    let top = ui.cursor().top();
    let x = ui.max_rect().x_range();
    ui.add_space(4.0);
    ui.horizontal_top(|ui| {
        ui.add_space(12.0);
        let text_w = (ui.available_width() - CONTROL_W - 16.0).max(200.0);
        ui.allocate_ui_with_layout(egui::vec2(text_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(text_w);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(title).font(crate::theme::semibold(14.0)).color(p.foreground));
                ui.label(RichText::new(key).monospace().size(11.0).color(p.muted_fg));
            });
            if !help.is_empty() {
                ui.add(egui::Label::new(crate::theme::muted(help).size(12.0)).wrap(true));
            }
        });
        ui.add_space(16.0);
        ui.allocate_ui_with_layout(egui::vec2(CONTROL_W, 0.0), egui::Layout::left_to_right(egui::Align::Min), |ui| {
            out = control(ui);
        });
    });
    ui.add_space(4.0);
    let bottom = ui.cursor().top();
    let painter = ui.painter();
    if changed {
        painter.rect_filled(egui::Rect::from_x_y_ranges(x.min..=x.min + 3.0, top + 6.0..=bottom - 10.0), 1.5, p.signal);
    }
    painter.hline(x, bottom - 4.0, egui::Stroke::new(1.0_f32, p.border));
    out
}

fn yaml_rows(ui: &mut egui::Ui, f: &mut ServerFiles, group: &str, needle: &str, only: bool) -> bool {
    let fields: Vec<&Field> = schema().iter().filter(|fl| yaml_group(fl) == group && yaml_matches(f, fl, needle, only)).collect();
    let mut c = false;
    for fl in fields {
        let ch = yaml_changed(f, fl);
        let title = humanize(fl.path.last().unwrap());
        c |= setting_row(ui, &title, &fl.key(), &fl.help, ch, |ui| yaml_control(ui, f, fl));
    }
    c
}

fn srv_rows(ui: &mut egui::Ui, f: &mut ServerFiles, group: &str, needle: &str) -> bool {
    let keys: Vec<(String, String)> =
        srv_keys(f).into_iter().filter(|(k, _)| server_key_info(k).0 == group && srv_matches(k, needle)).collect();
    let mut c = false;
    for (k, v) in keys {
        let (_, help) = server_key_info(&k);
        let managed = matches!(k.to_ascii_uppercase().as_str(), "TRACK" | "CONFIG_TRACK" | "CARS");
        c |= setting_row(ui, &humanize(&k), &k, help, false, |ui| {
            let mut val = v.clone();
            if text_input(ui, &mut val, !managed).changed() {
                f.server_ini.set("SERVER", &k, val.replace(['\r', '\n'], " "));
                return true;
            }
            false
        });
    }
    c
}

/// Overige secties van server_cfg.ini: [PRACTICE], [RACE], [WEATHER_n], … plus sectie toevoegen.
fn sections_body(ui: &mut egui::Ui, f: &mut ServerFiles, needle: &str) -> bool {
    let p = crate::theme::palette();
    let mut changed = false;
    let mut remove: Option<String> = None;
    for name in section_names(f) {
        if !section_matches(f, &name, needle) {
            continue;
        }
        let Some(sec) = f.server_ini.section(&name).cloned() else { continue };
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("[{name}]")).monospace().size(13.0).color(p.foreground));
            let removable = name.starts_with("QUALIFY")
                || name.starts_with("RACE")
                || name.starts_with("BOOK")
                || (name.starts_with("WEATHER_") && name != "WEATHER_0");
            if removable && ui.add(crate::theme::destructive_button(t!("adv.remove_section", name = name)).small()).clicked() {
                remove = Some(name.clone());
            }
        });
        for (k, v) in &sec.entries {
            changed |= setting_row(ui, &humanize(k), k, "", false, |ui| {
                let mut val = v.clone();
                if text_input(ui, &mut val, true).changed() {
                    f.server_ini.set(&name, k, val.replace(['\r', '\n'], " "));
                    return true;
                }
                false
            });
        }
    }
    if let Some(name) = remove {
        f.server_ini.sections.retain(|s| s.name != name);
        changed = true;
    }

    ui.add_space(12.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(t!("adv.add_section"));
        let has_qualify = f.server_ini.section("QUALIFY").is_some();
        let has_race = f.server_ini.section("RACE").is_some();
        if !has_qualify && ui.small_button("[QUALIFY]").clicked() {
            add_section(f, "QUALIFY", &[("NAME", "Qualify"), ("TIME", "15"), ("IS_OPEN", "1")]);
            changed = true;
        }
        if !has_race && ui.small_button("[RACE]").clicked() {
            add_section(f, "RACE", &[("NAME", "Race"), ("LAPS", "10"), ("TIME", "0"), ("IS_OPEN", "1"), ("WAIT_TIME", "60")]);
            changed = true;
        }
        if ui.small_button("[WEATHER_n]").on_hover_text(t!("adv.weather_hint")).clicked() {
            let n = (0..).find(|i| f.server_ini.section(&format!("WEATHER_{i}")).is_none()).unwrap_or(1);
            add_section(
                f,
                &format!("WEATHER_{n}"),
                &[
                    ("GRAPHICS", "3_clear"),
                    ("BASE_TEMPERATURE_AMBIENT", "18"),
                    ("BASE_TEMPERATURE_ROAD", "6"),
                    ("VARIATION_AMBIENT", "2"),
                    ("VARIATION_ROAD", "1"),
                    ("WIND_BASE_SPEED_MIN", "0"),
                    ("WIND_BASE_SPEED_MAX", "0"),
                    ("WIND_BASE_DIRECTION", "0"),
                    ("WIND_VARIATION_DIRECTION", "0"),
                ],
            );
            changed = true;
        }
    });
    changed
}

/// Raster voor sleutel-waarde-rijen: sleutel, invoer, uitleg. De AI-tab gebruikt dit.
pub(crate) fn field_grid(id: impl std::hash::Hash) -> egui::Grid {
    egui::Grid::new(id).striped(true).spacing([16.0, 8.0]).min_row_height(28.0)
}

/// Breedte van de invoerkolom: getallen smal, tekst breed, zodat de kolommen recht staan.
const NUMBER_W: f32 = 120.0;
const TEXT_W: f32 = 280.0;

/// Sleutel in monospace; een gewijzigde waarde krijgt een blauw bolletje ervoor.
fn key_label(ui: &mut egui::Ui, key: &str, changed: bool, hover: String) {
    let p = crate::theme::palette();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(6.0, 14.0), egui::Sense::hover());
        if changed {
            ui.painter().circle_filled(rect.center(), 3.0, p.signal);
        }
        ui.label(RichText::new(key).monospace().color(if changed { p.foreground } else { p.muted_fg }))
            .on_hover_text(hover);
    });
}

/// Tekstveld: één regel, behalve als de waarde te lang is om in één regel te lezen.
fn text_input(ui: &mut egui::Ui, value: &mut String, enabled: bool) -> egui::Response {
    let edit = if value.chars().count() > 40 {
        egui::TextEdit::multiline(value).desired_rows(2)
    } else {
        egui::TextEdit::singleline(value)
    };
    ui.add_enabled(enabled, edit.desired_width(TEXT_W))
}

/// Uitleg in de derde kolom: grijs, klein, en niet breder dan de rest van het venster toelaat.
fn help_text(ui: &mut egui::Ui, help: &str) {
    let w = ui.available_width().clamp(240.0, 520.0);
    ui.allocate_ui(egui::vec2(w, 0.0), |ui| {
        ui.add(egui::Label::new(crate::theme::muted(help).size(12.0)).wrap(true));
    });
}

/// Rij in een raster (AI-tab): sleutel, invoer met herstel, uitleg.
pub(crate) fn yaml_field_row(ui: &mut egui::Ui, f: &mut ServerFiles, fl: &Field) -> bool {
    let differs = yaml_changed(f, fl);
    let label = fl.path.last().unwrap().clone();
    key_label(ui, &label, differs, if fl.help.is_empty() { fl.key() } else { format!("{}\n\n{}", fl.key(), fl.help) });
    let c = yaml_control(ui, f, fl);
    help_text(ui, &fl.help);
    c
}

/// Invoer voor één extra_cfg-optie plus de herstelknop als de waarde afwijkt; schrijft direct.
fn yaml_control(ui: &mut egui::Ui, f: &mut ServerFiles, fl: &Field) -> bool {
    let path = yaml_path(fl);
    let default_plain = fl.default.trim_matches('\'').to_string();
    let mut value = yaml::get(&f.extra_text, &path).unwrap_or_else(|| default_plain.clone());
    let differs = value != default_plain;
    let mut new_value: Option<String> = None;

    ui.horizontal(|ui| {
        match fl.kind {
            Kind::Bool => {
                let mut b = value == "true";
                if ui.checkbox(&mut b, "").changed() {
                    new_value = Some(if b { "true" } else { "false" }.to_string());
                }
            }
            Kind::Number => {
                let valid = value.trim().parse::<f64>().is_ok();
                let mut edit = egui::TextEdit::singleline(&mut value).desired_width(NUMBER_W).horizontal_align(egui::Align::Max);
                if !valid {
                    edit = edit.text_color(crate::theme::palette().destructive);
                }
                let resp = ui.add(edit);
                let resp = if valid { resp } else { resp.on_hover_text(t!("adv.not_a_number")) };
                if resp.changed() && value.trim().parse::<f64>().is_ok() {
                    new_value = Some(value.trim().to_string());
                }
            }
            Kind::Text => {
                if text_input(ui, &mut value, true).changed() {
                    new_value = Some(format_text(&value.replace(['\r', '\n'], " ")));
                }
            }
        }
        if differs && ui.small_button(crate::theme::ph::ARROW_COUNTER_CLOCKWISE).on_hover_text(t!("adv.reset_default", value = fl.default)).clicked() {
            new_value = Some(fl.default.clone());
        }
    });

    if let Some(v) = new_value {
        f.extra_text = yaml::set(&f.extra_text, &path, &v);
        return true;
    }
    false
}

fn add_section(f: &mut ServerFiles, name: &str, entries: &[(&str, &str)]) {
    let mut sec = Section::new(name);
    for (k, v) in entries {
        sec.set(k, *v);
    }
    f.server_ini.sections.push(sec);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn humanize_makes_readable_titles() {
        assert_eq!(humanize("MaxAfkTimeMinutes"), "Max AFK time minutes");
        assert_eq!(humanize("EnableUPnP"), "Enable UPnP");
        assert_eq!(humanize("MAX_CLIENTS"), "Max clients");
        assert_eq!(humanize("CLIENT_SEND_INTERVAL_HZ"), "Client send interval Hz");
        assert_eq!(humanize("AiPerPlayerTargetCount"), "AI per player target count");
    }

    #[test]
    fn schema_has_expected_fields() {
        let s = schema();
        let find = |k: &str| s.iter().find(|f| f.key() == k);
        let ai = find("EnableAi").expect("EnableAi");
        assert_eq!(ai.kind, Kind::Bool);
        assert!(ai.help.contains("AI traffic"));
        assert_eq!(find("AiParams.MaxSpeedKph").unwrap().kind, Kind::Number);
        assert_eq!(find("AiParams.NamePrefix").unwrap().kind, Kind::Text);
        assert!(find("IgnoreConfigurationErrors.MissingCarChecksums").is_some());
        // Blokken met kinderen zijn geen veld; de velden in CarSpecificOverrides ook niet.
        assert!(find("AiParams.CarSpecificOverrides").is_none());
        assert!(find("AiParams.Model").is_none());
        assert!(s.len() > 60, "aantal velden: {}", s.len());
    }

    #[test]
    fn race_preset_keys_exist_in_schema() {
        for (k, _) in RACE_PRESET {
            assert!(
                schema().iter().any(|f| f.path == ["AiParams", *k]),
                "AiParams.{k} staat niet in de referentie; AssettoServer kent hem mogelijk niet"
            );
        }
    }

    #[test]
    fn text_formatting() {
        assert_eq!(format_text("Traffic"), "Traffic");
        assert_eq!(format_text("Hallo: wereld"), "'Hallo: wereld'");
        assert_eq!(format_text("[A, B]"), "[A, B]");
        assert_eq!(format_text(""), "");
    }

    #[test]
    fn text_formatting_quotes() {
        assert_eq!(format_text("  spaces  "), "spaces");
        assert_eq!(format_text("it's"), "it's");
        assert_eq!(format_text("'quoted'"), "'''quoted'''");
        assert_eq!(format_text("a #b"), "'a #b'");
        assert_eq!(format_text("a#b"), "a#b");
        assert_eq!(format_text("*star"), "'*star'");
        assert_eq!(format_text("{}"), "{}");
        // Wat format_text schrijft, leest yaml_edit weer terug als de oorspronkelijke tekst.
        for s in ["Hallo: wereld", "'quoted'", "a #b", "*x", "plain"] {
            let t = crate::server::yaml_edit::set("K: ''\n", &["K"], &format_text(s));
            assert_eq!(crate::server::yaml_edit::get(&t, &["K"]).as_deref(), Some(s), "{t}");
        }
    }

    #[test]
    fn parse_schema_rules() {
        let text = "# help top\nTop: 1\n# block help\nBlock:\n  # child help\n  Child: true\n  Nested:\n    Deep: 1\n  List:\n  - a\n  Text: hi\nEmptyTop: \nListTop:\n- x\n";
        let s = parse_schema(text);
        let keys: Vec<String> = s.iter().map(|f| f.key()).collect();
        assert_eq!(keys, vec!["Top", "Block.Child", "Block.Text", "EmptyTop"]);
        assert_eq!(s[0].help, "help top");
        assert_eq!(s[0].kind, Kind::Number);
        assert_eq!(s[1].help, "child help");
        assert_eq!(s[1].kind, Kind::Bool);
        assert_eq!(s[2].kind, Kind::Text);
        assert_eq!(s[3].kind, Kind::Text);
        assert_eq!(s[3].default, "");
    }

    #[test]
    fn groups() {
        let f = |p: &[&str]| Field { path: p.iter().map(|s| s.to_string()).collect(), help: String::new(), default: String::new(), kind: Kind::Text };
        assert_eq!(yaml_group(&f(&["AiParams", "MaxSpeedKph"])), "AI: snelheid en rijgedrag");
        assert_eq!(yaml_group(&f(&["AiParams", "MaxPlayerCount"])), "AI: aantal en spawnen");
        assert_eq!(yaml_group(&f(&["AiParams", "LaneWidthMeters"])), "AI: afstanden en rijstroken");
        assert_eq!(yaml_group(&f(&["AiParams", "MinCollisionStopTimeSeconds"])), "AI: botsingen en obstakels");
        assert_eq!(yaml_group(&f(&["AiParams", "Debug"])), "AI: overig");
        assert_eq!(yaml_group(&f(&["ServerDescription"])), "Serverinfo in Content Manager");
        assert_eq!(yaml_group(&f(&["Whatever"])), "Overig");
        // Elke groep uit het schema staat in de volgorde-lijst (anders verschijnt hij niet in de tab).
        for fl in schema() {
            assert!(YAML_GROUP_ORDER.contains(&yaml_group(fl)), "{}", fl.key());
        }
        assert_eq!(server_key_info("max_clients").0, "Algemeen");
        assert_eq!(server_key_info("UNKNOWN").0, "Sessies");
        for k in ["NAME", "UDP_PORT", "CARS", "ABS_ALLOWED", "KICK_QUORUM", "SUN_ANGLE", "X"] {
            assert!(SERVER_GROUP_ORDER.contains(&server_key_info(k).0), "{k}");
        }
    }

    #[test]
    fn ai_preset_race_and_back() {
        let t = crate::test_util::TempDir::new("adv_preset");
        let mut f = ServerFiles::new_default(t.path(), "n", "t", "");
        let original = f.extra_text.clone();
        f.ai.max_player_count = 4;
        apply_ai_preset(&mut f, true);
        for (k, v) in RACE_PRESET {
            assert_eq!(yaml::get(&f.extra_text, &["AiParams", k]).as_deref(), Some(*v), "{k}");
        }
        // Formulierwaarden worden eerst weggeschreven en daarna opnieuw ingelezen.
        assert_eq!(f.ai.max_player_count, 4);
        assert_eq!(f.ai.max_speed_kph, 160.0);
        apply_ai_preset(&mut f, false);
        assert_eq!(f.ai.max_speed_kph, 80.0);
        // Terug naar standaard: zelfde tekst als de referentie, behalve het formulierveld.
        let expected = yaml::set(&original, &["AiParams", "MaxPlayerCount"], "4");
        assert_eq!(f.extra_text, server::apply_ai_to_yaml(&expected, &f.ai));
    }

    #[test]
    fn forms_and_raw_stay_in_sync() {
        let t = crate::test_util::TempDir::new("adv_sync");
        let mut f = ServerFiles::new_default(t.path(), "n", "t", "");
        f.entries.push(crate::server::EntrySlot::new("m", "", crate::server::AiMode::None));
        f.settings.max_clients = 3;
        f.ai.traffic_density = 0.5;
        sync_forms_into_raw(&mut f);
        assert_eq!(f.server_ini.get("SERVER", "MAX_CLIENTS"), Some("3"));
        assert_eq!(f.server_ini.get("SERVER", "CARS"), Some("m"));
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "TrafficDensity"]).as_deref(), Some("0.5"));
        f.server_ini.set("SERVER", "MAX_CLIENTS", "9");
        f.extra_text = yaml::set(&f.extra_text, &["EnableAi"], "true");
        sync_raw_into_forms(&mut f);
        assert_eq!(f.settings.max_clients, 9);
        assert!(f.ai.enable_ai);
        let mut g = ServerFiles::new_default(t.path(), "n", "t", "");
        add_section(&mut g, "RACE", &[("NAME", "Race"), ("LAPS", "10")]);
        assert_eq!(g.server_ini.get("RACE", "LAPS"), Some("10"));
    }

    #[test]
    fn presets_apply_and_are_recognised() {
        let mut f = ServerFiles::new_default(std::path::Path::new("does-not-exist"), "s", "t", "");
        f.ai.name_prefix = "Bot".into();
        for p in AiPreset::ALL {
            apply_preset(&mut f, p);
            assert_eq!(active_preset(&f), Some(p), "{p:?}");
            // Wat een preset niet aanraakt, blijft staan.
            assert_eq!(f.ai.name_prefix, "Bot");
        }
        apply_preset(&mut f, AiPreset::Chaos);
        assert_eq!(f.ai.max_speed_kph, 170.0);
        f.ai.max_speed_kph = 171.0;
        assert_eq!(active_preset(&f), None);
        // Elke preset-key bestaat in het schema.
        for k in preset_keys() {
            assert!(ai_fields().any(|fl| fl.path[1] == k), "{k}");
        }
        assert!(ai_fields().count() >= 40);
    }
}
