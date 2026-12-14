//! Tab voor RubberbandPlugin: modus (free roam / race), moeilijkheid, spawnen, spelerbewustzijn,
//! experimentele "Smarter AI", extra rijlijnen en autoprestaties.
//! De config staat als `!RubberbandConfiguration`-document in extra_cfg.yml.
//! Houd de presets gelijk aan plugins-src/RubberbandPlugin/Difficulty.cs.

use crate::content::ac_content::AcContent;
use crate::ai::ai_lanes;
use crate::ai::character::{AiCharacter, CarCategory, Character};
use crate::server::plugins::{self, RUBBERBAND};
use crate::server::{AiMode, ServerFiles};
use crate::theme;
use crate::server::yaml_edit as yaml;
use eframe::egui::{self, Color32, RichText};
use std::path::Path;

const TAG: &str = "RubberbandConfiguration";
const SNAPSHOT_PREFIX: &str = "# wrapper-traffic: ";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
    Expert,
    Impossible,
    Custom,
}

impl Difficulty {
    pub const ALL: [Difficulty; 6] = [
        Difficulty::Easy,
        Difficulty::Medium,
        Difficulty::Hard,
        Difficulty::Expert,
        Difficulty::Impossible,
        Difficulty::Custom,
    ];

    fn as_str(self) -> &'static str {
        match self {
            Difficulty::Easy => "Easy",
            Difficulty::Medium => "Medium",
            Difficulty::Hard => "Hard",
            Difficulty::Expert => "Expert",
            Difficulty::Impossible => "Impossible",
            Difficulty::Custom => "Custom",
        }
    }

    /// Naam in de UI (vertaald); as_str() blijft de vaste naam voor yaml en demo-marks.
    fn label(self) -> &'static str {
        match self {
            Difficulty::Easy => t!("rb.diff.easy"),
            Difficulty::Medium => t!("rb.diff.medium"),
            Difficulty::Hard => t!("rb.diff.hard"),
            Difficulty::Expert => t!("rb.diff.expert"),
            Difficulty::Impossible => t!("rb.diff.impossible"),
            Difficulty::Custom => t!("rb.diff.custom"),
        }
    }

    fn parse(s: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|d| d.as_str().eq_ignore_ascii_case(s.trim()))
            .unwrap_or(Difficulty::Medium)
    }

    fn explain(self) -> &'static str {
        match self {
            Difficulty::Easy => t!("rb.diff.explain_easy"),
            Difficulty::Medium => t!("rb.diff.explain_medium"),
            Difficulty::Hard => t!("rb.diff.explain_hard"),
            Difficulty::Expert => t!("rb.diff.explain_expert"),
            Difficulty::Impossible => t!("rb.diff.explain_impossible"),
            Difficulty::Custom => t!("rb.diff.explain_custom"),
        }
    }

    /// Gemiddeld aantal fouten per AI-auto per minuut (als Fouten aan staat).
    fn mistakes_per_minute(self) -> f32 {
        match self {
            Difficulty::Easy => 1.0,
            Difficulty::Medium => 0.45,
            Difficulty::Hard => 0.25,
            Difficulty::Expert => 0.12,
            Difficulty::Impossible => 0.0,
            Difficulty::Custom => 0.5,
        }
    }

    /// Middelpunt van agressie en voorzichtigheid per coureur (0..1), gelijk aan Difficulty.cs.
    fn personality(self) -> (f32, f32) {
        match self {
            Difficulty::Easy => (0.38, 0.70),
            Difficulty::Medium => (0.55, 0.55),
            Difficulty::Hard => (0.70, 0.45),
            Difficulty::Expert => (0.78, 0.38),
            Difficulty::Impossible => (0.90, 0.28),
            Difficulty::Custom => (0.50, 0.50),
        }
    }
}

/// Voorinstellingen die meerdere instellingen tegelijk zetten.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Profile {
    TrackDay,
    Race,
    Hotlap,
}

impl Profile {
    pub const ALL: [Profile; 3] = [Profile::TrackDay, Profile::Race, Profile::Hotlap];

    /// Vaste naam voor demo-marks; niet vertalen.
    fn id(self) -> &'static str {
        match self {
            Profile::TrackDay => "Track day",
            Profile::Race => "Race",
            Profile::Hotlap => "Hotlap",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Profile::TrackDay => t!("rb.profile.track_day"),
            Profile::Race => t!("rb.profile.race"),
            Profile::Hotlap => t!("rb.profile.hotlap"),
        }
    }

    fn explain(self) -> &'static str {
        match self {
            Profile::TrackDay => t!("rb.profile.explain_track_day"),
            Profile::Race => t!("rb.profile.explain_race"),
            Profile::Hotlap => t!("rb.profile.explain_hotlap"),
        }
    }

    /// Zet alle waarden van dit profiel. Spawn-AiParams zet de tab apart (apply_spawn).
    fn apply(self, s: &mut RubberbandSettings) {
        s.mistake_frequency = 1.0;
        s.brake_mistakes = true;
        s.traction_mistakes = true;
        s.yield_lane_change = true;
        s.strength = 1.0;
        match self {
            Profile::TrackDay => {
                s.difficulty = Difficulty::Easy;
                s.yielding = true;
                s.yield_distance_m = 50.0;
                s.yield_speed_diff_kph = 0.0;
                s.yield_slowdown_percent = 0.0;
                s.mistakes = true;
                s.slipstream = false;
                s.smart_overtaking = true;
                s.preferred_lanes = true;
                s.spawn_distance_m = 150.0;
                s.defend_players_percent = 0.0;
                s.defend_ai_percent = 15.0;
            }
            Profile::Race => {
                s.difficulty = Difficulty::Medium;
                s.yielding = false;
                s.yield_distance_m = 50.0;
                s.yield_speed_diff_kph = 0.0;
                s.yield_slowdown_percent = 0.0;
                s.mistakes = true;
                s.slipstream = true;
                s.smart_overtaking = true;
                s.preferred_lanes = true;
                s.spawn_distance_m = 80.0;
                s.defend_players_percent = 60.0;
                s.defend_ai_percent = 25.0;
            }
            Profile::Hotlap => {
                s.difficulty = Difficulty::Easy;
                s.yielding = true;
                s.yield_distance_m = 200.0;
                s.yield_speed_diff_kph = 0.0;
                s.yield_slowdown_percent = 40.0;
                s.mistakes = false;
                s.slipstream = false;
                s.smart_overtaking = true;
                s.preferred_lanes = false;
                s.spawn_distance_m = 300.0;
                s.defend_players_percent = 0.0;
                s.defend_ai_percent = 0.0;
            }
        }
    }

    /// Het profiel waar de huidige instellingen precies mee overeenkomen, anders None (aangepast).
    fn detect(s: &RubberbandSettings) -> Option<Profile> {
        Self::ALL.into_iter().find(|p| {
            let mut t = s.clone();
            p.apply(&mut t);
            t == *s
        })
    }
}

/// Zelfde waarden als de plugin (Difficulty.cs), inclusief Scherpte: (skill, boost%, slowdown%, blend, bocht, accel, rem).
fn preset(d: Difficulty, s: &RubberbandSettings) -> (f32, f32, f32, f32, f32, f32, f32) {
    let (skill, boost, slow, blend, corner, accel, brake) = base_preset(d, s);
    let k = sharpness(s);
    (
        skill * (1.0 + 0.05 * k),
        (boost + 15.0 * k).max(0.0),
        (slow * (1.0 - 0.5 * k)).max(0.0),
        blend,
        corner * (1.0 + 0.05 * k),
        accel * (1.0 + 0.10 * k),
        brake * (1.0 + 0.10 * k),
    )
}

/// Scherpte als fractie -0,5..1 (IntensityPercent / 100).
fn sharpness(s: &RubberbandSettings) -> f32 {
    (s.intensity_percent / 100.0).clamp(-0.5, 1.0)
}

/// Agressie en voorzichtigheid inclusief Scherpte, zoals de plugin.
fn personality_for(s: &RubberbandSettings) -> (f32, f32) {
    let (a, c) = s.difficulty.personality();
    let k = sharpness(s);
    ((a + 0.15 * k).clamp(0.0, 1.0), (c - 0.08 * k).clamp(0.0, 1.0))
}

/// Fouten per minuut inclusief Scherpte.
fn mistakes_for(s: &RubberbandSettings) -> f32 {
    (s.difficulty.mistakes_per_minute() * (1.0 - 0.6 * sharpness(s))).max(0.0)
}

fn base_preset(d: Difficulty, s: &RubberbandSettings) -> (f32, f32, f32, f32, f32, f32, f32) {
    match d {
        Difficulty::Easy => (0.92, 15.0, 35.0, 0.45, 0.96, 0.95, 0.95),
        Difficulty::Medium => (1.00, 25.0, 20.0, 0.65, 1.04, 1.06, 1.06),
        Difficulty::Hard => (1.05, 40.0, 10.0, 0.80, 1.09, 1.15, 1.15),
        Difficulty::Expert => (1.09, 50.0, 5.0, 0.90, 1.14, 1.25, 1.25),
        Difficulty::Impossible => (1.20, 70.0, 0.0, 1.00, 1.28, 1.45, 1.45),
        Difficulty::Custom => (
            s.custom_skill_percent / 100.0,
            s.max_boost_percent,
            s.max_slowdown_percent,
            s.player_speed_blend,
            s.custom_cornering,
            s.custom_accel,
            s.custom_braking,
        ),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CarPerf {
    pub model: String,
    pub power_hp: f32,
    pub weight_kg: f32,
    pub top_speed_kph: f32,
    pub grip: f32,
    /// Uit ui_car.json; None in oude configs (dan geschat uit de grip).
    pub category: Option<CarCategory>,
    /// Karakter van coureurs in deze auto; komt uit het globale AI-karakter (character.rs).
    pub character: Character,
}

impl Default for CarPerf {
    fn default() -> Self {
        Self {
            model: String::new(),
            power_hp: 0.0,
            weight_kg: 0.0,
            top_speed_kph: 0.0,
            grip: 1.0,
            category: None,
            character: Character::default(),
        }
    }
}

impl CarPerf {
    pub fn category(&self) -> CarCategory {
        self.category.unwrap_or_else(|| CarCategory::from_grip(self.grip))
    }
    fn known(&self) -> bool {
        self.power_hp > 0.0 && self.weight_kg > 0.0
    }
    fn pw(&self) -> f32 {
        if self.known() {
            (self.power_hp / self.weight_kg).clamp(0.03, 1.5)
        } else {
            0.176
        }
    }
    fn top_speed(&self) -> f32 {
        if self.top_speed_kph > 0.0 {
            self.top_speed_kph
        } else {
            200.0 * (self.pw() / 0.176).powf(1.0 / 3.0)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RubberbandSettings {
    pub enabled: bool,
    pub difficulty: Difficulty,
    pub group_average: bool,
    pub car_performance_weight: f32,
    pub strength: f32,
    pub custom_skill_percent: f32,
    pub max_boost_percent: f32,
    pub max_slowdown_percent: f32,
    pub player_speed_blend: f32,
    pub custom_cornering: f32,
    pub custom_accel: f32,
    pub custom_braking: f32,
    pub adjust_car_physics: bool,
    pub deadzone_m: f32,
    pub full_effect_m: f32,
    pub max_range_m: f32,
    pub only_blend_upwards: bool,
    pub ignore_oncoming: bool,
    pub min_speed_kph: f32,
    pub max_speed_kph: f32,
    pub max_change_kph_s: f32,
    pub log_interval_s: i32,
    pub player_awareness: bool,
    pub awareness_width_m: f32,
    pub awareness_lookahead_s: f32,
    pub smart_overtaking: bool,
    pub overtake_cooldown_s: f32,
    pub overtake_clearance_m: f32,
    pub slipstream: bool,
    pub slipstream_boost_percent: f32,
    pub slipstream_distance_m: f32,
    pub mistakes: bool,
    pub mistake_frequency: f32,
    pub brake_mistakes: bool,
    pub traction_mistakes: bool,
    pub corner_radius_m: f32,
    pub personality_spread: f32,
    pub aggression_multiplier: f32,
    /// Scherpte bovenop elk niveau, -50..100 %.
    pub intensity_percent: f32,
    pub chase_players: bool,
    pub chase_seconds: f32,
    pub chase_boost_percent: f32,
    pub chase_corner_percent: f32,
    pub chase_gap_m: f32,
    pub yielding: bool,
    pub yield_distance_m: f32,
    pub yield_speed_diff_kph: f32,
    pub yield_slowdown_percent: f32,
    pub yield_lane_change: bool,
    /// Optimal / Left / Right / AwayFromPlayer
    pub yield_side: String,
    pub learn_from_players: bool,
    pub persist_learning: bool,
    pub learned_headroom_pct: f32,
    pub learn_max_distance_m: f32,
    pub yield_close_m: f32,
    pub yield_close_factor: f32,
    pub yield_min_kph: f32,
    pub yield_clear_ahead_m: f32,
    pub yield_corner_lookahead_m: f32,
    pub smooth_lane_changes: bool,
    /// Duur van een wissel tot 100, 100-200, 200-300 en boven 300 km/h
    pub lane_change_s: [f32; 4],
    pub indicators: bool,
    pub ai_separation: bool,
    pub ai_side_gap_m: f32,
    pub realistic_corner_braking: bool,
    pub corner_brake_safety: f32,
    pub use_track_hints: bool,
    pub free_lateral: bool,
    pub yield_offset_m: f32,
    pub lateral_edge_margin_m: f32,
    /// AI extend: experimentele laag in de plugin, één hoofdschakelaar (uit = normale plugin)
    pub ai_extend: bool,
    pub obstacle_side_clearance_m: f32,
    pub anti_rear_end: bool,
    pub rear_end_closing_kph: f32,
    pub rear_end_distance_m: f32,
    pub follow_seconds: f32,
    pub spawn_at_player_speed: bool,
    pub spawn_match_s: f32,
    pub no_slowdown_m: f32,
    pub max_approach_kph: f32,
    pub require_overlap: bool,
    pub side_attack_boost_pct: f32,
    pub players_in_track_space: bool,
    pub no_move_under_braking: bool,
    pub line_discipline_pct: f32,
    pub mistake_recovery: bool,
    pub driver_types: bool,
    pub skill_rubberband: bool,
    pub rubberband_visibility: f32,
    pub debug_overlay: bool,
    pub director_enabled: bool,
    pub director_max_attackers: i32,
    pub director_group_gap_s: f32,
    pub director_pressure_cars: i32,
    pub director_cohesion_pct: f32,
    pub learn_overtake_spots: bool,
    pub overtake_spot_influence_pct: f32,
    pub overtake_explore_pct: f32,
    pub director_event_log: bool,
    pub learned_corner_boost: bool,
    pub learned_corner_boost_max_pct: f32,
    pub overtake_players: bool,
    pub defending: bool,
    pub defend_players_percent: f32,
    pub defend_ai_percent: f32,
    pub yellow_flags: bool,
    pub preferred_lanes: bool,
    pub return_to_lane_s: f32,
    pub spawn_distance_m: f32,
    pub extra_lanes: i32,
    pub lane_spacing_m: f32,
    pub cars: Vec<CarPerf>,
    /// Eigen namen voor de AI-auto's (`AiNames`), op volgorde van de entry list. Leeg = "Traffic N".
    pub ai_names: Vec<String>,
    /// AiParams van free roam, bewaard bij overschakelen naar race ("K=V;K=V").
    pub traffic_snapshot: Option<String>,
    /// Onbekende top-level regels blijven bewaard.
    pub extra: Vec<String>,
}

impl Default for RubberbandSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            difficulty: Difficulty::Medium,
            group_average: false,
            car_performance_weight: 1.0,
            strength: 1.0,
            custom_skill_percent: 96.0,
            max_boost_percent: 20.0,
            max_slowdown_percent: 25.0,
            player_speed_blend: 0.6,
            custom_cornering: 1.0,
            custom_accel: 1.0,
            custom_braking: 1.0,
            adjust_car_physics: true,
            deadzone_m: 15.0,
            full_effect_m: 250.0,
            max_range_m: 600.0,
            only_blend_upwards: true,
            ignore_oncoming: true,
            min_speed_kph: 30.0,
            max_speed_kph: 300.0,
            max_change_kph_s: 25.0,
            log_interval_s: 10,
            player_awareness: true,
            awareness_width_m: 3.5,
            awareness_lookahead_s: 1.5,
            smart_overtaking: false,
            overtake_cooldown_s: 6.0,
            overtake_clearance_m: 18.0,
            slipstream: false,
            slipstream_boost_percent: 6.0,
            slipstream_distance_m: 30.0,
            mistakes: false,
            mistake_frequency: 1.0,
            brake_mistakes: true,
            traction_mistakes: true,
            corner_radius_m: 90.0,
            personality_spread: 0.3,
            aggression_multiplier: 1.0,
            intensity_percent: 0.0,
            chase_players: true,
            chase_seconds: 30.0,
            chase_boost_percent: 20.0,
            chase_corner_percent: 6.0,
            chase_gap_m: 150.0,
            yielding: false,
            yield_distance_m: 50.0,
            yield_speed_diff_kph: 0.0,
            yield_slowdown_percent: 0.0,
            yield_lane_change: true,
            yield_side: "Optimal".into(),
            learn_from_players: true,
            persist_learning: true,
            learned_headroom_pct: 3.0,
            learn_max_distance_m: 3.0,
            yield_close_m: 10.0,
            yield_close_factor: 0.7,
            yield_min_kph: 60.0,
            yield_clear_ahead_m: 10.0,
            yield_corner_lookahead_m: 500.0,
            smooth_lane_changes: true,
            lane_change_s: LANE_CHANGE_DEFAULT,
            indicators: true,
            ai_separation: true,
            ai_side_gap_m: 2.4,
            realistic_corner_braking: true,
            corner_brake_safety: 0.85,
            use_track_hints: true,
            free_lateral: true,
            yield_offset_m: 2.0,
            lateral_edge_margin_m: 1.4,
            ai_extend: false,
            obstacle_side_clearance_m: 2.2,
            anti_rear_end: true,
            rear_end_closing_kph: 15.0,
            rear_end_distance_m: 20.0,
            follow_seconds: 0.5,
            spawn_at_player_speed: true,
            spawn_match_s: 6.0,
            no_slowdown_m: 150.0,
            max_approach_kph: 20.0,
            require_overlap: true,
            side_attack_boost_pct: 5.0,
            players_in_track_space: true,
            no_move_under_braking: true,
            line_discipline_pct: 100.0,
            mistake_recovery: true,
            driver_types: true,
            skill_rubberband: true,
            rubberband_visibility: 0.5,
            debug_overlay: false,
            director_enabled: true,
            director_max_attackers: 1,
            director_group_gap_s: 1.5,
            director_pressure_cars: 2,
            director_cohesion_pct: 2.0,
            learn_overtake_spots: true,
            overtake_spot_influence_pct: 50.0,
            overtake_explore_pct: 15.0,
            director_event_log: false,
            learned_corner_boost: true,
            learned_corner_boost_max_pct: 20.0,
            overtake_players: true,
            defending: true,
            defend_players_percent: 60.0,
            defend_ai_percent: 25.0,
            yellow_flags: true,
            preferred_lanes: false,
            return_to_lane_s: 8.0,
            spawn_distance_m: 0.0,
            extra_lanes: 0,
            lane_spacing_m: 3.0,
            cars: Vec::new(),
            ai_names: Vec::new(),
            traffic_snapshot: None,
            extra: Vec::new(),
        }
    }
}

/// Standaard wisselduur per snelheidsband, zoals AssettoCorsaRealisticTrackday.
pub const LANE_CHANGE_DEFAULT: [f32; 4] = [3.2, 4.0, 12.8, 32.0];

fn fmt(v: f32) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn bool_of(v: &str) -> bool {
    v.trim().eq_ignore_ascii_case("true")
}

/// Leest een YAML-scalar terug: "dubbel" (escapes van `helpers::yaml_quote`), 'enkel' of kaal.
fn yaml_unquote(v: &str) -> String {
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        let mut out = String::new();
        let mut chars = v[1..v.len() - 1].chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => {}
            }
        }
        out
    } else if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
        v[1..v.len() - 1].replace("''", "'")
    } else {
        v.to_string()
    }
}

impl RubberbandSettings {
    pub fn parse(body: &str) -> Self {
        let mut s = Self::default();
        let (mut in_cars, mut in_names) = (false, false);
        for line in body.lines() {
            let t = line.trim();
            if let Some(snap) = t.strip_prefix(SNAPSHOT_PREFIX.trim_end()) {
                s.traffic_snapshot = Some(snap.trim().to_string());
                continue;
            }
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            let indented = line.starts_with(' ') || line.starts_with('-');
            if in_names && indented {
                if let Some(item) = t.strip_prefix('-') {
                    s.ai_names.push(yaml_unquote(item.trim()));
                }
                continue;
            }
            in_names = false;
            if in_cars && indented {
                let (item_start, kv) = match t.strip_prefix('-') {
                    Some(rest) => (true, rest.trim()),
                    None => (false, t),
                };
                if item_start {
                    s.cars.push(CarPerf { model: String::new(), power_hp: 0.0, weight_kg: 0.0, top_speed_kph: 0.0, grip: 1.0, ..Default::default() });
                }
                if let (Some(car), Some((k, v))) = (s.cars.last_mut(), kv.split_once(':')) {
                    let v = v.trim().trim_matches('"').trim_matches('\'');
                    let n = v.parse::<f32>().unwrap_or(0.0);
                    match k.trim() {
                        "Model" => car.model = v.to_string(),
                        "PowerHp" => car.power_hp = n,
                        "WeightKg" => car.weight_kg = n,
                        "TopSpeedKph" => car.top_speed_kph = n,
                        "GripFactor" => car.grip = if n > 0.0 { n } else { 1.0 },
                        "Category" => car.category = CarCategory::parse(v),
                        "AggressionOffset" => car.character.aggression = n,
                        "CautionOffset" => car.character.caution = n,
                        "SkillOffsetPercent" => car.character.skill_pct = n,
                        _ => {}
                    }
                }
                continue;
            }
            in_cars = false;
            let Some((k, v)) = t.split_once(':') else { continue };
            let v = v.trim();
            let n = v.parse::<f32>().ok();
            let num = |field: &mut f32| {
                if let Some(x) = n {
                    *field = x;
                }
            };
            match k.trim() {
                "Enabled" => s.enabled = bool_of(v),
                "Difficulty" => s.difficulty = Difficulty::parse(v),
                "Mode" => s.group_average = v.eq_ignore_ascii_case("GroupAverage"),
                "CarPerformanceWeight" => num(&mut s.car_performance_weight),
                "Strength" => num(&mut s.strength),
                "CustomSkillPercent" => num(&mut s.custom_skill_percent),
                "MaxBoostPercent" => num(&mut s.max_boost_percent),
                "MaxSlowdownPercent" => num(&mut s.max_slowdown_percent),
                "PlayerSpeedBlend" => num(&mut s.player_speed_blend),
                "CustomCorneringMultiplier" => num(&mut s.custom_cornering),
                "CustomAccelerationMultiplier" => num(&mut s.custom_accel),
                "CustomBrakingMultiplier" => num(&mut s.custom_braking),
                "AdjustCarPhysics" => s.adjust_car_physics = bool_of(v),
                "DeadzoneMeters" => num(&mut s.deadzone_m),
                "FullEffectDistanceMeters" => num(&mut s.full_effect_m),
                "MaxRangeMeters" => num(&mut s.max_range_m),
                "OnlyBlendUpwards" => s.only_blend_upwards = bool_of(v),
                "IgnoreOncomingPlayers" => s.ignore_oncoming = bool_of(v),
                "MinSpeedKph" => num(&mut s.min_speed_kph),
                "MaxSpeedKph" => num(&mut s.max_speed_kph),
                "MaxChangeKphPerSecond" => num(&mut s.max_change_kph_s),
                "LogIntervalSeconds" => s.log_interval_s = n.map(|x| x as i32).unwrap_or(s.log_interval_s),
                "PlayerAwareness" => s.player_awareness = bool_of(v),
                "AwarenessWidthMeters" => num(&mut s.awareness_width_m),
                "AwarenessLookaheadSeconds" => num(&mut s.awareness_lookahead_s),
                "SmartOvertaking" => s.smart_overtaking = bool_of(v),
                "OvertakeCooldownSeconds" => num(&mut s.overtake_cooldown_s),
                "OvertakeClearanceMeters" => num(&mut s.overtake_clearance_m),
                "Slipstream" => s.slipstream = bool_of(v),
                "SlipstreamBoostPercent" => num(&mut s.slipstream_boost_percent),
                "SlipstreamDistanceMeters" => num(&mut s.slipstream_distance_m),
                "Mistakes" => s.mistakes = bool_of(v),
                "MistakeFrequency" => num(&mut s.mistake_frequency),
                "BrakeMistakes" => s.brake_mistakes = bool_of(v),
                "TractionMistakes" => s.traction_mistakes = bool_of(v),
                "CornerRadiusMeters" => num(&mut s.corner_radius_m),
                "PersonalitySpread" => num(&mut s.personality_spread),
                "AggressionMultiplier" => num(&mut s.aggression_multiplier),
                "IntensityPercent" => num(&mut s.intensity_percent),
                "ChasePlayers" => s.chase_players = bool_of(v),
                "ChaseSeconds" => num(&mut s.chase_seconds),
                "ChaseBoostPercent" => num(&mut s.chase_boost_percent),
                "ChaseCornerPercent" => num(&mut s.chase_corner_percent),
                "ChaseGapMeters" => num(&mut s.chase_gap_m),
                "Yielding" => s.yielding = bool_of(v),
                "YieldDistanceMeters" => num(&mut s.yield_distance_m),
                "YieldSpeedDifferenceKph" => num(&mut s.yield_speed_diff_kph),
                "YieldSlowdownPercent" => num(&mut s.yield_slowdown_percent),
                "YieldLaneChange" => s.yield_lane_change = bool_of(v),
                "YieldSide" => s.yield_side = v.to_string(),
                "LearnFromPlayers" => s.learn_from_players = bool_of(v),
                "PersistLearning" => s.persist_learning = bool_of(v),
                "LearnedSpeedHeadroomPercent" => num(&mut s.learned_headroom_pct),
                "LearnMaxDistanceMeters" => num(&mut s.learn_max_distance_m),
                "YieldCloseMeters" => num(&mut s.yield_close_m),
                "YieldCloseSpeedFactor" => num(&mut s.yield_close_factor),
                "YieldMinSpeedKph" => num(&mut s.yield_min_kph),
                "YieldClearAheadMeters" => num(&mut s.yield_clear_ahead_m),
                "YieldCornerLookaheadMeters" => num(&mut s.yield_corner_lookahead_m),
                "SmoothLaneChanges" => s.smooth_lane_changes = bool_of(v),
                "LaneChangeSeconds" => num(&mut s.lane_change_s[0]),
                "LaneChangeSeconds100" => num(&mut s.lane_change_s[1]),
                "LaneChangeSeconds200" => num(&mut s.lane_change_s[2]),
                "LaneChangeSeconds300" => num(&mut s.lane_change_s[3]),
                "Indicators" => s.indicators = bool_of(v),
                "AiSeparation" => s.ai_separation = bool_of(v),
                "AiSideGapMeters" => num(&mut s.ai_side_gap_m),
                "RealisticCornerBraking" => s.realistic_corner_braking = bool_of(v),
                "CornerBrakeSafety" => num(&mut s.corner_brake_safety),
                "UseTrackHints" => s.use_track_hints = bool_of(v),
                "FreeLateral" => s.free_lateral = bool_of(v),
                "YieldOffsetMeters" => num(&mut s.yield_offset_m),
                "LateralEdgeMarginMeters" => num(&mut s.lateral_edge_margin_m),
                "AiExtend" => s.ai_extend = bool_of(v),
                "ObstacleSideClearanceMeters" => num(&mut s.obstacle_side_clearance_m),
                "AntiRearEnd" => s.anti_rear_end = bool_of(v),
                "RearEndClosingKph" => num(&mut s.rear_end_closing_kph),
                "RearEndDistanceMeters" => num(&mut s.rear_end_distance_m),
                "FollowSeconds" => num(&mut s.follow_seconds),
                "SpawnAtPlayerSpeed" => s.spawn_at_player_speed = bool_of(v),
                "SpawnMatchSeconds" => num(&mut s.spawn_match_s),
                "NoSlowdownMeters" => num(&mut s.no_slowdown_m),
                "MaxApproachKph" => num(&mut s.max_approach_kph),
                "RequireOverlap" => s.require_overlap = bool_of(v),
                "SideAttackBoostPercent" => num(&mut s.side_attack_boost_pct),
                "PlayersInTrackSpace" => s.players_in_track_space = bool_of(v),
                "NoMoveUnderBraking" => s.no_move_under_braking = bool_of(v),
                "LineDisciplinePercent" => num(&mut s.line_discipline_pct),
                "MistakeRecovery" => s.mistake_recovery = bool_of(v),
                "DriverTypes" => s.driver_types = bool_of(v),
                "SkillRubberband" => s.skill_rubberband = bool_of(v),
                "RubberbandVisibility" => num(&mut s.rubberband_visibility),
                "DebugOverlay" => s.debug_overlay = bool_of(v),
                "DirectorEnabled" => s.director_enabled = bool_of(v),
                "DirectorMaxAttackersPerGroup" => s.director_max_attackers = n.map(|x| x as i32).unwrap_or(s.director_max_attackers),
                "DirectorGroupGapSeconds" => num(&mut s.director_group_gap_s),
                "DirectorPressureCars" => s.director_pressure_cars = n.map(|x| x as i32).unwrap_or(s.director_pressure_cars),
                "DirectorCohesionPercent" => num(&mut s.director_cohesion_pct),
                "LearnOvertakeSpots" => s.learn_overtake_spots = bool_of(v),
                "OvertakeSpotInfluencePercent" => num(&mut s.overtake_spot_influence_pct),
                "OvertakeExplorePercent" => num(&mut s.overtake_explore_pct),
                "DirectorEventLog" => s.director_event_log = bool_of(v),
                "LearnedCornerBoost" => s.learned_corner_boost = bool_of(v),
                "LearnedCornerBoostMaxPercent" => num(&mut s.learned_corner_boost_max_pct),
                "OvertakePlayers" => s.overtake_players = bool_of(v),
                "Defending" => s.defending = bool_of(v),
                "DefendPlayersPercent" => num(&mut s.defend_players_percent),
                "DefendAiPercent" => num(&mut s.defend_ai_percent),
                "YellowFlags" => s.yellow_flags = bool_of(v),
                "PreferredLanes" => s.preferred_lanes = bool_of(v),
                "ReturnToLaneSeconds" => num(&mut s.return_to_lane_s),
                "SpawnDistanceMeters" => num(&mut s.spawn_distance_m),
                "ExtraLanes" => s.extra_lanes = n.map(|x| x as i32).unwrap_or(0),
                "LaneSpacingMeters" => num(&mut s.lane_spacing_m),
                "Cars" => in_cars = true,
                "AiNames" => in_names = true, // "AiNames: []" leaves the list empty
                _ => s.extra.push(line.to_string()),
            }
        }
        s.clamp_ranges();
        s
    }

    /// Dezelfde grenzen als bij het schrijven, zodat de tab nooit waarden buiten het bereik toont.
    fn clamp_ranges(&mut self) {
        self.obstacle_side_clearance_m = self.obstacle_side_clearance_m.clamp(1.8, 4.0);
        self.rear_end_closing_kph = self.rear_end_closing_kph.clamp(5.0, 60.0);
        self.rear_end_distance_m = self.rear_end_distance_m.clamp(5.0, 60.0);
        self.follow_seconds = self.follow_seconds.clamp(0.3, 1.0);
        self.spawn_match_s = self.spawn_match_s.clamp(0.0, 20.0);
        self.no_slowdown_m = self.no_slowdown_m.clamp(0.0, 300.0);
        self.max_approach_kph = self.max_approach_kph.clamp(5.0, 60.0);
        self.side_attack_boost_pct = self.side_attack_boost_pct.clamp(0.0, 15.0);
        self.line_discipline_pct = self.line_discipline_pct.clamp(0.0, 100.0);
        self.rubberband_visibility = self.rubberband_visibility.clamp(0.0, 1.0);
        self.director_max_attackers = self.director_max_attackers.clamp(1, 3);
        self.director_group_gap_s = self.director_group_gap_s.clamp(0.5, 3.0);
        self.director_pressure_cars = self.director_pressure_cars.clamp(0, 5);
        self.director_cohesion_pct = self.director_cohesion_pct.clamp(0.0, 5.0);
        self.overtake_spot_influence_pct = self.overtake_spot_influence_pct.clamp(0.0, 100.0);
        self.overtake_explore_pct = self.overtake_explore_pct.clamp(0.0, 50.0);
    }

    pub fn to_yaml(&self) -> String {
        let b = |v: bool| if v { "true" } else { "false" };
        let mut o = vec!["# Ingesteld via de wrapper (tab Rubberband AI).".to_string()];
        if let Some(snap) = &self.traffic_snapshot {
            o.push(format!("{SNAPSHOT_PREFIX}{snap}"));
        }
        o.extend([
            format!("Enabled: {}", b(self.enabled)),
            format!("Difficulty: {}", self.difficulty.as_str()),
            format!("Mode: {}", if self.group_average { "GroupAverage" } else { "Nearest" }),
            format!("CarPerformanceWeight: {}", fmt(self.car_performance_weight)),
            format!("Strength: {}", fmt(self.strength)),
            format!("CustomSkillPercent: {}", fmt(self.custom_skill_percent)),
            format!("MaxBoostPercent: {}", fmt(self.max_boost_percent)),
            format!("MaxSlowdownPercent: {}", fmt(self.max_slowdown_percent)),
            format!("PlayerSpeedBlend: {}", fmt(self.player_speed_blend)),
            format!("CustomCorneringMultiplier: {}", fmt(self.custom_cornering)),
            format!("CustomAccelerationMultiplier: {}", fmt(self.custom_accel)),
            format!("CustomBrakingMultiplier: {}", fmt(self.custom_braking)),
            format!("AdjustCarPhysics: {}", b(self.adjust_car_physics)),
            format!("DeadzoneMeters: {}", fmt(self.deadzone_m)),
            format!("FullEffectDistanceMeters: {}", fmt(self.full_effect_m)),
            format!("MaxRangeMeters: {}", fmt(self.max_range_m)),
            format!("OnlyBlendUpwards: {}", b(self.only_blend_upwards)),
            format!("IgnoreOncomingPlayers: {}", b(self.ignore_oncoming)),
            format!("MinSpeedKph: {}", fmt(self.min_speed_kph)),
            format!("MaxSpeedKph: {}", fmt(self.max_speed_kph)),
            format!("MaxChangeKphPerSecond: {}", fmt(self.max_change_kph_s)),
            format!("LogIntervalSeconds: {}", self.log_interval_s),
            format!("PlayerAwareness: {}", b(self.player_awareness)),
            format!("AwarenessWidthMeters: {}", fmt(self.awareness_width_m)),
            format!("AwarenessLookaheadSeconds: {}", fmt(self.awareness_lookahead_s)),
            format!("SmartOvertaking: {}", b(self.smart_overtaking)),
            format!("OvertakeCooldownSeconds: {}", fmt(self.overtake_cooldown_s)),
            format!("OvertakeClearanceMeters: {}", fmt(self.overtake_clearance_m)),
            format!("Slipstream: {}", b(self.slipstream)),
            format!("SlipstreamBoostPercent: {}", fmt(self.slipstream_boost_percent)),
            format!("SlipstreamDistanceMeters: {}", fmt(self.slipstream_distance_m)),
            format!("Mistakes: {}", b(self.mistakes)),
            format!("MistakeFrequency: {}", fmt(self.mistake_frequency)),
            format!("BrakeMistakes: {}", b(self.brake_mistakes)),
            format!("TractionMistakes: {}", b(self.traction_mistakes)),
            format!("CornerRadiusMeters: {}", fmt(self.corner_radius_m)),
            format!("PersonalitySpread: {}", fmt(self.personality_spread)),
            format!("AggressionMultiplier: {}", fmt(self.aggression_multiplier)),
            format!("IntensityPercent: {}", fmt(self.intensity_percent)),
            format!("ChasePlayers: {}", b(self.chase_players)),
            format!("ChaseSeconds: {}", fmt(self.chase_seconds)),
            format!("ChaseBoostPercent: {}", fmt(self.chase_boost_percent)),
            format!("ChaseCornerPercent: {}", fmt(self.chase_corner_percent)),
            format!("ChaseGapMeters: {}", fmt(self.chase_gap_m)),
            format!("Yielding: {}", b(self.yielding)),
            format!("YieldDistanceMeters: {}", fmt(self.yield_distance_m)),
            format!("YieldSpeedDifferenceKph: {}", fmt(self.yield_speed_diff_kph)),
            format!("YieldSlowdownPercent: {}", fmt(self.yield_slowdown_percent)),
            format!("YieldLaneChange: {}", b(self.yield_lane_change)),
            format!("YieldSide: {}", self.yield_side),
            format!("LearnFromPlayers: {}", b(self.learn_from_players)),
            format!("PersistLearning: {}", b(self.persist_learning)),
            format!("LearnedSpeedHeadroomPercent: {}", fmt(self.learned_headroom_pct)),
            format!("LearnMaxDistanceMeters: {}", fmt(self.learn_max_distance_m)),
            format!("YieldCloseMeters: {}", fmt(self.yield_close_m)),
            format!("YieldCloseSpeedFactor: {}", fmt(self.yield_close_factor)),
            format!("YieldMinSpeedKph: {}", fmt(self.yield_min_kph)),
            format!("YieldClearAheadMeters: {}", fmt(self.yield_clear_ahead_m)),
            format!("YieldCornerLookaheadMeters: {}", fmt(self.yield_corner_lookahead_m)),
            format!("SmoothLaneChanges: {}", b(self.smooth_lane_changes)),
            format!("LaneChangeSeconds: {}", fmt(self.lane_change_s[0])),
            format!("LaneChangeSeconds100: {}", fmt(self.lane_change_s[1])),
            format!("LaneChangeSeconds200: {}", fmt(self.lane_change_s[2])),
            format!("LaneChangeSeconds300: {}", fmt(self.lane_change_s[3])),
            format!("Indicators: {}", b(self.indicators)),
            format!("AiSeparation: {}", b(self.ai_separation)),
            format!("AiSideGapMeters: {}", fmt(self.ai_side_gap_m)),
            format!("RealisticCornerBraking: {}", b(self.realistic_corner_braking)),
            format!("CornerBrakeSafety: {}", fmt(self.corner_brake_safety)),
            format!("UseTrackHints: {}", b(self.use_track_hints)),
            format!("FreeLateral: {}", b(self.free_lateral)),
            format!("YieldOffsetMeters: {}", fmt(self.yield_offset_m)),
            format!("LateralEdgeMarginMeters: {}", fmt(self.lateral_edge_margin_m)),
            format!("AiExtend: {}", b(self.ai_extend)),
            format!("ObstacleSideClearanceMeters: {}", fmt(self.obstacle_side_clearance_m.clamp(1.8, 4.0))),
            format!("AntiRearEnd: {}", b(self.anti_rear_end)),
            format!("RearEndClosingKph: {}", fmt(self.rear_end_closing_kph.clamp(5.0, 60.0))),
            format!("RearEndDistanceMeters: {}", fmt(self.rear_end_distance_m.clamp(5.0, 60.0))),
            format!("FollowSeconds: {}", fmt(self.follow_seconds.clamp(0.3, 1.0))),
            format!("SpawnAtPlayerSpeed: {}", b(self.spawn_at_player_speed)),
            format!("SpawnMatchSeconds: {}", fmt(self.spawn_match_s.clamp(0.0, 20.0))),
            format!("NoSlowdownMeters: {}", fmt(self.no_slowdown_m.clamp(0.0, 300.0))),
            format!("MaxApproachKph: {}", fmt(self.max_approach_kph.clamp(5.0, 60.0))),
            format!("RequireOverlap: {}", b(self.require_overlap)),
            format!("SideAttackBoostPercent: {}", fmt(self.side_attack_boost_pct.clamp(0.0, 15.0))),
            format!("PlayersInTrackSpace: {}", b(self.players_in_track_space)),
            format!("NoMoveUnderBraking: {}", b(self.no_move_under_braking)),
            format!("LineDisciplinePercent: {}", fmt(self.line_discipline_pct.clamp(0.0, 100.0))),
            format!("MistakeRecovery: {}", b(self.mistake_recovery)),
            format!("DriverTypes: {}", b(self.driver_types)),
            format!("SkillRubberband: {}", b(self.skill_rubberband)),
            format!("RubberbandVisibility: {}", fmt(self.rubberband_visibility.clamp(0.0, 1.0))),
            format!("DebugOverlay: {}", b(self.debug_overlay)),
            format!("DirectorEnabled: {}", b(self.director_enabled)),
            format!("DirectorMaxAttackersPerGroup: {}", self.director_max_attackers.clamp(1, 3)),
            format!("DirectorGroupGapSeconds: {}", fmt(self.director_group_gap_s.clamp(0.5, 3.0))),
            format!("DirectorPressureCars: {}", self.director_pressure_cars.clamp(0, 5)),
            format!("DirectorCohesionPercent: {}", fmt(self.director_cohesion_pct.clamp(0.0, 5.0))),
            format!("LearnOvertakeSpots: {}", b(self.learn_overtake_spots)),
            format!("OvertakeSpotInfluencePercent: {}", fmt(self.overtake_spot_influence_pct.clamp(0.0, 100.0))),
            format!("OvertakeExplorePercent: {}", fmt(self.overtake_explore_pct.clamp(0.0, 50.0))),
            format!("DirectorEventLog: {}", b(self.director_event_log)),
            format!("LearnedCornerBoost: {}", b(self.learned_corner_boost)),
            format!("LearnedCornerBoostMaxPercent: {}", fmt(self.learned_corner_boost_max_pct)),
            format!("OvertakePlayers: {}", b(self.overtake_players)),
            format!("Defending: {}", b(self.defending)),
            format!("DefendPlayersPercent: {}", fmt(self.defend_players_percent)),
            format!("DefendAiPercent: {}", fmt(self.defend_ai_percent)),
            format!("YellowFlags: {}", b(self.yellow_flags)),
            format!("PreferredLanes: {}", b(self.preferred_lanes)),
            format!("ReturnToLaneSeconds: {}", fmt(self.return_to_lane_s)),
            format!("SpawnDistanceMeters: {}", fmt(self.spawn_distance_m)),
            format!("ExtraLanes: {}", self.extra_lanes),
            format!("LaneSpacingMeters: {}", fmt(self.lane_spacing_m)),
        ]);
        let names: Vec<&str> = self.ai_names.iter().map(|n| n.trim()).filter(|n| !n.is_empty()).collect();
        if names.is_empty() {
            o.push("AiNames: []".into());
        } else {
            o.push("AiNames:".into());
            o.extend(names.iter().map(|n| format!("- {}", crate::app::helpers::yaml_quote(n))));
        }
        o.extend(self.extra.iter().cloned());
        if self.cars.is_empty() {
            o.push("Cars: []".into());
        } else {
            o.push("Cars:".into());
            for c in &self.cars {
                o.push(format!("- Model: {}", c.model));
                o.push(format!("  PowerHp: {}", fmt(c.power_hp)));
                o.push(format!("  WeightKg: {}", fmt(c.weight_kg)));
                o.push(format!("  TopSpeedKph: {}", fmt(c.top_speed_kph)));
                o.push(format!("  GripFactor: {}", fmt(c.grip)));
                if let Some(cat) = c.category {
                    o.push(format!("  Category: {}", cat.as_str()));
                }
                let ch = c.character.clamped();
                o.push(format!("  AggressionOffset: {}", fmt(ch.aggression)));
                o.push(format!("  CautionOffset: {}", fmt(ch.caution)));
                o.push(format!("  SkillOffsetPercent: {}", fmt(ch.skill_pct)));
            }
        }
        o.join("\n")
    }

    /// Neemt het globale AI-karakter over: persoonlijkheid en per auto het karakter (model, anders categorie).
    pub fn apply_character(&mut self, c: &AiCharacter) {
        self.personality_spread = c.personality_spread.clamp(0.0, 1.0);
        self.aggression_multiplier = c.aggression_multiplier.clamp(0.0, 2.0);
        self.driver_types = c.driver_types;
        for car in &mut self.cars {
            if car.category.is_none() {
                car.category = Some(car.category());
            }
            car.character = c.for_car(&car.model, car.category());
        }
    }

    pub fn load(f: &ServerFiles) -> Self {
        plugins::get_doc(&f.plugin_docs, TAG).map(|b| Self::parse(&b)).unwrap_or_default()
    }

    pub fn store(&self, f: &mut ServerFiles) {
        f.plugin_docs = plugins::set_doc(&f.plugin_docs, TAG, &self.to_yaml());
    }

    fn car(&self, model: &str) -> Option<&CarPerf> {
        self.cars.iter().find(|c| c.model.eq_ignore_ascii_case(model))
    }
}

/// Zet het globale AI-karakter in de plugin-config van een server met de plugin aan. True als er iets veranderde.
pub fn sync_character(f: &mut ServerFiles, c: &AiCharacter) -> bool {
    if !plugins::is_enabled(f, RUBBERBAND) {
        return false;
    }
    let before = RubberbandSettings::load(f);
    let mut s = before.clone();
    s.apply_character(c);
    if s == before && plugins::get_doc(&f.plugin_docs, TAG).is_some() {
        return false;
    }
    s.store(f);
    true
}

// ---------- Modus: free roam / race ----------

/// AiParams die race-modus verandert (preset + spawnen + rijbaanbreedte); die bewaren we voor free roam.
fn race_keys() -> Vec<&'static str> {
    let mut keys: Vec<&str> = crate::server::advanced::RACE_PRESET.iter().map(|(k, _)| *k).collect();
    keys.push("LaneWidthMeters");
    keys
}

fn snapshot_traffic(f: &ServerFiles) -> String {
    race_keys()
        .into_iter()
        .filter_map(|k| yaml::get(&f.extra_text, &["AiParams", k]).map(|v| format!("{k}={v}")))
        .collect::<Vec<_>>()
        .join(";")
}

fn restore_traffic(f: &mut ServerFiles, snapshot: &str) {
    for kv in snapshot.split(';') {
        if let Some((k, v)) = kv.split_once('=') {
            f.extra_text = yaml::set(&f.extra_text, &["AiParams", k.trim()], v.trim());
        }
    }
    f.ai = crate::server::ai_from_yaml(&f.extra_text);
}

/// Zet spawn-afstand om naar AiParams. `spacing` = meters per splinepunt.
pub(crate) fn apply_spawn(f: &mut ServerFiles, distance_m: f32, spacing: f32) {
    if distance_m <= 0.0 {
        return;
    }
    // Bewust breed venster (tot 3× de afstand): een smal venster vlak voor de speler
    // gaf onrealistisch snelle AI, omdat die op volle snelheid spawnt en de plugin hem
    // daarna nog bijstuurt. Getest en teruggedraaid op 2026-11-22.
    let points = (distance_m / spacing.max(0.3)).round().max(5.0) as i64;
    let max_points = (points * 3).max(points + 50);
    let safety = (distance_m * 0.7).clamp(20.0, 150.0);
    f.extra_text = yaml::set(&f.extra_text, &["AiParams", "MinSpawnDistancePoints"], &points.to_string());
    f.extra_text = yaml::set(&f.extra_text, &["AiParams", "MaxSpawnDistancePoints"], &max_points.to_string());
    f.extra_text = yaml::set(&f.extra_text, &["AiParams", "SpawnSafetyDistanceToPlayerMeters"], &fmt(safety));
    let behind = keep_behind_m(f).unwrap_or(DEFAULT_KEEP_BEHIND_M);
    apply_keep_zone(f, distance_m, behind);
}

/// Standaard: auto's achter je blijven tot 150 m bestaan (inhalen terug is dan nog mogelijk).
pub(crate) const DEFAULT_KEEP_BEHIND_M: f32 = 150.0;

/// Hoe ver vóór je de AI blijft bestaan: ruim voorbij het verste spawnpunt (3× de spawnafstand).
fn keep_ahead_m(distance_m: f32) -> f32 {
    (distance_m * 4.0).max(300.0)
}

/// "Pizzavorm": AssettoServer houdt AI binnen PlayerRadiusMeters rond een punt dat
/// PlayerPositionOffsetMeters vóór je ligt (in je rijrichting). Vooruit blijft de AI dus tot
/// radius + offset bestaan, achter je tot radius − offset. Achter je kom je niet meer terug,
/// dus daar mag hij eerder weg; zo komen er sneller nieuwe auto's vóór je.
pub(crate) fn apply_keep_zone(f: &mut ServerFiles, distance_m: f32, behind_m: f32) {
    let ahead = keep_ahead_m(distance_m);
    let behind = behind_m.clamp(30.0, ahead);
    let radius = (ahead + behind) / 2.0;
    let offset = (ahead - behind) / 2.0;
    f.extra_text = yaml::set(&f.extra_text, &["AiParams", "PlayerRadiusMeters"], &fmt(radius.round()));
    f.extra_text = yaml::set(&f.extra_text, &["AiParams", "PlayerPositionOffsetMeters"], &fmt(offset.round()));
}

/// Huidige afstand achter je waarop AI verdwijnt (radius − offset), als die in de config staat.
pub(crate) fn keep_behind_m(f: &ServerFiles) -> Option<f32> {
    let r: f32 = yaml::get(&f.extra_text, &["AiParams", "PlayerRadiusMeters"])?.trim().parse().ok()?;
    let o: f32 = yaml::get(&f.extra_text, &["AiParams", "PlayerPositionOffsetMeters"])
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0.0);
    // Oude race-config (offset 0, radius 300+) telt niet als bewuste keuze: dan de nieuwe standaard.
    if o == 0.0 {
        return None;
    }
    Some(r - o)
}

fn switch_to_race(f: &mut ServerFiles, s: &mut RubberbandSettings, spacing: f32) {
    if s.traffic_snapshot.is_none() {
        s.traffic_snapshot = Some(snapshot_traffic(f));
    }
    crate::server::advanced::apply_ai_preset(f, true);
    if s.spawn_distance_m <= 0.0 {
        s.spawn_distance_m = 80.0;
    }
    apply_spawn(f, s.spawn_distance_m, spacing);
    if s.extra_lanes > 0 {
        f.extra_text = yaml::set(&f.extra_text, &["AiParams", "LaneWidthMeters"], &fmt(s.lane_spacing_m));
    }
    f.ai = crate::server::ai_from_yaml(&f.extra_text);
}

/// Wat de eenvoudige weergave toont: geen AI, verkeer (free roam) of tegenstanders (Rubberband AI).
#[derive(Clone, Copy, PartialEq, Debug)]
enum EasyMode {
    NoAi,
    Traffic,
    Race,
}

fn easy_mode(f: &ServerFiles) -> EasyMode {
    if plugins::is_enabled(f, RUBBERBAND) {
        EasyMode::Race
    } else if f.ai.enable_ai && crate::server::ai_switch::ai_count(f) > 0 {
        EasyMode::Traffic
    } else {
        EasyMode::NoAi
    }
}

/// `f.ai` in extra_cfg zetten, zodat een latere `ai_from_yaml` de wijziging niet terugdraait.
fn commit_ai(f: &mut ServerFiles) {
    f.extra_text = crate::server::apply_ai_to_yaml(&f.extra_text, &f.ai);
}

/// Alle AI-plekken mogen rond één speler rijden (anders blijft een deel van de AI ongebruikt).
fn sync_per_player(f: &mut ServerFiles) {
    f.ai.ai_per_player_target_count = crate::server::ai_switch::ai_count(f).max(1) as u32;
    commit_ai(f);
}

/// Wisselen tussen Geen AI, Verkeer en Tegenstanders. Geeft een melding terug.
fn set_easy_mode(f: &mut ServerFiles, s: &mut RubberbandSettings, template: &Path, spacing: Option<f32>, to: EasyMode) -> Option<(String, bool)> {
    use crate::server::ai_switch;
    let leave_race = |f: &mut ServerFiles, s: &mut RubberbandSettings| {
        if plugins::is_enabled(f, RUBBERBAND) {
            switch_to_free_roam(f, s);
            plugins::set_enabled(f, RUBBERBAND, false);
        }
    };
    match to {
        EasyMode::NoAi => {
            leave_race(f, s);
            ai_switch::turn_off(f);
            commit_ai(f);
            None
        }
        EasyMode::Traffic => {
            leave_race(f, s);
            if !f.ai.enable_ai || ai_switch::ai_count(f) == 0 {
                ai_switch::turn_on(f);
            }
            // turn_on zet een eerder aangezette Rubberband terug; verkeer is zonder.
            leave_race(f, s);
            commit_ai(f);
            None
        }
        EasyMode::Race => {
            let msg = enter_race(f, s, template, plugins::is_installed(&f.folder, RUBBERBAND), spacing);
            if plugins::is_enabled(f, RUBBERBAND) {
                // Eerste keer (of nog geen profiel): meteen het profiel Race, niet "aangepast".
                if Profile::detect(s).is_none() {
                    Profile::Race.apply(s);
                    apply_spawn(f, s.spawn_distance_m, spacing.unwrap_or(2.0));
                    f.ai = crate::server::ai_from_yaml(&f.extra_text);
                }
                sync_per_player(f);
            }
            msg
        }
    }
}

/// Inhaalstroken (2 extra rijlijnen) maken of weghalen. Lukt maken nu niet (rijlijn nog niet in de
/// servermap), dan doet de start het alsnog.
fn set_overtake_lanes(f: &mut ServerFiles, s: &mut RubberbandSettings, on: bool) -> (String, bool) {
    s.extra_lanes = if on { 2 } else { 0 };
    if on {
        f.extra_text = yaml::set(&f.extra_text, &["AiParams", "LaneWidthMeters"], &fmt(s.lane_spacing_m));
    }
    let track_dir = f.track_content_dir();
    match ai_lanes::generate(&track_dir, &f.settings.config_track, s.extra_lanes as usize, s.lane_spacing_m) {
        Ok(msg) => (msg, true),
        Err(_) if on => (t!("rb.easy.lanes_at_start").to_string(), true),
        Err(e) => (e, false),
    }
}

/// Eenvoudige weergave: één kaart met de soort AI, het aantal, de belangrijkste keuzes en een checklist.
/// Alles wat hier gebeurt, kan ook in Geavanceerd (dezelfde instellingen).
fn easy_view(
    ui: &mut egui::Ui,
    f: &mut ServerFiles,
    s: &mut RubberbandSettings,
    ac: &AcContent,
    template: &Path,
    spacing: Option<f32>,
    out: &mut TabOut,
) {
    use crate::server::ai_switch;
    let p = theme::palette();
    theme::card(ui, t!("rb.easy.title"), |ui| {
        let mut mode = easy_mode(f);
        let old = mode;
        theme::tabs(
            ui,
            &mut mode,
            &[
                (EasyMode::NoAi, t!("rb.easy.mode_none").to_string()),
                (EasyMode::Traffic, t!("rb.easy.mode_traffic").to_string()),
                (EasyMode::Race, t!("rb.easy.mode_race").to_string()),
            ],
        );
        if mode != old {
            out.message = set_easy_mode(f, s, template, spacing, mode);
            out.changed = true;
            mode = easy_mode(f);
        }
        ui.add_space(4.0);
        ui.label(theme::muted(match mode {
            EasyMode::NoAi => t!("rb.easy.explain_none"),
            EasyMode::Traffic => t!("rb.easy.explain_traffic"),
            EasyMode::Race => t!("rb.easy.explain_race"),
        }));
        if mode == EasyMode::NoAi {
            return;
        }

        ui.add_space(6.0);
        egui::Grid::new("rb_easy").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label(t!("rb.easy.count"));
            let total = f.entries.len();
            if total >= 2 {
                // Minstens één plek blijft voor een speler.
                let mut n = ai_switch::ai_count(f).clamp(1, total - 1);
                let r = ui.add(egui::Slider::new(&mut n, 1..=total - 1)).on_hover_text(t!("rb.easy.count_hover", total = total));
                if r.changed() {
                    ai_switch::set_ai_count(f, n);
                    sync_per_player(f);
                    out.changed = true;
                }
            } else {
                ui.label(theme::muted(t!("rb.easy.count_few")));
            }
            ui.end_row();

            if mode == EasyMode::Traffic {
                ui.label(t!("rb.easy.busy"));
                ui.horizontal_wrapped(|ui| {
                    let active = crate::server::advanced::active_preset(f);
                    for preset in crate::server::advanced::AiPreset::ALL {
                        let (label, hover) = crate::server::advanced::preset_text(preset);
                        if ui.selectable_label(active == Some(preset), label).on_hover_text(hover).clicked() {
                            crate::server::advanced::apply_preset(f, preset);
                            out.changed = true;
                        }
                    }
                });
                ui.end_row();

                ui.label(t!("rb.easy.two_way"));
                if ui.checkbox(&mut f.ai.two_way_traffic, "").on_hover_text(t!("rb.easy.two_way_hover")).changed() {
                    commit_ai(f);
                    out.changed = true;
                }
                ui.end_row();
            } else {
                ui.label(t!("rb.easy.kind"));
                ui.horizontal_wrapped(|ui| {
                    let current = Profile::detect(s);
                    for pr in Profile::ALL {
                        if ui.selectable_label(current == Some(pr), pr.label()).on_hover_text(pr.explain()).clicked() {
                            pr.apply(s);
                            apply_spawn(f, s.spawn_distance_m, spacing.unwrap_or(2.0));
                            f.ai = crate::server::ai_from_yaml(&f.extra_text);
                        }
                    }
                    if current.is_none() {
                        theme::badge(ui, t!("rb.profile.modified"), p.muted_fg);
                    }
                });
                ui.end_row();

                ui.label(t!("rb.diff.title"));
                ui.horizontal_wrapped(|ui| {
                    for d in Difficulty::ALL {
                        ui.selectable_value(&mut s.difficulty, d, d.label()).on_hover_text(d.explain());
                    }
                });
                ui.end_row();

                ui.label(t!("rb.easy.spawn"));
                let mut d = if s.spawn_distance_m > 0.0 { s.spawn_distance_m } else { 80.0 };
                if ui.add(egui::Slider::new(&mut d, 30.0..=400.0).suffix(" m")).on_hover_text(t!("rb.easy.spawn_hover")).changed() {
                    s.spawn_distance_m = d.round();
                    apply_spawn(f, s.spawn_distance_m, spacing.unwrap_or(2.0));
                    f.ai = crate::server::ai_from_yaml(&f.extra_text);
                    out.changed = true;
                }
                ui.end_row();

                ui.label(t!("rb.easy.lanes"));
                ui.horizontal_wrapped(|ui| {
                    let mut on = s.extra_lanes > 0;
                    if ui.checkbox(&mut on, "").on_hover_text(t!("rb.easy.lanes_hover")).changed() {
                        out.message = Some(set_overtake_lanes(f, s, on));
                        out.changed = true;
                    }
                    let existing = ai_lanes::existing_lanes(&f.track_content_dir());
                    if existing > 0 {
                        theme::badge(ui, &t!("rb.lanes.existing", n = existing), p.success);
                    }
                });
                ui.end_row();

                ui.label(t!("rb.easy.names"));
                let mut text = s.ai_names.join("\n");
                if ui.add(egui::TextEdit::multiline(&mut text).desired_rows(3).hint_text(t!("rb.drivers.names_hint"))).changed() {
                    s.ai_names = text.split('\n').map(str::to_string).collect();
                }
                ui.end_row();
            }
        });

        ui.add_space(6.0);
        ui.separator();
        let slots = ai_switch::ai_count(f);
        let spline = f.has_ai_spline()
            || ac
                .card(crate::server::track_folder_name(&f.settings.track), &f.settings.config_track)
                .map(|c| c.spline == crate::content::ac_content::SplineStatus::Ok)
                .unwrap_or(false);
        let mut checks = Vec::new();
        if mode == EasyMode::Race {
            checks.push((plugins::is_installed(&f.folder, RUBBERBAND), t!("rb.easy.chk_plugin").to_string()));
        }
        checks.push((f.ai.enable_ai, t!("rb.easy.chk_ai").to_string()));
        checks.push((slots > 0, t!("rb.easy.chk_slots", n = slots)));
        checks.push((spline, t!("rb.easy.chk_spline").to_string()));
        let all_ok = checks.iter().all(|(ok, _)| *ok);
        for (ok, text) in checks {
            ui.colored_label(if ok { p.success } else { p.destructive }, format!("{} {text}", if ok { "\u{EA30}" } else { "\u{EDDB}" }));
        }
        if (!f.ai.enable_ai || slots == 0) && ui.add(theme::outline_button(t!("val.fix.turn_on_ai"))).clicked() {
            ai_switch::turn_on(f);
            commit_ai(f);
            out.changed = true;
        }
        ui.add_space(4.0);
        if all_ok {
            ui.label(theme::muted(t!("rb.easy.tip")));
        }
    });
}

/// Race aan: plugin installeren, AI en AI-plekken aanzetten, race-instellingen. Mislukt de installatie,
/// dan blijft alles zoals het was (een aangezette plugin zonder dll laat de server niet starten).
fn enter_race(f: &mut ServerFiles, s: &mut RubberbandSettings, template: &Path, installed: bool, spacing: Option<f32>) -> Option<(String, bool)> {
    let mut msg = None;
    if !installed {
        match plugins::install(template, &f.folder, RUBBERBAND) {
            Ok(n) => msg = Some((t!("rb.mode.plugin_installed", n = n).to_string(), true)),
            Err(e) => return Some((e, false)),
        }
    }
    // Zonder EnableAi en AI-plekken doet de plugin niets en blijft de baan leeg.
    if !f.ai.enable_ai || crate::server::ai_switch::ai_count(f) == 0 {
        crate::server::ai_switch::turn_on(f);
    }
    switch_to_race(f, s, spacing.unwrap_or(2.0));
    plugins::set_enabled(f, RUBBERBAND, true);
    msg
}

fn switch_to_free_roam(f: &mut ServerFiles, s: &mut RubberbandSettings) {
    match s.traffic_snapshot.take() {
        Some(snap) => restore_traffic(f, &snap),
        None => crate::server::advanced::apply_ai_preset(f, false),
    }
}

/// Meters per splinepunt van de server-spline (gecachet per pad).
fn spline_spacing(ctx: &egui::Context, f: &ServerFiles) -> Option<f32> {
    let path = ai_lanes::base_spline(&f.ai_spline_dir());
    let id = egui::Id::new(("rb_spacing", path.clone()));
    if let Some(v) = ctx.data(|d| d.get_temp::<Option<f32>>(id)) {
        return v;
    }
    let v = ai_lanes::read_spline(&path).ok().and_then(|p| ai_lanes::average_spacing(&p));
    ctx.data_mut(|d| d.insert_temp(id, v));
    v
}

// ---------- Autodata uit de AC-installatie ----------

/// Waarde van `"key": "..."` (of een getal) in ui_car.json; die is vaak geen geldige JSON.
fn json_value(text: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let start = text.find(&pat)? + pat.len();
    let rest = text[start..].trim_start().strip_prefix(':')?.trim_start();
    if let Some(r) = rest.strip_prefix('"') {
        return Some(r[..r.find('"')?].to_string());
    }
    let end = rest.find([',', '}', '\n']).unwrap_or(rest.len());
    let v = rest[..end].trim();
    (v != "null").then(|| v.to_string())
}

/// Eerste getal in een tekst als "1210kg", "245bhp" of "0.296kg/hp".
/// Een `.`, `,` of spatie gevolgd door precies drie cijfers en dan een niet-cijfer is een
/// duizendtal ("1.210kg", "1,200 kg", "1 200kg" = 1200), mits het deel ervoor 1-3 cijfers is
/// en niet met 0 begint ("0.296" blijft 0,296; "1.2kg" blijft 1,2).
fn first_number(s: &str) -> Option<f32> {
    let start = s.find(|c: char| c.is_ascii_digit())?;
    let rest = &s[start..];
    let b: Vec<char> = rest.chars().collect();
    let int_len = b.iter().take_while(|c| c.is_ascii_digit()).count();
    let mut digits: String = b[..int_len].iter().collect();
    if int_len <= 3 && b[0] != '0' {
        let mut i = int_len;
        let mut grouped = false;
        while i + 4 < b.len()
            && matches!(b[i], '.' | ',' | ' ')
            && b[i + 1..i + 4].iter().all(|c| c.is_ascii_digit())
            && !b[i + 4].is_ascii_digit()
        {
            digits.extend(&b[i + 1..i + 4]);
            i += 4;
            grouped = true;
        }
        if grouped {
            return digits.parse().ok();
        }
    }
    let num: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    num.parse().ok()
}

/// Leest vermogen, gewicht, topsnelheid en een grip-schatting uit `ui/ui_car.json`.
pub fn car_from_ac(ac: &AcContent, model: &str) -> Option<CarPerf> {
    let bytes = std::fs::read(ac.car_dir(model).join("ui").join("ui_car.json")).ok()?;
    let text = String::from_utf8_lossy(&bytes).to_string();
    let lower = text.to_lowercase();
    let power = json_value(&text, "bhp").and_then(|v| first_number(&v)).unwrap_or(0.0);
    let weight = json_value(&text, "weight").and_then(|v| first_number(&v)).unwrap_or(0.0);
    let top = json_value(&text, "topspeed").and_then(|v| first_number(&v)).unwrap_or(0.0);
    let class = json_value(&text, "class").unwrap_or_default().to_lowercase();
    let tags = lower
        .find("\"tags\"")
        .map(|i| {
            let r = &lower[i..];
            r[..r.find(']').unwrap_or(r.len())].to_string()
        })
        .unwrap_or_default();
    // Grip: banden en type auto. Grof, maar je kunt het per auto aanpassen.
    // Categorie (voor het karakter van de coureurs) volgt dezelfde indeling.
    let (grip, category) = if tags.contains("\"slicks\"") || tags.contains("downforce") {
        (1.30, CarCategory::Race)
    } else if tags.contains("semislicks") || class == "race" || tags.contains("#race") || tags.contains("\"race\"") {
        (1.15, CarCategory::Race)
    } else if tags.contains("drift") {
        (0.95, CarCategory::Drift)
    } else if tags.contains("vintage") {
        (0.90, CarCategory::Vintage)
    } else {
        (1.0, CarCategory::Street)
    };
    Some(CarPerf {
        model: model.to_string(),
        power_hp: power,
        weight_kg: weight,
        top_speed_kph: top,
        grip,
        category: Some(category),
        ..Default::default()
    })
}

/// Vult ontbrekende auto's aan uit de AC-installatie. `overwrite` ververst ook bestaande.
fn fill_cars(s: &mut RubberbandSettings, models: &[String], ac: &AcContent, overwrite: bool) -> usize {
    let mut n = 0;
    for m in models {
        let existing = s.cars.iter().position(|c| c.model.eq_ignore_ascii_case(m));
        if existing.map(|i| s.cars[i].known()).unwrap_or(false) && !overwrite {
            continue;
        }
        let Some(perf) = car_from_ac(ac, m) else { continue };
        match existing {
            Some(i) => s.cars[i] = perf,
            None => s.cars.push(perf),
        }
        n += 1;
    }
    n
}

// ---------- Tab ----------

pub struct TabOut {
    pub changed: bool,
    pub message: Option<(String, bool)>,
    /// Het globale AI-karakter is gewijzigd: wrapper_settings.json opslaan.
    pub character_changed: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    FreeRoam,
    Race,
}

fn experimental(ui: &mut egui::Ui) {
    theme::badge(ui, t!("rb.experimental"), theme::palette().warning);
}

/// Bestand naar de Prullenbak van Windows (via PowerShell en Microsoft.VisualBasic, zonder extra crate).
fn to_recycle_bin(path: &std::path::Path) -> Result<(), String> {
    let p = path.to_string_lossy().replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile('{p}', 'OnlyErrorDialogs', 'SendToRecycleBin')"
    );
    let mut cmd = std::process::Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    match cmd.output() {
        Ok(o) if o.status.success() && !path.exists() => Ok(()),
        Ok(o) => Err(format!("{}: {}", path.display(), String::from_utf8_lossy(&o.stderr).trim())),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Drie invoervelden voor een karakter (agressie, voorzichtigheid, tempo), voor een Grid-rij.
fn character_editors(ui: &mut egui::Ui, ch: &mut Character) {
    ui.add(egui::DragValue::new(&mut ch.aggression).clamp_range(-0.5..=0.5).speed(0.01).custom_formatter(|v, _| format!("{v:+.2}")));
    ui.add(egui::DragValue::new(&mut ch.caution).clamp_range(-0.5..=0.5).speed(0.01).custom_formatter(|v, _| format!("{v:+.2}")));
    ui.add(egui::DragValue::new(&mut ch.skill_pct).clamp_range(-10.0..=10.0).speed(0.1).custom_formatter(|v, _| format!("{v:+.1} %")));
}

/// `character` is het globale AI-karakter (wrapper_settings.json); `out.character_changed` meldt een wijziging.
/// `easy`: de eenvoudige kaart (Geen AI, Verkeer, Tegenstanders) in plaats van alle Rubberband-kaarten.
pub fn rubberband_tab(ui: &mut egui::Ui, f: &mut ServerFiles, ac: &AcContent, template: &Path, character: &mut AiCharacter, easy: bool) -> TabOut {
    let mut out = TabOut { changed: false, message: None, character_changed: false };
    let character_before = character.clone();
    let mut s = RubberbandSettings::load(f);
    let before = s.clone();
    s.apply_character(character);
    let extra_before = f.extra_text.clone();
    let models = f.car_models();
    let p = theme::palette();
    let spacing = spline_spacing(ui.ctx(), f);

    // Ontbrekende autodata automatisch aanvullen (één poging per server en set auto's).
    let fill_id = egui::Id::new(("rb_autofill", f.folder.clone(), models.clone()));
    let tried = ui.ctx().data(|d| d.get_temp::<bool>(fill_id)).unwrap_or(false);
    if !tried && ac.is_valid() && models.iter().any(|m| s.car(m).map(|c| !c.known()).unwrap_or(true)) {
        fill_cars(&mut s, &models, ac, false);
        ui.ctx().data_mut(|d| d.insert_temp(fill_id, true));
    }

    // Eigen id: anders deelt deze tab de scrollpositie met de andere tabs en opent hij halverwege.
    egui::ScrollArea::vertical().id_source("rubberband_tab").auto_shrink([false, false]).show(ui, |ui| {
        if easy {
            easy_view(ui, f, &mut s, ac, template, spacing, &mut out);
            return;
        }
        // --- modus
        theme::card(ui, t!("rb.mode.title"), |ui| {
            let installed = plugins::is_installed(&f.folder, RUBBERBAND);
            let mut mode = if plugins::is_enabled(f, RUBBERBAND) { Mode::Race } else { Mode::FreeRoam };
            let old = mode;
            theme::tabs(
                ui,
                &mut mode,
                &[(Mode::FreeRoam, t!("rb.mode.free_roam").to_string()), (Mode::Race, t!("rb.mode.race").to_string())],
            );
            if mode != old {
                if mode == Mode::Race {
                    out.message = enter_race(f, &mut s, template, installed, spacing);
                } else {
                    switch_to_free_roam(f, &mut s);
                    plugins::set_enabled(f, RUBBERBAND, false);
                }
                out.changed = true;
            }
            ui.add_space(4.0);
            match mode {
                Mode::FreeRoam => {
                    ui.label(theme::muted(t!("rb.mode.free_roam_explain")));
                }
                Mode::Race => {
                    ui.label(theme::muted(t!("rb.mode.race_explain")));
                }
            }
            ui.horizontal(|ui| {
                if plugins::is_installed(&f.folder, RUBBERBAND) {
                    theme::badge(ui, t!("rb.mode.badge_installed"), p.success);
                } else {
                    theme::badge(ui, t!("rb.mode.badge_not_installed"), p.warning);
                }
                if !f.ai.enable_ai {
                    theme::badge(ui, t!("rb.mode.badge_ai_off"), p.warning);
                }
            });
        });
        let race = plugins::is_enabled(f, RUBBERBAND);
        ui.add_space(8.0);

        ui.add_enabled_ui(race, |ui| {
            // --- profiel
            theme::card(ui, t!("rb.profile.title"), |ui| {
                let current = Profile::detect(&s);
                ui.horizontal_wrapped(|ui| {
                    for pr in Profile::ALL {
                        let r = ui.selectable_label(current == Some(pr), pr.label());
                        if crate::app::demo::active() {
                            crate::app::demo::mark_resp(&format!("rb_profile:{}", pr.id()), &r);
                        }
                        if r.clicked() {
                            pr.apply(&mut s);
                            apply_spawn(f, s.spawn_distance_m, spacing.unwrap_or(2.0));
                            f.ai = crate::server::ai_from_yaml(&f.extra_text);
                        }
                    }
                    match current {
                        Some(_) => theme::badge(ui, t!("rb.profile.active"), p.success),
                        None => theme::badge(ui, t!("rb.profile.modified"), p.muted_fg),
                    }
                });
                match current {
                    Some(pr) => ui.label(pr.explain()),
                    None => ui.label(theme::muted(t!("rb.profile.custom_explain"))),
                };
            });
            ui.add_space(8.0);

            // --- moeilijkheid
            theme::card(ui, t!("rb.diff.title"), |ui| {
                ui.horizontal_wrapped(|ui| {
                    for d in Difficulty::ALL {
                        let r = ui.selectable_value(&mut s.difficulty, d, d.label());
                        if crate::app::demo::active() {
                            crate::app::demo::mark_resp(&format!("rb_diff:{}", d.as_str()), &r);
                        }
                    }
                });
                ui.label(s.difficulty.explain());
                ui.horizontal(|ui| {
                    let sharp = ui.add(
                        egui::Slider::new(&mut s.intensity_percent, -50.0..=100.0)
                            .suffix(" %")
                            .step_by(5.0)
                            .text(t!("rb.diff.sharpness")),
                    );
                    crate::app::demo::mark_resp("rb_sharp", &sharp);
                    sharp.on_hover_text(t!("rb.diff.sharpness_hover"));
                    if s.intensity_percent != 0.0 && ui.small_button("0").clicked() {
                        s.intensity_percent = 0.0;
                    }
                });
                let (skill, boost, slow, blend, corner, accel, brake) = preset(s.difficulty, &s);
                let tempo = ui.label(theme::muted(t!(
                    "rb.diff.tempo_summary",
                    skill = format!("{:.0}", skill * 100.0),
                    boost = format!("{boost:.0}"),
                    slow = format!("{slow:.0}"),
                    blend = format!("{:.0}", blend * 100.0),
                    corner = format!("{corner:.2}"),
                    accel = format!("{accel:.2}"),
                    brake = format!("{brake:.2}")
                )));
                crate::app::demo::mark_resp("rb_tempo", &tempo);
                if s.difficulty == Difficulty::Custom {
                    egui::Grid::new("rb_custom").num_columns(2).show(ui, |ui| {
                        ui.label(t!("rb.custom.skill"));
                        ui.add(egui::Slider::new(&mut s.custom_skill_percent, 70.0..=140.0).suffix(" %"));
                        ui.end_row();
                        ui.label(t!("rb.custom.boost"));
                        ui.add(egui::Slider::new(&mut s.max_boost_percent, 0.0..=100.0).suffix(" %"));
                        ui.end_row();
                        ui.label(t!("rb.custom.slowdown"));
                        ui.add(egui::Slider::new(&mut s.max_slowdown_percent, 0.0..=80.0).suffix(" %"));
                        ui.end_row();
                        ui.label(t!("rb.custom.blend"));
                        ui.add(egui::Slider::new(&mut s.player_speed_blend, 0.0..=1.0));
                        ui.end_row();
                        ui.label(t!("rb.custom.cornering"));
                        ui.add(egui::Slider::new(&mut s.custom_cornering, 0.7..=1.5));
                        ui.end_row();
                        ui.label(t!("rb.custom.accel"));
                        ui.add(egui::Slider::new(&mut s.custom_accel, 0.5..=2.0));
                        ui.end_row();
                        ui.label(t!("rb.custom.braking"));
                        ui.add(egui::Slider::new(&mut s.custom_braking, 0.5..=2.0));
                        ui.end_row();
                    });
                }
            });
            ui.add_space(8.0);

            // --- achtervolgen
            theme::card(ui, t!("rb.chase.title"), |ui| {
                ui.checkbox(&mut s.chase_players, t!("rb.chase.enable"));
                ui.add_enabled_ui(s.chase_players, |ui| {
                    let r = ui.add(egui::Slider::new(&mut s.chase_seconds, 5.0..=120.0).suffix(" s").text(t!("rb.chase.seconds")));
                    crate::app::demo::mark_resp("rb_chase_secs", &r);
                    ui.add(egui::Slider::new(&mut s.chase_boost_percent, 0.0..=50.0).suffix(" %").text(t!("rb.chase.boost")));
                    ui.add(egui::Slider::new(&mut s.chase_corner_percent, 0.0..=15.0).suffix(" %").text(t!("rb.chase.corner")));
                    ui.add(egui::Slider::new(&mut s.chase_gap_m, 30.0..=400.0).suffix(" m").text(t!("rb.chase.gap")));
                });
                ui.label(theme::muted(
                    t!("rb.chase.explain"),
                ));
            });
            ui.add_space(8.0);

            // --- persoonlijkheid (globaal, wrapper_settings.json)
            theme::card(ui, t!("rb.drivers.title"), |ui| {
                ui.horizontal(|ui| {
                    theme::badge(ui, t!("rb.drivers.global_badge"), p.accent);
                    ui.label(theme::muted(t!("rb.drivers.global_note")));
                });
                let r = ui.add(egui::Slider::new(&mut character.personality_spread, 0.0..=1.0).text(t!("rb.drivers.spread")).custom_formatter(|v, _| {
                    if v < 0.01 { t!("rb.drivers.spread_none").into() } else { format!("{v:.2}") }
                }));
                crate::app::demo::mark_resp("rb_spread", &r);
                ui.add(egui::Slider::new(&mut character.aggression_multiplier, 0.0..=2.0).text(t!("rb.drivers.aggression")));
                ui.checkbox(&mut character.driver_types, t!("rb.drivers.types"));
                let (aggr, caution) = personality_for(&s);
                ui.label(theme::muted(t!(
                    "rb.drivers.explain",
                    spread = format!("{:.0}", character.personality_spread * 6.0),
                    aggr = format!("{:.2}", (aggr * character.aggression_multiplier).min(1.0)),
                    caution = format!("{caution:.2}")
                )));

                ui.add_space(6.0);
                ui.label(RichText::new(t!("rb.drivers.per_category")).font(theme::semibold(14.0)));
                egui::Grid::new("rb_char_cat").num_columns(4).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                    for h in [t!("rb.col.kind"), t!("rb.col.aggression"), t!("rb.col.caution"), t!("rb.col.pace")] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for cat in CarCategory::ALL {
                        let mut ch = character.category(cat);
                        ui.label(cat.label());
                        character_editors(ui, &mut ch);
                        ui.end_row();
                        if ch != character.category(cat) {
                            character.categories.insert(cat, ch.clamped());
                        }
                    }
                });
                if ui.add(theme::outline_button(t!("rb.drivers.reset_categories"))).clicked() {
                    character.categories = AiCharacter::default().categories;
                }

                if !models.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new(t!("rb.drivers.per_car")).font(theme::semibold(14.0)));
                    egui::Grid::new("rb_char_model").num_columns(6).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                        for h in [t!("rb.col.car"), t!("rb.col.kind"), t!("rb.col.own_character"), t!("rb.col.aggression"), t!("rb.col.caution"), t!("rb.col.pace")] {
                            ui.strong(h);
                        }
                        ui.end_row();
                        for m in &models {
                            let cat = s.car(m).map(|c| c.category()).unwrap_or(CarCategory::Street);
                            let own = character.model_override(m);
                            let mut has_own = own.is_some();
                            let mut ch = own.unwrap_or_else(|| character.category(cat));
                            ui.label(m.as_str());
                            ui.label(cat.label());
                            ui.checkbox(&mut has_own, "").on_hover_text(t!("rb.drivers.own_hover"));
                            ui.add_enabled_ui(has_own, |ui| character_editors(ui, &mut ch));
                            ui.end_row();
                            let new = has_own.then_some(ch);
                            if new != own {
                                character.set_model(m, new);
                            }
                        }
                    });
                    ui.label(theme::muted(t!("rb.drivers.per_car_note")));
                }
                ui.add_space(6.0);
                ui.label(t!("rb.drivers.names"));
                // Splitsen op '\n' en weer samenvoegen is verliesvrij, dus lege regels tijdens het typen blijven staan.
                let mut text = s.ai_names.join("\n");
                if ui.add(egui::TextEdit::multiline(&mut text).desired_rows(4).hint_text(t!("rb.drivers.names_hint"))).changed() {
                    s.ai_names = text.split('\n').map(str::to_string).collect();
                }
                ui.label(theme::muted(t!("rb.drivers.names_note")));
            });
            ui.add_space(8.0);

            // --- spawnen
            theme::card(ui, t!("rb.spawn.title"), |ui| {
                let mut d = if s.spawn_distance_m > 0.0 { s.spawn_distance_m } else { 80.0 };
                let resp = ui.add(egui::Slider::new(&mut d, 30.0..=400.0).suffix(" m").text(t!("rb.spawn.distance")));
                if resp.changed() {
                    s.spawn_distance_m = d.round();
                    apply_spawn(f, s.spawn_distance_m, spacing.unwrap_or(2.0));
                    f.ai = crate::server::ai_from_yaml(&f.extra_text);
                }
                // Aantal AI per speler staat op de tab AI (één plek voor verkeer én race).
                let per_player = f.ai.ai_per_player_target_count;
                let ai_slots = f.entries.iter().filter(|e| e.ai != crate::server::AiMode::None).count();
                ui.horizontal(|ui| {
                    ui.label(t!("rb.spawn.per_player_ai_tab", n = per_player)).on_hover_text(t!("rb.spawn.per_player_hover"));
                    ui.label(theme::muted(t!("rb.spawn.ai_slots", ai_slots = ai_slots)));
                });
                if ai_slots > 0 && (per_player as usize) > ai_slots {
                    ui.label(theme::muted(
                        t!("rb.spawn.overbooking"),
                    ));
                }
                ui.add_space(4.0);
                let ahead = keep_ahead_m(d);
                let radius: f32 = yaml::get(&f.extra_text, &["AiParams", "PlayerRadiusMeters"])
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(200.0);
                let old_round = keep_behind_m(f).is_none();
                let mut behind = keep_behind_m(f).unwrap_or(radius).clamp(30.0, ahead.min(600.0));
                ui.horizontal(|ui| {
                    let resp = ui
                        .add(egui::Slider::new(&mut behind, 30.0..=ahead.min(600.0)).suffix(" m").text(t!("rb.spawn.behind")))
                        .on_hover_text(t!("rb.spawn.behind_hover"));
                    if resp.changed() {
                        apply_keep_zone(f, d, behind.round());
                        f.ai = crate::server::ai_from_yaml(&f.extra_text);
                    }
                    if ui.small_button(t!("rb.spawn.behind_default", m = format!("{DEFAULT_KEEP_BEHIND_M:.0}"))).clicked() {
                        apply_keep_zone(f, d, DEFAULT_KEEP_BEHIND_M);
                        f.ai = crate::server::ai_from_yaml(&f.extra_text);
                    }
                });
                if old_round {
                    ui.colored_label(
                        theme::palette().warning,
                        t!("rb.spawn.old_round"),
                    );
                }
                ui.label(theme::muted(t!(
                    "rb.spawn.zone",
                    ahead = format!("{ahead:.0}"),
                    behind = format!("{behind:.0}"),
                    radius = yaml::get(&f.extra_text, &["AiParams", "PlayerRadiusMeters"]).unwrap_or_default(),
                    offset = yaml::get(&f.extra_text, &["AiParams", "PlayerPositionOffsetMeters"]).unwrap_or_default(),
                )));
                let sp = spacing.unwrap_or(2.0);
                ui.label(theme::muted(t!(
                    "rb.spawn.points",
                    min = yaml::get(&f.extra_text, &["AiParams", "MinSpawnDistancePoints"]).unwrap_or_default(),
                    max = yaml::get(&f.extra_text, &["AiParams", "MaxSpawnDistancePoints"]).unwrap_or_default(),
                    safety = yaml::get(&f.extra_text, &["AiParams", "SpawnSafetyDistanceToPlayerMeters"]).unwrap_or_default(),
                    spacing = format!("{sp:.1}"),
                    estimated = if spacing.is_none() { t!("rb.spawn.estimated") } else { "" }
                )));
            });
            ui.add_space(8.0);

            // --- spelerbewustzijn
            theme::card(ui, t!("rb.aware.title"), |ui| {
                ui.checkbox(&mut s.player_awareness, t!("rb.aware.enable"));
                ui.add_enabled_ui(s.player_awareness, |ui| {
                    ui.add(egui::Slider::new(&mut s.awareness_width_m, 2.0..=6.0).suffix(" m").text(t!("rb.aware.width")));
                    ui.add(egui::Slider::new(&mut s.awareness_lookahead_s, 0.5..=3.0).suffix(" s").text(t!("rb.aware.lookahead")));
                });
                ui.label(theme::muted(t!("rb.aware.explain")));
            });
            ui.add_space(8.0);

            // --- blauwe vlag
            theme::card(ui, t!("rb.yield.title"), |ui| {
                ui.checkbox(&mut s.yielding, t!("rb.yield.enable"));
                ui.add_enabled_ui(s.yielding, |ui| {
                    ui.add(egui::Slider::new(&mut s.yield_distance_m, 10.0..=300.0).suffix(" m").text(t!("rb.yield.distance")));
                    ui.add(egui::Slider::new(&mut s.yield_speed_diff_kph, 0.0..=30.0).suffix(" km/h").text(t!("rb.yield.speed_diff")));
                    ui.add(egui::Slider::new(&mut s.yield_slowdown_percent, 0.0..=60.0).suffix(" %").text(t!("rb.yield.slowdown")));
                    ui.add(egui::Slider::new(&mut s.yield_close_m, 0.0..=50.0).suffix(" m").text(t!("rb.yield.close")).custom_formatter(|v, _| {
                        if v < 0.5 { t!("rb.yield.off").into() } else { format!("{v:.0}") }
                    }));
                    ui.add_enabled_ui(s.yield_close_m >= 0.5, |ui| {
                        ui.add(egui::Slider::new(&mut s.yield_close_factor, 0.3..=1.0).text(t!("rb.yield.close_factor")));
                        ui.add(egui::Slider::new(&mut s.yield_min_kph, 0.0..=150.0).suffix(" km/h").text(t!("rb.yield.min_speed")));
                    });
                    ui.add(egui::Slider::new(&mut s.yield_clear_ahead_m, 0.0..=40.0).suffix(" m").text(t!("rb.yield.clear_ahead")));
                    ui.checkbox(&mut s.yield_lane_change, t!("rb.yield.lane_change"));
                    ui.add_enabled_ui(s.yield_lane_change, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(t!("rb.yield.side"));
                            for (v, label) in [
                                ("Optimal", t!("rb.yield.side_optimal")),
                                ("Left", t!("rb.yield.side_left")),
                                ("Right", t!("rb.yield.side_right")),
                                ("AwayFromPlayer", t!("rb.yield.side_away")),
                            ] {
                                if ui.selectable_label(s.yield_side.eq_ignore_ascii_case(v), label).clicked() {
                                    s.yield_side = v.to_string();
                                }
                            }
                        });
                        ui.label(theme::muted(match s.yield_side.to_ascii_lowercase().as_str() {
                            "left" => t!("rb.yield.side_left_explain"),
                            "right" => t!("rb.yield.side_right_explain"),
                            "awayfromplayer" => t!("rb.yield.side_away_explain"),
                            _ => t!("rb.yield.side_optimal_explain"),
                        }));
                        if s.yield_side.eq_ignore_ascii_case("Optimal") {
                            ui.add(egui::Slider::new(&mut s.yield_corner_lookahead_m, 100.0..=1500.0).suffix(" m").text(t!("rb.yield.corner_lookahead")));
                        }
                    });
                    if ui.small_button(t!("rb.yield.defaults")).clicked() {
                        let d = RubberbandSettings::default();
                        s.yield_distance_m = d.yield_distance_m;
                        s.yield_speed_diff_kph = d.yield_speed_diff_kph;
                        s.yield_slowdown_percent = d.yield_slowdown_percent;
                        s.yield_close_m = d.yield_close_m;
                        s.yield_close_factor = d.yield_close_factor;
                        s.yield_min_kph = d.yield_min_kph;
                        s.yield_clear_ahead_m = d.yield_clear_ahead_m;
                        s.yield_corner_lookahead_m = d.yield_corner_lookahead_m;
                    }
                });
                ui.label(theme::muted(t!("rb.yield.explain")));
                if s.yielding && s.yield_lane_change && s.extra_lanes == 0 && ai_lanes::existing_lanes(&f.track_content_dir()) == 0 {
                    theme::badge(ui, t!("rb.yield.no_lanes"), p.warning);
                }
            });
            ui.add_space(8.0);

            // --- rijstrookwissel en remmen
            theme::card(ui, t!("rb.lane.title"), |ui| {
                ui.checkbox(&mut s.smooth_lane_changes, t!("rb.lane.smooth"));
                ui.add_enabled_ui(s.smooth_lane_changes, |ui| {
                    egui::Grid::new("rb_lane_change").num_columns(2).show(ui, |ui| {
                        for (i, label) in [t!("rb.lane.band_0"), t!("rb.lane.band_1"), t!("rb.lane.band_2"), t!("rb.lane.band_3")].iter().enumerate() {
                            ui.label(t!("rb.lane.duration", label = label));
                            ui.add(egui::Slider::new(&mut s.lane_change_s[i], 0.5..=40.0).suffix(" s").logarithmic(true));
                            ui.end_row();
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.small_button(t!("rb.lane.default")).clicked() {
                            s.lane_change_s = LANE_CHANGE_DEFAULT;
                        }
                        if ui.small_button(t!("rb.lane.short_track")).clicked() {
                            s.lane_change_s = [3.0, 3.5, 5.0, 6.0];
                        }
                    });
                    ui.checkbox(&mut s.indicators, t!("rb.lane.indicators"));
                });
                ui.label(theme::muted(t!("rb.lane.explain")));
                ui.add_space(6.0);
                ui.checkbox(&mut s.free_lateral, t!("rb.lane.free_lateral"));
                ui.add_enabled_ui(s.free_lateral, |ui| {
                    ui.add(egui::Slider::new(&mut s.yield_offset_m, 0.0..=4.0).suffix(" m").text(t!("rb.lane.yield_offset")));
                    ui.add(egui::Slider::new(&mut s.lateral_edge_margin_m, 0.8..=3.0).suffix(" m").text(t!("rb.lane.edge_margin")));
                });
                ui.label(theme::muted(t!("rb.lane.free_lateral_explain")));
                ui.add_space(6.0);
                ui.checkbox(&mut s.ai_separation, t!("rb.lane.separation"));
                ui.add_enabled_ui(s.ai_separation, |ui| {
                    ui.add(egui::Slider::new(&mut s.ai_side_gap_m, 1.5..=4.0).suffix(" m").text(t!("rb.lane.side_gap")));
                });
                ui.add_space(6.0);
                ui.checkbox(&mut s.realistic_corner_braking, t!("rb.lane.corner_braking"));
                ui.add_enabled_ui(s.realistic_corner_braking, |ui| {
                    ui.add(egui::Slider::new(&mut s.corner_brake_safety, 0.3..=1.0).text(t!("rb.lane.brake_safety")));
                });
                ui.label(theme::muted(t!("rb.lane.corner_braking_explain")));
                ui.add_space(6.0);
                let mut ignore: f32 = yaml::get(&f.extra_text, &["AiParams", "IgnoreObstaclesAfterSeconds"]).and_then(|v| v.trim().parse().ok()).unwrap_or(10.0);
                if ui.add(egui::Slider::new(&mut ignore, 1.0..=60.0).suffix(" s").text(t!("rb.lane.ignore_obstacles"))).changed() {
                    f.extra_text = yaml::set(&f.extra_text, &["AiParams", "IgnoreObstaclesAfterSeconds"], &fmt(ignore.round()));
                    out.changed = true;
                }
                ui.label(theme::muted(t!("rb.lane.ignore_obstacles_explain")));
                ui.add_space(6.0);
                ui.checkbox(&mut s.use_track_hints, t!("rb.lane.track_hints"));
                let hints_id = egui::Id::new(("rb_hints", f.track_content_dir(), f.settings.config_track.clone()));
                let hints = match ui.ctx().data(|d| d.get_temp::<Option<String>>(hints_id)) {
                    Some(v) => v,
                    None => {
                        let v = crate::content::track_hints::read_hints(&f.track_content_dir(), &f.settings.config_track)
                            .map(|h| crate::content::track_hints::summary(&h));
                        ui.ctx().data_mut(|d| d.insert_temp(hints_id, v.clone()));
                        v
                    }
                };
                match hints {
                    Some(sum) => theme::badge(ui, &t!("rb.lane.hints_summary", sum = sum), p.success),
                    None => theme::badge(ui, t!("rb.lane.no_hints"), p.muted_fg),
                };
                ui.label(theme::muted(t!("rb.lane.hints_explain")));
            });
            ui.add_space(8.0);

            // --- AI extend (experimenteel): verborgen in releases, tenzij WRAPPER_DEV=1 of hij al aan staat.
            if crate::app::dev_mode() || s.ai_extend {
            theme::card(ui, t!("rb.extend.title"), |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut s.ai_extend, t!("rb.extend.enable"));
                    experimental(ui);
                });
                ui.label(theme::muted(t!("rb.extend.explain")));
                ui.add_enabled_ui(s.ai_extend, |ui| {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(t!("rb.extend.safe")).strong());
                    ui.checkbox(&mut s.anti_rear_end, t!("rb.extend.anti_rear_end"));
                    ui.add_enabled_ui(s.anti_rear_end, |ui| {
                        ui.add(egui::Slider::new(&mut s.rear_end_closing_kph, 5.0..=60.0).suffix(" km/h").text(t!("rb.extend.closing")));
                        ui.add(egui::Slider::new(&mut s.rear_end_distance_m, 5.0..=60.0).suffix(" m").text(t!("rb.extend.within")));
                    });
                    ui.label(theme::muted(t!("rb.extend.anti_rear_end_explain")));
                    ui.add(egui::Slider::new(&mut s.follow_seconds, 0.3..=1.0).suffix(" s").text(t!("rb.extend.follow")));
                    ui.label(theme::muted(t!("rb.extend.follow_explain")));
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(t!("rb.extend.spawn")).strong());
                    ui.checkbox(&mut s.spawn_at_player_speed, t!("rb.extend.spawn_at_speed"));
                    ui.add_enabled_ui(s.spawn_at_player_speed, |ui| {
                        ui.add(egui::Slider::new(&mut s.spawn_match_s, 0.0..=20.0).suffix(" s").text(t!("rb.extend.spawn_match")));
                    });
                    ui.label(theme::muted(t!("rb.extend.spawn_at_speed_explain")));
                    ui.add(egui::Slider::new(&mut s.no_slowdown_m, 0.0..=300.0).suffix(" m").text(t!("rb.extend.no_slowdown")));
                    ui.add(egui::Slider::new(&mut s.max_approach_kph, 5.0..=60.0).suffix(" km/h").text(t!("rb.extend.max_approach")));
                    ui.label(theme::muted(t!("rb.extend.approach_explain")));
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(t!("rb.extend.racing")).strong());
                    ui.add(egui::Slider::new(&mut s.obstacle_side_clearance_m, 1.8..=4.0).suffix(" m").text(t!("rb.extend.side_clearance")));
                    ui.label(theme::muted(t!("rb.extend.side_clearance_explain")));
                    ui.add(egui::Slider::new(&mut s.side_attack_boost_pct, 0.0..=15.0).suffix(" %").text(t!("rb.extend.side_attack")));
                    ui.checkbox(&mut s.players_in_track_space, t!("rb.extend.players_track_space"));
                    ui.checkbox(&mut s.require_overlap, t!("rb.extend.require_overlap"));
                    ui.label(theme::muted(t!("rb.extend.require_overlap_explain")));
                    ui.checkbox(&mut s.no_move_under_braking, t!("rb.extend.no_move_braking"));
                    ui.label(theme::muted(t!("rb.extend.no_move_braking_explain")));
                    ui.add(egui::Slider::new(&mut s.line_discipline_pct, 0.0..=100.0).suffix(" %").text(t!("rb.extend.line_discipline")));
                    ui.label(theme::muted(t!("rb.extend.line_discipline_explain")));
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(t!("rb.extend.drivers")).strong());
                    ui.checkbox(&mut s.mistake_recovery, t!("rb.extend.mistake_recovery"));
                    ui.label(theme::muted(t!("rb.extend.mistake_recovery_explain")));
                    ui.label(theme::muted(t!("rb.extend.driver_types_note")));
                    ui.checkbox(&mut s.skill_rubberband, t!("rb.extend.skill_rubberband"));
                    ui.add_enabled_ui(s.skill_rubberband, |ui| {
                        ui.add(egui::Slider::new(&mut s.rubberband_visibility, 0.0..=1.0).text(t!("rb.extend.visibility")));
                    });
                    ui.label(theme::muted(t!("rb.extend.skill_rubberband_explain")));
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(t!("rb.extend.director_title")).strong());
                    ui.checkbox(&mut s.director_enabled, t!("rb.extend.director"));
                    ui.label(theme::muted(t!("rb.extend.director_explain")));
                    ui.add_enabled_ui(s.director_enabled, |ui| {
                        ui.add(egui::Slider::new(&mut s.director_max_attackers, 1..=3).text(t!("rb.extend.max_attackers")));
                        ui.add(egui::Slider::new(&mut s.director_group_gap_s, 0.5..=3.0).suffix(" s").text(t!("rb.extend.group_gap")));
                        ui.add(egui::Slider::new(&mut s.director_pressure_cars, 0..=5).text(t!("rb.extend.pressure_cars")));
                        ui.label(theme::muted(t!("rb.extend.pressure_explain")));
                        ui.add(egui::Slider::new(&mut s.director_cohesion_pct, 0.0..=5.0).suffix(" %").text(t!("rb.extend.cohesion")));
                        ui.label(theme::muted(t!("rb.extend.cohesion_explain")));
                    });
                    ui.checkbox(&mut s.learn_overtake_spots, t!("rb.extend.learn_spots"));
                    ui.label(theme::muted(t!("rb.extend.learn_spots_explain")));
                    ui.add_enabled_ui(s.learn_overtake_spots, |ui| {
                        ui.add(egui::Slider::new(&mut s.overtake_spot_influence_pct, 0.0..=100.0).suffix(" %").text(t!("rb.extend.spot_influence")));
                        ui.add(egui::Slider::new(&mut s.overtake_explore_pct, 0.0..=50.0).suffix(" %").text(t!("rb.extend.spot_explore")));
                        let spots: Vec<std::path::PathBuf> = std::fs::read_dir(f.folder.join("rubberband_learned"))
                            .map(|rd| rd.flatten().map(|e| e.path().join("_overtakes.rbo")).filter(|p| p.is_file()).collect())
                            .unwrap_or_default();
                        ui.horizontal_wrapped(|ui| {
                            if spots.is_empty() {
                                theme::badge(ui, t!("rb.extend.no_spots"), p.muted_fg);
                            } else {
                                theme::badge(ui, &t!("rb.extend.spots_learned", n = spots.len()), p.success);
                                if ui.add(theme::outline_button(t!("rb.extend.clear_spots"))).clicked() {
                                    let failed: Vec<String> = spots.iter().filter_map(|path| to_recycle_bin(path).err()).collect();
                                    out.message = Some(if failed.is_empty() {
                                        (t!("rb.extend.spots_cleared").into(), true)
                                    } else {
                                        (t!("rb.clear_failed", error = failed.join("; ")), false)
                                    });
                                }
                            }
                        });
                    });
                    ui.checkbox(&mut s.director_event_log, t!("rb.extend.event_log"));
                    ui.label(theme::muted(t!("rb.extend.event_log_explain")));
                    ui.add_space(6.0);
                    ui.checkbox(&mut s.debug_overlay, t!("rb.extend.debug_overlay"));
                    ui.label(theme::muted(t!("rb.extend.debug_overlay_explain")));
                });
            });
            ui.add_space(8.0);
            }

            // --- smarter AI
            theme::card(ui, t!("rb.smart.title"), |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut s.smart_overtaking, t!("rb.smart.overtaking"));
                    experimental(ui);
                });
                ui.add_enabled_ui(s.smart_overtaking, |ui| {
                    ui.checkbox(&mut s.overtake_players, t!("rb.smart.overtake_players"));
                });
                ui.label(theme::muted(t!("rb.smart.overtaking_explain")));
                ui.add_space(6.0);
                ui.checkbox(&mut s.defending, t!("rb.smart.defending"));
                ui.add_enabled_ui(s.defending, |ui| {
                    ui.add(egui::Slider::new(&mut s.defend_players_percent, 0.0..=100.0).suffix(" %").step_by(5.0).text(t!("rb.smart.defend_players")))
                        .on_hover_text(t!("rb.smart.defend_players_hover"));
                    ui.add(egui::Slider::new(&mut s.defend_ai_percent, 0.0..=100.0).suffix(" %").step_by(5.0).text(t!("rb.smart.defend_ai")))
                        .on_hover_text(t!("rb.smart.defend_ai_hover"));
                });
                ui.label(theme::muted(t!("rb.smart.defending_explain")));
                ui.add_space(6.0);
                ui.checkbox(&mut s.yellow_flags, t!("rb.smart.yellow_flags"));
                ui.label(theme::muted(t!("rb.smart.yellow_flags_explain")));
                if s.smart_overtaking && s.extra_lanes == 0 && ai_lanes::existing_lanes(&f.track_content_dir()) == 0 {
                    theme::badge(ui, t!("rb.smart.no_lanes"), p.warning);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut s.preferred_lanes, t!("rb.smart.preferred_lanes"));
                    experimental(ui);
                });
                ui.add_enabled_ui(s.preferred_lanes, |ui| {
                    ui.add(egui::Slider::new(&mut s.return_to_lane_s, 2.0..=30.0).suffix(" s").text(t!("rb.smart.return_to_lane")));
                });
                ui.label(theme::muted(t!("rb.smart.preferred_lanes_explain")));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut s.slipstream, t!("rb.smart.slipstream"));
                    experimental(ui);
                });
                ui.add_enabled_ui(s.slipstream, |ui| {
                    ui.add(egui::Slider::new(&mut s.slipstream_boost_percent, 1.0..=15.0).suffix(" %").text(t!("rb.smart.slipstream_boost")));
                    ui.add(egui::Slider::new(&mut s.slipstream_distance_m, 10.0..=60.0).suffix(" m").text(t!("rb.smart.slipstream_distance")));
                });
                ui.label(theme::muted(t!("rb.smart.slipstream_explain")));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut s.mistakes, t!("rb.smart.mistakes"));
                    experimental(ui);
                });
                ui.add_enabled_ui(s.mistakes, |ui| {
                    ui.add(egui::Slider::new(&mut s.mistake_frequency, 0.0..=3.0).text(t!("rb.smart.mistake_frequency")));
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut s.brake_mistakes, t!("rb.smart.brake_mistakes"));
                        ui.checkbox(&mut s.traction_mistakes, t!("rb.smart.traction_mistakes"));
                    });
                });
                ui.label(theme::muted(t!(
                    "rb.smart.mistakes_explain",
                    chance = format!("{:.0}", (mistakes_for(&s) * s.mistake_frequency / 10.0 * mistake_factor(personality_for(&s).1)).min(0.9) * 100.0),
                    difficulty = s.difficulty.label()
                )));
            });
            ui.add_space(8.0);

            // --- leren van spelers
            theme::card(ui, t!("rb.learn.title"), |ui| {
                ui.checkbox(&mut s.learn_from_players, t!("rb.learn.enable"));
                ui.add_enabled_ui(s.learn_from_players, |ui| {
                    ui.checkbox(&mut s.persist_learning, t!("rb.learn.persist"));
                    ui.add(egui::Slider::new(&mut s.learned_headroom_pct, 0.0..=20.0).suffix(" %").text(t!("rb.learn.headroom")));
                    ui.add(egui::Slider::new(&mut s.learn_max_distance_m, 1.0..=8.0).suffix(" m").text(t!("rb.learn.max_distance")));
                    ui.checkbox(&mut s.learned_corner_boost, t!("rb.learn.corner_boost"));
                    ui.add_enabled_ui(s.learned_corner_boost, |ui| {
                        ui.add(egui::Slider::new(&mut s.learned_corner_boost_max_pct, 0.0..=50.0).suffix(" %").text(t!("rb.learn.corner_boost_max")));
                    });
                });
                ui.label(theme::muted(t!("rb.learn.explain")));
                let dir = f.folder.join("rubberband_learned");
                let profiles: Vec<String> = std::fs::read_dir(&dir)
                    .map(|rd| {
                        rd.flatten()
                            .filter(|e| e.path().is_dir())
                            .map(|e| {
                                let n = std::fs::read_dir(e.path())
                                    .map(|r| r.flatten().filter(|x| x.path().extension().is_some_and(|ext| ext == "rbl")).count())
                                    .unwrap_or(0);
                                t!("rb.learn.profile_files", name = e.file_name().to_string_lossy(), n = n)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                ui.horizontal_wrapped(|ui| {
                    if profiles.is_empty() {
                        theme::badge(ui, t!("rb.learn.nothing"), p.muted_fg);
                    } else {
                        theme::badge(ui, &t!("rb.learn.learned", list = profiles.join(", ")), p.success);
                        if ui.add(theme::outline_button(t!("rb.learn.clear"))).clicked() {
                            match std::fs::remove_dir_all(&dir) {
                                Ok(()) => out.message = Some((t!("rb.learn.cleared").into(), true)),
                                Err(e) => out.message = Some((t!("rb.clear_failed", error = e), false)),
                            }
                        }
                    }
                });
            });
            ui.add_space(8.0);

            // --- extra rijlijnen
            theme::card(ui, t!("rb.lanes.title"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(t!("rb.lanes.subtitle"));
                    experimental(ui);
                });
                let track_dir = f.track_content_dir();
                let layout = f.settings.config_track.clone();
                let existing = ai_lanes::existing_lanes(&track_dir);
                ui.horizontal(|ui| {
                    ui.label(t!("rb.lanes.count"));
                    ui.add(egui::DragValue::new(&mut s.extra_lanes).clamp_range(0..=3));
                    ui.label(t!("rb.lanes.spacing"));
                    ui.add(egui::DragValue::new(&mut s.lane_spacing_m).clamp_range(2.2..=6.0).speed(0.1).suffix(" m"));
                });
                ui.horizontal(|ui| {
                    let label = if s.extra_lanes == 0 { t!("rb.lanes.remove") } else { t!("rb.lanes.generate") };
                    if ui.add(theme::outline_button(label)).clicked() {
                        match ai_lanes::generate(&track_dir, &layout, s.extra_lanes as usize, s.lane_spacing_m) {
                            Ok(msg) => {
                                if s.extra_lanes > 0 {
                                    f.extra_text = yaml::set(&f.extra_text, &["AiParams", "LaneWidthMeters"], &fmt(s.lane_spacing_m));
                                }
                                out.message = Some((msg, true));
                            }
                            Err(e) => out.message = Some((e, false)),
                        }
                    }
                    if existing > 0 {
                        theme::badge(ui, &t!("rb.lanes.existing", n = existing), p.success);
                    } else {
                        theme::badge(ui, t!("rb.lanes.none"), p.muted_fg);
                    }
                });
                ui.label(theme::muted(t!(
                    "rb.lanes.explain",
                    spacing = format!("{:.1}", s.lane_spacing_m),
                    dir = track_dir.join("ai").display()
                )));

                // --- baancontrole
                ui.add_space(6.0);
                let check_id = egui::Id::new(("rb_track_check", f.folder.clone()));
                ui.horizontal(|ui| {
                    if ui.add(theme::outline_button(t!("rb.check.button"))).clicked() {
                        let r = crate::content::track_check::check(&track_dir, &f.settings.track, &layout, Some(&f.folder.join("baancontrole")));
                        ui.ctx().data_mut(|d| d.insert_temp(check_id, std::sync::Arc::new(r)));
                    }
                    ui.label(theme::muted(t!("rb.check.explain")));
                });
                if let Some(r) = ui.ctx().data(|d| d.get_temp::<std::sync::Arc<crate::content::track_check::TrackReport>>(check_id)) {
                    ui.horizontal(|ui| {
                        match r.verdict() {
                            "ok" => theme::badge(ui, t!("rb.check.ok"), p.success),
                            "let op" => theme::badge(ui, t!("rb.check.warning"), p.warning),
                            _ => theme::badge(ui, t!("rb.check.no_spline"), p.warning),
                        };
                        ui.strong(r.name());
                        if let Some(plot) = &r.plot {
                            if ui.small_button(t!("rb.check.open_plot")).clicked() {
                                let _ = std::process::Command::new("explorer").arg(plot).spawn();
                            }
                        }
                    });
                    for l in crate::content::track_check::describe(&r) {
                        ui.label(l);
                    }
                    if let Ok(info) = &r.spline {
                        let rec = (info.rec_lanes as i32, info.rec_spacing_m, info.rec_lane_change_s);
                        let current = (s.extra_lanes, s.lane_spacing_m, s.lane_change_s);
                        if (rec.0, (rec.1 * 10.0).round(), rec.2) != (current.0, (current.1 * 10.0).round(), current.2) {
                            if ui.button(t!("rb.check.apply_recommended")).on_hover_text(t!("rb.check.apply_recommended_hover")).clicked() {
                                s.extra_lanes = rec.0;
                                s.lane_spacing_m = (rec.1 * 10.0).round() / 10.0;
                                s.lane_change_s = rec.2;
                            }
                        } else {
                            theme::badge(ui, t!("rb.check.already_recommended"), p.success);
                        }
                    }
                    for pr in &r.problems {
                        ui.colored_label(p.warning, format!("• {pr}"));
                    }
                    for n in &r.notes {
                        ui.label(theme::muted(format!("• {n}")));
                    }
                    ui.label(theme::muted(t!("rb.check.spline_from", dir = r.spline_dir.display())));
                }
            });
            ui.add_space(8.0);

            // --- auto's
            theme::card(ui, t!("rb.cars.title"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(t!("rb.cars.weight"));
                    ui.add(egui::Slider::new(&mut s.car_performance_weight, 0.0..=1.5).custom_formatter(|v, _| match v {
                        v if v < 0.05 => t!("rb.cars.weight_none").into(),
                        v if (v - 1.0).abs() < 0.05 => t!("rb.cars.weight_realistic").into(),
                        v => format!("{v:.2}"),
                    }));
                });
                ui.checkbox(&mut s.adjust_car_physics, t!("rb.cars.adjust_physics"));
                ui.label(theme::muted(t!("rb.cars.explain")));

                ui.horizontal(|ui| {
                    if ui.add_enabled(ac.is_valid(), theme::outline_button(t!("rb.cars.refetch"))).clicked() {
                        let n = fill_cars(&mut s, &models, ac, true);
                        out.message = Some((t!("rb.cars.updated", n = n), true));
                    }
                    if !ac.is_valid() {
                        ui.label(theme::muted(t!("rb.cars.no_ac")));
                    }
                });

                for m in &models {
                    if s.car(m).is_none() {
                        s.cars.push(CarPerf { model: m.clone(), power_hp: 0.0, weight_kg: 0.0, top_speed_kph: 0.0, grip: 1.0, ..Default::default() });
                    }
                }
                egui::Grid::new("rb_cars").num_columns(7).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                    for h in [t!("rb.col.car"), t!("rb.col.role"), t!("rb.col.hp"), "kg", t!("rb.col.hp_kg"), t!("rb.col.top_speed"), t!("rb.col.grip")] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for m in &models {
                        let role = role_of(f, m);
                        let Some(c) = s.cars.iter_mut().find(|c| c.model.eq_ignore_ascii_case(m)) else { continue };
                        ui.label(m);
                        ui.label(role);
                        ui.add(egui::DragValue::new(&mut c.power_hp).clamp_range(0.0..=2000.0).speed(1.0));
                        ui.add(egui::DragValue::new(&mut c.weight_kg).clamp_range(0.0..=5000.0).speed(5.0));
                        if c.known() {
                            ui.label(format!("{:.3}", c.pw()));
                        } else {
                            ui.colored_label(p.warning, t!("rb.cars.unknown"));
                        }
                        ui.add(egui::DragValue::new(&mut c.top_speed_kph).clamp_range(0.0..=500.0).speed(1.0))
                            .on_hover_text(t!("rb.cars.top_speed_hover", kph = format!("{:.0}", c.top_speed())));
                        ui.add(egui::DragValue::new(&mut c.grip).clamp_range(0.5..=2.0).speed(0.01))
                            .on_hover_text(t!("rb.cars.grip_hover"));
                        ui.end_row();
                    }
                });

                // opmerkingen over de autobestanden (ui_car.json, data.acd, collider.kn5)
                if ac.is_valid() {
                    let car_id = egui::Id::new(("rb_car_check", models.clone()));
                    let notes = match ui.ctx().data(|d| d.get_temp::<std::sync::Arc<Vec<String>>>(car_id)) {
                        Some(v) => v,
                        None => {
                            let v: Vec<String> = models
                                .iter()
                                .map(|m| crate::content::car_check::check(ac, m))
                                .filter(|r| !r.problems.is_empty())
                                .map(|r| format!("{}: {}", r.model, r.problems.join("; ")))
                                .collect();
                            let v = std::sync::Arc::new(v);
                            ui.ctx().data_mut(|d| d.insert_temp(car_id, v.clone()));
                            v
                        }
                    };
                    for n in notes.iter() {
                        ui.colored_label(p.warning, format!("• {n}"));
                    }
                }

                // tempo-overzicht
                let (skill, ..) = preset(s.difficulty, &s);
                let ai_models: Vec<&String> = models.iter().filter(|m| f.entries.iter().any(|e| &e.model == *m && e.ai != AiMode::None)).collect();
                let player_models: Vec<&String> = models.iter().filter(|m| f.entries.iter().any(|e| &e.model == *m && e.ai != AiMode::Fixed)).collect();
                if !ai_models.is_empty() && !player_models.is_empty() {
                    ui.add_space(8.0);
                    ui.label(RichText::new(t!("rb.cars.matrix_title")).font(theme::semibold(14.0)));
                    ui.label(theme::muted(t!("rb.cars.matrix_explain")));
                    let avg = average_car(&s);
                    egui::Grid::new("rb_matrix").num_columns(player_models.len() + 1).striped(true).show(ui, |ui| {
                        ui.strong(t!("rb.cars.matrix_corner"));
                        for pm in &player_models {
                            ui.strong(pm.as_str());
                        }
                        ui.end_row();
                        for a in &ai_models {
                            ui.label(a.as_str());
                            for pm in &player_models {
                                let ca = s.car(a).filter(|c| c.known()).cloned().unwrap_or_else(|| avg.clone());
                                let cp = s.car(pm).filter(|c| c.known()).cloned().unwrap_or_else(|| avg.clone());
                                let pace = skill * pace_ratio(&ca, &cp, s.car_performance_weight);
                                let color: Color32 = if pace < 0.97 {
                                    p.success
                                } else if pace < 1.05 {
                                    p.warning
                                } else {
                                    p.destructive
                                };
                                ui.colored_label(color, format!("{:.0}%", pace * 100.0));
                            }
                            ui.end_row();
                        }
                    });
                }
            });

            // --- geavanceerd
            ui.add_space(8.0);
            egui::CollapsingHeader::new(t!("rb.adv.title")).id_source("rb_advanced").show(ui, |ui| {
                egui::Grid::new("rb_adv").num_columns(2).show(ui, |ui| {
                    ui.label(t!("rb.adv.follows"));
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut s.group_average, false, t!("rb.adv.nearest"));
                        ui.radio_value(&mut s.group_average, true, t!("rb.adv.average"));
                    });
                    ui.end_row();
                    ui.label(t!("rb.adv.strength"));
                    ui.add(egui::Slider::new(&mut s.strength, 0.0..=2.0));
                    ui.end_row();
                    ui.label(t!("rb.adv.deadzone"));
                    ui.add(egui::DragValue::new(&mut s.deadzone_m).clamp_range(0.0..=200.0).suffix(" m"));
                    ui.end_row();
                    ui.label(t!("rb.adv.full_effect"));
                    ui.add(egui::DragValue::new(&mut s.full_effect_m).clamp_range(20.0..=2000.0).suffix(" m"));
                    ui.end_row();
                    ui.label(t!("rb.adv.max_range"));
                    ui.add(egui::DragValue::new(&mut s.max_range_m).clamp_range(50.0..=5000.0).suffix(" m"));
                    ui.end_row();
                    ui.label(t!("rb.adv.speed_range"));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut s.min_speed_kph).clamp_range(0.0..=200.0).suffix(" km/h"));
                        ui.label(t!("rb.adv.and"));
                        ui.add(egui::DragValue::new(&mut s.max_speed_kph).clamp_range(50.0..=500.0).suffix(" km/h"));
                    });
                    ui.end_row();
                    ui.label(t!("rb.adv.max_change"));
                    ui.add(egui::DragValue::new(&mut s.max_change_kph_s).clamp_range(1.0..=200.0).suffix(" km/h per s"));
                    ui.end_row();
                    ui.label(t!("rb.adv.overtake"));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut s.overtake_cooldown_s).clamp_range(1.0..=60.0).suffix(" s"));
                        ui.add(egui::DragValue::new(&mut s.overtake_clearance_m).clamp_range(5.0..=100.0).suffix(" m"));
                    });
                    ui.end_row();
                    ui.label(t!("rb.adv.corner_radius"));
                    ui.add(egui::DragValue::new(&mut s.corner_radius_m).clamp_range(20.0..=300.0).suffix(" m"));
                    ui.end_row();
                    ui.label(t!("rb.adv.log_interval"));
                    ui.add(egui::DragValue::new(&mut s.log_interval_s).clamp_range(0..=600).suffix(" s"));
                    ui.end_row();
                });
                ui.checkbox(&mut s.only_blend_upwards, t!("rb.adv.only_upwards"));
                ui.checkbox(&mut s.ignore_oncoming, t!("rb.adv.ignore_oncoming"));
                ui.checkbox(&mut s.enabled, t!("rb.adv.enabled"));
            });
        });
    });

    if s.full_effect_m <= s.deadzone_m {
        s.full_effect_m = s.deadzone_m + 10.0;
    }
    if s.max_speed_kph <= s.min_speed_kph {
        s.max_speed_kph = s.min_speed_kph + 10.0;
    }
    character.clamp_ranges();
    if *character != character_before {
        out.character_changed = true;
    }
    // ook auto's die net zijn aangevuld krijgen hun karakter
    s.apply_character(character);
    let had_doc = plugins::get_doc(&f.plugin_docs, TAG).is_some();
    if s != before || (!had_doc && plugins::is_enabled(f, RUBBERBAND)) {
        s.store(f);
        out.changed = true;
    }
    if f.extra_text != extra_before {
        out.changed = true;
    }
    out
}

/// Zelfde als Personality.MistakeFactor in de plugin, voor een coureur met gemiddeld tempo.
fn mistake_factor(caution: f32) -> f32 {
    1.5 - caution
}

fn role_of(f: &ServerFiles, model: &str) -> &'static str {
    let ai = f.entries.iter().any(|e| e.model == model && e.ai != AiMode::None);
    let player = f.entries.iter().any(|e| e.model == model && e.ai != AiMode::Fixed);
    match (ai, player) {
        (true, true) => t!("rb.role.both"),
        (true, false) => t!("rb.role.ai"),
        _ => t!("rb.role.player"),
    }
}

fn average_car(s: &RubberbandSettings) -> CarPerf {
    let known: Vec<&CarPerf> = s.cars.iter().filter(|c| c.known()).collect();
    if known.is_empty() {
        return CarPerf { model: String::new(), power_hp: 0.0, weight_kg: 0.0, top_speed_kph: 0.0, grip: 1.0, ..Default::default() };
    }
    let n = known.len() as f32;
    let pw = known.iter().map(|c| c.pw()).sum::<f32>() / n;
    CarPerf {
        model: String::new(),
        power_hp: pw * 1000.0,
        weight_kg: 1000.0,
        top_speed_kph: 0.0,
        grip: known.iter().map(|c| c.grip).sum::<f32>() / n,
        ..Default::default()
    }
}

/// Zelfde formule als CarStats.PaceRatio in de plugin.
fn pace_ratio(a: &CarPerf, b: &CarPerf, weight: f32) -> f32 {
    let r = (a.pw() / b.pw()).powf(1.0 / 3.0) * (a.grip / b.grip).sqrt();
    r.powf(weight).clamp(0.6, 1.7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut s = RubberbandSettings {
            difficulty: Difficulty::Hard,
            group_average: true,
            smart_overtaking: true,
            mistakes: true,
            extra_lanes: 2,
            spawn_distance_m: 120.0,
            brake_mistakes: false,
            traction_mistakes: false,
            corner_radius_m: 70.0,
            lane_change_s: [2.5, 3.0, 6.5, 9.0],
            yield_side: "Right".into(),
            yield_close_m: 15.0,
            indicators: false,
            corner_brake_safety: 0.7,
            personality_spread: 0.75,
            aggression_multiplier: 1.4,
            yielding: true,
            yield_distance_m: 90.0,
            yield_speed_diff_kph: 0.0,
            yield_slowdown_percent: 33.0,
            yield_lane_change: false,
            preferred_lanes: true,
            return_to_lane_s: 12.5,
            traffic_snapshot: Some("MaxSpeedKph=80;LaneWidthMeters=3".into()),
            ai_extend: true,
            obstacle_side_clearance_m: 2.6,
            anti_rear_end: false,
            rear_end_closing_kph: 25.0,
            rear_end_distance_m: 30.0,
            follow_seconds: 0.7,
            spawn_at_player_speed: false,
            spawn_match_s: 4.0,
            no_slowdown_m: 100.0,
            max_approach_kph: 30.0,
            require_overlap: false,
            side_attack_boost_pct: 8.0,
            players_in_track_space: false,
            no_move_under_braking: false,
            line_discipline_pct: 60.0,
            mistake_recovery: false,
            driver_types: false,
            skill_rubberband: false,
            rubberband_visibility: 0.8,
            debug_overlay: true,
            director_enabled: false,
            director_max_attackers: 2,
            director_group_gap_s: 2.5,
            director_pressure_cars: 4,
            director_cohesion_pct: 3.5,
            learn_overtake_spots: false,
            overtake_spot_influence_pct: 75.0,
            overtake_explore_pct: 30.0,
            director_event_log: true,
            ..Default::default()
        };
        s.cars.push(CarPerf { model: "ks_mazda_mx5_cup".into(), power_hp: 160.0, weight_kg: 908.0, top_speed_kph: 0.0, grip: 1.15, ..Default::default() });
        s.cars.push(CarPerf { model: "x".into(), power_hp: 0.0, weight_kg: 0.0, top_speed_kph: 250.0, grip: 1.0, ..Default::default() });
        s.extra.push("UpdateIntervalMs: 50".into());
        let again = RubberbandSettings::parse(&s.to_yaml());
        assert_eq!(again, s);
    }

    #[test]
    fn profiles_apply_and_detect() {
        let mut s = RubberbandSettings::default();
        assert_eq!(Profile::detect(&s), None);
        for p in Profile::ALL {
            p.apply(&mut s);
            assert_eq!(Profile::detect(&s), Some(p), "{p:?}");
            // ook na opslaan en opnieuw inlezen
            assert_eq!(Profile::detect(&RubberbandSettings::parse(&s.to_yaml())), Some(p));
        }
        Profile::Hotlap.apply(&mut s);
        assert!(s.yielding && s.yield_speed_diff_kph == 0.0 && !s.mistakes && s.spawn_distance_m == 300.0);
        // Persoonlijkheid is globaal (character.rs): profielen laten die staan.
        s.aggression_multiplier = 1.7;
        s.personality_spread = 0.9;
        assert_eq!(Profile::detect(&s), Some(Profile::Hotlap));
        s.spawn_distance_m = 123.0;
        assert_eq!(Profile::detect(&s), None);
    }

    #[test]
    fn global_character_reaches_every_car_and_roundtrips() {
        let mut c = AiCharacter::default();
        c.personality_spread = 0.7;
        c.aggression_multiplier = 1.3;
        c.driver_types = false;
        c.set_model("bmw_m3_e30_dtm", Some(Character::new(0.25, -0.1, 3.0)));
        let mut s = RubberbandSettings::default();
        s.cars.push(CarPerf { model: "bmw_m3_e30_dtm".into(), grip: 1.15, category: Some(CarCategory::Race), ..Default::default() });
        s.cars.push(CarPerf { model: "ks_mazda_mx5_cup".into(), grip: 1.15, ..Default::default() }); // oude config: geen categorie
        s.cars.push(CarPerf { model: "street".into(), grip: 1.0, category: Some(CarCategory::Street), ..Default::default() });
        s.apply_character(&c);
        assert_eq!((s.personality_spread, s.aggression_multiplier, s.driver_types), (0.7, 1.3, false));
        assert_eq!(s.cars[0].character, Character::new(0.25, -0.1, 3.0));
        assert_eq!(s.cars[1].category, Some(CarCategory::Race));
        assert_eq!(s.cars[1].character, CarCategory::Race.default_character());
        assert_eq!(s.cars[2].character, CarCategory::Street.default_character());
        let yaml_text = s.to_yaml();
        assert!(yaml_text.contains("  Category: Race") && yaml_text.contains("  AggressionOffset: 0.25") && yaml_text.contains("  SkillOffsetPercent: 3"));
        assert_eq!(RubberbandSettings::parse(&yaml_text), s);

        // sync: alleen servers met de plugin aan, en alleen bij een verschil
        let mut f = ServerFiles::new_default(Path::new("."), "t", "track", "");
        assert!(!sync_character(&mut f, &c));
        plugins::set_enabled(&mut f, RUBBERBAND, true);
        s.store(&mut f);
        assert!(!sync_character(&mut f, &c));
        c.set_model("ks_mazda_mx5_cup", Some(Character::new(-0.2, 0.2, -1.0)));
        assert!(sync_character(&mut f, &c));
        let back = RubberbandSettings::load(&f);
        assert_eq!(back.car("ks_mazda_mx5_cup").unwrap().character, Character::new(-0.2, 0.2, -1.0));
    }

    #[test]
    fn easy_modes_none_traffic_race_and_back() {
        use crate::server::{ai_switch, EntrySlot};
        let t = crate::test_util::TempDir::new("rb_easy");
        let template = t.join("template");
        crate::test_util::write(&template.join("plugins/RubberbandPlugin/RubberbandPlugin.dll"), "dll");
        let mut f = ServerFiles::new_default(&t.join("server"), "n", "t", "");
        for _ in 0..6 {
            f.entries.push(EntrySlot::new("car", "", AiMode::None));
        }
        let mut s = RubberbandSettings::default();
        assert_eq!(easy_mode(&f), EasyMode::NoAi);

        // Verkeer: AI aan, de helft van de plekken AI, geen plugin.
        set_easy_mode(&mut f, &mut s, &template, None, EasyMode::Traffic);
        assert_eq!(easy_mode(&f), EasyMode::Traffic);
        assert_eq!(ai_switch::ai_count(&f), 3);
        assert!(!plugins::is_enabled(&f, RUBBERBAND));

        // Tegenstanders: plugin geïnstalleerd en aan, profiel Race, alle AI rond één speler.
        set_easy_mode(&mut f, &mut s, &template, None, EasyMode::Race);
        assert_eq!(easy_mode(&f), EasyMode::Race);
        assert!(plugins::is_installed(&f.folder, RUBBERBAND));
        assert_eq!(Profile::detect(&s), Some(Profile::Race));
        assert_eq!(f.ai.ai_per_player_target_count, 3);
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "AiPerPlayerTargetCount"]).as_deref(), Some("3"));
        assert_eq!(yaml::get(&f.extra_text, &["EnableAi"]).as_deref(), Some("true"));

        // Terug naar Verkeer: plugin uit, AI blijft.
        set_easy_mode(&mut f, &mut s, &template, None, EasyMode::Traffic);
        assert_eq!(easy_mode(&f), EasyMode::Traffic);

        // Geen AI, dan weer Tegenstanders: dezelfde plekken komen terug.
        set_easy_mode(&mut f, &mut s, &template, None, EasyMode::NoAi);
        assert_eq!(easy_mode(&f), EasyMode::NoAi);
        assert_eq!(yaml::get(&f.extra_text, &["EnableAi"]).as_deref(), Some("false"));
        set_easy_mode(&mut f, &mut s, &template, None, EasyMode::Race);
        assert_eq!((easy_mode(&f), ai_switch::ai_count(&f)), (EasyMode::Race, 3));

        // Zonder plugin in de bronmap: blijft Geen AI, met een foutmelding.
        let mut g = ServerFiles::new_default(&t.join("other"), "n", "t", "");
        g.entries.push(EntrySlot::new("car", "", AiMode::None));
        let msg = set_easy_mode(&mut g, &mut s, &t.join("nope"), None, EasyMode::Race);
        assert!(matches!(msg, Some((_, false))));
        assert_eq!(easy_mode(&g), EasyMode::NoAi);
    }

    #[test]
    fn spawn_and_mode_switch_restore_traffic() {
        let extra = "EnableAi: true\nEnablePlugins: []\nAiParams:\n  MaxSpeedKph: 80\n  MinSpawnDistancePoints: 100\n  MaxSpawnDistancePoints: 400\n  SpawnSafetyDistanceToPlayerMeters: 150\n  LaneWidthMeters: 3\n";
        let mut f = ServerFiles::new_default(Path::new("."), "t", "track", "");
        f.extra_text = extra.to_string();
        let mut s = RubberbandSettings {
            spawn_distance_m: 60.0,
            ..Default::default()
        };
        switch_to_race(&mut f, &mut s, 1.5);
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "MinSpawnDistancePoints"]).as_deref(), Some("40"));
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "SpawnSafetyDistanceToPlayerMeters"]).as_deref(), Some("42"));
        // breed venster: max(3 × 40, 40 + 50) punten
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "MaxSpawnDistancePoints"]).as_deref(), Some("120"));
        // pizzavorm: 300 m vooruit, 150 m achter → radius 225, offset 75
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "PlayerRadiusMeters"]).as_deref(), Some("225"));
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "PlayerPositionOffsetMeters"]).as_deref(), Some("75"));
        assert_eq!(keep_behind_m(&f), Some(150.0));
        apply_keep_zone(&mut f, 60.0, 80.0);
        assert_eq!(keep_behind_m(&f), Some(80.0));
        // spawnafstand wijzigen houdt de gekozen afstand achter je vast
        apply_spawn(&mut f, 100.0, 1.5);
        assert_eq!(keep_behind_m(&f), Some(80.0));
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "PlayerRadiusMeters"]).as_deref(), Some("240"));
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "MaxSpeedKph"]).as_deref(), Some("160"));
        assert!(s.traffic_snapshot.as_deref().unwrap().contains("MaxSpeedKph=80"));
        switch_to_free_roam(&mut f, &mut s);
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "MaxSpeedKph"]).as_deref(), Some("80"));
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "MinSpawnDistancePoints"]).as_deref(), Some("100"));
        assert!(s.traffic_snapshot.is_none());
    }

    /// `cargo test dump_example -- --ignored --nocapture` toont een voorbeeldconfig.
    #[test]
    #[ignore]
    fn dump_example() {
        let mut s = RubberbandSettings::default();
        Profile::TrackDay.apply(&mut s);
        s.slipstream = true;
        s.mistake_frequency = 3.0;
        s.personality_spread = 0.6;
        s.yield_speed_diff_kph = 0.0;
        s.return_to_lane_s = 4.0;
        s.extra_lanes = 2;
        s.lane_spacing_m = 3.5;
        s.traffic_snapshot = Some("MaxSpeedKph=80".into());
        s.cars.push(CarPerf { model: "ks_mazda_mx5_cup".into(), power_hp: 160.0, weight_kg: 908.0, top_speed_kph: 0.0, grip: 1.15, ..Default::default() });
        s.cars.push(CarPerf { model: "ford_fiesta_st_PS340".into(), power_hp: 230.0, weight_kg: 1200.0, top_speed_kph: 0.0, grip: 1.0, category: Some(CarCategory::Street), ..Default::default() });
        s.cars.push(CarPerf { model: "bmw_m3_e30_dtm".into(), power_hp: 350.0, weight_kg: 945.0, top_speed_kph: 280.0, grip: 1.15, category: Some(CarCategory::Race), ..Default::default() });
        // globaal karakter met een eigen waarde voor de M3
        let mut c = AiCharacter::default();
        c.personality_spread = 0.6;
        c.set_model("bmw_m3_e30_dtm", Some(Character::new(0.4, -0.2, 3.0)));
        s.apply_character(&c);
        println!("---\n!{TAG}\n{}", s.to_yaml());
    }

    /// Leest de auto's van de Mettet-server uit de lokale AC-installatie (overgeslagen als die er niet is).
    #[test]
    fn reads_cars_from_ac_install() {
        let ac = AcContent::scan(Path::new(&crate::content::ac_content::default_ac_folder()));
        if !ac.car_dir("ks_mazda_mx5_cup").is_dir() {
            return;
        }
        let mx5 = car_from_ac(&ac, "ks_mazda_mx5_cup").unwrap();
        assert_eq!(mx5.power_hp, 160.0);
        assert_eq!(mx5.weight_kg, 908.0);
    }

    #[test]
    fn parses_numbers_from_specs() {
        assert_eq!(first_number("350+bhp"), Some(350.0));
        assert_eq!(first_number("1200 kg"), Some(1200.0));
        assert_eq!(first_number("--km/h"), None);
        // Echte Kunos-teksten uit ui_car.json (specs: bhp, weight, topspeed, pwratio, torque).
        assert_eq!(first_number("1210kg"), Some(1210.0));
        assert_eq!(first_number("1.210kg"), Some(1210.0));
        assert_eq!(first_number("1,200 kg"), Some(1200.0));
        assert_eq!(first_number("1 200kg"), Some(1200.0));
        assert_eq!(first_number("1.234.567 x"), Some(1234567.0));
        assert_eq!(first_number("245bhp"), Some(245.0));
        assert_eq!(first_number("0.296kg/hp"), Some(0.296));
        assert_eq!(first_number("0.296"), Some(0.296));
        assert_eq!(first_number("1.2kg"), Some(1.2));
        assert_eq!(first_number("1.25 t"), Some(1.25));
        assert_eq!(first_number("+300km/h"), Some(300.0));
        assert_eq!(first_number("390Nm"), Some(390.0));
        // Drie cijfers aan het eind zonder eenheid: decimaal (geen duizendtal te herkennen).
        assert_eq!(first_number("1.250"), Some(1.25));
        let t = "{ \"specs\": { \"bhp\": \"160bhp\", \"weight\": \"908kg\", \"topspeed\": null } }";
        assert_eq!(json_value(t, "bhp").as_deref(), Some("160bhp"));
        assert_eq!(json_value(t, "topspeed"), None);
    }

    #[test]
    fn pace_matches_plugin() {
        let mx5 = CarPerf { model: "a".into(), power_hp: 160.0, weight_kg: 908.0, top_speed_kph: 0.0, grip: 1.15, ..Default::default() };
        let m3 = CarPerf { model: "b".into(), power_hp: 350.0, weight_kg: 945.0, top_speed_kph: 0.0, grip: 1.2, ..Default::default() };
        let r = pace_ratio(&m3, &mx5, 1.0);
        assert!((r - 1.30).abs() < 0.02, "{r}");
        assert!((pace_ratio(&m3, &mx5, 0.0) - 1.0).abs() < 1e-6);
    }

    /// Top-level keys (en de keys per auto) die `to_yaml` schrijft.
    fn written_keys(yaml_text: &str) -> (Vec<String>, Vec<String>) {
        let (mut top, mut car) = (Vec::new(), Vec::new());
        for line in yaml_text.lines() {
            if line.trim_start().starts_with('#') || line.trim().is_empty() || line.starts_with("- \"") {
                continue;
            }
            let (k, _) = line.split_once(':').unwrap_or_else(|| panic!("geen key in regel '{line}'"));
            if let Some(rest) = k.strip_prefix("- ") {
                car.push(rest.trim().to_string());
            } else if k.starts_with(' ') {
                car.push(k.trim().to_string());
            } else {
                top.push(k.to_string());
            }
        }
        (top, car)
    }

    fn full_settings() -> RubberbandSettings {
        let mut s = RubberbandSettings::default();
        s.cars.push(CarPerf {
            model: "a".into(),
            power_hp: 100.0,
            weight_kg: 1000.0,
            top_speed_kph: 180.0,
            grip: 1.0,
            category: Some(CarCategory::Street),
            ..Default::default()
        });
        s.traffic_snapshot = Some("MaxSpeedKph=80".into());
        s.ai_names = vec!["Racer_A".into()];
        s
    }

    /// Namen met YAML-tekens (: # " ' \ -) komen ongeschonden terug; lege regels vallen weg.
    #[test]
    fn ai_names_roundtrip() {
        let mut s = RubberbandSettings::default();
        s.ai_names = vec!["Racer_A".into(), "  ".into(), "Dr. \"Q\": #1".into(), "- it's \\ me".into(), "".into()];
        let yaml = s.to_yaml();
        assert!(yaml.contains("AiNames:\n- \"Racer_A\"\n"), "{yaml}");
        let back = RubberbandSettings::parse(&yaml);
        assert_eq!(back.ai_names, vec!["Racer_A", "Dr. \"Q\": #1", "- it's \\ me"]);
        assert!(back.extra.is_empty(), "{:?}", back.extra);
        assert!(RubberbandSettings::parse("AiNames: []\nEnabled: true").ai_names.is_empty());
        assert_eq!(RubberbandSettings::parse("AiNames:\n  - 'O''Neil'\n  - Plain Name\nEnabled: false").ai_names, vec!["O'Neil", "Plain Name"]);
    }

    /// Elke key die de wrapper schrijft moet als property bestaan in RubberbandConfiguration.cs,
    /// anders weigert de plugin (YamlDotNet) de config.
    #[test]
    fn written_keys_exist_in_plugin_configuration() {
        let cs_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("plugins-src")
            .join("RubberbandPlugin")
            .join("RubberbandConfiguration.cs");
        let Ok(cs) = std::fs::read_to_string(&cs_path) else {
            eprintln!("{} niet gevonden; test overgeslagen", cs_path.display());
            return;
        };
        // Properties per klasse: `public <type> <Naam> { get; set; }`.
        let class_props = |class: &str| -> Vec<String> {
            let start = cs.find(&format!("public class {class}")).unwrap_or_else(|| panic!("klasse {class}"));
            let body = &cs[start..];
            let end = body[1..].find("\npublic class ").map(|i| i + 1).unwrap_or(body.len());
            body[..end]
                .lines()
                .filter(|l| l.contains("{ get;"))
                .filter_map(|l| l.split('{').next()?.split_whitespace().last().map(str::to_string))
                .collect()
        };
        let config = class_props("RubberbandConfiguration");
        let car = class_props("CarPerformance");
        assert!(config.len() > 50, "{config:?}");
        let (top, car_keys) = written_keys(&full_settings().to_yaml());
        let mut missing: Vec<String> = top.iter().filter(|k| !config.contains(k)).cloned().collect();
        missing.extend(car_keys.iter().filter(|k| !car.contains(k)).map(|k| format!("Cars.{k}")));
        assert!(missing.is_empty(), "keys die de plugin niet kent: {missing:?}");
        assert_eq!(
            car_keys,
            vec!["Model", "PowerHp", "WeightKg", "TopSpeedKph", "GripFactor", "Category", "AggressionOffset", "CautionOffset", "SkillOffsetPercent"]
        );
        // Geen dubbele keys.
        let mut sorted = top.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), top.len());
    }

    #[test]
    fn every_profile_and_difficulty_is_stable() {
        for profile in [None, Some(Profile::TrackDay), Some(Profile::Race), Some(Profile::Hotlap)] {
            for d in Difficulty::ALL {
                let mut s = full_settings();
                if let Some(p) = profile {
                    p.apply(&mut s);
                }
                s.difficulty = d;
                let text = s.to_yaml();
                let back = RubberbandSettings::parse(&text);
                assert_eq!(back, s, "{profile:?} {d:?}");
                assert_eq!(back.to_yaml(), text, "{profile:?} {d:?}");
                assert!(text.contains(&format!("\nDifficulty: {}\n", d.as_str())));
                assert!(text.starts_with("# Ingesteld via de wrapper (tab Rubberband AI).\n# wrapper-traffic: MaxSpeedKph=80\nEnabled: true\n"));
                assert!(!text.ends_with('\n'));
            }
        }
    }

    #[test]
    fn store_and_load_through_server_files() {
        let t = crate::test_util::TempDir::new("rb_store");
        let mut f = ServerFiles::new_default(t.path(), "n", "t", "");
        f.plugin_docs = "---\n!OtherConfiguration\nA: 1\n".into();
        assert_eq!(RubberbandSettings::load(&f), RubberbandSettings::default());
        let mut s = full_settings();
        Profile::Race.apply(&mut s);
        s.difficulty = Difficulty::Expert;
        s.store(&mut f);
        assert!(f.plugin_docs.starts_with("---\n!OtherConfiguration\nA: 1\n---\n!RubberbandConfiguration\n# Ingesteld"));
        f.save().unwrap();
        let again = ServerFiles::load(t.path()).unwrap();
        assert_eq!(RubberbandSettings::load(&again), s);
        assert_eq!(plugins::get_doc(&again.plugin_docs, "OtherConfiguration").as_deref(), Some("A: 1"));
        // Opnieuw opslaan met dezelfde instellingen: plugin-documenten blijven gelijk.
        let mut again = again;
        let docs = again.plugin_docs.clone();
        s.store(&mut again);
        assert_eq!(again.plugin_docs, docs);
    }

    #[test]
    fn parse_details() {
        let body = "Difficulty: nonsense\nMode: groupaverage\nEnabled: TRUE\nLogIntervalSeconds: 2.9\nExtraLanes: x\n\
                    UnknownKey: 5\nUnknownBlock:\n  Child: 1\nStrength: abc\nCars:\n- Model: \"q\"\n  GripFactor: 0\n  PowerHp: n/a\n- Model: r\nAfterCars: 1\n";
        let s = RubberbandSettings::parse(body);
        assert_eq!(s.difficulty, Difficulty::Medium);
        assert!(s.group_average && s.enabled);
        assert_eq!(s.log_interval_s, 2);
        // Ongeldig getal bij ExtraLanes = 0, bij andere velden blijft de standaardwaarde staan.
        assert_eq!(s.extra_lanes, 0);
        assert_eq!(s.strength, 1.0);
        assert_eq!(s.cars.len(), 2);
        assert_eq!((s.cars[0].model.as_str(), s.cars[0].grip, s.cars[0].power_hp), ("q", 1.0, 0.0));
        assert_eq!(s.cars[1].model, "r");
        // Onbekende regels blijven bewaard (ook ingesprongen) en komen vóór Cars terug.
        assert_eq!(s.extra, vec!["UnknownKey: 5", "UnknownBlock:", "  Child: 1", "AfterCars: 1"]);
        let out = s.to_yaml();
        let i_extra = out.find("UnknownKey: 5\nUnknownBlock:\n  Child: 1\nAfterCars: 1\nCars:\n- Model: q\n").unwrap();
        assert!(i_extra > out.find("LaneSpacingMeters").unwrap());
        assert_eq!(RubberbandSettings::parse(&out), s);
    }

    #[test]
    fn to_yaml_clamps_some_values() {
        let mut s = RubberbandSettings {
            obstacle_side_clearance_m: 10.0,
            follow_seconds: 0.0,
            rubberband_visibility: 2.0,
            line_discipline_pct: 150.0,
            ..Default::default()
        };
        let back = RubberbandSettings::parse(&s.to_yaml());
        // Begrensd bij schrijven én bij lezen: ook een met de hand aangepaste config geeft geen waarden buiten het bereik.
        let read = RubberbandSettings::parse(
            "ObstacleSideClearanceMeters: 10\nFollowSeconds: 0\nRubberbandVisibility: 2\nLineDisciplinePercent: 150\nRearEndClosingKph: 1\nRearEndDistanceMeters: 99\nSpawnMatchSeconds: -3\nNoSlowdownMeters: 900\nMaxApproachKph: 100\nSideAttackBoostPercent: 40",
        );
        assert_eq!(read.obstacle_side_clearance_m, 4.0);
        assert_eq!(read.follow_seconds, 0.3);
        assert_eq!(read.rubberband_visibility, 1.0);
        assert_eq!(read.line_discipline_pct, 100.0);
        assert_eq!((read.rear_end_closing_kph, read.rear_end_distance_m), (5.0, 60.0));
        assert_eq!((read.spawn_match_s, read.no_slowdown_m), (0.0, 300.0));
        assert_eq!((read.max_approach_kph, read.side_attack_boost_pct), (60.0, 15.0));
        assert_eq!(RubberbandSettings::parse(&read.to_yaml()), read);
        assert_eq!(back.obstacle_side_clearance_m, 4.0);
        assert_eq!(back.follow_seconds, 0.3);
        assert_eq!(back.rubberband_visibility, 1.0);
        assert_eq!(back.line_discipline_pct, 100.0);
        assert_ne!(back, s);
        let d = RubberbandSettings::parse("DirectorMaxAttackersPerGroup: 9\nDirectorGroupGapSeconds: 0.1\nDirectorPressureCars: -2\nDirectorCohesionPercent: 50\nOvertakeSpotInfluencePercent: 300\nOvertakeExplorePercent: 99");
        assert_eq!((d.director_max_attackers, d.director_group_gap_s, d.director_pressure_cars), (3, 0.5, 0));
        assert_eq!((d.director_cohesion_pct, d.overtake_spot_influence_pct, d.overtake_explore_pct), (5.0, 100.0, 50.0));
        // Niet begrensd: bijvoorbeeld de spawnafstand.
        s.spawn_distance_m = -5.0;
        assert_eq!(RubberbandSettings::parse(&s.to_yaml()).spawn_distance_m, -5.0);
    }

    #[test]
    fn default_yaml_snapshot() {
        let text = RubberbandSettings::default().to_yaml();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 117, "{text}");
        assert!(lines.contains(&"AiNames: []"));
        assert!(lines.contains(&"DirectorEnabled: true"));
        assert!(lines.contains(&"DirectorMaxAttackersPerGroup: 1"));
        assert!(lines.contains(&"DirectorEventLog: false"));
        assert_eq!(lines[1], "Enabled: true");
        assert_eq!(lines[2], "Difficulty: Medium");
        assert_eq!(lines[3], "Mode: Nearest");
        assert!(lines.contains(&"PlayerSpeedBlend: 0.6"));
        assert!(lines.contains(&"YieldSide: Optimal"));
        assert!(lines.contains(&"LaneChangeSeconds200: 12.8"));
        assert!(lines.contains(&"AiSideGapMeters: 2.4"));
        assert_eq!(*lines.last().unwrap(), "Cars: []");
        assert_eq!(fmt(0.1 + 0.2), "0.3");
        assert_eq!(fmt(-0.0001), "-0");
    }

    #[test]
    fn spawn_window_math() {
        let mut f = ServerFiles::new_default(Path::new("."), "t", "track", "");
        f.extra_text = "AiParams:\n  MaxSpeedKph: 80\n".into();
        // Afstand 0 of minder: niets.
        apply_spawn(&mut f, 0.0, 1.0);
        assert_eq!(f.extra_text, "AiParams:\n  MaxSpeedKph: 80\n");
        // Minimaal 5 punten, venster minimaal +50, veiligheidsafstand 20..150.
        apply_spawn(&mut f, 2.0, 1.0);
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "MinSpawnDistancePoints"]).as_deref(), Some("5"));
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "MaxSpawnDistancePoints"]).as_deref(), Some("55"));
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "SpawnSafetyDistanceToPlayerMeters"]).as_deref(), Some("20"));
        // Spacing onder 0,3 m telt als 0,3.
        apply_spawn(&mut f, 300.0, 0.1);
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "MinSpawnDistancePoints"]).as_deref(), Some("1000"));
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "SpawnSafetyDistanceToPlayerMeters"]).as_deref(), Some("150"));
        // Pizzavorm: vooruit 4× afstand (min 300), achter 150 standaard.
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "PlayerRadiusMeters"]).as_deref(), Some("675"));
        assert_eq!(yaml::get(&f.extra_text, &["AiParams", "PlayerPositionOffsetMeters"]).as_deref(), Some("525"));
        assert_eq!(keep_behind_m(&f), Some(150.0));
        // Offset 0 (oude race-config) telt niet als keuze.
        f.extra_text = yaml::set(&f.extra_text, &["AiParams", "PlayerPositionOffsetMeters"], "0");
        assert_eq!(keep_behind_m(&f), None);
        // Achter wordt begrensd tot 30..vooruit.
        apply_keep_zone(&mut f, 50.0, 5.0);
        assert_eq!(keep_behind_m(&f), Some(30.0));
    }

    #[test]
    fn car_data_from_fake_install() {
        let t = crate::test_util::TempDir::new("rb_cars");
        let mut ac = AcContent::default();
        ac.root = t.path().to_path_buf();
        let car = |m: &str, json: &str| crate::test_util::write(&ac.car_dir(m).join("ui/ui_car.json"), json);
        car("slick", "{\"tags\": [\"Slicks\", \"race\"], \"specs\": {\"bhp\": \"500 bhp\", \"weight\": \"1.200kg\", \"topspeed\": \"300km/h\"}}");
        car("semi", "{\"class\": \"Race\", \"tags\": [], \"specs\": {\"bhp\": \"200\"}}");
        car("drift", "{\"tags\": [\"#Drift\"]}");
        car("old", "{\"tags\": [\"vintage\"]}");
        let g = |m: &str| car_from_ac(&ac, m).unwrap();
        assert_eq!(g("slick").grip, 1.30);
        assert_eq!((g("slick").power_hp, g("slick").top_speed_kph), (500.0, 300.0));
        // "1.200kg": punt als duizendtal.
        assert_eq!(g("slick").weight_kg, 1200.0);
        assert_eq!(g("semi").grip, 1.15);
        assert_eq!(g("drift").grip, 0.95);
        assert_eq!(g("old").grip, 0.90);
        assert!(car_from_ac(&ac, "missing").is_none());
        let mut s = RubberbandSettings::default();
        s.cars.push(CarPerf { model: "SEMI".into(), power_hp: 1.0, weight_kg: 1.0, top_speed_kph: 0.0, grip: 2.0, ..Default::default() });
        let models: Vec<String> = ["semi", "drift", "missing"].iter().map(|m| m.to_string()).collect();
        assert_eq!(fill_cars(&mut s, &models, &ac, false), 1);
        assert_eq!(s.cars[0].grip, 2.0);
        assert_eq!(fill_cars(&mut s, &models, &ac, true), 2);
        assert_eq!(s.cars[0].model, "semi");
        assert_eq!(s.cars.len(), 2);
    }
}
