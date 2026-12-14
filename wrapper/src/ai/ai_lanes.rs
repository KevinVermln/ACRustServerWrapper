//! EXPERIMENTEEL: extra rijlijnen naast de AI-spline.
//!
//! AssettoServer 0.0.54 laadt alle `fast_lane*.ai` uit `<track>/ai/` (niet als er een `fast_lane.aip` ligt)
//! en koppelt punten die `LaneWidthMeters` (±2 m) naast elkaar liggen als buur-rijbanen.
//! Deze module maakt offset-kopieën `fast_lane_rbN.ai` (formaat versie -1: positie, radius, camber).
//! Ze komen in `<track>/ai/` én, bij een layout, in `<track>/<layout>/ai/` van de servermap.
//! Zo blijft de spiegeling van `provision::mirror_layout_ai` gelijk en verwijdert die ze niet.

use std::path::{Path, PathBuf};

const PREFIX: &str = "fast_lane_rb";

/// Index in het v7-extrablok voor de baanrand aan onze linker-/rechterkant.
/// Kunos' "sideRight" ligt aan onze linkerkant: bij Mettet, Imola en Brands Hatch ligt de
/// ideale lijn bij 8 van de 9 apexen dan aan de binnenkant (test `side_convention`).
const SIDE_LEFT_FIELD: usize = 6;
const SIDE_RIGHT_FIELD: usize = 5;

/// Minimale afstand van het midden van een extra rijlijn tot de baanrand (halve auto + marge).
pub const EDGE_MARGIN: f32 = 1.8;
/// Venster (in punten) waarover een versmalling vooruit/achteruit wordt aangekondigd.
const LIMIT_WINDOW: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct SplinePt {
    pub pos: [f32; 3],
    pub radius: f32,
    pub camber: f32,
    /// Ruimte tot de baanrand (m) aan de linker- en rechterkant, gezien in rijrichting
    /// (rechts = `offset_spline` met positieve offset). 0 = onbekend (v-1-bestanden).
    pub room_left: f32,
    pub room_right: f32,
    /// Normaal van het wegdek (v7-bestanden); [0,0,0] = onbekend.
    pub normal: [f32; 3],
}

fn rd_i32(b: &[u8], o: &mut usize) -> Result<i32, String> {
    let v = b.get(*o..*o + 4).ok_or(t!("lanes.err_too_short"))?;
    *o += 4;
    Ok(i32::from_le_bytes(v.try_into().unwrap()))
}

fn rd_f32(b: &[u8], o: &mut usize) -> Result<f32, String> {
    let v = b.get(*o..*o + 4).ok_or(t!("lanes.err_too_short"))?;
    *o += 4;
    Ok(f32::from_le_bytes(v.try_into().unwrap()))
}

/// Leest een Kunos fast_lane.ai (versie 7) of AssettoServer-formaat (versie -1).
pub fn read_spline(path: &Path) -> Result<Vec<SplinePt>, String> {
    let b = std::fs::read(path).map_err(|e| t!("lanes.err_read", path = path.display(), e = e))?;
    let mut o = 0;
    let version = rd_i32(&b, &mut o)?;
    match version {
        7 => {
            let count = rd_i32(&b, &mut o)? as usize;
            rd_i32(&b, &mut o)?; // lap time
            rd_i32(&b, &mut o)?; // sample count
            let mut pts = Vec::with_capacity(count);
            for _ in 0..count {
                let pos = [rd_f32(&b, &mut o)?, rd_f32(&b, &mut o)?, rd_f32(&b, &mut o)?];
                rd_f32(&b, &mut o)?; // length
                rd_i32(&b, &mut o)?; // id
                pts.push(SplinePt { pos, ..Default::default() });
            }
            let extra = rd_i32(&b, &mut o)? as usize;
            if extra != count {
                return Err(t!("lanes.err_extra_count").into());
            }
            for p in pts.iter_mut() {
                // speed, gas, brake, latG, radius, sideLeft, sideRight, camber, direction, normal(3), length, forward(3), tag, grade
                let mut f = [0f32; 18];
                for x in f.iter_mut() {
                    *x = rd_f32(&b, &mut o)?;
                }
                p.radius = f[4];
                p.camber = f[7] * f[8];
                // sideLeft/sideRight: afstand van de ideale lijn tot de baanranden.
                p.room_left = f[SIDE_LEFT_FIELD];
                p.room_right = f[SIDE_RIGHT_FIELD];
                p.normal = [f[9], f[10], f[11]];
            }
            Ok(pts)
        }
        -1 => {
            let count = rd_i32(&b, &mut o)? as usize;
            let mut pts = Vec::with_capacity(count);
            for _ in 0..count {
                let pos = [rd_f32(&b, &mut o)?, rd_f32(&b, &mut o)?, rd_f32(&b, &mut o)?];
                let radius = rd_f32(&b, &mut o)?;
                let camber = rd_f32(&b, &mut o)?;
                pts.push(SplinePt { pos, radius, camber, ..Default::default() });
            }
            Ok(pts)
        }
        v => Err(t!("lanes.err_version", v = v)),
    }
}

pub fn write_spline_vn1(path: &Path, pts: &[SplinePt]) -> Result<(), String> {
    let mut b = Vec::with_capacity(8 + pts.len() * 20);
    b.extend_from_slice(&(-1i32).to_le_bytes());
    b.extend_from_slice(&(pts.len() as i32).to_le_bytes());
    for p in pts {
        for v in [p.pos[0], p.pos[1], p.pos[2], p.radius, p.camber] {
            b.extend_from_slice(&v.to_le_bytes());
        }
    }
    // Eerst weghalen: het bestand kan een hardlink naar de AC-installatie zijn (die mag niet veranderen).
    let _ = std::fs::remove_file(path);
    std::fs::write(path, b).map_err(|e| t!("lanes.err_write", path = path.display(), e = e))
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Kopie van de spline, `offset` meter naar rechts (negatief = links), horizontaal loodrecht op de rijrichting.
#[cfg(test)]
fn offset_spline(pts: &[SplinePt], offset: f32) -> Vec<SplinePt> {
    offset_spline_var(pts, &vec![offset; pts.len()])
}

fn is_closed(pts: &[SplinePt]) -> bool {
    pts.len() > 2 && dist(pts[0].pos, pts[pts.len() - 1].pos) < 50.0
}

/// `true` als de spline baanbreedtes bevat (Kunos v7-bestand).
pub fn has_track_limits(pts: &[SplinePt]) -> bool {
    pts.iter().filter(|p| p.room_left > 0.5 || p.room_right > 0.5).count() > pts.len() / 2
}

/// Afgevlakte bovengrens: eerst het minimum over ±2`w` punten (zo wordt een versmalling ruim van
/// tevoren ingezet), dan twee keer het gemiddelde over ±`w`. Twee rondes geven een zachte S-overgang
/// in plaats van een rechte helling met een knik aan beide uiteinden.
/// Elk punt dat meetelt ligt binnen 2`w` van i, dus zijn minimum telt punt i mee:
/// het resultaat komt nooit boven de waarde op dat punt uit.
fn smooth_limit(raw: &[f32], w: usize, closed: bool) -> Vec<f32> {
    let n = raw.len();
    let idx = |i: isize| -> Option<usize> {
        if closed {
            Some(i.rem_euclid(n as isize) as usize)
        } else if i >= 0 && (i as usize) < n {
            Some(i as usize)
        } else {
            None
        }
    };
    let h = w as isize;
    let minf: Vec<f32> = (0..n as isize)
        .map(|i| (i - 2 * h..=i + 2 * h).filter_map(idx).map(|j| raw[j]).fold(f32::MAX, f32::min))
        .collect();
    let mean = |src: &[f32]| -> Vec<f32> {
        (0..n as isize)
            .map(|i| {
                let v: Vec<f32> = (i - h..=i + h).filter_map(idx).map(|j| src[j]).collect();
                v.iter().sum::<f32>() / v.len() as f32
            })
            .collect()
    };
    mean(&mean(&minf))
}

/// Offsets per punt voor elke rijlijn, binnen de baanranden.
/// Lijnen aan dezelfde kant schuiven gelijkmatig in als de baan smaller wordt; is er
/// geen ruimte meer (binnenkant van een bocht), dan valt de lijn samen met de ideale lijn.
pub fn limited_offsets(pts: &[SplinePt], offsets: &[f32]) -> Vec<Vec<f32>> {
    let n = pts.len();
    if !has_track_limits(pts) {
        return offsets.iter().map(|o| vec![*o; n]).collect();
    }
    let closed = is_closed(pts);
    let avail = |f: fn(&SplinePt) -> f32| -> Vec<f32> { pts.iter().map(|p| (f(p) - EDGE_MARGIN).max(0.0)).collect() };
    let right = avail(|p| p.room_right);
    let left = avail(|p| p.room_left);
    let n_right = offsets.iter().filter(|o| **o > 0.0).count().max(1) as f32;
    let n_left = offsets.iter().filter(|o| **o < 0.0).count().max(1) as f32;
    offsets
        .iter()
        .map(|&o| {
            let side_list: Vec<f32> = offsets.iter().copied().filter(|x| x.signum() == o.signum()).collect();
            // rang aan deze kant: 1 = dichtst bij de ideale lijn
            let rank = side_list.iter().filter(|x| x.abs() <= o.abs()).count() as f32;
            // Afvlakken ná het begrenzen: ook de knik waar de lijn de ruimte raakt verdwijnt.
            let clipped: Vec<f32> = (0..n)
                .map(|i| {
                    let (room, count) = if o > 0.0 { (right[i], n_right) } else { (left[i], n_left) };
                    o.abs().min(room * rank / count)
                })
                .collect();
            smooth_limit(&clipped, LIMIT_WINDOW, closed).into_iter().map(|x| o.signum() * x).collect()
        })
        .collect()
}

/// Horizontale "rechts"-richting per punt (XZ-vlak), zelfde conventie als de plugin-testclient.
fn side_dirs(pts: &[SplinePt]) -> Vec<(f32, f32)> {
    let n = pts.len();
    let closed = is_closed(pts);
    (0..n)
        .map(|i| {
            let prev = if i == 0 { if closed { n - 1 } else { 0 } } else { i - 1 };
            let next = if i == n - 1 { if closed { 0 } else { n - 1 } } else { i + 1 };
            let tx = pts[next].pos[0] - pts[prev].pos[0];
            let tz = pts[next].pos[2] - pts[prev].pos[2];
            let len = (tx * tx + tz * tz).sqrt().max(1e-4);
            (tz / len, -tx / len)
        })
        .collect()
}

/// Dwarshelling per punt: hoogteverschil per meter verschuiving langs de offset-richting van
/// `offset_spline_var`, uit de wegdeknormaal in fast_lane.ai. Zonder normaal (v-1-bestanden) 0.
/// Licht afgevlakt over ±2 punten; begrensd op ±60 %.
pub fn cross_slopes(pts: &[SplinePt]) -> Vec<f32> {
    let n = pts.len();
    if n < 3 {
        return vec![0.0; n];
    }
    let dirs = side_dirs(pts);
    let raw: Vec<f32> = (0..n)
        .map(|i| {
            let nm = pts[i].normal;
            if nm[1] < 0.3 {
                return 0.0; // onbekend of onzinnig
            }
            let (rx, rz) = dirs[i];
            (-(nm[0] * rx + nm[2] * rz) / nm[1]).clamp(-0.6, 0.6)
        })
        .collect();
    let closed = is_closed(pts);
    (0..n as isize)
        .map(|i| {
            let v: Vec<f32> = (i - 2..=i + 2)
                .filter_map(|j| {
                    if closed {
                        Some(raw[j.rem_euclid(n as isize) as usize])
                    } else if j >= 0 && (j as usize) < n {
                        Some(raw[j as usize])
                    } else {
                        None
                    }
                })
                .collect();
            v.iter().sum::<f32>() / v.len() as f32
        })
        .collect()
}

/// Kopie van de spline met per punt een eigen offset (zie `offset_spline`).
/// De hoogte volgt het wegdek opzij (dwarshelling uit de normaal), zodat de AI niet zweeft of in de grond zakt.
pub fn offset_spline_var(pts: &[SplinePt], offsets: &[f32]) -> Vec<SplinePt> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let dirs = side_dirs(pts);
    let slopes = cross_slopes(pts);
    (0..n)
        .map(|i| {
            let (rx, rz) = dirs[i];
            let p = pts[i];
            let offset = offsets[i];
            SplinePt { pos: [p.pos[0] + rx * offset, p.pos[1] + slopes[i] * offset, p.pos[2] + rz * offset], ..p }
        })
        .collect()
}

/// Gemiddelde afstand tussen splinepunten (voor spawn-afstand in punten).
pub fn average_spacing(pts: &[SplinePt]) -> Option<f32> {
    if pts.len() < 2 {
        return None;
    }
    let total: f32 = pts.windows(2).map(|w| dist(w[0].pos, w[1].pos)).sum();
    Some(total / (pts.len() - 1) as f32)
}

/// Mappen waarin de rijlijnen moeten staan.
fn target_dirs(track_dir: &Path, layout: &str) -> Vec<PathBuf> {
    let mut v = vec![track_dir.join("ai")];
    if !layout.is_empty() && track_dir.join(layout).join("ai").is_dir() {
        v.push(track_dir.join(layout).join("ai"));
    }
    v
}

pub fn base_spline(dir: &Path) -> PathBuf {
    dir.join("fast_lane.ai")
}

fn is_generated(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with(PREFIX) && n.ends_with(".ai")
}

/// Aantal gegenereerde rijlijnen in `<track>/ai/`.
pub fn existing_lanes(track_dir: &Path) -> usize {
    std::fs::read_dir(track_dir.join("ai"))
        .map(|rd| rd.flatten().filter(|e| is_generated(&e.file_name().to_string_lossy())).count())
        .unwrap_or(0)
}

pub fn remove(track_dir: &Path, layout: &str) -> usize {
    let mut n = 0;
    for dir in target_dirs(track_dir, layout) {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                if is_generated(&e.file_name().to_string_lossy()) && std::fs::remove_file(e.path()).is_ok() {
                    n += 1;
                }
            }
        }
    }
    n
}

/// Offsets: +1, -1, +2, -2, ... keer de tussenafstand.
pub fn lane_offsets(count: usize, spacing: f32) -> Vec<f32> {
    (0..count)
        .map(|i| {
            let k = (i / 2 + 1) as f32 * spacing;
            if i % 2 == 0 { k } else { -k }
        })
        .collect()
}

/// Maakt `count` rijlijnen op `spacing` meter. Vervangt eerder gegenereerde.
pub fn generate(track_dir: &Path, layout: &str, count: usize, spacing: f32) -> Result<String, String> {
    let dirs = target_dirs(track_dir, layout);
    let main = &dirs[0];
    if main.join("fast_lane.aip").is_file() {
        return Err(t!("lanes.err_aip", path = main.display()));
    }
    let base_path = base_spline(main);
    if !base_path.is_file() {
        return Err(t!("lanes.err_no_base", path = main.display()));
    }
    let mut base = read_spline(&base_path)?;
    remove(track_dir, layout);
    if count == 0 {
        return Ok(t!("lanes.removed").into());
    }
    let mut offsets = lane_offsets(count, spacing);
    // Geen breedtes in fast_lane.ai? Dan de randen uit data/side_l.csv en side_r.csv.
    let from_csv = !has_track_limits(&base) && crate::content::track_hints::fill_room_from_csv(&mut base, track_dir, layout);
    let limits = has_track_limits(&base);
    if limits {
        // De kant met gemiddeld meer ruimte krijgt de extra (oneven) lijn.
        let avg = |f: fn(&SplinePt) -> f32| base.iter().map(f).sum::<f32>() / base.len() as f32;
        if avg(|p| p.room_left) > avg(|p| p.room_right) {
            offsets.iter_mut().for_each(|o| *o = -*o);
        }
    }
    let per_point = limited_offsets(&base, &offsets);
    for dir in &dirs {
        for (i, offs) in per_point.iter().enumerate() {
            write_spline_vn1(&dir.join(format!("{PREFIX}{}.ai", i + 1)), &offset_spline_var(&base, offs))?;
        }
    }
    let limit_note = if limits {
        let squeezed: Vec<String> = offsets
            .iter()
            .zip(&per_point)
            .map(|(o, offs)| {
                let pct = offs.iter().filter(|x| x.abs() < o.abs() - 0.05).count() * 100 / offs.len().max(1);
                format!("{o:+.1} m: {pct}%")
            })
            .collect();
        let csv = if from_csv { format!(" {}", t!("lanes.note_csv")) } else { String::new() };
        format!(" {}", t!("lanes.note_limited", csv = csv, margin = EDGE_MARGIN, list = squeezed.join(", ")))
    } else {
        format!(" {}", t!("lanes.note_unlimited"))
    };
    let offsets_text = offsets.iter().map(|o| format!("{o:+.1} m")).collect::<Vec<_>>().join(", ");
    Ok(t!("lanes.done", count = count, offsets = offsets_text, points = base.len(), note = limit_note))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circle(n: usize, r: f32) -> Vec<SplinePt> {
        (0..n)
            .map(|i| {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                SplinePt { pos: [r * a.cos(), 0.0, r * a.sin()], radius: r, ..Default::default() }
            })
            .collect()
    }

    #[test]
    fn offset_keeps_distance() {
        let c = circle(400, 100.0);
        let o = offset_spline(&c, 3.0);
        for (a, b) in c.iter().zip(&o) {
            assert!((dist(a.pos, b.pos) - 3.0).abs() < 0.01);
        }
        let ra = (o[0].pos[0].powi(2) + o[0].pos[2].powi(2)).sqrt();
        assert!((ra - 97.0).abs() < 0.05 || (ra - 103.0).abs() < 0.05, "{ra}");
    }

    #[test]
    fn write_and_read_vn1() {
        let tmp = std::env::temp_dir().join(format!("acwrap_lane_{}.ai", std::process::id()));
        let c = circle(50, 40.0);
        write_spline_vn1(&tmp, &c).unwrap();
        assert_eq!(read_spline(&tmp).unwrap(), c);
        let _ = std::fs::remove_file(&tmp);
        assert!((average_spacing(&c).unwrap() - 2.0 * 40.0 * (std::f32::consts::PI / 50.0).sin()).abs() < 0.01);
    }

    /// Controle van gegenereerde lijnen in een servermap: hoogte t.o.v. het wegdek, afstand tot de rand,
    /// onderlinge afstand en knikken. `$env:RB_AI_DIR="...\ai"; cargo test lanes_diag -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn lanes_diag() {
        let dir = std::path::PathBuf::from(std::env::var("RB_AI_DIR").expect("RB_AI_DIR"));
        let base = read_spline(&dir.join("fast_lane.ai")).unwrap();
        let n = base.len();
        let dirs = side_dirs(&base);
        let slopes = cross_slopes(&base);
        let mut offs_all: Vec<Vec<f32>> = Vec::new();
        for k in 1..=9 {
            let p = dir.join(format!("{PREFIX}{k}.ai"));
            let Ok(lane) = read_spline(&p) else { break };
            assert_eq!(lane.len(), n, "{k}: ander aantal punten");
            let mut off = Vec::with_capacity(n);
            let (mut hz_err, mut edge_viol, mut kinks, mut along_err) = (Vec::new(), 0, 0, 0f32);
            for i in 0..n {
                let (rx, rz) = dirs[i];
                let d = [lane[i].pos[0] - base[i].pos[0], lane[i].pos[1] - base[i].pos[1], lane[i].pos[2] - base[i].pos[2]];
                let o = d[0] * rx + d[2] * rz;
                along_err = along_err.max((d[0] * -rz + d[2] * rx).abs()); // moet 0 zijn: alleen zijwaarts
                off.push(o);
                hz_err.push((d[1] - slopes[i] * o).abs());
                let room = if o > 0.0 { base[i].room_right } else { base[i].room_left };
                if room > 0.0 && o.abs() > room - 1.0 { edge_viol += 1; }
                if i > 0 && (o - off[i - 1]).abs() > 0.3 { kinks += 1; }
            }
            let mut h = hz_err.clone();
            h.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let mut a: Vec<f32> = off.iter().map(|x| x.abs()).collect();
            a.sort_by(|x, y| x.partial_cmp(y).unwrap());
            let ymax = (0..n).map(|i| (lane[i].pos[1] - base[i].pos[1]).abs()).fold(0f32, f32::max);
            println!(
                "rb{k}: offset mediaan {:+.2} m (|min| {:.2}, |max| {:.2}), hoogteverschil met basis max {:.2} m, afwijking van wegdek max {:.3} m, \
                 < 1 m van rand {} pt, knikken (>0,3 m per punt) {}, zijdrift {:.3} m",
                off[n / 2], a[0], a[n - 1], ymax, h[n - 1], edge_viol, kinks, along_err
            );
            offs_all.push(off);
        }
        // onderlinge afstand en samenvallen met de ideale lijn
        for (x, ox) in offs_all.iter().enumerate() {
            let on_base = ox.iter().filter(|o| o.abs() < 1.0).count();
            print!("rb{}: {:.0}% op < 1 m van de ideale lijn", x + 1, 100.0 * on_base as f32 / n as f32);
            for (y, oy) in offs_all.iter().enumerate().skip(x + 1) {
                let close = ox.iter().zip(oy).filter(|(a, b)| (*a - *b).abs() < 2.4).count();
                print!(", met rb{}: {:.0}% < 2,4 m", y + 1, 100.0 * close as f32 / n as f32);
            }
            println!();
        }
        println!("baanbreedte mediaan {:.1} m", {
            let mut w: Vec<f32> = base.iter().map(|p| p.room_left + p.room_right).collect();
            w.sort_by(|a, b| a.partial_cmp(b).unwrap());
            w[n / 2]
        });
    }

    /// Een rechte over een hellend vlak y = 0.1·x: een lijn 3 m opzij moet 0,3 m hoger of lager liggen.
    #[test]
    fn offset_follows_cross_slope() {
        let k = 0.1f32;
        let len = (k * k + 1.0).sqrt();
        let pts: Vec<SplinePt> = (0..50)
            .map(|i| SplinePt { pos: [0.0, 0.0, i as f32 * 2.0], normal: [-k / len, 1.0 / len, 0.0], ..Default::default() })
            .collect();
        let s = cross_slopes(&pts);
        assert!((s[25] - 0.1).abs() < 1e-4, "{}", s[25]);
        let o = offset_spline(&pts, 3.0);
        // offset +3 m gaat naar +x (zie side_dirs), het vlak stijgt daar 0,1 per meter
        assert!((o[25].pos[0] - 3.0).abs() < 1e-4);
        assert!((o[25].pos[1] - 0.3).abs() < 1e-4, "{}", o[25].pos[1]);
        // zonder normaal (v-1) blijft de hoogte gelijk
        let flat: Vec<SplinePt> = pts.iter().map(|p| SplinePt { normal: [0.0; 3], ..*p }).collect();
        assert_eq!(offset_spline(&flat, 3.0)[25].pos[1], 0.0);
    }

    /// Diagnose: is de normaal in fast_lane.ai bruikbaar voor de hoogte naast de lijn?
    /// Vergelijkt met de randhoogte uit side_l/side_r.csv waar die bestaan.
    /// `cargo test normals_diag -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn normals_diag() {
        let root = std::path::PathBuf::from(crate::content::ac_content::default_ac_folder()).join("content").join("tracks");
        for (t, l) in [("monza", ""), ("spa", ""), ("imola", ""), ("ks_nordschleife", "nordschleife"), ("aa_assen_2001", "")] {
            let td = root.join(t);
            let dir = if l.is_empty() { td.join("ai") } else { td.join(l).join("ai") };
            let Ok(pts) = read_spline(&dir.join("fast_lane.ai")) else { println!("{t}: geen spline"); continue };
            let n = pts.len();
            let lens: Vec<f32> = pts.iter().map(|p| (p.normal[0].powi(2) + p.normal[1].powi(2) + p.normal[2].powi(2)).sqrt()).collect();
            let mut slopes: Vec<f32> = (0..n)
                .map(|i| {
                    let a = pts[i.saturating_sub(1)].pos;
                    let b = pts[(i + 1).min(n - 1)].pos;
                    let (tx, tz) = (b[0] - a[0], b[2] - a[2]);
                    let len = (tx * tx + tz * tz).sqrt().max(1e-4);
                    let (rx, rz) = (tz / len, -tx / len);
                    let nm = pts[i].normal;
                    if nm[1].abs() < 0.3 { return f32::NAN; }
                    -(nm[0] * rx + nm[2] * rz) / nm[1]
                })
                .collect();
            slopes.retain(|s| s.is_finite());
            let mut abs: Vec<f32> = slopes.iter().map(|s| s.abs()).collect();
            abs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let pct = |q: f32| abs.get(((abs.len() as f32 - 1.0) * q) as usize).copied().unwrap_or(f32::NAN);
            println!(
                "{t}: {n} punten, |normaal| {:.3}..{:.3}, ny gem {:.3}, dwarshelling mediaan {:.3}, p95 {:.3}, max {:.3}",
                lens.iter().cloned().fold(f32::MAX, f32::min),
                lens.iter().cloned().fold(0.0, f32::max),
                pts.iter().map(|p| p.normal[1]).sum::<f32>() / n as f32,
                pct(0.5), pct(0.95), pct(1.0)
            );
            // Vergelijk met de csv-randen: voorspelde hoogte aan de rand vs gemeten.
            let edge: Vec<[f32; 3]> = ["side_l.csv", "side_r.csv"]
                .iter()
                .filter_map(|f| crate::content::track_hints::first_file(&td, l, f))
                .flat_map(|p| crate::content::track_hints::read_csv(&p))
                .collect();
            if edge.len() > 100 {
                let mut grid: std::collections::HashMap<(i32, i32), Vec<usize>> = Default::default();
                for (k, e) in edge.iter().enumerate() {
                    grid.entry(((e[0] / 10.0).floor() as i32, (e[2] / 10.0).floor() as i32)).or_default().push(k);
                }
                let (mut ef, mut en) = (Vec::new(), Vec::new());
                for i in (1..n - 1).step_by(10) {
                    let p = pts[i].pos;
                    let (a, b) = (pts[i - 1].pos, pts[i + 1].pos);
                    let (tx, tz) = (b[0] - a[0], b[2] - a[2]);
                    let len = (tx * tx + tz * tz).sqrt().max(1e-4);
                    let (rx, rz) = (tz / len, -tx / len);
                    let nm = pts[i].normal;
                    if nm[1].abs() < 0.3 { continue; }
                    let slope = -(nm[0] * rx + nm[2] * rz) / nm[1];
                    let (cx, cz) = ((p[0] / 10.0).floor() as i32, (p[2] / 10.0).floor() as i32);
                    for sgn in [1.0f32, -1.0] {
                        let mut best: Option<(f32, [f32; 3])> = None;
                        for dx in -2..=2 { for dz in -2..=2 {
                            for &k in grid.get(&(cx + dx, cz + dz)).map(|v| v.as_slice()).unwrap_or(&[]) {
                                let e = edge[k];
                                let (ex, ez) = (e[0] - p[0], e[2] - p[2]);
                                let side = (ex * rx + ez * rz) * sgn;
                                let d = (ex * ex + ez * ez).sqrt();
                                if side > 0.9 * d && d < 20.0 && best.map(|b| d < b.0).unwrap_or(true) && (e[1] - p[1]).abs() < 5.0 {
                                    best = Some((d, e));
                                }
                            }
                        }}
                        if let Some((d, e)) = best {
                            if d > 2.0 {
                                ef.push((e[1] - p[1]).abs());
                                en.push((e[1] - (p[1] + slope * d * sgn)).abs());
                            }
                        }
                    }
                }
                let st = |v: &mut Vec<f32>| { v.sort_by(|a, b| a.partial_cmp(b).unwrap()); if v.is_empty() { (0.0, 0.0) } else { (v[v.len() / 2], v[v.len() * 95 / 100]) } };
                println!("   randhoogte ({} metingen): fout zonder correctie mediaan/p95 {:?}, met normaal {:?}", ef.len(), st(&mut ef), st(&mut en));
            } else {
                println!("   geen side_l/side_r.csv");
            }
        }
    }

    /// Handmatig: `$env:RB_TRACK_DIR="...\content\tracks\x"; $env:RB_LANES="2"; cargo test generate_from_env -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn generate_from_env() {
        let dir = std::env::var("RB_TRACK_DIR").expect("RB_TRACK_DIR");
        let n: usize = std::env::var("RB_LANES").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
        let spacing: f32 = std::env::var("RB_SPACING").ok().and_then(|v| v.parse().ok()).unwrap_or(3.0);
        println!("{}", generate(Path::new(&dir), "", n, spacing).unwrap());
    }

    /// Bepaalt welk side-veld bij onze "rechts" hoort: in bochten ligt de ideale lijn
    /// dicht bij de binnenkant, dus de ruimte aan de binnenkant moet klein zijn.
    /// `$env:RB_SPLINES="pad1;pad2"; cargo test side_convention -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn side_convention() {
        for p in std::env::var("RB_SPLINES").unwrap().split(';') {
            let pts = read_spline(Path::new(p)).unwrap();
            let n = pts.len();
            let (mut agree, mut disagree) = (0, 0);
            let (mut wl, mut wr) = (0.0, 0.0);
            for i in 5..n - 5 {
                let (a, b, c) = (pts[i - 5].pos, pts[i].pos, pts[i + 5].pos);
                let (tx, tz) = (c[0] - a[0], c[2] - a[2]);
                let len = (tx * tx + tz * tz).sqrt().max(1e-4);
                let (rx, rz) = (tz / len, -tx / len);
                // kromming: afwijking van het midden t.o.v. de koorde
                let (mx, mz) = ((a[0] + c[0]) / 2.0 - b[0], (a[2] + c[2]) / 2.0 - b[2]);
                let bend = mx * rx + mz * rz; // > 0: middelpunt van de bocht ligt rechts
                wl += pts[i].room_left;
                wr += pts[i].room_right;
                if bend.abs() < 0.3 {
                    continue;
                }
                let (inside, outside) = if bend > 0.0 {
                    (pts[i].room_right, pts[i].room_left)
                } else {
                    (pts[i].room_left, pts[i].room_right)
                };
                if inside < outside { agree += 1 } else { disagree += 1 }
            }
            // Apex-test: lokale maxima van de kromming (venster 10 punten), daar ligt de lijn binnen.
            let k = 10;
            let bend_at = |i: usize| -> f32 {
                let (a, b, c) = (pts[i - k].pos, pts[i].pos, pts[i + k].pos);
                let (tx, tz) = (c[0] - a[0], c[2] - a[2]);
                let len = (tx * tx + tz * tz).sqrt().max(1e-4);
                let (rx, rz) = (tz / len, -tx / len);
                ((a[0] + c[0]) / 2.0 - b[0]) * rx + ((a[2] + c[2]) / 2.0 - b[2]) * rz
            };
            let bends: Vec<f32> = (0..n).map(|i| if i >= k && i + k < n { bend_at(i) } else { 0.0 }).collect();
            let (mut apex_ok, mut apex_swap) = (0, 0);
            for i in 15..n.saturating_sub(15) {
                let m = bends[i].abs();
                if m < 1.0 || (i - 15..=i + 15).any(|j| bends[j].abs() > m) {
                    continue;
                }
                let (inside, outside) = if bends[i] > 0.0 {
                    (pts[i].room_right, pts[i].room_left)
                } else {
                    (pts[i].room_left, pts[i].room_right)
                };
                if inside < outside { apex_ok += 1 } else { apex_swap += 1 }
            }
            println!("  apexen: kloppend {apex_ok}, omgekeerd {apex_swap}");
            // Middenlijn bij huidige en omgekeerde toewijzing; de echte is de rustigste.
            let rough = |sign: f32| -> f32 {
                let centre: Vec<[f32; 3]> = (0..n)
                    .map(|i| {
                        let (a, c) = (pts[i.saturating_sub(1)].pos, pts[(i + 1).min(n - 1)].pos);
                        let (tx, tz) = (c[0] - a[0], c[2] - a[2]);
                        let len = (tx * tx + tz * tz).sqrt().max(1e-4);
                        let (rx, rz) = (tz / len, -tx / len);
                        let d = sign * (pts[i].room_right - pts[i].room_left) / 2.0;
                        [pts[i].pos[0] + rx * d, 0.0, pts[i].pos[2] + rz * d]
                    })
                    .collect();
                (5..n - 5)
                    .map(|i| {
                        let (a, b, c) = (centre[i - 5], centre[i], centre[i + 5]);
                        (((a[0] + c[0]) / 2.0 - b[0]).powi(2) + ((a[2] + c[2]) / 2.0 - b[2]).powi(2)).sqrt()
                    })
                    .sum::<f32>()
            };
            println!(
                "{p}\n  {n} punten, gem. links {:.1} m rechts {:.1} m; bochtpunten kloppend {agree}, omgekeerd {disagree}; onrust middenlijn huidig {:.0} vs omgekeerd {:.0}",
                wl / n as f32,
                wr / n as f32,
                rough(1.0),
                rough(-1.0)
            );
        }
    }

    #[test]
    fn lanes_stay_inside_track_limits() {
        // Rechte lijn van 400 punten; rond punt 200 is links bijna geen ruimte (binnenkant bocht).
        let pts: Vec<SplinePt> = (0..400)
            .map(|i| {
                let narrow = (180..220).contains(&i);
                SplinePt {
                    pos: [i as f32 * 2.0, 0.0, 0.0],
                    room_left: if narrow { 2.0 } else { 9.0 },
                    room_right: 7.0,
                    ..Default::default()
                }
            })
            .collect();
        let offsets = lane_offsets(3, 3.0); // +3, -3, +6
        let per = limited_offsets(&pts, &offsets);
        for (o, offs) in offsets.iter().zip(&per) {
            for (i, x) in offs.iter().enumerate() {
                let room = if *o > 0.0 { pts[i].room_right } else { pts[i].room_left };
                assert!(x.abs() <= room - EDGE_MARGIN + 1e-3 || x.abs() < 1e-3, "lijn {o} punt {i}: {x}");
                assert!(x.signum() == o.signum() || x.abs() < 1e-3);
            }
        }
        // +6 past niet (7 - 1.8 = 5.2) en wordt 5.2; +3 blijft op 2.6 (helft van de ruimte).
        assert!((per[2][50] - 5.2).abs() < 0.01, "{}", per[2][50]);
        assert!((per[0][50] - 2.6).abs() < 0.01, "{}", per[0][50]);
        // Links: normaal -3, rond de apex samen met de ideale lijn (2.0 - 1.8 = 0.2 m).
        assert!((per[1][50] + 3.0).abs() < 0.01);
        assert!(per[1][200].abs() <= 0.2 + 1e-3);
        // Al vóór het smalle stuk ingezet (aankondiging), dus geen sprong.
        assert!(per[1][170].abs() < 3.0);
        for w in per[1].windows(2) {
            assert!((w[0] - w[1]).abs() < 0.5, "sprong {} -> {}", w[0], w[1]);
        }
        // Geen knik bij in- en uitschuiven: de helling verandert per punt maar een beetje
        // (een rechte helling met knikken gaf hier 0,11 m; op de baan voelde dat hoekig).
        for w in per[1].windows(3) {
            let bend = (w[0] - 2.0 * w[1] + w[2]).abs();
            assert!(bend < 0.03, "knik {bend} in {w:?}");
        }
    }

    /// Tekent baanranden (grijs), ideale lijn (wit) en extra lijnen (kleur) naar een PNG.
    /// `$env:RB_TRACK_DIR=...; $env:RB_PNG=...; cargo test plot_lanes -- --ignored`
    #[test]
    #[ignore]
    fn plot_lanes() {
        let dir = PathBuf::from(std::env::var("RB_TRACK_DIR").unwrap()).join("ai");
        let base = read_spline(&dir.join("fast_lane.ai")).unwrap();
        let mut lanes = Vec::new();
        for i in 1..=6 {
            if let Ok(l) = read_spline(&dir.join(format!("{PREFIX}{i}.ai"))) {
                lanes.push(l);
            }
        }
        let edge = |sign: f32| -> Vec<SplinePt> {
            let offs: Vec<f32> = base.iter().map(|p| if sign > 0.0 { p.room_right } else { -p.room_left }).collect();
            offset_spline_var(&base, &offs)
        };
        let (er, el) = (edge(1.0), edge(-1.0));
        let all: Vec<[f32; 3]> = base.iter().chain(&er).chain(&el).map(|p| p.pos).collect();
        let (minx, maxx) = all.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
        let (minz, maxz) = all.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[2]), a.1.max(p[2])));
        let size = 3000u32;
        let scale = (size as f32 - 20.0) / (maxx - minx).max(maxz - minz);
        let mut img = image::RgbImage::new(size, size);
        let mut draw = |pts: &[SplinePt], c: [u8; 3]| {
            for w in pts.windows(2) {
                for s in 0..=8 {
                    let t = s as f32 / 8.0;
                    let x = ((w[0].pos[0] * (1.0 - t) + w[1].pos[0] * t - minx) * scale + 10.0) as u32;
                    let z = ((w[0].pos[2] * (1.0 - t) + w[1].pos[2] * t - minz) * scale + 10.0) as u32;
                    if x < size && z < size {
                        img.put_pixel(x, z, image::Rgb(c));
                    }
                }
            }
        };
        draw(&er, [120, 120, 120]);
        draw(&el, [120, 120, 120]);
        for (i, l) in lanes.iter().enumerate() {
            draw(l, [[255, 80, 80], [80, 160, 255], [80, 220, 120]][i % 3]);
        }
        draw(&base, [255, 255, 255]);
        img.save(std::env::var("RB_PNG").unwrap()).unwrap();
    }

    #[test]
    fn offsets_alternate() {
        assert_eq!(lane_offsets(3, 3.0), vec![3.0, -3.0, 6.0]);
    }

    #[test]
    fn reads_mettet_v7_if_present() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../Mettet server AI/content/tracks/circuit_jules_tacheny_mettet/ai/fast_lane.ai");
        if !p.is_file() {
            return;
        }
        let pts = read_spline(&p).unwrap();
        assert!(pts.len() > 500);
        let s = average_spacing(&pts).unwrap();
        assert!(s > 0.5 && s < 10.0, "{s}");
    }
}

#[cfg(test)]
mod timing {
    /// Hoe lang 2 rijlijnen maken duurt op een lange baan: `cargo test --release lanes_timing -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn lanes_timing_nordschleife() {
        let src = std::path::Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\assettocorsa\content\tracks\ks_nordschleife\endurance");
        let t = crate::test_util::TempDir::new("lanes_timing");
        let track = t.join("ks_nordschleife");
        for sub in ["ai", "data"] {
            let from = src.join(sub);
            let Ok(rd) = std::fs::read_dir(&from) else { continue };
            let to = if sub == "ai" { track.join("ai") } else { track.join("endurance").join(sub) };
            std::fs::create_dir_all(&to).unwrap();
            for e in rd.flatten() {
                if e.path().is_file() {
                    std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
                }
            }
        }
        let start = std::time::Instant::now();
        let r = super::generate(&track, "endurance", 2, 3.0);
        println!("generate: {:?} in {:.2} s", r.map(|m| m.chars().take(80).collect::<String>()), start.elapsed().as_secs_f32());
    }
}
