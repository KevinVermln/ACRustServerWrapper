//! Formulieren in de indeling van Content Manager (Regels, Condities, Sessies, Overig).
//! Alles leest en schrijft rechtstreeks in `server_cfg.ini`; de aanroeper synchroniseert
//! `ServerSettings` ervoor en erna, zodat beide kanten gelijk blijven.

use crate::server::ini::Ini;
use crate::theme;
use eframe::egui;
use std::ops::RangeInclusive;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum ServerSub {
    #[default]
    Main,
    Rules,
    Conditions,
    Sessions,
    Other,
    Content,
}

impl ServerSub {
    pub fn items() -> Vec<(ServerSub, String)> {
        vec![
            (ServerSub::Main, "Main".into()),
            (ServerSub::Rules, t!("form.tab.rules").into()),
            (ServerSub::Conditions, t!("form.tab.conditions").into()),
            (ServerSub::Sessions, t!("form.tab.sessions").into()),
            (ServerSub::Other, t!("form.tab.other").into()),
            (ServerSub::Content, t!("form.tab.content").into()),
        ]
    }
}

const LABEL_W: f32 = 200.0;
const SLIDER_W: f32 = 320.0;

// ---------- Bouwstenen ----------

/// Twee kolommen als er ruimte is, anders onder elkaar. `add` krijgt de kolomindex.
pub fn two_cols(ui: &mut egui::Ui, mut add: impl FnMut(&mut egui::Ui, usize)) {
    if ui.available_width() >= 1100.0 {
        ui.columns(2, |cols| {
            for (i, col) in cols.iter_mut().enumerate() {
                add(col, i);
            }
        });
    } else {
        add(ui, 0);
        ui.add_space(10.0);
        add(ui, 1);
    }
}

pub fn grid(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    // Schuifregelaar past zich aan de beschikbare breedte aan (label + waardeveld eraf).
    ui.spacing_mut().slider_width = (ui.available_width() - LABEL_W - 120.0).clamp(120.0, SLIDER_W);
    egui::Grid::new(id)
        .num_columns(2)
        .min_col_width(LABEL_W)
        .spacing([12.0, 8.0])
        .show(ui, add);
}

pub fn label(ui: &mut egui::Ui, text: &str, help: &str) {
    let r = ui.label(text);
    if !help.is_empty() {
        r.on_hover_text(help);
    }
}

fn get_i(ini: &Ini, sec: &str, key: &str, default: i64) -> i64 {
    ini.get(sec, key)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .map(|v| v.round() as i64)
        .unwrap_or(default)
}

/// Schuifregelaar voor een geheel getal met eenheid.
pub fn num(
    ui: &mut egui::Ui,
    ini: &mut Ini,
    sec: &str,
    key: &str,
    default: i64,
    range: RangeInclusive<i64>,
    suffix: &str,
) -> bool {
    let mut v = get_i(ini, sec, key, default);
    let changed = ui.add(egui::Slider::new(&mut v, range).suffix(suffix)).changed();
    if changed {
        ini.set(sec, key, v.to_string());
    }
    changed
}

/// Eigen weergave en invoer van een schuifregelaar, bijvoorbeeld "Uit" of mm:ss.
pub struct SliderText<F, P> {
    fmt: F,
    parse: P,
}

impl<F: Fn(i64) -> String + 'static, P: Fn(&str) -> Option<i64> + 'static> SliderText<F, P> {
    pub fn new(fmt: F, parse: P) -> Self {
        Self { fmt, parse }
    }
}

impl SliderText<fn(i64) -> String, fn(&str) -> Option<i64>> {
    /// Seconden als m:ss of h:mm:ss.
    pub fn secs() -> Self {
        Self { fmt: fmt_secs, parse: parse_secs }
    }
}

/// Schuifregelaar met eigen weergave, bijvoorbeeld "Uit" of mm:ss.
fn num_fmt<F, P>(
    ui: &mut egui::Ui,
    ini: &mut Ini,
    sec: &str,
    key: &str,
    default: i64,
    range: RangeInclusive<i64>,
    text: SliderText<F, P>,
) -> bool
where
    F: Fn(i64) -> String + 'static,
    P: Fn(&str) -> Option<i64> + 'static,
{
    let SliderText { fmt, parse } = text;
    let mut v = get_i(ini, sec, key, default);
    let changed = ui
        .add(
            egui::Slider::new(&mut v, range)
                .custom_formatter(move |x, _| fmt(x.round() as i64))
                .custom_parser(move |s| parse(s).map(|x| x as f64)),
        )
        .changed();
    if changed {
        ini.set(sec, key, v.to_string());
    }
    changed
}

/// Seconden als m:ss of h:mm:ss.
fn fmt_secs(s: i64) -> String {
    let (h, m, sec) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

fn parse_secs(s: &str) -> Option<i64> {
    let parts: Vec<i64> = s.trim().split(':').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    Some(parts.iter().fold(0, |acc, p| acc * 60 + p))
}

fn parse_leading_int(s: &str) -> Option<i64> {
    let t: String = s.trim().chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
    t.parse().ok()
}

pub fn check(ui: &mut egui::Ui, ini: &mut Ini, sec: &str, key: &str, default: bool, text: &str) -> bool {
    let mut v = ini.get_bool(sec, key, default);
    let changed = ui.checkbox(&mut v, text).changed();
    if changed {
        ini.set_bool(sec, key, v);
    }
    changed
}

fn choice(
    ui: &mut egui::Ui,
    ini: &mut Ini,
    sec: &str,
    key: &str,
    default: i64,
    options: &[(i64, &str)],
) -> bool {
    let v = get_i(ini, sec, key, default);
    let current = options
        .iter()
        .find(|(k, _)| *k == v)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| v.to_string());
    let mut changed = false;
    egui::ComboBox::from_id_source(format!("choice_{sec}_{key}"))
        .width(ui.spacing().slider_width + 50.0)
        .selected_text(current)
        .show_ui(ui, |ui| {
            for (k, l) in options {
                if ui.selectable_label(*k == v, *l).clicked() && *k != v {
                    ini.set(sec, key, k.to_string());
                    changed = true;
                }
            }
        });
    changed
}

pub fn text(ui: &mut egui::Ui, ini: &mut Ini, sec: &str, key: &str, hint: &str) -> bool {
    let mut v = ini.get(sec, key).unwrap_or("").to_string();
    let changed = ui
        .add(egui::TextEdit::singleline(&mut v).desired_width(ui.spacing().slider_width + 60.0).hint_text(hint))
        .changed();
    if changed {
        ini.set(sec, key, v);
    }
    changed
}

/// Kop met vinkje dat een hele sectie aan- of uitzet (bijv. [QUALIFY]).
fn section_toggle(ui: &mut egui::Ui, ini: &mut Ini, sec: &str, title: &str, defaults: &[(&str, &str)]) -> bool {
    let mut on = ini.has_section(sec);
    let changed = ui
        .checkbox(&mut on, egui::RichText::new(title).font(theme::semibold(15.0)))
        .changed();
    if changed {
        if on {
            for (k, v) in defaults {
                if ini.get(sec, k).is_none() {
                    ini.set(sec, k, *v);
                }
            }
        } else {
            ini.remove_section(sec);
        }
    }
    changed
}

fn assist() -> [(i64, &'static str); 3] {
    [(0, t!("form.assist.denied")), (1, t!("form.assist.factory")), (2, t!("form.assist.forced"))]
}

// ---------- Regels ----------

pub fn rules(ui: &mut egui::Ui, ini: &mut Ini) -> bool {
    let mut c = false;
    let s = "SERVER";
    two_cols(ui, |ui, col| {
        if col == 0 {
        theme::card(ui, t!("form.rules.assists"), |ui| {
            grid(ui, "cm_assists", |ui| {
                label(ui, "ABS:", "ABS_ALLOWED");
                c |= choice(ui, ini, s, "ABS_ALLOWED", 1, &assist());
                ui.end_row();
                label(ui, t!("form.rules.tc"), "TC_ALLOWED");
                c |= choice(ui, ini, s, "TC_ALLOWED", 1, &assist());
                ui.end_row();
                ui.label("");
                ui.vertical(|ui| {
                    c |= check(ui, ini, s, "STABILITY_ALLOWED", false, t!("form.rules.stability"));
                    c |= check(ui, ini, s, "AUTOCLUTCH_ALLOWED", false, t!("form.rules.autoclutch"));
                    c |= check(ui, ini, s, "TYRE_BLANKETS_ALLOWED", false, t!("form.rules.tyre_blankets"));
                    c |= check(ui, ini, s, "FORCE_VIRTUAL_MIRROR", true, t!("form.rules.virtual_mirror"));
                });
                ui.end_row();
            });
        });
        ui.add_space(10.0);
        theme::card(ui, t!("form.rules.voting"), |ui| {
            grid(ui, "cm_voting", |ui| {
                label(ui, t!("form.rules.kick_quorum"), t!("form.rules.kick_quorum_hover"));
                c |= num(ui, ini, s, "KICK_QUORUM", 80, 0..=100, " %");
                ui.end_row();
                label(ui, t!("form.rules.voting_quorum"), t!("form.rules.voting_quorum_hover"));
                c |= num(ui, ini, s, "VOTING_QUORUM", 70, 0..=100, " %");
                ui.end_row();
                label(ui, t!("form.rules.vote_duration"), t!("form.rules.vote_duration_hover"));
                c |= num_fmt(ui, ini, s, "VOTE_DURATION", 20, 5..=300, SliderText::secs());
                ui.end_row();
                label(ui, t!("form.rules.after_kick"), "BLACKLIST_MODE");
                c |= choice(
                    ui,
                    ini,
                    s,
                    "BLACKLIST_MODE",
                    1,
                    &[(0, t!("form.rules.kick_rejoin")), (1, t!("form.rules.kick_until_restart")), (2, t!("form.rules.kick_blacklist"))],
                );
                ui.end_row();
                label(ui, t!("form.rules.max_contacts"), t!("form.rules.max_contacts_hover"));
                c |= num_fmt(
                    ui,
                    ini,
                    s,
                    "MAX_CONTACTS_PER_KM",
                    -1,
                    -1..=20,
                    SliderText::new(
                        |v| if v < 0 { t!("form.off").into() } else { v.to_string() },
                        |t| if t.trim().to_lowercase() == t!("form.off").to_lowercase() { Some(-1) } else { parse_leading_int(t) },
                    ),
                );
                ui.end_row();
            });
        });

        } else {
        theme::card(ui, t!("form.rules.realism"), |ui| {
            grid(ui, "cm_realism", |ui| {
                label(ui, t!("form.rules.fuel_rate"), "FUEL_RATE");
                c |= num(ui, ini, s, "FUEL_RATE", 100, 0..=500, " %");
                ui.end_row();
                label(ui, t!("form.rules.damage"), "DAMAGE_MULTIPLIER");
                c |= num(ui, ini, s, "DAMAGE_MULTIPLIER", 100, 0..=100, " %");
                ui.end_row();
                label(ui, t!("form.rules.tyre_wear"), "TYRE_WEAR_RATE");
                c |= num(ui, ini, s, "TYRE_WEAR_RATE", 100, 0..=500, " %");
                ui.end_row();
                label(ui, t!("form.rules.tyres_out"), t!("form.rules.tyres_out_hover"));
                c |= num_fmt(
                    ui,
                    ini,
                    s,
                    "ALLOWED_TYRES_OUT",
                    2,
                    -1..=4,
                    SliderText::new(
                        |v| if v < 0 { t!("form.rules.no_penalty").into() } else { t!("form.rules.n_tyres", n = v) },
                        |t| if t.trim().to_lowercase() == t!("form.rules.no_penalty").to_lowercase() { Some(-1) } else { parse_leading_int(t) },
                    ),
                );
                ui.end_row();
                label(ui, t!("form.rules.max_ballast"), "MAX_BALLAST_KG");
                c |= num(ui, ini, s, "MAX_BALLAST_KG", 0, 0..=300, " kg");
                ui.end_row();
                label(ui, t!("form.rules.jump_start"), "START_RULE");
                c |= choice(
                    ui,
                    ini,
                    s,
                    "START_RULE",
                    1,
                    &[(0, t!("form.rules.start_locked")), (1, t!("form.rules.start_teleport")), (2, t!("form.rules.start_drive_through"))],
                );
                ui.end_row();
                ui.label("");
                c |= check(ui, ini, s, "RACE_GAS_PENALTY_DISABLED", false, t!("form.rules.no_gas_penalty"));
                ui.end_row();
            });
        });
        }
    });
    c
}

// ---------- Condities ----------

const WEATHER_PRESETS: [&str; 7] = [
    "1_heavy_fog",
    "2_light_fog",
    "3_clear",
    "4_mid_clear",
    "5_light_clouds",
    "6_mid_clouds",
    "7_heavy_clouds",
];

/// Weertypes uit `content/weather` van de AC-installatie, aangevuld met de standaardlijst.
pub fn weather_names(ac_root: &std::path::Path) -> Vec<String> {
    use std::sync::Mutex;
    static CACHE: Mutex<Option<(std::path::PathBuf, Vec<String>)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap();
    if let Some((root, list)) = cache.as_ref() {
        if root == ac_root {
            return list.clone();
        }
    }
    let mut list: Vec<String> = WEATHER_PRESETS.iter().map(|s| s.to_string()).collect();
    if let Ok(rd) = std::fs::read_dir(ac_root.join("content").join("weather")) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                let n = e.file_name().to_string_lossy().to_string();
                if !list.contains(&n) {
                    list.push(n);
                }
            }
        }
    }
    list.sort();
    *cache = Some((ac_root.to_path_buf(), list.clone()));
    list
}

fn weather_sections(ini: &Ini) -> Vec<String> {
    let mut v: Vec<(u32, String)> = ini
        .sections
        .iter()
        .filter_map(|s| {
            let n: u32 = s.name.to_ascii_uppercase().strip_prefix("WEATHER_")?.parse().ok()?;
            Some((n, s.name.clone()))
        })
        .collect();
    v.sort();
    v.into_iter().map(|(_, n)| n).collect()
}

/// Nummert de weersecties opnieuw doorlopend (WEATHER_0..n) na verwijderen.
fn renumber_weather(ini: &mut Ini) {
    let names = weather_sections(ini);
    for (i, old) in names.iter().enumerate() {
        if let Some(sec) = ini.sections.iter_mut().find(|s| &s.name == old) {
            sec.name = format!("WEATHER_{i}");
        }
    }
}

pub fn conditions(ui: &mut egui::Ui, ini: &mut Ini, extra: &mut String, weathers: &[String]) -> bool {
    let mut c = false;
    let s = "SERVER";
    theme::card(ui, t!("form.cond.time"), |ui| {
        grid(ui, "cm_time", |ui| {
            label(ui, t!("form.cond.time_of_day"), t!("form.cond.time_of_day_hover"));
            let sun: f64 = ini.get_or(s, "SUN_ANGLE", 0.0);
            let mut hours = sun / 16.0 + 13.0;
            let r = ui.add(
                egui::Slider::new(&mut hours, 8.0..=18.0)
                    .step_by(0.25)
                    .custom_formatter(|v, _| {
                        let total = (v * 60.0).round() as i64;
                        format!("{:02}:{:02}", (total / 60) % 24, total % 60)
                    })
                    .custom_parser(|t| {
                        let (h, m) = t.trim().split_once(':')?;
                        Some(h.trim().parse::<f64>().ok()? + m.trim().parse::<f64>().ok()? / 60.0)
                    }),
            );
            if r.changed() {
                ini.set(s, "SUN_ANGLE", format!("{}", (16.0 * (hours - 13.0)).round() as i64));
                c = true;
            }
            ui.end_row();
            label(ui, t!("form.cond.time_mult"), "TIME_OF_DAY_MULT");
            c |= num(ui, ini, s, "TIME_OF_DAY_MULT", 1, 0..=60, "×");
            ui.end_row();
        });
    });

    ui.add_space(10.0);
    theme::card(ui, t!("form.cond.dynamic_track"), |ui| {
        c |= section_toggle(
            ui,
            ini,
            "DYNAMIC_TRACK",
            t!("form.cond.dynamic_track_toggle"),
            &[("SESSION_START", "95"), ("RANDOMNESS", "2"), ("SESSION_TRANSFER", "90"), ("LAP_GAIN", "10")],
        );
        if ini.has_section("DYNAMIC_TRACK") {
            let d = "DYNAMIC_TRACK";
            grid(ui, "cm_dyn", |ui| {
                label(ui, t!("form.cond.session_start"), t!("form.cond.session_start_hover"));
                c |= num(ui, ini, d, "SESSION_START", 95, 0..=100, " %");
                ui.end_row();
                label(ui, t!("form.cond.randomness"), "RANDOMNESS");
                c |= num(ui, ini, d, "RANDOMNESS", 2, 0..=10, " %");
                ui.end_row();
                label(ui, t!("form.cond.transfer"), t!("form.cond.transfer_hover"));
                c |= num(ui, ini, d, "SESSION_TRANSFER", 90, 0..=100, " %");
                ui.end_row();
                label(ui, t!("form.cond.lap_gain"), "LAP_GAIN");
                c |= num(ui, ini, d, "LAP_GAIN", 10, 1..=100, &format!(" {}", t!("form.laps_unit")));
                ui.end_row();
            });
        }
    });

    ui.add_space(10.0);
    theme::card(ui, t!("form.cond.weather"), |ui| {
        ui.label(theme::muted(t!("form.cond.weather_intro")));
        ui.add_space(6.0);
        c |= weather_fx_switch(ui, ini, extra);
        ui.add_space(6.0);
        let names = weather_sections(ini);
        let mut remove: Option<String> = None;
        // Kaarten bovenaan uitlijnen; ze zijn niet even hoog (WeatherFX heeft extra regels).
        ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP).with_main_wrap(true), |ui| {
            for (idx, sec) in names.iter().enumerate() {
                egui::Frame::group(ui.style()).rounding(theme::RADIUS).show(ui, |ui| {
                    // Verticaal: de kaart staat in een horizontale rij, anders lopen de onderdelen naast elkaar door.
                    ui.vertical(|ui| {
                    ui.set_width(360.0);
                    ui.spacing_mut().slider_width = 150.0;
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("#{}", idx + 1)).font(theme::semibold(14.0)));
                        c |= weather_kind_row(ui, ini, sec, weathers);
                        if names.len() > 1 && ui.small_button("\u{ED8A}").on_hover_text(t!("form.cond.weather_remove")).clicked() {
                            remove = Some(sec.clone());
                        }
                    });
                    c |= weather_fx_details(ui, ini, extra, sec);
                    egui::Grid::new(format!("wgrid_{sec}")).num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                        let amb = get_i(ini, sec, "BASE_TEMPERATURE_AMBIENT", 18);
                        ui.label(t!("form.cond.ambient"));
                        ui.horizontal(|ui| {
                            c |= num(ui, ini, sec, "BASE_TEMPERATURE_AMBIENT", 18, -10..=45, " °C");
                            ui.label("±");
                            c |= drag(ui, ini, sec, "VARIATION_AMBIENT", 1, 0..=10);
                        });
                        ui.end_row();
                        let road = get_i(ini, sec, "BASE_TEMPERATURE_ROAD", 6);
                        ui.label(t!("form.cond.road")).on_hover_text(t!("form.cond.road_hover", total = amb + road));
                        ui.horizontal(|ui| {
                            c |= num(ui, ini, sec, "BASE_TEMPERATURE_ROAD", 6, -10..=30, " °C");
                            ui.label("±");
                            c |= drag(ui, ini, sec, "VARIATION_ROAD", 1, 0..=10);
                        });
                        ui.end_row();
                        ui.label(t!("form.cond.wind_min"));
                        c |= num(ui, ini, sec, "WIND_BASE_SPEED_MIN", 0, 0..=40, &format!(" {}", t!("form.cond.kmh_unit")));
                        ui.end_row();
                        ui.label(t!("form.cond.wind_max"));
                        c |= num(ui, ini, sec, "WIND_BASE_SPEED_MAX", 0, 0..=40, &format!(" {}", t!("form.cond.kmh_unit")));
                        ui.end_row();
                        ui.label(t!("form.cond.wind_direction"));
                        ui.horizontal(|ui| {
                            c |= num(ui, ini, sec, "WIND_BASE_DIRECTION", 0, 0..=359, "°");
                            ui.label("±");
                            c |= drag(ui, ini, sec, "WIND_VARIATION_DIRECTION", 0, 0..=90);
                        });
                        ui.end_row();
                    });
                    });
                });
            }
            if ui.add_sized([120.0, 60.0], egui::Button::new(t!("form.cond.weather_add"))).clicked() {
                let n = names.len();
                let sec = format!("WEATHER_{n}");
                for (k, v) in [
                    ("GRAPHICS", "3_clear"),
                    ("BASE_TEMPERATURE_AMBIENT", "18"),
                    ("BASE_TEMPERATURE_ROAD", "6"),
                    ("VARIATION_AMBIENT", "1"),
                    ("VARIATION_ROAD", "1"),
                    ("WIND_BASE_SPEED_MIN", "0"),
                    ("WIND_BASE_SPEED_MAX", "0"),
                    ("WIND_BASE_DIRECTION", "0"),
                    ("WIND_VARIATION_DIRECTION", "0"),
                ] {
                    ini.set(&sec, k, v);
                }
                c = true;
            }
        });
        if let Some(sec) = remove {
            ini.remove_section(&sec);
            renumber_weather(ini);
            c = true;
        }
    });
    c
}

/// Schakelaar `EnableWeatherFx` (extra_cfg.yml) met uitleg; waarschuwt als WeatherFX-weer gekozen is terwijl hij uit staat.
fn weather_fx_switch(ui: &mut egui::Ui, ini: &Ini, extra: &mut String) -> bool {
    use crate::server::yaml_edit as yaml;
    let mut on = yaml::get_bool(extra, &["EnableWeatherFx"], false);
    let mut c = false;
    ui.horizontal_wrapped(|ui| {
        if ui.checkbox(&mut on, egui::RichText::new(t!("wfx.enable")).strong()).on_hover_text(t!("wfx.enable_hover")).changed() {
            *extra = yaml::set(extra, &["EnableWeatherFx"], if on { "true" } else { "false" });
            c = true;
        }
    });
    if !on && crate::server::weather_fx::any(ini) {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(theme::palette().warning, t!("wfx.needs_enable"));
            if ui.add(theme::primary_button(t!("wfx.turn_on")).small()).clicked() {
                *extra = yaml::set(extra, &["EnableWeatherFx"], "true");
                c = true;
            }
        });
    }
    c
}

fn wfx_type_name(kind: i32) -> String {
    let id = crate::server::weather_fx::TYPES.iter().find(|(k, _)| *k == kind).map(|(_, n)| *n).unwrap_or("clear");
    crate::i18n::tr_dyn(&format!("wfx.t.{id}"))
}

/// Keuze Basis/WeatherFX plus het weertype.
fn weather_kind_row(ui: &mut egui::Ui, ini: &mut Ini, sec: &str, weathers: &[String]) -> bool {
    use crate::server::weather_fx as wfx;
    let mut c = false;
    let cur = wfx::read(ini, sec);
    let base_now = match &cur {
        Some(w) => w.base.clone(),
        None => ini.get(sec, "GRAPHICS").unwrap_or("3_clear").to_string(),
    };
    if ui.selectable_label(cur.is_none(), t!("wfx.basic")).on_hover_text(t!("wfx.basic_hover")).clicked() && cur.is_some() {
        wfx::write(ini, sec, None, &base_now);
        c = true;
    }
    if ui.selectable_label(cur.is_some(), "WeatherFX").on_hover_text(t!("wfx.fx_hover")).clicked() && cur.is_none() {
        let w = wfx::Wfx { base: wfx::base_for(wfx::CLEAR, weathers), kind: wfx::CLEAR, custom_time: false, time_s: 12 * 3600, mult: 1.0, custom_date: false, date: wfx::today() };
        wfx::write(ini, sec, Some(&w), &base_now);
        c = true;
    }
    match cur {
        None => {
            egui::ComboBox::from_id_source(format!("wg_{sec}")).width(150.0).height(400.0).selected_text(&base_now).show_ui(ui, |ui| {
                // Eerst het weer van Kunos (heeft iedereen), daarna mods zoals Sol (spelers moeten die ook hebben).
                let (kunos, mods): (Vec<&String>, Vec<&String>) = weathers.iter().partition(|w| WEATHER_PRESETS.contains(&w.as_str()));
                ui.label(theme::muted(t!("wfx.list_kunos")));
                for w in kunos {
                    if ui.selectable_label(&base_now == w, w.as_str()).clicked() {
                        ini.set(sec, "GRAPHICS", w.clone());
                        c = true;
                    }
                }
                if !mods.is_empty() {
                    ui.separator();
                    ui.label(theme::muted(t!("wfx.list_mods"))).on_hover_text(t!("wfx.list_mods_hover"));
                    for w in mods {
                        if ui.selectable_label(&base_now == w, w.as_str()).clicked() {
                            ini.set(sec, "GRAPHICS", w.clone());
                            c = true;
                        }
                    }
                }
            });
        }
        Some(mut w) => {
            egui::ComboBox::from_id_source(format!("wfx_{sec}")).width(150.0).selected_text(wfx_type_name(w.kind)).show_ui(ui, |ui| {
                for (k, _) in wfx::TYPES {
                    if ui.selectable_label(w.kind == k, wfx_type_name(k)).clicked() {
                        w.kind = k;
                        w.base = wfx::base_for(k, weathers);
                        wfx::write(ini, sec, Some(&w), "");
                        c = true;
                    }
                }
            });
        }
    }
    c
}

/// Datum van een WeatherFX-weer. Het basisweer voor spelers zonder CSP kiest de wrapper zelf (`base_for`). Een eigen tijd per weer negeert AssettoServer 0.0.54
/// ("Do not use WeatherFX start times or time multipliers"); die geldt via de kaart Tijd.
fn weather_fx_details(ui: &mut egui::Ui, ini: &mut Ini, extra: &mut String, sec: &str) -> bool {
    use crate::server::weather_fx as wfx;
    use crate::server::yaml_edit as yaml;
    let Some(mut w) = wfx::read(ini, sec) else { return false };
    let before = w.clone();
    let mut c = false;
    if w.custom_time {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(theme::palette().warning, t!("wfx.time_ignored"));
            if ui.small_button(t!("wfx.time_remove")).clicked() {
                w.custom_time = false;
            }
        });
    }
    ui.horizontal(|ui| {
        if ui.checkbox(&mut w.custom_date, t!("wfx.date")).on_hover_text(t!("wfx.date_hover")).changed() && w.custom_date && yaml::get_bool(extra, &["LockServerDate"], true) {
            *extra = yaml::set(extra, &["LockServerDate"], "false");
            c = true;
        }
        ui.add_enabled_ui(w.custom_date, |ui| date_picker(ui, egui::Id::new(("wfxdate", sec)), &mut w.date));
    });
    ui.add_space(4.0);
    if w.custom_date && yaml::get_bool(extra, &["LockServerDate"], true) {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(theme::palette().warning, t!("wfx.lock_date"));
            if ui.small_button(t!("wfx.lock_date_off")).clicked() {
                *extra = yaml::set(extra, &["LockServerDate"], "false");
                c = true;
            }
        });
    }
    if w != before {
        wfx::write(ini, sec, Some(&w), "");
        c = true;
    }
    c
}

/// Knop met de datum; klik opent een maandkalender. `date` is unix-tijd (UTC middernacht).
fn date_picker(ui: &mut egui::Ui, id: egui::Id, date: &mut i64) -> bool {
    use crate::server::weather_fx as wfx;
    const CELL: egui::Vec2 = egui::vec2(30.0, 24.0);
    const GAP: f32 = 2.0;
    let width = 7.0 * CELL.x + 6.0 * GAP;
    let p = theme::palette();
    let (y, m, d) = wfx::civil_from_days(date.div_euclid(86_400));
    let open_id = id.with("open");
    let view_id = id.with("view");
    let mut open = ui.data(|x| x.get_temp::<bool>(open_id).unwrap_or(false));
    let btn = ui.button(format!("{d:02}-{m:02}-{y}")).on_hover_text(t!("wfx.pick_date"));
    if btn.clicked() {
        open = !open;
        ui.data_mut(|x| x.insert_temp(view_id, (y, m)));
    }
    let mut changed = false;
    if open {
        let (mut vy, mut vm) = ui.data(|x| x.get_temp::<(i64, u32)>(view_id).unwrap_or((y, m)));
        let months: Vec<&str> = t!("wfx.months").split(',').map(str::trim).collect();
        let days: Vec<&str> = t!("wfx.weekdays").split(',').map(str::trim).collect();
        let today = wfx::civil_from_days(wfx::today().div_euclid(86_400));
        let weekend = p.muted_fg.gamma_multiply(0.6);
        let nav = |ui: &mut egui::Ui, text: &str, hover: &str| ui.add_sized([24.0, CELL.y], egui::SelectableLabel::new(false, text)).on_hover_text(hover).clicked();
        let area = egui::Area::new(id.with("area")).order(egui::Order::Foreground).fixed_pos(btn.rect.left_bottom() + egui::vec2(0.0, 4.0)).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style())
                .fill(p.background)
                .stroke(egui::Stroke::new(1.0_f32, p.ring))
                .rounding(theme::RADIUS)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
                    // Kop: pijlen tegen de randen, maand en jaar in het midden, even breed als het raster.
                    ui.horizontal(|ui| {
                        if nav(ui, "<<", t!("wfx.prev_year")) {
                            vy -= 1;
                        }
                        if nav(ui, "<", t!("wfx.prev_month")) {
                            (vy, vm) = if vm == 1 { (vy - 1, 12) } else { (vy, vm - 1) };
                        }
                        let name = months.get(vm as usize - 1).copied().unwrap_or("");
                        ui.add_sized([width - 4.0 * 24.0 - 4.0 * GAP, CELL.y], egui::Label::new(egui::RichText::new(format!("{name} {vy}")).strong()));
                        if nav(ui, ">", t!("wfx.next_month")) {
                            (vy, vm) = if vm == 12 { (vy + 1, 1) } else { (vy, vm + 1) };
                        }
                        if nav(ui, ">>", t!("wfx.next_year")) {
                            vy += 1;
                        }
                    });
                    ui.add_space(6.0);
                    egui::Grid::new(id.with("grid")).spacing([GAP, GAP]).min_col_width(CELL.x).show(ui, |ui| {
                        for (i, wd) in days.iter().enumerate() {
                            let col = if i >= 5 { weekend } else { p.muted_fg };
                            ui.add_sized([CELL.x, 18.0], egui::Label::new(egui::RichText::new(*wd).small().color(col)));
                        }
                        ui.end_row();
                        // 1-1-1970 was een donderdag; maandag = 0.
                        let lead = (wfx::days_from_civil(vy, vm, 1) + 3).rem_euclid(7) as u32;
                        let count = wfx::days_in_month(vy, vm);
                        // Altijd 6 weken, zodat de kalender niet van hoogte verspringt.
                        for cell in 0..42u32 {
                            let day = cell.wrapping_sub(lead) + 1;
                            if cell < lead || day > count {
                                ui.allocate_space(CELL);
                            } else {
                                let selected = (vy, vm, day) == (y, m, d);
                                let mut text = egui::RichText::new(day.to_string());
                                if selected {
                                    text = text.color(p.primary_fg).strong();
                                } else if cell % 7 >= 5 {
                                    text = text.color(weekend.gamma_multiply(1.4));
                                }
                                let r = ui.add_sized(CELL, egui::SelectableLabel::new(selected, text));
                                if selected {
                                    ui.painter().rect_filled(r.rect, 4.0, p.primary);
                                    ui.painter().text(r.rect.center(), egui::Align2::CENTER_CENTER, day.to_string(), egui::TextStyle::Body.resolve(ui.style()), p.primary_fg);
                                } else if (vy, vm, day) == today {
                                    ui.painter().rect_stroke(r.rect.shrink(1.0), 4.0, egui::Stroke::new(1.0_f32, p.ring));
                                }
                                if r.clicked() {
                                    *date = wfx::days_from_civil(vy, vm, day) * 86_400;
                                    changed = true;
                                    open = false;
                                }
                            }
                            if cell % 7 == 6 {
                                ui.end_row();
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(theme::muted(t!("wfx.picked", date = format!("{d:02}-{m:02}-{y}"))));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button(t!("wfx.today")).clicked() {
                                *date = wfx::today();
                                changed = true;
                                open = false;
                            }
                        });
                    });
                });
        });
        ui.data_mut(|x| x.insert_temp(view_id, (vy, vm)));
        let pointer = ui.input(|i| i.pointer.interact_pos()).unwrap_or_default();
        let clicked_outside = ui.input(|i| i.pointer.any_click()) && !btn.clicked() && !area.response.rect.contains(pointer);
        if clicked_outside || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
    }
    ui.data_mut(|x| x.insert_temp(open_id, open));
    changed
}

fn drag(ui: &mut egui::Ui, ini: &mut Ini, sec: &str, key: &str, default: i64, range: RangeInclusive<i64>) -> bool {
    let mut v = get_i(ini, sec, key, default);
    let changed = ui.add(egui::DragValue::new(&mut v).clamp_range(range)).changed();
    if changed {
        ini.set(sec, key, v.to_string());
    }
    changed
}

// ---------- Sessies ----------

pub fn sessions(ui: &mut egui::Ui, ini: &mut Ini) -> bool {
    let mut c = false;
    let s = "SERVER";
    theme::card(ui, t!("form.sess.general"), |ui| {
        ui.horizontal_wrapped(|ui| {
            c |= check(ui, ini, s, "PICKUP_MODE_ENABLED", true, "Pickup mode");
            c |= check(ui, ini, s, "LOCKED_ENTRY_LIST", false, t!("form.sess.locked_entry_list"));
            c |= check(ui, ini, s, "LOOP_MODE", true, t!("form.sess.loop_mode"));
        });
        if ini.get_bool(s, "PICKUP_MODE_ENABLED", true) && ini.has_section("BOOK") {
            ui.colored_label(theme::palette().warning, t!("form.sess.booking_pickup_warning"));
        }
    });
    ui.add_space(10.0);
    two_cols(ui, |ui, col| {
        if col == 1 {
            race_card(ui, ini, &mut c);
            return;
        }
        theme::card(ui, "Booking", |ui| {
            c |= section_toggle(ui, ini, "BOOK", "Booking", &[("NAME", "Booking"), ("TIME", "10")]);
            if ini.has_section("BOOK") {
                grid(ui, "cm_book", |ui| {
                    label(ui, t!("form.sess.duration"), t!("form.sess.duration_hover"));
                    c |= num(ui, ini, "BOOK", "TIME", 10, 1..=120, " min");
                    ui.end_row();
                });
            }
        });
        ui.add_space(10.0);
        theme::card(ui, "Practice", |ui| {
            c |= section_toggle(ui, ini, "PRACTICE", "Practice", &[("NAME", "Practice"), ("TIME", "10"), ("IS_OPEN", "1")]);
            if ini.has_section("PRACTICE") {
                grid(ui, "cm_prac", |ui| {
                    label(ui, t!("form.sess.duration"), t!("form.sess.duration_hover"));
                    c |= num(ui, ini, "PRACTICE", "TIME", 10, 1..=1440, " min");
                    ui.end_row();
                    ui.label("");
                    c |= check(ui, ini, "PRACTICE", "IS_OPEN", true, t!("form.sess.can_join"));
                    ui.end_row();
                });
            }
        });
        ui.add_space(10.0);
        theme::card(ui, t!("form.sess.qualify"), |ui| {
            c |= section_toggle(ui, ini, "QUALIFY", t!("form.sess.qualify"), &[("NAME", "Qualify"), ("TIME", "10"), ("IS_OPEN", "1")]);
            if ini.has_section("QUALIFY") {
                grid(ui, "cm_qual", |ui| {
                    label(ui, t!("form.sess.duration"), t!("form.sess.duration_hover"));
                    c |= num(ui, ini, "QUALIFY", "TIME", 10, 1..=1440, " min");
                    ui.end_row();
                    ui.label("");
                    c |= check(ui, ini, "QUALIFY", "IS_OPEN", true, t!("form.sess.can_join"));
                    ui.end_row();
                    label(ui, t!("form.sess.qualify_limit"), t!("form.sess.qualify_limit_hover"));
                    c |= num(ui, ini, s, "QUALIFY_MAX_WAIT_PERC", 120, 100..=300, " %");
                    ui.end_row();
                });
            }
        });

    });
    c
}

fn race_card(ui: &mut egui::Ui, ini: &mut Ini, out: &mut bool) {
    let mut c = false;
    let s = "SERVER";
        theme::card(ui, "Race", |ui| {
            c |= section_toggle(
                ui,
                ini,
                "RACE",
                "Race",
                &[("NAME", "Race"), ("LAPS", "5"), ("TIME", "0"), ("WAIT_TIME", "60"), ("IS_OPEN", "2")],
            );
            if !ini.has_section("RACE") {
                return;
            }
            let r = "RACE";
            grid(ui, "cm_race", |ui| {
                let by_time = get_i(ini, r, "LAPS", 0) == 0 && get_i(ini, r, "TIME", 0) > 0;
                label(ui, t!("form.race.limited_by"), t!("form.race.limited_by_hover"));
                let mut t = by_time;
                ui.horizontal(|ui| {
                    if ui.selectable_value(&mut t, false, t!("form.race.laps")).clicked() && by_time {
                        ini.set(r, "LAPS", "5");
                        ini.set(r, "TIME", "0");
                        c = true;
                    }
                    if ui.selectable_value(&mut t, true, t!("form.race.time")).clicked() && !by_time {
                        ini.set(r, "LAPS", "0");
                        ini.set(r, "TIME", "15");
                        c = true;
                    }
                });
                ui.end_row();
                if t {
                    label(ui, t!("form.race.duration"), t!("form.sess.duration_hover"));
                    c |= num(ui, ini, r, "TIME", 15, 1..=480, " min");
                    ui.end_row();
                    ui.label("");
                    c |= check(ui, ini, s, "RACE_EXTRA_LAP", false, t!("form.race.extra_lap"));
                    ui.end_row();
                } else {
                    label(ui, t!("form.race.lap_count"), "LAPS");
                    c |= num(ui, ini, r, "LAPS", 5, 1..=200, &format!(" {}", t!("form.laps_unit")));
                    ui.end_row();
                }
                label(ui, t!("form.race.wait_time"), t!("form.race.wait_time_hover"));
                c |= num_fmt(ui, ini, r, "WAIT_TIME", 60, 0..=600, SliderText::secs());
                ui.end_row();
                label(ui, t!("form.race.over_time"), t!("form.race.over_time_hover"));
                c |= num_fmt(ui, ini, s, "RACE_OVER_TIME", 60, 0..=600, SliderText::secs());
                ui.end_row();
                label(ui, t!("form.race.result_screen"), t!("form.race.result_screen_hover"));
                c |= num_fmt(ui, ini, s, "RESULT_SCREEN_TIME", 60, 0..=600, SliderText::secs());
                ui.end_row();
                label(ui, t!("form.race.joining"), "IS_OPEN");
                c |= choice(
                    ui,
                    ini,
                    r,
                    "IS_OPEN",
                    2,
                    &[(0, t!("form.race.closed")), (1, t!("form.race.open")), (2, t!("form.race.close_at_start"))],
                );
                ui.end_row();

                let mut pit = get_i(ini, s, "RACE_PIT_WINDOW_END", 0) > 0;
                ui.label("");
                if ui.checkbox(&mut pit, t!("form.race.mandatory_pit")).changed() {
                    ini.set(s, "RACE_PIT_WINDOW_START", if pit { "1" } else { "0" });
                    ini.set(s, "RACE_PIT_WINDOW_END", if pit { "5" } else { "0" });
                    c = true;
                }
                ui.end_row();
                if pit {
                    label(ui, t!("form.race.pit_window_start"), "RACE_PIT_WINDOW_START");
                    c |= num(ui, ini, s, "RACE_PIT_WINDOW_START", 1, 0..=200, "");
                    ui.end_row();
                    label(ui, t!("form.race.pit_window_end"), "RACE_PIT_WINDOW_END");
                    c |= num(ui, ini, s, "RACE_PIT_WINDOW_END", 5, 1..=200, "");
                    ui.end_row();
                }
                label(ui, t!("form.race.reversed_grid"), t!("form.race.reversed_grid_hover"));
                c |= num_fmt(
                    ui,
                    ini,
                    s,
                    "REVERSED_GRID_RACE_POSITIONS",
                    0,
                    -1..=24,
                    SliderText::new(
                        |v| match v {
                            0 => t!("form.off").into(),
                            -1 => t!("form.race.whole_field").into(),
                            n => t!("form.race.top_n", n = n),
                        },
                        |t| {
                            let t = t.trim().to_lowercase();
                            let top = t!("form.race.top_n", n = "").trim().to_lowercase();
                            if t == t!("form.off").to_lowercase() {
                                Some(0)
                            } else if t == t!("form.race.whole_field").to_lowercase() {
                                Some(-1)
                            } else {
                                parse_leading_int(t.trim_start_matches(top.as_str()).trim())
                            }
                        },
                    ),
                );
                ui.end_row();
            });
        });
    *out |= c;
}

// ---------- Overig ----------

pub fn other(ui: &mut egui::Ui, ini: &mut Ini) -> bool {
    let mut c = false;
    let s = "SERVER";
    theme::card(ui, t!("form.other.tyres"), |ui| {
        grid(ui, "cm_tyres", |ui| {
            label(ui, t!("form.other.legal_tyres"), t!("form.other.legal_tyres_hover"));
            c |= text(ui, ini, s, "LEGAL_TYRES", t!("form.other.legal_tyres_hint"));
            ui.end_row();
        });
    });
    ui.add_space(10.0);
    theme::card(ui, t!("form.net.title"), |ui| {
        grid(ui, "cm_net", |ui| {
            label(ui, t!("form.net.packets"), t!("form.net.packets_hover"));
            c |= num(ui, ini, s, "CLIENT_SEND_INTERVAL_HZ", 18, 10..=60, " Hz");
            ui.end_row();
            label(ui, t!("form.net.threads"), "NUM_THREADS");
            c |= num(ui, ini, s, "NUM_THREADS", 2, 1..=16, "");
            ui.end_row();
        });
    });
    ui.add_space(10.0);
    theme::card(ui, t!("form.other.plugin"), |ui| {
        ui.label(theme::muted(t!("form.other.plugin_intro")));
        grid(ui, "cm_plugin", |ui| {
            label(ui, t!("form.other.address"), t!("form.other.address_hover"));
            c |= text(ui, ini, s, "UDP_PLUGIN_ADDRESS", "127.0.0.1:12000");
            ui.end_row();
            label(ui, t!("form.other.local_port"), "UDP_PLUGIN_LOCAL_PORT");
            c |= text(ui, ini, s, "UDP_PLUGIN_LOCAL_PORT", "11000");
            ui.end_row();
            label(ui, "Auth:", "AUTH_PLUGIN_ADDRESS");
            c |= text(ui, ini, s, "AUTH_PLUGIN_ADDRESS", "");
            ui.end_row();
        });
    });
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secs_roundtrip() {
        assert_eq!(fmt_secs(80), "1:20");
        assert_eq!(parse_secs("1:20"), Some(80));
        assert_eq!(parse_secs("1:00:05"), Some(3605));
        assert_eq!(fmt_secs(3605), "1:00:05");
    }

    #[test]
    fn weather_renumber() {
        let mut ini = Ini::parse("[WEATHER_0]\nGRAPHICS=a\n[WEATHER_1]\nGRAPHICS=b\n[WEATHER_2]\nGRAPHICS=c\n");
        ini.remove_section("WEATHER_1");
        renumber_weather(&mut ini);
        assert_eq!(ini.get("WEATHER_1", "GRAPHICS"), Some("c"));
        assert!(!ini.has_section("WEATHER_2"));
    }

    #[test]
    fn number_helpers() {
        let ini = Ini::parse("[S]\nA=1.5\nB= 7 \nC=x\nD=-2.5\n");
        assert_eq!(get_i(&ini, "S", "A", 0), 2);
        assert_eq!(get_i(&ini, "S", "B", 0), 7);
        assert_eq!(get_i(&ini, "S", "C", 9), 9);
        assert_eq!(get_i(&ini, "S", "D", 0), -3);
        assert_eq!(get_i(&ini, "X", "A", 4), 4);
        assert_eq!(fmt_secs(0), "0:00");
        assert_eq!(fmt_secs(59), "0:59");
        assert_eq!(fmt_secs(7322), "2:02:02");
        assert_eq!(parse_secs(" 90 "), Some(90));
        assert_eq!(parse_secs("1:x"), None);
        assert_eq!(parse_secs(""), None);
        assert_eq!(parse_leading_int("15 min"), Some(15));
        assert_eq!(parse_leading_int("-3x"), Some(-3));
        assert_eq!(parse_leading_int("x"), None);
    }

    #[test]
    fn weather_sections_numeric_order_and_renumber_keeps_content() {
        let mut ini = Ini::parse(
            "[SERVER]\nNAME=x\n[WEATHER_10]\nGRAPHICS=ten\n[WEATHER_2]\nGRAPHICS=two\nCUSTOM=1\n[weather_x]\nA=1\n[WEATHER_5]\nGRAPHICS=five\n",
        );
        assert_eq!(weather_sections(&ini), vec!["WEATHER_2", "WEATHER_5", "WEATHER_10"]);
        renumber_weather(&mut ini);
        assert_eq!(ini.get("WEATHER_0", "GRAPHICS"), Some("two"));
        assert_eq!(ini.get("WEATHER_0", "CUSTOM"), Some("1"));
        assert_eq!(ini.get("WEATHER_1", "GRAPHICS"), Some("five"));
        assert_eq!(ini.get("WEATHER_2", "GRAPHICS"), Some("ten"));
        // Volgorde in het bestand blijft gelijk.
        let names: Vec<&str> = ini.sections.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["SERVER", "WEATHER_2", "WEATHER_0", "weather_x", "WEATHER_1"]);
    }

    #[test]
    fn weather_names_merge_install_and_presets() {
        let t = crate::test_util::TempDir::new("cm_weather");
        for d in ["sol_01_clear", "3_clear"] {
            std::fs::create_dir_all(t.join("content/weather").join(d)).unwrap();
        }
        crate::test_util::write(&t.join("content/weather/file.txt"), "x");
        let list = weather_names(t.path());
        assert_eq!(list.len(), WEATHER_PRESETS.len() + 1);
        assert!(list.contains(&"sol_01_clear".to_string()));
        assert!(!list.contains(&"file.txt".to_string()));
        let mut sorted = list.clone();
        sorted.sort();
        assert_eq!(list, sorted);
    }
}
