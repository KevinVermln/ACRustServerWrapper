//! WeatherFX-weer in `[WEATHER_n]` van server_cfg.ini, in hetzelfde formaat als Content Manager:
//! `GRAPHICS=3_clear_type=17_time=43200_mult=2_start=1797033600` plus `__CM_WFX_*`-keys,
//! zodat CM en de wrapper elkaars instellingen lezen. AssettoServer 0.0.54 leest `_type`, `_time`,
//! `_mult` en `_start` uit GRAPHICS, maar waarschuwt bij `_time` en `_mult` ("Do not use WeatherFX start
//! times or time multipliers") en gebruikt dan de tijd uit [SERVER]. Daarom schrijft de wrapper die niet.
//! De CSP-weertypes werken alleen met `EnableWeatherFx: true`.

use super::ini::Ini;

/// CSP-weertypes (zelfde nummers als Content Manager en CSP). -1 = geen.
pub const TYPES: [(i32, &str); 34] = [
    (0, "light_thunderstorm"),
    (1, "thunderstorm"),
    (2, "heavy_thunderstorm"),
    (3, "light_drizzle"),
    (4, "drizzle"),
    (5, "heavy_drizzle"),
    (6, "light_rain"),
    (7, "rain"),
    (8, "heavy_rain"),
    (9, "light_snow"),
    (10, "snow"),
    (11, "heavy_snow"),
    (12, "light_sleet"),
    (13, "sleet"),
    (14, "heavy_sleet"),
    (15, "clear"),
    (16, "few_clouds"),
    (17, "scattered_clouds"),
    (18, "broken_clouds"),
    (19, "overcast_clouds"),
    (20, "fog"),
    (21, "mist"),
    (22, "smoke"),
    (23, "haze"),
    (24, "sand"),
    (25, "dust"),
    (26, "squalls"),
    (27, "tornado"),
    (28, "hurricane"),
    (29, "cold"),
    (30, "hot"),
    (31, "windy"),
    (32, "hail"),
    (-1, "none"),
];

pub const CLEAR: i32 = 15;

#[derive(Debug, Clone, PartialEq)]
pub struct Wfx {
    /// Vanilla weer (map in content/weather) voor spelers zonder CSP.
    pub base: String,
    pub kind: i32,
    pub custom_time: bool,
    /// Seconden na middernacht.
    pub time_s: u32,
    pub mult: f64,
    pub custom_date: bool,
    /// Unix-tijd (UTC) van de datum.
    pub date: i64,
}

fn tag<'a>(g: &'a str, key: &str) -> Option<&'a str> {
    let i = g.find(&format!("_{key}="))?;
    let rest = &g[i + key.len() + 2..];
    Some(rest.split('_').next().unwrap_or(rest))
}

/// WeatherFX-instellingen van een weersectie, of `None` bij gewoon (vanilla) weer.
pub fn read(ini: &Ini, sec: &str) -> Option<Wfx> {
    let g = ini.get(sec, "GRAPHICS").unwrap_or("");
    let cm_type = ini.get(sec, "__CM_WFX_TYPE").and_then(|v| v.trim().parse::<i32>().ok());
    let g_type = tag(g, "type").and_then(|v| v.parse::<i32>().ok());
    let kind = cm_type.or(g_type)?;
    let base = ini
        .get(sec, "__CM_GRAPHICS")
        .map(str::to_string)
        .unwrap_or_else(|| g.split("_type=").next().unwrap_or("3_clear").to_string());
    let g_time = tag(g, "time").and_then(|v| v.parse::<u32>().ok());
    let g_start = tag(g, "start").and_then(|v| v.parse::<i64>().ok());
    let flag = |k: &str, fallback: bool| ini.get(sec, k).map(|v| matches!(v.trim(), "1" | "true" | "True")).unwrap_or(fallback);
    Some(Wfx {
        base: if base.trim().is_empty() { "3_clear".into() } else { base },
        kind,
        custom_time: flag("__CM_WFX_USE_CUSTOM_TIME", g_time.is_some()),
        time_s: ini.get(sec, "__CM_WFX_TIME").and_then(|v| v.trim().parse().ok()).or(g_time).unwrap_or(12 * 3600),
        mult: ini.get(sec, "__CM_WFX_TIME_MULT").and_then(|v| v.trim().parse().ok()).or_else(|| tag(g, "mult").and_then(|v| v.parse().ok())).unwrap_or(1.0),
        custom_date: flag("__CM_WFX_USE_CUSTOM_DATE", g_start.is_some()),
        date: ini.get(sec, "__CM_WFX_DATE").and_then(|v| v.trim().parse().ok()).or(g_start).unwrap_or_else(today),
    })
}

/// Middernacht (UTC) van de dag van `t`.
pub fn day_start(t: i64) -> i64 {
    t.div_euclid(86_400) * 86_400
}

pub fn today() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    day_start(now)
}

const CM_KEYS: [&str; 7] = ["__CM_GRAPHICS", "__CM_WFX_TYPE", "__CM_WFX_USE_CUSTOM_TIME", "__CM_WFX_TIME", "__CM_WFX_TIME_MULT", "__CM_WFX_USE_CUSTOM_DATE", "__CM_WFX_DATE"];

/// Schrijft de sectie zoals Content Manager. `None` = gewoon weer met `base`.
pub fn write(ini: &mut Ini, sec: &str, w: Option<&Wfx>, base: &str) {
    match w {
        Some(w) => {
            let mut g = format!("{}_type={}", w.base, w.kind);
            if w.custom_date {
                g += &format!("_start={}", day_start(w.date));
            }
            let b = |v: bool| if v { "1" } else { "0" };
            ini.set(sec, "GRAPHICS", g);
            ini.set(sec, "__CM_GRAPHICS", w.base.clone());
            ini.set(sec, "__CM_WFX_TYPE", w.kind.to_string());
            ini.set(sec, "__CM_WFX_USE_CUSTOM_TIME", b(w.custom_time));
            ini.set(sec, "__CM_WFX_TIME", w.time_s.to_string());
            ini.set(sec, "__CM_WFX_TIME_MULT", format!("{}", w.mult));
            ini.set(sec, "__CM_WFX_USE_CUSTOM_DATE", b(w.custom_date));
            ini.set(sec, "__CM_WFX_DATE", w.date.to_string());
        }
        None => {
            ini.set(sec, "GRAPHICS", base);
            ini.section_mut(sec).entries.retain(|(k, _)| !CM_KEYS.iter().any(|c| k.eq_ignore_ascii_case(c)));
        }
    }
}

/// Vanilla weer dat het meest op een WeatherFX-type lijkt, voor spelers zonder CSP. Alleen uit `available`;
/// anders `3_clear`.
pub fn base_for(kind: i32, available: &[String]) -> String {
    let wish: &[&str] = match kind {
        20 | 21 => &["1_heavy_fog", "2_light_fog"],
        22..=25 => &["2_light_fog", "1_heavy_fog"],
        16 => &["4_mid_clear", "5_light_clouds"],
        17 | 26 | 31 => &["5_light_clouds", "4_mid_clear"],
        18 => &["6_mid_clouds", "5_light_clouds"],
        0..=14 | 19 | 27 | 28 | 32 => &["7_heavy_clouds", "6_mid_clouds"],
        _ => &["3_clear"],
    };
    wish.iter().find(|w| available.iter().any(|a| a == *w)).map(|w| w.to_string()).unwrap_or_else(|| "3_clear".into())
}

/// Is er minstens één WeatherFX-weer?
pub fn any(ini: &Ini) -> bool {
    ini.sections.iter().filter(|s| s.name.to_ascii_uppercase().starts_with("WEATHER_")).any(|s| read(ini, &s.name).is_some())
}

/// Nummer van het eerste weer met een eigen datum (WEATHER_n). AssettoServer 0.0.54 zet bij het opstarten
/// de datum terug op vandaag; `setweather n` via RCON daarna zet de eigen datum alsnog.
pub fn first_custom_date(ini: &Ini) -> Option<usize> {
    (0..32).find(|n| read(ini, &format!("WEATHER_{n}")).map(|w| w.custom_date).unwrap_or(false))
}

/// (jaar, maand, dag) uit dagen sinds 1970 (algoritme van Howard Hinnant).
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zoals Content Manager het opsloeg (SERVER_03 en SERVER_04).
    const CM: &str = "[WEATHER_0]\nGRAPHICS=3_clear_type=17_time=43200_start=1797033600\n__CM_GRAPHICS=3_clear\n__CM_WFX_TYPE=17\n__CM_WFX_USE_CUSTOM_TIME=1\n__CM_WFX_TIME=43200\n__CM_WFX_TIME_MULT=1\n__CM_WFX_USE_CUSTOM_DATE=1\n__CM_WFX_DATE=1797117113\nBASE_TEMPERATURE_AMBIENT=18\n[WEATHER_1]\nGRAPHICS=3_clear\nBASE_TEMPERATURE_AMBIENT=18\n";

    #[test]
    fn reads_content_manager_and_writes_it_back_the_same() {
        let mut ini = Ini::parse(CM);
        let w = read(&ini, "WEATHER_0").unwrap();
        assert_eq!((w.base.as_str(), w.kind, w.custom_time, w.time_s, w.custom_date), ("3_clear", 17, true, 43200, true));
        assert_eq!(w.date, 1797117113);
        assert_eq!(read(&ini, "WEATHER_1"), None);
        write(&mut ini, "WEATHER_0", Some(&w), "3_clear");
        // `_time` laat de wrapper weg: AssettoServer negeert hem.
        assert_eq!(ini.get("WEATHER_0", "GRAPHICS"), Some("3_clear_type=17_start=1797033600"));
        assert_eq!(ini.get("WEATHER_0", "BASE_TEMPERATURE_AMBIENT"), Some("18"));
        assert!(any(&ini));
    }

    #[test]
    fn mult_only_with_custom_time_and_back_to_vanilla() {
        let mut ini = Ini::parse("[WEATHER_0]\nGRAPHICS=3_clear\n");
        let w = Wfx { base: "4_mid_clear".into(), kind: 7, custom_time: true, time_s: 3600, mult: 2.5, custom_date: false, date: 0 };
        write(&mut ini, "WEATHER_0", Some(&w), "");
        assert_eq!(ini.get("WEATHER_0", "GRAPHICS"), Some("4_mid_clear_type=7"));
        assert_eq!(read(&ini, "WEATHER_0").unwrap(), w);
        let mut w2 = w.clone();
        w2.custom_time = false;
        write(&mut ini, "WEATHER_0", Some(&w2), "");
        assert_eq!(ini.get("WEATHER_0", "GRAPHICS"), Some("4_mid_clear_type=7"));
        write(&mut ini, "WEATHER_0", None, "4_mid_clear");
        assert_eq!(ini.get("WEATHER_0", "GRAPHICS"), Some("4_mid_clear"));
        assert_eq!(ini.get("WEATHER_0", "__CM_WFX_TYPE"), None);
        assert!(!any(&ini));
    }

    #[test]
    fn graphics_only_without_cm_keys() {
        let ini = Ini::parse("[WEATHER_0]\nGRAPHICS=7_heavy_clouds_type=8_start=1700000000\n");
        let w = read(&ini, "WEATHER_0").unwrap();
        assert_eq!((w.base.as_str(), w.kind, w.custom_time, w.custom_date, w.date), ("7_heavy_clouds", 8, false, true, 1700000000));
    }

    #[test]
    fn base_weather_follows_the_type() {
        let v: Vec<String> = ["1_heavy_fog", "3_clear", "5_light_clouds", "7_heavy_clouds"].iter().map(|s| s.to_string()).collect();
        assert_eq!(base_for(8, &v), "7_heavy_clouds");
        assert_eq!(base_for(20, &v), "1_heavy_fog");
        assert_eq!(base_for(16, &v), "5_light_clouds");
        assert_eq!(base_for(15, &v), "3_clear");
        assert_eq!(base_for(8, &[]), "3_clear");
    }

    #[test]
    fn dates() {
        assert_eq!(civil_from_days(1797033600 / 86400), (2026, 12, 12));
        assert_eq!(days_from_civil(2026, 12, 12) * 86400, 1797033600);
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2100, 2), 28);
        // Weekdag zoals de kalender rekent (maandag = 0): 14-12-2026 is een maandag.
        assert_eq!((days_from_civil(2026, 12, 14) + 3).rem_euclid(7), 0);
    }
}

/// Leesbare weernaam voor een `[WEATHER_n]`: "Clear", of "Light rain (WeatherFX)".
pub fn display_name(ini: &Ini, sec: &str) -> String {
    let pretty = |s: &str| {
        let s = s.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches('_').replace('_', " ");
        let mut c = s.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    };
    match read(ini, sec) {
        Some(w) => {
            let name = TYPES.iter().find(|(k, _)| *k == w.kind).map(|(_, n)| pretty(n)).unwrap_or_else(|| pretty(&w.base));
            format!("{name} (WeatherFX)")
        }
        None => pretty(ini.get(sec, "GRAPHICS").unwrap_or("3_clear")),
    }
}

#[cfg(test)]
mod display_tests {
    #[test]
    fn display_name_is_readable() {
        let ini = super::Ini::parse("[WEATHER_0]\nGRAPHICS=3_clear_type=7_start=1780358400\n[WEATHER_1]\nGRAPHICS=7_heavy_clouds\n");
        assert_eq!(super::display_name(&ini, "WEATHER_0"), "Rain (WeatherFX)");
        assert_eq!(super::display_name(&ini, "WEATHER_1"), "Heavy clouds");
    }
}
