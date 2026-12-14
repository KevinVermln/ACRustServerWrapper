//! Inlezen van auto's, skins en tracks uit de Assetto Corsa-installatie.

use crate::content::track_params::{self, ParamsSource};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplineStatus {
    /// fast_lane.ai of een geldige fast_lane.aip.
    Ok,
    /// Alleen een kapotte .aip (de wrapper schakelt die uit; er is dan geen spline).
    InvalidAip,
    Missing,
}

/// Eén tegel in de trackkiezer: een track + layout.
#[derive(Debug, Clone)]
pub struct TrackCard {
    pub track: String,
    pub layout: String,
    pub title: String,
    pub preview: Option<PathBuf>,
    pub spline: SplineStatus,
    pub params: ParamsSource,
    pub pitboxes: Option<u32>,
    pub country: Option<String>,
    /// (lat, lon) uit geotags, of het midden van het land als schatting.
    pub coords: Option<(f64, f64)>,
}

/// Eén tegel in de autokiezer.
#[derive(Debug, Clone)]
pub struct CarCard {
    pub model: String,
    pub name: String,
    pub brand: Option<String>,
    pub class: Option<String>,
    pub preview: Option<PathBuf>,
    pub skins: usize,
    pub has_acd: bool,
    /// Tags uit ui_car.json, kleine letters.
    pub tags: Vec<String>,
    pub country: Option<String>,
    /// "Basisspel", naam van het DLC-pakket, "Kunos DLC" of "Mod".
    pub source: String,
}

/// Auto's van het basisspel zonder ks_-prefix (oudere Kunos-auto's).
const KUNOS_BASE: &[&str] = &[
    "abarth500", "abarth500_s1", "alfa_romeo_giulietta_qv", "alfa_romeo_giulietta_qv_le", "bmw_1m", "bmw_1m_s3",
    "bmw_m3_e30", "bmw_m3_e30_drift", "bmw_m3_e30_dtm", "bmw_m3_e30_gra", "bmw_m3_e30_s1", "bmw_m3_e92",
    "bmw_m3_e92_drift", "bmw_m3_e92_s1", "bmw_m3_gt2", "bmw_z4", "bmw_z4_drift", "bmw_z4_gt3", "bmw_z4_s1",
    "ferrari_312t", "ferrari_458", "ferrari_458_gt2", "ferrari_458_s3", "ferrari_599xxevo", "ferrari_f40",
    "ferrari_f40_s3", "ferrari_laferrari", "lotus_2_eleven", "lotus_2_eleven_gt4", "lotus_49", "lotus_98t",
    "lotus_elise_sc", "lotus_elise_sc_s1", "lotus_elise_sc_s2", "lotus_evora_gtc", "lotus_evora_gte",
    "lotus_evora_gte_carbon", "lotus_evora_gx", "lotus_evora_s", "lotus_evora_s_s2", "lotus_exige_240",
    "lotus_exige_240_s3", "lotus_exige_s", "lotus_exige_s_roadster", "lotus_exige_scura", "lotus_exige_v6_cup",
    "lotus_exos_125", "lotus_exos_125_s1", "mclaren_mp412c", "mclaren_mp412c_gt3", "mercedes_sls",
    "mercedes_sls_gt3", "p4-5_2011", "pagani_huayra", "pagani_zonda_r", "ruf_yellowbird", "shelby_cobra_427sc",
    "tatuusfa1",
];

/// Steam-app-id uit dlc_ui_car.json → naam van het DLC-pakket.
const DLC_PACKS: &[(&str, &str)] = &[
    ("347990", "Dream Pack 1"),
    ("467980", "Japanese Pack"),
    ("493190", "Red Pack"),
    ("509350", "Tripl3 Pack"),
    ("526060", "Porsche Pack I"),
    ("540710", "Porsche Pack II"),
    ("619680", "Ready To Race Pack"),
    ("675590", "Ferrari 70th Anniversary Pack"),
];

/// Landen die Kunos als tag gebruikt (zonder apart country-veld).
const COUNTRY_TAGS: &[(&str, &str)] = &[
    ("italy", "Italy"), ("germany", "Germany"), ("japan", "Japan"), ("usa", "USA"), ("united states", "USA"),
    ("great britain", "Great Britain"), ("england", "Great Britain"), ("uk", "Great Britain"), ("france", "France"),
    ("sweden", "Sweden"), ("austria", "Austria"), ("czech republic", "Czech Republic"), ("netherlands", "Netherlands"),
    ("spain", "Spain"), ("australia", "Australia"), ("korea", "South Korea"), ("south korea", "South Korea"), ("republic of korea", "South Korea"),
    ("china", "China"), ("russia", "Russia"), ("belgium", "Belgium"), ("canada", "Canada"),
];

/// Naam van een DLC-pakket bij zijn Steam-app-id.
pub(crate) fn dlc_name(app_id: &str) -> Option<&'static str> {
    DLC_PACKS.iter().find(|(id, _)| *id == app_id).map(|(_, n)| *n)
}

/// Baan van Kunos (basisspel of DLC), alleen op naam.
pub(crate) fn is_kunos_track(track: &str) -> bool {
    let t = track.to_ascii_lowercase();
    t.starts_with("ks_") || KUNOS_TRACKS.contains(&t.as_str())
}

/// Basisspel, Kunos DLC of Mod voor een baan. Kunos-DLC-banen hebben een `dlc_ui_track.json` in `ui\`.
pub(crate) fn track_source(dir: &Path, track: &str) -> String {
    let dlc = std::fs::read_dir(dir.join("ui")).map(|rd| {
        rd.flatten().any(|e| e.path().join("dlc_ui_track.json").is_file()) || dir.join("ui").join("dlc_ui_track.json").is_file()
    });
    let kunos = is_kunos_track(track);
    if dlc.unwrap_or(false) && kunos {
        "Kunos DLC".into()
    } else if kunos {
        t!("car.source_base_game").into()
    } else {
        "Mod".into()
    }
}

/// Banen van het basisspel zonder ks_-prefix.
const KUNOS_TRACKS: &[&str] = &[
    "drift", "imola", "magione", "monza", "monza66", "mugello", "nurburgring", "spa", "trento-bondone", "vallelunga",
    "silverstone", "silverstone-international",
];

pub(crate) fn car_source(dir: &Path, model: &str) -> String {
    let m = model.to_ascii_lowercase();
    let kunos = m.starts_with("ks_") || KUNOS_BASE.contains(&m.as_str());
    if !kunos {
        return "Mod".into();
    }
    match std::fs::read_to_string(dir.join("ui").join("dlc_ui_car.json")) {
        Err(_) => t!("car.source_base_game").into(),
        Ok(text) => DLC_PACKS
            .iter()
            .find(|(id, _)| text.contains(&format!("app/{id}")))
            .map(|(_, n)| n.to_string())
            .unwrap_or_else(|| "Kunos DLC".into()),
    }
}

#[derive(Default)]
pub struct AcContent {
    pub root: PathBuf,
    pub cars: Vec<String>,
    /// Aantal gevonden tracks (mappen onder content/tracks, zonder csp).
    pub track_count: usize,
    pub cards: Vec<TrackCard>,
    skins: HashMap<String, Vec<String>>,
    pub car_cards: Option<Vec<CarCard>>,
}

fn sub_dirs(path: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(path)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir())
                .filter_map(|e| e.file_name().to_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|s| s.to_lowercase());
    out
}

/// Voortgang van het inlezen, gedeeld met het laadscherm.
#[derive(Default)]
pub struct ScanProgress {
    pub step: Mutex<String>,
    pub done: AtomicUsize,
    pub total: AtomicUsize,
}

impl ScanProgress {
    pub fn start(&self, step: &str, total: usize) {
        if let Ok(mut s) = self.step.lock() {
            *s = step.to_string();
        }
        self.done.store(0, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
    }

    /// (stap, klaar, totaal)
    pub fn get(&self) -> (String, usize, usize) {
        let step = self.step.lock().map(|s| s.clone()).unwrap_or_default();
        (step, self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed))
    }
}

/// Voert `f` uit voor alle items, verdeeld over alle processorkernen. Volgorde blijft behouden.
fn par_map<T: Sync, R: Send>(items: &[T], progress: &ScanProgress, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 16);
    let next = AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads.min(items.len().max(1)))
            .map(|_| {
                s.spawn(|| {
                    let mut local = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else { break };
                        local.push((i, f(item)));
                        progress.done.fetch_add(1, Ordering::Relaxed);
                    }
                    local
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    out.sort_unstable_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}

impl AcContent {
    #[allow(dead_code)] // tests en tools
    pub fn scan(root: &Path) -> Self {
        Self::scan_with(root, &ScanProgress::default(), false)
    }

    /// Leest tracks (en met `with_cars` ook alle autotegels) parallel in en meldt de voortgang.
    pub fn scan_with(root: &Path, progress: &ScanProgress, with_cars: bool) -> Self {
        let content = root.join("content");
        progress.start(t!("track.scan_folders"), 0);
        let cars = sub_dirs(&content.join("cars"));
        let track_names: Vec<String> = sub_dirs(&content.join("tracks")).into_iter().filter(|t| t != "csp").collect();

        progress.start(t!("track.scan_tracks"), track_names.len());
        let tracks_dir = content.join("tracks");
        let per_track = par_map(&track_names, progress, |name| {
            let dir = tracks_dir.join(name);
            let layouts = track_layouts(&dir);
            let cards: Vec<TrackCard> = layouts.iter().map(|l| build_card(&dir, name, l)).collect();
            cards
        });
        let track_count = per_track.len();
        let cards: Vec<TrackCard> = per_track.into_iter().flatten().collect();

        let mut me = Self {
            root: root.to_path_buf(),
            cars,
            track_count,
            cards,
            skins: HashMap::new(),
            car_cards: None,
        };
        if with_cars {
            progress.start(t!("car.scan_cars"), me.cars.len());
            let cars_dir = content.join("cars");
            let built = par_map(&me.cars, progress, |m| build_car_card(&cars_dir.join(m), m));
            let mut list = Vec::with_capacity(built.len());
            for (card, skins) in built {
                me.skins.insert(card.model.clone(), skins);
                list.push(card);
            }
            me.car_cards = Some(list);
        }
        me
    }

    /// Autotegels; worden bij het eerste gebruik ingelezen (als de opstartscan dat nog niet deed).
    pub fn car_cards(&mut self) -> &[CarCard] {
        if self.car_cards.is_none() {
            let built = par_map(&self.cars, &ScanProgress::default(), |m| build_car_card(&self.car_dir(m), m));
            let mut list = Vec::with_capacity(built.len());
            for (card, skins) in built {
                self.skins.insert(card.model.clone(), skins);
                list.push(card);
            }
            self.car_cards = Some(list);
        }
        self.car_cards.as_deref().unwrap()
    }

    /// Alleen beschikbaar nadat `car_cards()` één keer is aangeroepen.
    pub fn car_card(&self, model: &str) -> Option<&CarCard> {
        self.car_cards.as_ref()?.iter().find(|c| c.model == model)
    }

    pub fn skin_preview(&self, model: &str, skin: &str) -> Option<PathBuf> {
        if model.is_empty() || skin.is_empty() {
            return None;
        }
        let dir = self.car_dir(model).join("skins").join(skin);
        ["preview.jpg", "preview.png"].iter().map(|f| dir.join(f)).find(|p| p.is_file())
    }

    pub fn is_valid(&self) -> bool {
        self.root.join("content").join("cars").is_dir()
    }

    pub fn car_dir(&self, model: &str) -> PathBuf {
        self.root.join("content").join("cars").join(model)
    }

    pub fn track_dir(&self, track: &str) -> PathBuf {
        self.root.join("content").join("tracks").join(track)
    }

    pub fn card(&self, track: &str, layout: &str) -> Option<&TrackCard> {
        self.cards
            .iter()
            .find(|c| c.track.eq_ignore_ascii_case(track) && c.layout.eq_ignore_ascii_case(layout))
    }

    pub fn skins(&mut self, model: &str) -> &[String] {
        if !self.skins.contains_key(model) {
            let list = sub_dirs(&self.car_dir(model).join("skins"));
            self.skins.insert(model.to_string(), list);
        }
        &self.skins[model]
    }
}

/// Autotegel plus de skinlijst (die gaat in de skins-cache).
fn build_car_card(dir: &Path, model: &str) -> (CarCard, Vec<String>) {
    let text = std::fs::read(dir.join("ui").join("ui_car.json"))
        .map(|b| String::from_utf8_lossy(&b).to_string())
        .unwrap_or_default();
    let json: Option<serde_json::Value> = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .ok()
        .or_else(|| serde_json::from_str(&lenient_json(text.trim_start_matches('\u{feff}'))).ok());
    // ui_car.json is vaak geen geldige JSON (tabs, trailing commas); dan zelf zoeken.
    let field = |k: &str| -> Option<String> {
        json.as_ref()
            .and_then(|v| v.get(k))
            .and_then(|x| x.as_str())
            .map(|s| s.trim().to_string())
            .or_else(|| loose_json_string(&text, k))
            .filter(|s| !s.is_empty())
    };
    let skins = sub_dirs(&dir.join("skins"));
    let preview = skins.iter().find_map(|s| {
        let d = dir.join("skins").join(s);
        ["preview.jpg", "preview.png"].iter().map(|f| d.join(f)).find(|p| p.is_file())
    });
    let mut tags: Vec<String> = json
        .as_ref()
        .and_then(|v| v.get("tags"))
        .and_then(|t| t.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str()).map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    tags.sort();
    tags.dedup();
    let country = field("country").map(|c| {
        COUNTRY_TAGS.iter().find(|(k, _)| c.eq_ignore_ascii_case(k)).map(|(_, n)| n.to_string()).unwrap_or(c)
    }).or_else(|| {
        tags.iter().find_map(|t| COUNTRY_TAGS.iter().find(|(k, _)| t == k).map(|(_, n)| n.to_string()))
    });
    let card = CarCard {
        model: model.to_string(),
        name: field("name").unwrap_or_else(|| model.to_string()),
        brand: field("brand"),
        class: field("class").map(|c| c.to_lowercase()),
        preview,
        skins: skins.len(),
        has_acd: dir.join("data.acd").is_file(),
        tags,
        country,
        source: car_source(dir, model),
    };
    (card, skins)
}

/// Maakt veelvoorkomende fouten in ui_car.json van mods goed: regeleinden en tabs in strings, komma vóór } of ].
fn lenient_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_str = false;
    let mut esc = false;
    for ch in text.chars() {
        if in_str {
            match ch {
                _ if esc => esc = false,
                '\\' => esc = true,
                '"' => in_str = false,
                '\n' | '\r' | '\t' => {
                    out.push(' ');
                    continue;
                }
                _ => {}
            }
            out.push(ch);
            continue;
        }
        match ch {
            '"' => in_str = true,
            '}' | ']' => {
                let trimmed = out.trim_end().len();
                if out[..trimmed].ends_with(',') {
                    out.truncate(trimmed - 1);
                }
            }
            _ => {}
        }
        out.push(ch);
    }
    out
}

/// Haalt `"key": "waarde"` uit tekst die geen geldige JSON is.
pub fn loose_json_string(text: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let start = text.find(&pat)? + pat.len();
    let rest = text[start..].trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// Layouts herken je aan `ui/<layout>/ui_track.json`.
fn track_layouts(track_dir: &Path) -> Vec<String> {
    let ui = track_dir.join("ui");
    let mut layouts: Vec<String> = sub_dirs(&ui)
        .into_iter()
        .filter(|l| ui.join(l).join("ui_track.json").exists())
        .collect();
    if ui.join("ui_track.json").exists() || layouts.is_empty() {
        layouts.insert(0, String::new());
    }
    layouts
}

fn build_card(track_dir: &Path, track: &str, layout: &str) -> TrackCard {
    let ui_dir = if layout.is_empty() {
        track_dir.join("ui")
    } else {
        track_dir.join("ui").join(layout)
    };
    let json = track_params::read_json(&ui_dir.join("ui_track.json"));
    let s = |k: &str| {
        json.as_ref()
            .and_then(|v| v.get(k))
            .and_then(|x| x.as_str())
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(str::to_string)
    };
    let title = s("name").unwrap_or_else(|| {
        if layout.is_empty() {
            track.to_string()
        } else {
            format!("{track} ({layout})")
        }
    });
    let pitboxes = s("pitboxes").and_then(|p| {
        p.chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .ok()
    });
    let preview = ["preview.png", "preview.jpg"]
        .iter()
        .map(|f| ui_dir.join(f))
        .find(|p| p.is_file());
    let (suggested, params) = track_params::suggest(track_dir, track, layout);
    let coords = suggested.map(|p| (p.lat, p.lon));
    TrackCard {
        track: track.to_string(),
        layout: layout.to_string(),
        title,
        preview,
        spline: spline_status(track_dir, layout),
        params,
        pitboxes,
        country: s("country"),
        coords,
    }
}

/// Zelfde zoekvolgorde als AssettoServer: eerst `<layout>/ai/`, anders `ai/`.
pub fn spline_status(track_dir: &Path, layout: &str) -> SplineStatus {
    let mut dir = track_dir.join("ai");
    if !layout.is_empty() && track_dir.join(layout).join("ai").is_dir() {
        dir = track_dir.join(layout).join("ai");
    }
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return SplineStatus::Missing;
    };
    let mut has_ai = false;
    let mut has_valid_aip = false;
    let mut has_bad_aip = false;
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_ascii_lowercase();
        if !n.starts_with("fast_lane") {
            continue;
        }
        if n.ends_with(".ai") {
            has_ai = true;
        } else if n.ends_with(".aip") {
            if crate::server::provision::is_valid_aip(&e.path()) {
                has_valid_aip = true;
            } else {
                has_bad_aip = true;
            }
        }
    }
    if has_ai || has_valid_aip {
        SplineStatus::Ok
    } else if has_bad_aip {
        SplineStatus::InvalidAip
    } else {
        SplineStatus::Missing
    }
}

pub fn default_ac_folder() -> String {
    let candidates = [
        r"C:\Program Files (x86)\Steam\steamapps\common\assettocorsa",
        r"C:\Program Files\Steam\steamapps\common\assettocorsa",
        r"D:\SteamLibrary\steamapps\common\assettocorsa",
    ];
    candidates
        .iter()
        .find(|c| Path::new(c).join("content").is_dir())
        .map(|c| c.to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scant de echte AC-installatie. `cargo test scan_real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn scan_real_install() {
        let t = std::time::Instant::now();
        let ac = AcContent::scan(Path::new(&default_ac_folder()));
        println!("{} auto's, {} tracks, {} tegels in {:?}", ac.cars.len(), ac.track_count, ac.cards.len(), t.elapsed());
        for c in ac.cards.iter().filter(|c| c.track == "ek_akina" || c.track == "circuit_jules_tacheny_mettet") {
            println!("{:?}", c);
        }
        let akina = ac.cards.iter().find(|c| c.track == "ek_akina").expect("ek_akina");
        assert_eq!(akina.params, ParamsSource::Country);

        // Track params voor ek_akina aanmaken in een tijdelijke servermap.
        let tmp = std::env::temp_dir().join(format!("acwrap_akina_{}", std::process::id()));
        let note = crate::content::track_params::ensure_params(&tmp, &ac.track_dir("ek_akina"), "ek_akina", &akina.layout).unwrap();
        println!("{note:?}");
        assert!(crate::content::track_params::has_params(&tmp, "ek_akina"));
        let _ = std::fs::remove_dir_all(&tmp);

        // Thumbnail van een grote preview.
        if let Some(p) = &akina.preview {
            let t = std::time::Instant::now();
            let img = image::open(p).unwrap().thumbnail(320, 180);
            println!("thumbnail {}x{} in {:?}", img.width(), img.height(), t.elapsed());
        }
        println!("lsg_extra_ride data.acd: {}", ac.car_dir("lsg_extra_ride").join("data.acd").is_file());

        let mut ac = ac;
        let t = std::time::Instant::now();
        let n = ac.car_cards().len();
        println!("{n} autotegels in {:?}", t.elapsed());

        let t = std::time::Instant::now();
        let full = AcContent::scan_with(Path::new(&default_ac_folder()), &ScanProgress::default(), true);
        println!(
            "volledige opstartscan: {} tegels, {} autotegels in {:?}",
            full.cards.len(),
            full.car_cards.as_ref().map(|c| c.len()).unwrap_or(0),
            t.elapsed()
        );
        assert_eq!(full.cards.len(), ac.cards.len());

        let cc = full.car_cards.as_ref().unwrap();
        let by = |label: &str, f: &dyn Fn(&CarCard) -> Vec<String>| {
            let mut m: HashMap<String, usize> = HashMap::new();
            for c in cc {
                for v in f(c) {
                    *m.entry(v).or_default() += 1;
                }
            }
            let mut v: Vec<_> = m.into_iter().collect();
            v.sort_by_key(|a| std::cmp::Reverse(a.1));
            println!("{label} ({} waarden): {:?}", v.len(), v.iter().take(14).collect::<Vec<_>>());
        };
        by("bron", &|c| vec![c.source.clone()]);
        by("klasse", &|c| vec![c.class.clone().unwrap_or_else(|| "?".into())]);
        by("land", &|c| vec![c.country.clone().unwrap_or_else(|| "?".into())]);
        by("tags", &|c| c.tags.clone());
        println!("zonder tags: {}", cc.iter().filter(|c| c.tags.is_empty()).count());
        for m in ["660_series_ha23v_rs5", "actk_lancia_037_str", "lsg_extra_ride"] {
            println!("{:?}", ac.car_card(m));
        }
    }
}
