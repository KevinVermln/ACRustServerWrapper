//! Tab "Geavanceerd": alle opties uit extra_cfg.yml en server_cfg.ini, gegroepeerd.
//! Het schema (keys, standaardwaarden en uitleg) komt uit de referentie-extra_cfg.yml
//! die AssettoServer zelf genereert; de uitleg staat daar als commentaar boven elke key.

use crate::server::ini::Section;
use crate::server::{self, ServerFiles};
use crate::server::yaml_edit as yaml;
use eframe::egui::{self, Color32, RichText};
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
}


pub fn advanced_tab(ui: &mut egui::Ui, f: &mut ServerFiles, st: &mut AdvancedState) -> bool {
    sync_forms_into_raw(f);
    let mut changed = false;

    ui.horizontal_wrapped(|ui| {
        ui.label(t!("adv.search"));
        ui.add(egui::TextEdit::singleline(&mut st.filter).desired_width(220.0).hint_text(t!("adv.search_hint")));
        ui.checkbox(&mut st.only_changed, t!("adv.only_changed"));
        ui.separator();
        let cfg = f.folder.join("cfg");
        for file in ["server_cfg.ini", "entry_list.ini", "extra_cfg.yml"] {
            if ui.small_button(format!("📝 {file}")).on_hover_text(t!("adv.open_notepad")).clicked() {
                let _ = std::process::Command::new("notepad").arg(cfg.join(file)).spawn();
            }
        }
    });
    ui.label(
        RichText::new(t!("adv.intro"))
            .weak(),
    );
    ui.separator();

    let needle = st.filter.to_lowercase();
    let only_changed = st.only_changed;

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.heading("extra_cfg.yml");
        for group in YAML_GROUP_ORDER {
            let fields: Vec<&Field> = schema()
                .iter()
                .filter(|fl| yaml_group(fl) == *group)
                .filter(|fl| needle.is_empty() || fl.key().to_lowercase().contains(&needle) || fl.help.to_lowercase().contains(&needle))
                .filter(|fl| {
                    !only_changed
                        || yaml::get(&f.extra_text, &fl.path.iter().map(String::as_str).collect::<Vec<_>>())
                            .map(|v| v != fl.default.trim_matches('\''))
                            .unwrap_or(false)
                })
                .collect();
            if fields.is_empty() {
                continue;
            }
            egui::CollapsingHeader::new(format!("{} ({})", group_label(group), fields.len()))
                .id_source(("yaml_group", *group))
                .default_open(!needle.is_empty() || only_changed)
                .show(ui, |ui| {
                    egui::Grid::new(("yaml_grid", *group)).num_columns(3).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                        for fl in fields {
                            changed |= yaml_field_row(ui, f, fl);
                            ui.end_row();
                        }
                    });
                });
        }

        ui.add_space(12.0);
        ui.heading("server_cfg.ini");
        changed |= server_cfg_section(ui, f, &needle);
    });

    if changed {
        sync_raw_into_forms(f);
    }
    changed
}

pub(crate) fn yaml_field_row(ui: &mut egui::Ui, f: &mut ServerFiles, fl: &Field) -> bool {
    let path: Vec<&str> = fl.path.iter().map(String::as_str).collect();
    let present = yaml::get(&f.extra_text, &path);
    let mut value = present.clone().unwrap_or_else(|| fl.default.trim_matches('\'').to_string());
    let default_plain = fl.default.trim_matches('\'').to_string();
    let differs = value != default_plain;
    let mut new_value: Option<String> = None;

    let label = fl.path.last().unwrap().clone();
    let mut text = RichText::new(label);
    if differs {
        text = text.strong();
    }
    ui.label(text).on_hover_text(if fl.help.is_empty() { fl.key() } else { format!("{}\n\n{}", fl.key(), fl.help) });

    ui.horizontal(|ui| match fl.kind {
        Kind::Bool => {
            let mut b = value == "true";
            if ui.checkbox(&mut b, "").changed() {
                new_value = Some(if b { "true" } else { "false" }.to_string());
            }
        }
        Kind::Number => {
            let resp = ui.add(egui::TextEdit::singleline(&mut value).desired_width(90.0));
            let valid = value.trim().parse::<f64>().is_ok();
            if !valid {
                ui.colored_label(Color32::from_rgb(220, 80, 80), t!("adv.not_a_number"));
            }
            if resp.changed() && valid {
                new_value = Some(value.trim().to_string());
            }
        }
        Kind::Text => {
            // Meerregelig zodat lange waarden (URL's, beschrijvingen, lijsten) volledig leesbaar zijn.
            let resp = ui.add(egui::TextEdit::multiline(&mut value).desired_rows(1).desired_width(320.0));
            if resp.changed() {
                new_value = Some(format_text(&value.replace(['\r', '\n'], " ")));
            }
        }
    });

    ui.horizontal(|ui| {
        if differs && ui.small_button("↺").on_hover_text(t!("adv.reset_default", value = fl.default)).clicked() {
            new_value = Some(fl.default.clone());
        }
        ui.vertical(|ui| {
            ui.set_max_width(460.0);
            ui.add(egui::Label::new(RichText::new(&fl.help).size(12.0).weak()).wrap(true));
        });
    });

    if let Some(v) = new_value {
        f.extra_text = yaml::set(&f.extra_text, &path, &v);
        return true;
    }
    false
}

fn server_cfg_section(ui: &mut egui::Ui, f: &mut ServerFiles, needle: &str) -> bool {
    let mut changed = false;

    // [SERVER] in groepen
    let server_keys: Vec<(String, String)> = f
        .server_ini
        .section("SERVER")
        .map(|s| s.entries.clone())
        .unwrap_or_default();
    for group in SERVER_GROUP_ORDER {
        let keys: Vec<&(String, String)> = server_keys
            .iter()
            .filter(|(k, _)| server_key_info(k).0 == *group)
            .filter(|(k, _)| needle.is_empty() || k.to_lowercase().contains(needle) || server_key_info(k).1.to_lowercase().contains(needle))
            .collect();
        if keys.is_empty() {
            continue;
        }
        egui::CollapsingHeader::new(format!("[SERVER] {} ({})", group_label(group), keys.len()))
            .id_source(("srv_group", *group))
            .default_open(!needle.is_empty())
            .show(ui, |ui| {
                egui::Grid::new(("srv_grid", *group)).num_columns(3).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                    for (k, v) in keys {
                        let (_, help) = server_key_info(k);
                        ui.label(k.as_str()).on_hover_text(help);
                        let mut val = v.clone();
                        let managed = matches!(k.to_ascii_uppercase().as_str(), "TRACK" | "CONFIG_TRACK" | "CARS");
                        let resp = ui.add_enabled(!managed, egui::TextEdit::multiline(&mut val).desired_rows(1).desired_width(320.0));
                        if resp.changed() {
                            f.server_ini.set("SERVER", k, val.replace(['\r', '\n'], " "));
                            changed = true;
                        }
                        ui.vertical(|ui| {
                            ui.set_max_width(460.0);
                            ui.add(egui::Label::new(RichText::new(help).size(12.0).weak()).wrap(true));
                        });
                        ui.end_row();
                    }
                });
            });
    }

    // Overige secties: [PRACTICE], [QUALIFY], [RACE], [DYNAMIC_TRACK], [WEATHER_n], …
    let mut remove: Option<String> = None;
    let names: Vec<String> = f
        .server_ini
        .sections
        .iter()
        .map(|s| s.name.clone())
        .filter(|n| !n.eq_ignore_ascii_case("SERVER") && !n.is_empty())
        .collect();
    for name in names {
        let Some(sec) = f.server_ini.section(&name).cloned() else { continue };
        if !needle.is_empty()
            && !name.to_lowercase().contains(needle)
            && !sec.entries.iter().any(|(k, _)| k.to_lowercase().contains(needle))
        {
            continue;
        }
        egui::CollapsingHeader::new(format!("[{name}] ({})", sec.entries.len()))
            .id_source(("sec", name.clone()))
            .default_open(!needle.is_empty())
            .show(ui, |ui| {
                egui::Grid::new(("sec_grid", name.clone())).num_columns(2).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                    for (k, v) in &sec.entries {
                        ui.label(k.as_str());
                        let mut val = v.clone();
                        if ui.add(egui::TextEdit::multiline(&mut val).desired_rows(1).desired_width(320.0)).changed() {
                            f.server_ini.set(&name, k, val.replace(['\r', '\n'], " "));
                            changed = true;
                        }
                        ui.end_row();
                    }
                });
                let removable = name.starts_with("QUALIFY")
                    || name.starts_with("RACE")
                    || name.starts_with("BOOK")
                    || (name.starts_with("WEATHER_") && name != "WEATHER_0");
                if removable && ui.small_button(t!("adv.remove_section", name = name)).clicked() {
                    remove = Some(name.clone());
                }
            });
    }
    if let Some(name) = remove {
        f.server_ini.sections.retain(|s| s.name != name);
        changed = true;
    }

    ui.add_space(6.0);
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
            let n = (0..)
                .find(|i| f.server_ini.section(&format!("WEATHER_{i}")).is_none())
                .unwrap_or(1);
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
