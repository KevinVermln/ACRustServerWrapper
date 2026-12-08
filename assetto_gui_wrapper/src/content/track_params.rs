//! `cfg/data_track_params.ini`: coördinaten en tijdzone per track.
//! AssettoServer stopt als de track hier ontbreekt (MissingTrackParams).
//! Mod-tracks staan vaak niet in de lijst van CSP; die vullen we aan uit
//! `ui_track.json` (geotags), of anders met een schatting op basis van het land.

use crate::server::ini::Ini;
use crate::server::track_folder_name;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct TrackParams {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub timezone: String,
}

/// Waar de voorgestelde params vandaan komen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamsSource {
    /// Exacte coördinaten uit de geotags.
    Geotags,
    /// Geen geotags, wel een bekend land: middelpunt van het land.
    Country,
    /// Niets bruikbaars gevonden.
    None,
}

pub fn params_path(server: &Path) -> PathBuf {
    server.join("cfg").join("data_track_params.ini")
}

fn read_ini(server: &Path) -> Option<Ini> {
    std::fs::read(params_path(server))
        .ok()
        .map(|b| Ini::parse(&String::from_utf8_lossy(&b)))
}

/// `true` als de track een sectie heeft in data_track_params.ini.
pub fn has_params(server: &Path, track: &str) -> bool {
    read_params(server, track).is_some()
}

pub fn read_params(server: &Path, track: &str) -> Option<TrackParams> {
    let ini = read_ini(server)?;
    let sec = ini.section(track_folder_name(track))?;
    Some(TrackParams {
        name: sec.get("NAME").unwrap_or("").to_string(),
        lat: sec.get("LATITUDE")?.trim().parse().ok()?,
        lon: sec.get("LONGITUDE")?.trim().parse().ok()?,
        timezone: sec.get("TIMEZONE").unwrap_or("UTC").to_string(),
    })
}

/// Schrijft (of vervangt) de sectie van deze track.
pub fn write_params(server: &Path, track: &str, p: &TrackParams) -> Result<(), String> {
    let key = track_folder_name(track);
    let mut ini = read_ini(server).unwrap_or_default();
    let sec = ini.section_mut(key);
    sec.set("HEADING_ANGLE", sec.get("HEADING_ANGLE").unwrap_or("0").to_string());
    sec.set("LATITUDE", format!("{:.6}", p.lat));
    sec.set("LONGITUDE", format!("{:.6}", p.lon));
    sec.set("TIMEZONE", p.timezone.clone());
    sec.set("NAME", if p.name.is_empty() { key.to_string() } else { p.name.clone() });
    let path = params_path(server);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, ini.to_text()).map_err(|e| format!("Kan {} niet schrijven: {e}", path.display()))
}

/// Voorstel voor de params van een track, met de bron.
pub fn suggest(ac_track_dir: &Path, track: &str, layout: &str) -> (Option<TrackParams>, ParamsSource) {
    let name = track_folder_name(track).to_string();
    let Some(ui) = read_ui_track(ac_track_dir, layout) else {
        return (None, ParamsSource::None);
    };
    let display = ui.name.clone().unwrap_or(name);
    let country = lookup_country(ui.country.as_deref());
    if let Some((lat, lon)) = ui.geotags {
        let timezone = country.map(|c| c.1.to_string()).unwrap_or_else(|| tz_from_longitude(lon));
        return (Some(TrackParams { name: display, lat, lon, timezone }), ParamsSource::Geotags);
    }
    if let Some((_, tz, lat, lon)) = country {
        return (
            Some(TrackParams { name: display, lat, lon, timezone: tz.to_string() }),
            ParamsSource::Country,
        );
    }
    (None, ParamsSource::None)
}

/// Voegt een sectie toe als die ontbreekt. Geeft een melding terug als er iets is toegevoegd.
pub fn ensure_params(server: &Path, ac_track_dir: &Path, track: &str, layout: &str) -> Result<Option<String>, String> {
    if track.is_empty() || has_params(server, track) {
        return Ok(None);
    }
    let name = track_folder_name(track);
    match suggest(ac_track_dir, track, layout) {
        (Some(p), source) => {
            write_params(server, track, &p)?;
            let how = match source {
                ParamsSource::Geotags => "uit de geotags",
                _ => "geschat op basis van het land (pas aan op de tab Server als je de exacte plek weet)",
            };
            Ok(Some(format!(
                "Track params voor '{name}' toegevoegd {how}: {:.4}, {:.4}, {}",
                p.lat, p.lon, p.timezone
            )))
        }
        (None, _) => Err(format!(
            "'{name}' heeft geen geotags en geen bekend land in ui_track.json. Vul de track params in op de tab Server."
        )),
    }
}

struct UiTrack {
    name: Option<String>,
    country: Option<String>,
    geotags: Option<(f64, f64)>,
}

fn read_ui_track(track_dir: &Path, layout: &str) -> Option<UiTrack> {
    let mut candidates = Vec::new();
    if !layout.is_empty() {
        candidates.push(track_dir.join("ui").join(layout).join("ui_track.json"));
    }
    candidates.push(track_dir.join("ui").join("ui_track.json"));
    // De map ui/ alleen doorzoeken als de vaste plekken niets opleveren (scheelt veel schijftoegang bij het opstarten).
    let others = || {
        std::fs::read_dir(track_dir.join("ui"))
            .map(|rd| rd.flatten().map(|e| e.path().join("ui_track.json")).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    for c in candidates.into_iter().map(Some).chain([None]).flat_map(|c| match c {
        Some(p) => vec![p],
        None => others(),
    }) {
        let Some(v) = read_json(&c) else { continue };
        let s = |k: &str| {
            v.get(k)
                .and_then(|x| x.as_str())
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
        };
        let geotags = v.get("geotags").and_then(|g| g.as_array()).and_then(|arr| {
            let parts: Vec<&str> = arr.iter().filter_map(|x| x.as_str()).collect();
            match parts.as_slice() {
                [a, b, ..] => Some((parse_coord(a)?, parse_coord(b)?)),
                _ => None,
            }
        });
        return Some(UiTrack {
            name: s("name"),
            country: s("country"),
            geotags,
        });
    }
    None
}

pub fn read_json(path: &Path) -> Option<serde_json::Value> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Leest `50.32`, `-4.65`, `50° 19′ 11″ N` of `4 39 28 E`.
fn parse_coord(s: &str) -> Option<f64> {
    // Zuid/west uit losse richtingwoorden ("S", "South", "W", "West", ook vast aan het getal: "4.65S").
    let direction_negative = s
        .split(|c: char| !c.is_ascii_alphabetic())
        .any(|w| ["s", "south", "w", "west"].contains(&w.to_ascii_lowercase().as_str()));
    let negative = direction_negative || s.trim_start().starts_with('-');
    let mut nums = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() || c == '.' || c == ',' {
            cur.push(if c == ',' { '.' } else { c });
        } else if !cur.is_empty() {
            nums.push(cur.clone());
            cur.clear();
        }
    }
    if !cur.is_empty() {
        nums.push(cur);
    }
    let vals: Vec<f64> = nums.iter().filter_map(|n| n.parse().ok()).collect();
    let abs = match vals.as_slice() {
        [d] => *d,
        [d, m] => d + m / 60.0,
        [d, m, sec, ..] => d + m / 60.0 + sec / 3600.0,
        [] => return None,
    };
    Some(if negative { -abs } else { abs })
}

/// (land, tijdzone, lat, lon). Coördinaten zijn ongeveer het midden van het land
/// of de hoofdregio; genoeg voor zonnestand en tijdzone.
const COUNTRIES: &[(&str, &str, f64, f64)] = &[
    ("belgium", "Europe/Brussels", 50.50, 4.47),
    ("netherlands", "Europe/Amsterdam", 52.13, 5.29),
    ("the netherlands", "Europe/Amsterdam", 52.13, 5.29),
    ("germany", "Europe/Berlin", 51.17, 10.45),
    ("france", "Europe/Paris", 46.23, 2.21),
    ("italy", "Europe/Rome", 41.87, 12.57),
    ("spain", "Europe/Madrid", 40.46, -3.75),
    ("portugal", "Europe/Lisbon", 39.40, -8.22),
    ("united kingdom", "Europe/London", 52.50, -1.50),
    ("uk", "Europe/London", 52.50, -1.50),
    ("great britain", "Europe/London", 52.50, -1.50),
    ("england", "Europe/London", 52.50, -1.50),
    ("scotland", "Europe/London", 56.49, -4.20),
    ("wales", "Europe/London", 52.13, -3.78),
    ("ireland", "Europe/Dublin", 53.41, -8.24),
    ("isle of man", "Europe/Isle_of_Man", 54.24, -4.55),
    ("austria", "Europe/Vienna", 47.52, 14.55),
    ("switzerland", "Europe/Zurich", 46.82, 8.23),
    ("monaco", "Europe/Monaco", 43.74, 7.42),
    ("czech republic", "Europe/Prague", 49.82, 15.47),
    ("czechia", "Europe/Prague", 49.82, 15.47),
    ("hungary", "Europe/Budapest", 47.16, 19.50),
    ("poland", "Europe/Warsaw", 51.92, 19.15),
    ("sweden", "Europe/Stockholm", 60.13, 18.64),
    ("norway", "Europe/Oslo", 60.47, 8.47),
    ("finland", "Europe/Helsinki", 61.92, 25.75),
    ("denmark", "Europe/Copenhagen", 56.26, 9.50),
    ("slovakia", "Europe/Bratislava", 48.67, 19.70),
    ("slovenia", "Europe/Ljubljana", 46.15, 14.99),
    ("croatia", "Europe/Zagreb", 45.10, 15.20),
    ("greece", "Europe/Athens", 39.07, 21.82),
    ("turkey", "Europe/Istanbul", 38.96, 35.24),
    ("russia", "Europe/Moscow", 55.75, 37.62),
    ("japan", "Asia/Tokyo", 36.20, 138.25),
    ("china", "Asia/Shanghai", 35.86, 104.20),
    ("south korea", "Asia/Seoul", 35.91, 127.77),
    ("korea", "Asia/Seoul", 35.91, 127.77),
    ("singapore", "Asia/Singapore", 1.35, 103.82),
    ("malaysia", "Asia/Kuala_Lumpur", 4.21, 101.98),
    ("bahrain", "Asia/Bahrain", 26.07, 50.56),
    ("united arab emirates", "Asia/Dubai", 24.47, 54.37),
    ("uae", "Asia/Dubai", 24.47, 54.37),
    ("usa", "America/Chicago", 39.80, -98.60),
    ("united states", "America/Chicago", 39.80, -98.60),
    ("canada", "America/Toronto", 43.65, -79.38),
    ("mexico", "America/Mexico_City", 19.43, -99.13),
    ("brazil", "America/Sao_Paulo", -23.55, -46.63),
    ("argentina", "America/Argentina/Buenos_Aires", -34.60, -58.38),
    ("australia", "Australia/Sydney", -33.87, 151.21),
    ("new zealand", "Pacific/Auckland", -40.90, 174.89),
    ("south africa", "Africa/Johannesburg", -26.20, 28.05),
];

fn lookup_country(country: Option<&str>) -> Option<(&'static str, &'static str, f64, f64)> {
    let c = country?.trim().to_lowercase();
    COUNTRIES.iter().copied().find(|(k, ..)| *k == c)
}

/// Schatting op lengtegraad. Let op: Etc/GMT-1 betekent UTC+1.
fn tz_from_longitude(lon: f64) -> String {
    let offset = (lon / 15.0).round() as i32;
    match offset {
        0 => "Etc/GMT".to_string(),
        o if o > 0 => format!("Etc/GMT-{o}"),
        o => format!("Etc/GMT+{}", -o),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_coords() {
        let lat = parse_coord("50° 19′ 11″ N").unwrap();
        assert!((lat - 50.3197).abs() < 0.001);
        let lon = parse_coord("4° 39′ 28″ E").unwrap();
        assert!((lon - 4.6578).abs() < 0.001);
        assert!(parse_coord("33.5 W").unwrap() < 0.0);
        assert_eq!(parse_coord("44.361229"), Some(44.361229));
        assert_eq!(parse_coord(""), None);
    }

    #[test]
    fn timezone_fallback() {
        assert_eq!(tz_from_longitude(15.2), "Etc/GMT-1");
        assert_eq!(tz_from_longitude(-74.0), "Etc/GMT+5");
        assert_eq!(lookup_country(Some("Japan")).unwrap().1, "Asia/Tokyo");
    }

    #[test]
    fn write_and_read_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("acwrap_tp_{}", std::process::id()));
        let p = TrackParams { name: "Akina".into(), lat: 36.2, lon: 138.25, timezone: "Asia/Tokyo".into() };
        write_params(&tmp, "ek_akina", &p).unwrap();
        assert_eq!(read_params(&tmp, "ek_akina"), Some(p.clone()));
        let p2 = TrackParams { lat: 36.47, ..p };
        write_params(&tmp, "ek_akina", &p2).unwrap();
        assert_eq!(read_params(&tmp, "ek_akina").unwrap().lat, 36.47);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    use crate::test_util::{write, TempDir};

    #[test]
    fn parse_coord_oddities() {
        assert_eq!(parse_coord("4,65"), Some(4.65));
        assert_eq!(parse_coord("-4.65"), Some(-4.65));
        assert_eq!(parse_coord("12 30"), Some(12.5));
        assert_eq!(parse_coord("N"), None);
        // Teken alleen uit richtingwoorden (S, South, W, West), niet uit losse letters in andere woorden.
        assert_eq!(parse_coord("4.65 East"), Some(4.65));
        assert_eq!(parse_coord("50.1 North"), Some(50.1));
        assert_eq!(parse_coord("50.3 N"), Some(50.3));
        assert_eq!(parse_coord("6.9W"), Some(-6.9));
        assert_eq!(parse_coord("4.65S"), Some(-4.65));
        assert_eq!(parse_coord("33.9 south"), Some(-33.9));
        assert_eq!(parse_coord("70.1 West"), Some(-70.1));
        assert_eq!(parse_coord("-4.65 E"), Some(-4.65));
        assert_eq!(parse_coord("12 Sweden"), Some(12.0));
    }

    #[test]
    fn write_keeps_other_sections_and_heading() {
        let t = TempDir::new("tp_write");
        write(&params_path(t.path()), "[other]\nLATITUDE=1\nLONGITUDE=2\n[t]\nHEADING_ANGLE=45\nCUSTOM=1\n");
        let p = TrackParams { name: String::new(), lat: 1.23456789, lon: -2.0, timezone: "UTC".into() };
        // CSP-tracknaam: de sectie heet naar de map.
        write_params(t.path(), "csp/1/../t", &p).unwrap();
        let text = std::fs::read_to_string(params_path(t.path())).unwrap();
        assert_eq!(
            text,
            "[other]\nLATITUDE=1\nLONGITUDE=2\n\n[t]\nHEADING_ANGLE=45\nCUSTOM=1\nLATITUDE=1.234568\nLONGITUDE=-2.000000\nTIMEZONE=UTC\nNAME=t\n\n"
        );
        assert!(has_params(t.path(), "t"));
        // Sectie zonder LATITUDE telt niet; TIMEZONE ontbreekt = UTC.
        write(&params_path(t.path()), "[a]\nLONGITUDE=1\n[b]\nLATITUDE=1\nLONGITUDE=2\n");
        assert!(!has_params(t.path(), "a"));
        assert_eq!(read_params(t.path(), "B").unwrap().timezone, "UTC");
        assert!(!has_params(&t.join("nope"), "a"));
    }

    #[test]
    fn suggest_sources() {
        let t = TempDir::new("tp_suggest");
        let dir = t.path();
        assert_eq!(suggest(dir, "trk", ""), (None, ParamsSource::None));
        // Alleen land.
        write(&dir.join("ui/ui_track.json"), r#"{"name":"  ","country":"japan"}"#);
        let (p, s) = suggest(dir, "trk", "");
        assert_eq!(s, ParamsSource::Country);
        assert_eq!(p.unwrap(), TrackParams { name: "trk".into(), lat: 36.20, lon: 138.25, timezone: "Asia/Tokyo".into() });
        // Layout heeft voorrang; geotags zonder bekend land: tijdzone uit de lengtegraad.
        write(&dir.join("ui/lay/ui_track.json"), "\u{feff}{\"name\":\"Lay\",\"country\":\"Atlantis\",\"geotags\":[\"10 30 N\",\"31 W\"]}");
        let (p, s) = suggest(dir, "trk", "lay");
        assert_eq!(s, ParamsSource::Geotags);
        let p = p.unwrap();
        assert_eq!((p.name.as_str(), p.lat, p.lon, p.timezone.as_str()), ("Lay", 10.5, -31.0, "Etc/GMT+2"));
        // Geen bruikbaar land en geen geotags.
        write(&dir.join("ui/ui_track.json"), r#"{"country":"Atlantis"}"#);
        assert_eq!(suggest(dir, "trk", ""), (None, ParamsSource::None));
        // Kapotte JSON in de vaste plekken: andere ui-submappen worden doorzocht.
        write(&dir.join("ui/ui_track.json"), "{kapot");
        assert_eq!(suggest(dir, "trk", "").1, ParamsSource::Geotags);
    }

    #[test]
    fn ensure_params_adds_once() {
        let t = TempDir::new("tp_ensure");
        let srv = t.join("srv");
        let trk = t.join("trk");
        assert_eq!(ensure_params(&srv, &trk, "", ""), Ok(None));
        let err = ensure_params(&srv, &trk, "trk", "").unwrap_err();
        assert!(err.starts_with("'trk' heeft geen geotags"));
        write(&trk.join("ui/ui_track.json"), r#"{"country":"Belgium"}"#);
        let note = ensure_params(&srv, &trk, "trk", "").unwrap().unwrap();
        assert!(note.contains("geschat op basis van het land"), "{note}");
        assert_eq!(read_params(&srv, "trk").unwrap().timezone, "Europe/Brussels");
        assert_eq!(ensure_params(&srv, &trk, "trk", ""), Ok(None));
    }
}
