//! Gegevens uit de `data/`-map van een baan voor de RubberbandPlugin.
//!
//! - `ai_hints.ini`: Kunos-hints voor de AI. `[HINT_n]` met START/END (0..1 over de ronde) en
//!   VALUE (snelheidsfactor), `[DANGER_n]` met START/END en LEFT/RIGHT (gevaar aan die kant).
//!   AssettoServer leest dit bestand niet. De wrapper zet de posities om naar wereldcoördinaten
//!   (via `fast_lane.ai`) en schrijft ze bij Start naar `rubberband_hints.txt` in de servermap.
//! - `side_l.csv` / `side_r.csv`: baanranden (x,y,z,positie). Reserve voor de baanbreedte als
//!   `fast_lane.ai` die niet bevat (zie `ai_lanes::generate`).

use crate::ai::ai_lanes::{self, SplinePt};
use crate::server::ini::Ini;
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "rubberband_hints.txt";

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Speed { value: f32 },
    Danger { left: f32, right: f32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct RawHint {
    pub kind: Kind,
    pub start: f32,
    pub end: f32,
}

/// `data/` van de layout eerst, daarna die van de baan zelf.
fn data_dirs(track_dir: &Path, layout: &str) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if !layout.is_empty() {
        v.push(track_dir.join(layout).join("data"));
    }
    v.push(track_dir.join("data"));
    v
}

pub(crate) fn first_file(track_dir: &Path, layout: &str, name: &str) -> Option<PathBuf> {
    data_dirs(track_dir, layout).into_iter().map(|d| d.join(name)).find(|p| p.is_file())
}

fn parse_ai_hints(text: &str) -> Vec<RawHint> {
    let ini = Ini::parse(text);
    let mut out = Vec::new();
    for sec in &ini.sections {
        let num = |key: &str| sec.get(key).and_then(|v| v.trim().parse::<f32>().ok());
        let upper = sec.name.to_ascii_uppercase();
        let (Some(start), Some(end)) = (num("START"), num("END")) else { continue };
        if !start.is_finite() || !end.is_finite() {
            continue;
        }
        let kind = if upper.starts_with("HINT") {
            match num("VALUE") {
                Some(value) if value > 0.0 => Kind::Speed { value },
                _ => continue,
            }
        } else if upper.starts_with("DANGER") {
            Kind::Danger { left: num("LEFT").unwrap_or(0.0), right: num("RIGHT").unwrap_or(0.0) }
        } else {
            continue;
        };
        out.push(RawHint { kind, start: start.rem_euclid(1.0), end: end.rem_euclid(1.0) });
    }
    out
}

/// Gevaarzones van Kunos beslaan 3–5% van de ronde met niveau 0,5–1,0. Mods zetten soms een zone over
/// de hele ronde met een laag niveau (aa_assen_2001: 0,001–0,99, 0,1); die zou elke wissel blokkeren.
const DANGER_MAX_SPAN: f32 = 0.25;
const DANGER_MIN_LEVEL: f32 = 0.3;

/// `false` voor een gevaarzone die te breed of te zwak is om iets te betekenen.
pub fn usable(h: &RawHint) -> bool {
    match h.kind {
        Kind::Speed { .. } => true,
        Kind::Danger { left, right } => {
            (h.end - h.start).rem_euclid(1.0) <= DANGER_MAX_SPAN && left.max(right) >= DANGER_MIN_LEVEL
        }
    }
}

/// Cumulatieve afstand per punt en de totale ronde (inclusief het sluitstuk bij een gesloten spline).
fn cumulative(pts: &[SplinePt]) -> (Vec<f32>, f32) {
    let mut cum = Vec::with_capacity(pts.len());
    let mut d = 0.0;
    for (i, p) in pts.iter().enumerate() {
        if i > 0 {
            d += dist(pts[i - 1].pos, p.pos);
        }
        cum.push(d);
    }
    let closing = if pts.len() > 2 { dist(pts[pts.len() - 1].pos, pts[0].pos) } else { 0.0 };
    let total = d + if closing < 50.0 { closing } else { 0.0 };
    (cum, total.max(1.0))
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn point_at(cum: &[f32], total: f32, pos: f32) -> usize {
    let target = pos * total;
    cum.partition_point(|&c| c < target).min(cum.len() - 1)
}

/// Regels voor `rubberband_hints.txt`:
/// `speed;x;y;z;lengte;waarde` en `danger;x;y;z;lengte;links;rechts` (begin in wereldcoördinaten, lengte in m).
fn to_lines(hints: &[RawHint], pts: &[SplinePt]) -> Vec<String> {
    if pts.len() < 3 {
        return Vec::new();
    }
    let (cum, total) = cumulative(pts);
    hints
        .iter()
        .filter(|h| usable(h))
        .map(|h| {
            let p = pts[point_at(&cum, total, h.start)].pos;
            let length = (h.end - h.start).rem_euclid(1.0) * total;
            let head = format!("{:.2};{:.2};{:.2};{:.1}", p[0], p[1], p[2], length);
            match h.kind {
                Kind::Speed { value } => format!("speed;{head};{value:.3}"),
                Kind::Danger { left, right } => format!("danger;{head};{left:.3};{right:.3}"),
            }
        })
        .collect()
}

/// Leest de hints van de baan en schrijft `rubberband_hints.txt` in de servermap.
/// Zonder `ai_hints.ini` wordt een oud bestand weggehaald. Geeft een korte samenvatting terug.
pub fn write_for_server(server: &Path, track_dir: &Path, layout: &str) -> Result<String, String> {
    let out = server.join(FILE_NAME);
    // Altijd eerst het oude bestand weg: een fout of een baan zonder hints mag nooit oude hints achterlaten.
    let _ = std::fs::remove_file(&out);
    let Some(path) = first_file(track_dir, layout, "ai_hints.ini") else {
        return Ok("geen hints voor deze baan (geen ai_hints.ini)".into());
    };
    let text = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let hints = parse_ai_hints(&String::from_utf8_lossy(&text));
    if hints.is_empty() {
        return Ok("geen hints voor deze baan (ai_hints.ini is leeg of onleesbaar)".into());
    }
    let spline_path = ai_lanes::base_spline(&track_dir.join("ai"));
    let pts = ai_lanes::read_spline(&spline_path)?;
    let lines = to_lines(&hints, &pts);
    if lines.is_empty() {
        return Ok(format!("geen bruikbare hints voor deze baan ({})", summary(&hints)));
    }
    let mut body = format!("# Gemaakt door de wrapper uit {} (niet met de hand aanpassen)\n", path.display());
    for l in &lines {
        body.push_str(l);
        body.push('\n');
    }
    std::fs::write(&out, body).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(summary(&hints))
}

pub const ROOM_FILE: &str = "rubberband_track.txt";

/// Schrijft de baanranden van de hoofdlijn voor de vrije zijpositie van de plugin:
/// `x;y;z;links;rechts` per punt, ruimte tot de echte linker- en rechterrand gezien in rijrichting.
/// Breedtes uit fast_lane.ai, anders uit side_l/side_r.csv. Zonder breedtes geen bestand (plugin: max ±1 m).
pub fn write_room_for_server(server: &Path, track_dir: &Path, layout: &str) -> Result<String, String> {
    let out = server.join(ROOM_FILE);
    let _ = std::fs::remove_file(&out);
    let mut pts = ai_lanes::read_spline(&ai_lanes::base_spline(&track_dir.join("ai")))?;
    let source = if ai_lanes::has_track_limits(&pts) {
        "fast_lane.ai"
    } else if fill_room_from_csv(&mut pts, track_dir, layout) {
        "side_l/side_r.csv"
    } else {
        return Ok("geen baanbreedte bekend (zijpositie max 1 m)".into());
    };
    // Onze `room_right` ligt langs (tz, -tx): dat is de echte linkerkant (zie ai_lanes::SIDE_*_FIELD).
    // Zelfde voor de dwarshelling: die geldt langs (tz, -tx), dus naar de echte rechterkant is het min daarvan.
    let slopes = ai_lanes::cross_slopes(&pts);
    let mut body = String::from(
        "# Gemaakt door de wrapper (niet met de hand aanpassen): x;y;z;ruimte links;ruimte rechts;hoogte per m naar rechts\n",
    );
    for (p, s) in pts.iter().zip(&slopes).filter(|(p, _)| p.room_left > 0.0 || p.room_right > 0.0) {
        body.push_str(&format!(
            "{:.2};{:.2};{:.2};{:.2};{:.2};{:.4}\n",
            p.pos[0], p.pos[1], p.pos[2], p.room_right, p.room_left, -s
        ));
    }
    std::fs::write(&out, body).map_err(|e| format!("{}: {e}", out.display()))?;
    let sloped = slopes.iter().filter(|s| s.abs() > 0.001).count();
    Ok(if sloped > 0 {
        let max = slopes.iter().fold(0f32, |m, s| m.max(s.abs()));
        format!("baanranden uit {source}, dwarshelling uit de wegdeknormaal (max {:.0} %)", max * 100.0)
    } else {
        format!("baanranden uit {source}, geen dwarshelling bekend (vlak)")
    })
}

pub fn summary(hints: &[RawHint]) -> String {
    if hints.is_empty() {
        return "geen bruikbare hints".into();
    }
    let speed = hints.iter().filter(|h| matches!(h.kind, Kind::Speed { .. })).count();
    let skipped = hints.iter().filter(|h| !usable(h)).count();
    let danger = hints.len() - speed - skipped;
    let mut s = format!("{speed} snelheidshint(s), {danger} gevaarzone(s)");
    if skipped > 0 {
        s.push_str(&format!(", {skipped} gevaarzone(s) genegeerd (te breed of te zwak)"));
    }
    s
}

/// Hints van een baan voor de UI (zonder iets te schrijven).
pub fn read_hints(track_dir: &Path, layout: &str) -> Option<Vec<RawHint>> {
    let path = first_file(track_dir, layout, "ai_hints.ini")?;
    let text = std::fs::read(path).ok()?;
    Some(parse_ai_hints(&String::from_utf8_lossy(&text)))
}

// ---------- baanranden uit side_l.csv / side_r.csv ----------

pub(crate) fn read_csv(path: &Path) -> Vec<[f32; 3]> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    text.lines()
        .filter_map(|l| {
            let mut it = l.split(',').map(|x| x.trim().parse::<f32>());
            match (it.next(), it.next(), it.next()) {
                // De csv's hebben een gespiegelde Z-as t.o.v. de AI-spline (gemeten bij Mettet en Assen).
                (Some(Ok(x)), Some(Ok(y)), Some(Ok(z))) => Some([x, y, -z]),
                _ => None,
            }
        })
        .collect()
}

/// Vult `room_left`/`room_right` uit de randbestanden. Welke rand links of rechts ligt, wordt
/// per punt meetkundig bepaald (geen aanname over de bestandsnamen).
/// Geeft `false` als de bestanden ontbreken of niet bij de spline passen.
pub fn fill_room_from_csv(pts: &mut [SplinePt], track_dir: &Path, layout: &str) -> bool {
    let edges: Vec<Vec<[f32; 3]>> = ["side_l.csv", "side_r.csv"]
        .iter()
        .filter_map(|n| first_file(track_dir, layout, n))
        .map(|p| read_csv(&p))
        .filter(|e| e.len() > 10)
        .collect();
    if edges.len() < 2 || pts.len() < 3 {
        return false;
    }
    let n = pts.len();
    let closed = dist(pts[0].pos, pts[n - 1].pos) < 50.0;
    let mut filled = 0;
    for i in 0..n {
        let prev = if i == 0 { if closed { n - 1 } else { 0 } } else { i - 1 };
        let next = if i == n - 1 { if closed { 0 } else { n - 1 } } else { i + 1 };
        let tx = pts[next].pos[0] - pts[prev].pos[0];
        let tz = pts[next].pos[2] - pts[prev].pos[2];
        let len = (tx * tx + tz * tz).sqrt().max(1e-4);
        let (rx, rz) = (tz / len, -tx / len); // zelfde "rechts" als ai_lanes::offset_spline_var
        let p = pts[i].pos;
        let (mut left, mut right) = (f32::MAX, f32::MAX);
        for edge in &edges {
            let nearest = edge
                .iter()
                .min_by(|a, b| {
                    let da = (a[0] - p[0]).powi(2) + (a[2] - p[2]).powi(2);
                    let db = (b[0] - p[0]).powi(2) + (b[2] - p[2]).powi(2);
                    da.total_cmp(&db)
                })
                .unwrap();
            let (dx, dz) = (nearest[0] - p[0], nearest[2] - p[2]);
            let side = dx * rx + dz * rz;
            // De rand moet naast de lijn liggen, niet ervoor of erachter (dan past het bestand niet).
            if side.abs() < 0.8 * (dx * dx + dz * dz).sqrt() {
                continue;
            }
            if side >= 0.0 {
                right = right.min(side);
            } else {
                left = left.min(-side);
            }
        }
        let width = left + right;
        if left < 25.0 && right < 25.0 && (4.0..=40.0).contains(&width) {
            pts[i].room_left = left;
            pts[i].room_right = right;
            filled += 1;
        } else {
            pts[i].room_left = 0.0;
            pts[i].room_right = 0.0;
        }
    }
    // Pas alleen gebruiken als het bestand duidelijk bij deze spline hoort.
    let ok = filled * 10 >= n * 8;
    if !ok {
        for p in pts.iter_mut() {
            p.room_left = 0.0;
            p.room_right = 0.0;
        }
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cargo test room_with_slope_real -- --ignored --nocapture`: baanbestand met dwarshelling voor de Nordschleife.
    #[test]
    #[ignore]
    fn room_with_slope_real() {
        let layout_dir = std::path::PathBuf::from(crate::content::ac_content::default_ac_folder())
            .join("content").join("tracks").join("ks_nordschleife").join("nordschleife");
        let tmp = std::env::temp_dir().join(format!("rb_room_{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let msg = write_room_for_server(&tmp, &layout_dir, "").unwrap();
        println!("{msg}");
        let text = std::fs::read_to_string(tmp.join(ROOM_FILE)).unwrap();
        let lines: Vec<&str> = text.lines().skip(1).collect();
        println!("{} regels, voorbeeld: {:?}", lines.len(), &lines[lines.len() / 3..lines.len() / 3 + 2]);
        assert!(lines.iter().all(|l| l.split(';').count() == 6));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parses_hints_and_danger() {
        let h = parse_ai_hints("[HINT_0]\nSTART=0.1\nEND=0.15\nVALUE=0.95\n\n[DANGER_0]\nSTART=0.48\nEND=0.53\nLEFT=0.6\nRIGHT=0\n\n[OTHER]\nX=1\n");
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].kind, Kind::Speed { value: 0.95 });
        assert_eq!(h[1].kind, Kind::Danger { left: 0.6, right: 0.0 });
    }

    #[test]
    fn broken_or_missing_hints_are_harmless() {
        // kapotte/lege ini: niets bruikbaars, geen paniek
        assert!(parse_ai_hints("").is_empty());
        assert!(parse_ai_hints("[HINT_0]\nSTART=abc\nEND=\nVALUE=0.9\n[DANGER_1]\nSTART=0.1\n\u{0}\u{ff}garbage").is_empty());
        assert!(parse_ai_hints("[HINT_0]\nSTART=0.1\nEND=0.2\nVALUE=0\n").is_empty());

        let tmp = std::env::temp_dir().join(format!("rb_hints_test_{}", std::process::id()));
        let server = tmp.join("server");
        let track = tmp.join("track");
        std::fs::create_dir_all(&server).unwrap();
        std::fs::create_dir_all(track.join("lay").join("data")).unwrap();
        // oud bestand moet verdwijnen
        std::fs::write(server.join(FILE_NAME), "speed;0;0;0;10;0.5\n").unwrap();

        // geen data-map, geen spline: geen fout
        let msg = write_for_server(&server, &track, "lay").unwrap();
        assert!(msg.starts_with("geen hints"), "{msg}");
        assert!(!server.join(FILE_NAME).exists());
        assert!(read_hints(&track, "lay").is_none());

        // alleen de baan-map heeft een (lege) ai_hints.ini, de layout niet
        std::fs::create_dir_all(track.join("data")).unwrap();
        std::fs::write(track.join("data").join("ai_hints.ini"), "").unwrap();
        let msg = write_for_server(&server, &track, "lay").unwrap();
        assert!(msg.contains("leeg"), "{msg}");
        assert_eq!(read_hints(&track, "lay").map(|h| summary(&h)).as_deref(), Some("geen bruikbare hints"));

        // geldige hints maar geen spline: fout melden, geen bestand achterlaten
        std::fs::write(track.join("lay").join("data").join("ai_hints.ini"), "[HINT_0]\nSTART=0.1\nEND=0.2\nVALUE=0.8\n").unwrap();
        assert!(write_for_server(&server, &track, "lay").is_err());
        assert!(!server.join(FILE_NAME).exists());

        // geen randbestanden: geen vulling
        let mut pts: Vec<SplinePt> = (0..50).map(|i| SplinePt { pos: [i as f32, 0.0, 0.0], ..Default::default() }).collect();
        assert!(!fill_room_from_csv(&mut pts, &track, "lay"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn positions_and_wrap() {
        // rechte lijn van 0 tot 99 m, open spline
        let pts: Vec<SplinePt> = (0..100).map(|i| SplinePt { pos: [i as f32, 0.0, 0.0], ..Default::default() }).collect();
        let lines = to_lines(&[RawHint { kind: Kind::Speed { value: 0.8 }, start: 0.5, end: 0.6 }], &pts);
        assert_eq!(lines.len(), 1);
        let f: Vec<&str> = lines[0].split(';').collect();
        assert_eq!(f[0], "speed");
        assert!((f[1].parse::<f32>().unwrap() - 50.0).abs() < 1.1, "{}", lines[0]);
        assert!((f[4].parse::<f32>().unwrap() - 9.9).abs() < 0.2, "{}", lines[0]);
        // over de finish heen: 0.95 -> 0.05 = 10% van de ronde
        let l = to_lines(&[RawHint { kind: Kind::Danger { left: 1.0, right: 0.0 }, start: 0.95, end: 0.05 }], &pts);
        let len: f32 = l[0].split(';').nth(4).unwrap().parse().unwrap();
        assert!((len - 9.9).abs() < 0.2, "{len}");
        // zone over (bijna) de hele ronde of met laag niveau: overgeslagen (aa_assen_2001)
        let wide = RawHint { kind: Kind::Danger { left: 0.1, right: 0.1 }, start: 0.001, end: 0.99 };
        let weak = RawHint { kind: Kind::Danger { left: 0.1, right: 0.2 }, start: 0.1, end: 0.12 };
        assert!(to_lines(&[wide.clone(), weak.clone()], &pts).is_empty());
        assert!(summary(&[wide, weak]).contains("2 gevaarzone(s) genegeerd"));
    }

    /// Met RB_SERVER en RB_TRACK_DIR: rubberband_hints.txt schrijven zoals bij Start.
    #[test]
    #[ignore]
    fn write_hints_for_server() {
        let server = PathBuf::from(std::env::var("RB_SERVER").unwrap());
        let track = PathBuf::from(std::env::var("RB_TRACK_DIR").unwrap());
        println!("{}", write_for_server(&server, &track, "").unwrap());
        println!("{}", std::fs::read_to_string(server.join(FILE_NAME)).unwrap());
    }

    /// Met RB_TRACK_DIR: randen uit csv vergelijken met de breedtes in fast_lane.ai.
    #[test]
    #[ignore]
    fn csv_matches_fast_lane() {
        let dir = PathBuf::from(std::env::var("RB_TRACK_DIR").unwrap());
        let base = ai_lanes::read_spline(&dir.join("ai").join("fast_lane.ai")).unwrap();
        for name in ["side_l.csv", "side_r.csv"] {
            let e = read_csv(&dir.join("data").join(name));
            let mut ds: Vec<f32> = base
                .iter()
                .step_by(10)
                .map(|p| e.iter().map(|a| ((a[0] - p.pos[0]).powi(2) + (a[2] - p.pos[2]).powi(2)).sqrt()).fold(f32::MAX, f32::min))
                .collect();
            ds.sort_by(f32::total_cmp);
            let (minx, maxx) = e.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[0]), b.max(p[0])));
            let (minz, maxz) = e.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[2]), b.max(p[2])));
            let (sx0, sx1) = base.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.pos[0]), b.max(p.pos[0])));
            let (sz0, sz1) = base.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.pos[2]), b.max(p.pos[2])));
            println!(
                "{name}: {} punten, afstand mediaan {:.1} max {:.1}; rand x {minx:.0}..{maxx:.0} z {minz:.0}..{maxz:.0}; spline x {sx0:.0}..{sx1:.0} z {sz0:.0}..{sz1:.0}",
                e.len(), ds[ds.len() / 2], ds[ds.len() - 1]
            );
        }
        // Rondepositie (4e kolom) tegen onze omrekening van afstand naar 0..1.
        let (cum, total) = cumulative(&base);
        let text = std::fs::read_to_string(dir.join("data").join("side_l.csv")).unwrap();
        let mut diffs = Vec::new();
        for l in text.lines().step_by(50) {
            let f: Vec<f32> = l.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if f.len() < 4 {
                continue;
            }
            let i = (0..base.len())
                .min_by(|&a, &b| {
                    let d = |k: usize| (base[k].pos[0] - f[0]).powi(2) + (base[k].pos[2] + f[2]).powi(2);
                    d(a).total_cmp(&d(b))
                })
                .unwrap();
            let ours = cum[i] / total;
            let d = (ours - f[3]).rem_euclid(1.0);
            diffs.push(d.min(1.0 - d));
        }
        diffs.sort_by(f32::total_cmp);
        println!("rondepositie: mediaan verschil {:.4}, 90% {:.4}", diffs[diffs.len() / 2], diffs[diffs.len() * 9 / 10]);

        let mut csv = base.clone();
        if !fill_room_from_csv(&mut csv, &dir, "") {
            println!("csv past niet bij deze spline: niet gebruikt");
            return;
        }
        let (mut dl, mut dr, mut swapped, mut n) = (0.0, 0.0, 0.0, 0);
        for (a, b) in base.iter().zip(&csv) {
            if b.room_left == 0.0 {
                continue;
            }
            dl += (a.room_left - b.room_left).abs();
            dr += (a.room_right - b.room_right).abs();
            swapped += (a.room_left - b.room_right).abs() + (a.room_right - b.room_left).abs();
            n += 1;
        }
        let n = n as f32;
        println!("gem. verschil links {:.2} m, rechts {:.2} m, verwisseld {:.2} m", dl / n, dr / n, swapped / n / 2.0);
        assert!((dl + dr) / n < swapped / n, "kanten lijken verwisseld");
    }
}
