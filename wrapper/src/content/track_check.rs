//! Statische controle van een baan voor AI en extra rijlijnen, zonder server:
//! spline leesbaar, baanbreedte (spline of side_l/side_r.csv), ai_hints.ini, bochten,
//! straal tegen geometrie, gesloten/punt-naar-punt en hoe de extra rijlijnen binnen de baan passen.
//! Gebruikt door de knop "Baan controleren" en door de testset (`testset_static`).

use crate::ai::ai_lanes::{self, SplinePt};
use crate::content::track_hints;
use std::path::{Path, PathBuf};

/// Standaard voor de controle: 3 extra lijnen op 3 m, zoals de wrapper meestal gebruikt.
pub const CHECK_LANES: usize = 3;
pub const CHECK_SPACING: f32 = 3.0;
/// Minimale zijafstand tussen twee AI-middens (zelfde als de plugin, AiSideGapMeters).
const SIDE_GAP: f32 = 2.4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widths {
    Spline,
    Csv,
    None,
}

#[derive(Clone, Debug)]
pub struct SplineInfo {
    pub version: i32,
    pub points: usize,
    pub length_m: f32,
    pub spacing_m: f32,
    pub closed: bool,
    pub widths: Widths,
    pub median_width_m: f32,
    pub min_width_m: f32,
    /// Aantal bochten (aaneengesloten stukken met straal < 90 m) en waarvan krap (< 30 m).
    pub corners: usize,
    pub tight_corners: usize,
    /// Langste recht stuk (straal > 300 m) in meters.
    pub longest_straight_m: f32,
    /// % punten waar de straal uit het bestand sterk afwijkt van de vorm van de lijn.
    pub radius_mismatch_pct: f32,
    /// Per extra lijn: offset en % van de ronde ingeschoven.
    pub lanes: Vec<(f32, f32)>,
    /// % van de ronde waar twee buurlijnen dichter dan SIDE_GAP bij elkaar liggen.
    pub lanes_too_close_pct: f32,
    /// Aanbevolen voor deze baan: aantal extra lijnen, tussenafstand, wat er dan nog te dicht ligt,
    /// en wisselduur per snelheidsband (tot 100, 100-200, 200-300, boven 300 km/h).
    pub rec_lanes: usize,
    pub rec_spacing_m: f32,
    pub rec_close_pct: f32,
    pub rec_lane_change_s: [f32; 4],
}

/// Ruimte per extra lijn: zijafstand van de plugin plus wat marge.
const LANE_ROOM: f32 = 2.6;

/// Aantal extra lijnen dat in de mediane breedte past (randmarge aan beide kanten), max 3,
/// en de tussenafstand waarmee ze de breedte gelijk verdelen (2,4..3 m).
fn recommend_lanes(median_width: f32, widths: Widths) -> (usize, f32) {
    if widths == Widths::None || median_width <= 0.0 {
        return (1, CHECK_SPACING);
    }
    let usable = (median_width - 2.0 * ai_lanes::EDGE_MARGIN).max(0.0);
    let count = ((usable / LANE_ROOM).floor() as usize).min(3);
    let spacing = if count == 0 { CHECK_SPACING } else { (usable / count as f32).clamp(SIDE_GAP, CHECK_SPACING) };
    (count, spacing)
}

/// Wisselduur per snelheidsband: de standaard van AssettoCorsaRealisticTrackday, maar een wissel moet
/// klaar zijn binnen ~35% van het langste rechte stuk (anders is hij pas na de bocht klaar). Min 3 s.
fn recommend_lane_change(longest_straight_m: f32) -> [f32; 4] {
    let d = crate::ai::rubberband::LANE_CHANGE_DEFAULT;
    let fit = |band: usize, kph: f32| -> f32 {
        let t = 0.35 * longest_straight_m / (kph / 3.6);
        (t.max(3.0).min(d[band]) * 10.0).round() / 10.0
    };
    [d[0], fit(1, 150.0), fit(2, 250.0), fit(3, 320.0)]
}

/// Offsets per lijn zoals `ai_lanes::generate` ze maakt, % ingeschoven per lijn en % van de ronde
/// waar buurlijnen (incl. de ideale lijn) dichter dan SIDE_GAP liggen.
fn lane_fit(pts: &[SplinePt], widths: Widths, count: usize, spacing: f32) -> (Vec<(f32, f32)>, f32, Vec<Vec<f32>>) {
    let n = pts.len();
    let mut offsets = ai_lanes::lane_offsets(count, spacing);
    if widths != Widths::None {
        let avg = |f: fn(&SplinePt) -> f32| pts.iter().map(f).sum::<f32>() / n as f32;
        if avg(|p| p.room_left) > avg(|p| p.room_right) {
            offsets.iter_mut().for_each(|o| *o = -*o);
        }
    }
    let per_point = ai_lanes::limited_offsets(pts, &offsets);
    let lanes = offsets
        .iter()
        .zip(&per_point)
        .map(|(o, offs)| (*o, offs.iter().filter(|x| x.abs() < o.abs() - 0.05).count() as f32 * 100.0 / n as f32))
        .collect();
    let mut close = 0;
    for i in 0..n {
        let mut at: Vec<f32> = per_point.iter().map(|l| l[i]).chain(std::iter::once(0.0)).collect();
        at.sort_by(f32::total_cmp);
        if at.windows(2).any(|p| p[1] - p[0] < SIDE_GAP) {
            close += 1;
        }
    }
    (lanes, close as f32 * 100.0 / n as f32, per_point)
}

#[derive(Clone, Debug)]
pub struct TrackReport {
    pub track: String,
    pub layout: String,
    pub spline_dir: PathBuf,
    pub spline: Result<SplineInfo, String>,
    pub has_aip: bool,
    pub hints: Option<String>,
    pub problems: Vec<String>,
    pub notes: Vec<String>,
    /// Plot met de lijnen (als de spline leesbaar was en een uitvoermap gegeven is).
    pub plot: Option<PathBuf>,
}

impl TrackReport {
    pub fn name(&self) -> String {
        if self.layout.is_empty() { self.track.clone() } else { format!("{} ({})", self.track, self.layout) }
    }

    /// Eén regel samenvatting.
    pub fn verdict(&self) -> &'static str {
        if self.spline.is_err() {
            "geen AI"
        } else if !self.problems.is_empty() {
            "let op"
        } else {
            "ok"
        }
    }
}

/// Zelfde zoekvolgorde als AssettoServer en `ac_content::spline_status`.
pub fn spline_dir(track_dir: &Path, layout: &str) -> PathBuf {
    if !layout.is_empty() && track_dir.join(layout).join("ai").is_dir() {
        track_dir.join(layout).join("ai")
    } else {
        track_dir.join("ai")
    }
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn spline_version(path: &Path) -> Option<i32> {
    let b = std::fs::read(path).ok()?;
    Some(i32::from_le_bytes(b.get(0..4)?.try_into().ok()?))
}

/// Straal uit drie punten ±12 m uit elkaar (horizontaal).
fn geo_radius(pts: &[SplinePt], i: usize, k: usize, closed: bool) -> Option<f32> {
    let n = pts.len();
    let (a, c) = if closed {
        ((i + n - k % n) % n, (i + k) % n)
    } else {
        if i < k || i + k >= n {
            return None;
        }
        (i - k, i + k)
    };
    let (a, b, c) = (pts[a].pos, pts[i].pos, pts[c].pos);
    let h = |p: [f32; 3], q: [f32; 3]| ((p[0] - q[0]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
    let cross = ((b[0] - a[0]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[0] - a[0])).abs();
    Some(if cross < 1e-4 { 1e6 } else { h(a, b) * h(b, c) * h(c, a) / (2.0 * cross) })
}

pub fn check(track_dir: &Path, track: &str, layout: &str, plot_dir: Option<&Path>) -> TrackReport {
    let dir = spline_dir(track_dir, layout);
    let mut r = TrackReport {
        track: track.to_string(),
        layout: layout.to_string(),
        spline_dir: dir.clone(),
        spline: Err(String::new()),
        has_aip: dir.join("fast_lane.aip").is_file(),
        hints: track_hints::read_hints(track_dir, layout).map(|h| track_hints::summary(&h)),
        problems: Vec::new(),
        notes: Vec::new(),
        plot: None,
    };
    if r.has_aip {
        r.problems.push(t!("track.check.aip_present").into());
    }
    let path = dir.join("fast_lane.ai");
    if !path.is_file() {
        r.spline = Err(if r.has_aip { t!("track.check.only_aip").into() } else { t!("track.check.no_ai").into() });
        return r;
    }
    let version = spline_version(&path).unwrap_or(0);
    let mut pts = match ai_lanes::read_spline(&path) {
        Ok(p) if p.len() >= 10 => p,
        Ok(p) => {
            r.spline = Err(t!("track.check.too_short", n = p.len()));
            return r;
        }
        Err(e) => {
            r.spline = Err(e);
            return r;
        }
    };
    let n = pts.len();
    let closed = dist(pts[0].pos, pts[n - 1].pos) < 50.0;
    let length: f32 = pts.windows(2).map(|w| dist(w[0].pos, w[1].pos)).sum::<f32>()
        + if closed { dist(pts[n - 1].pos, pts[0].pos) } else { 0.0 };
    let spacing = length / n as f32;

    let widths = if ai_lanes::has_track_limits(&pts) {
        Widths::Spline
    } else if track_hints::fill_room_from_csv(&mut pts, track_dir, layout) {
        Widths::Csv
    } else {
        Widths::None
    };
    let mut w: Vec<f32> = pts.iter().map(|p| p.room_left + p.room_right).filter(|w| *w > 0.5).collect();
    w.sort_by(f32::total_cmp);
    let (median_width, min_width) = if w.is_empty() { (0.0, 0.0) } else { (w[w.len() / 2], w[w.len() / 50]) };

    // bochten en rechte stukken
    let corner = 90.0;
    let (mut corners, mut tight, mut in_corner, mut min_r) = (0, 0, false, f32::MAX);
    let (mut straight, mut longest) = (0.0f32, 0.0f32);
    for i in 0..n {
        let rad = pts[i].radius;
        if rad < corner && rad > 0.0 {
            if !in_corner {
                corners += 1;
                in_corner = true;
                min_r = f32::MAX;
            }
            min_r = min_r.min(rad);
        } else if in_corner && rad > corner * 1.5 {
            in_corner = false;
            if min_r < 30.0 {
                tight += 1;
            }
        }
        let seg = if i + 1 < n { dist(pts[i].pos, pts[i + 1].pos) } else { 0.0 };
        if rad > 300.0 {
            straight += seg;
            longest = longest.max(straight);
        } else {
            straight = 0.0;
        }
    }

    // straal uit het bestand tegen de vorm van de lijn
    let k = ((12.0 / spacing.max(0.1)).round() as usize).clamp(2, n / 4);
    let (mut mismatch, mut counted) = (0, 0);
    let radius_known = pts.iter().filter(|p| p.radius > 0.0).count() > n / 2;
    if radius_known {
        for i in 0..n {
            let Some(geo) = geo_radius(&pts, i, k, closed) else { continue };
            counted += 1;
            let f = pts[i].radius;
            if (f < 90.0 && geo > 300.0) || (f > 500.0 && geo < 60.0) {
                mismatch += 1;
            }
        }
    }
    let mismatch_pct = if counted > 0 { mismatch as f32 * 100.0 / counted as f32 } else { 0.0 };

    // extra rijlijnen zoals de wrapper ze maakt: standaard (3 op 3 m) en aanbevolen voor deze breedte
    let (lanes, close_pct, per_point) = lane_fit(&pts, widths, CHECK_LANES, CHECK_SPACING);
    let (rec_lanes, rec_spacing) = recommend_lanes(median_width, widths);
    let rec_close_pct = if rec_lanes > 0 { lane_fit(&pts, widths, rec_lanes, rec_spacing).1 } else { 0.0 };
    let rec_lane_change = recommend_lane_change(longest);

    // oordeel
    if widths == Widths::None {
        r.problems.push(t!("track.check.no_width").into());
    } else if widths == Widths::Csv {
        r.notes.push(t!("track.check.width_from_csv").into());
    }
    if mismatch_pct > 5.0 {
        r.problems.push(t!("track.check.radius_mismatch", pct = format!("{mismatch_pct:.0}")));
    }
    if !radius_known {
        r.problems.push(t!("track.check.no_radius").into());
    }
    if close_pct > 25.0 {
        r.problems.push(t!(
            "track.check.lanes_too_close",
            lanes = CHECK_LANES,
            spacing = CHECK_SPACING,
            pct = format!("{close_pct:.0}"),
            gap = SIDE_GAP,
            rec_lanes = rec_lanes,
            rec_spacing = format!("{rec_spacing:.1}"),
            rec_pct = format!("{rec_close_pct:.0}"),
        ));
    }
    if !closed {
        r.notes.push(t!("track.check.point_to_point").into());
    }
    if median_width > 0.0 && median_width < 7.0 {
        r.notes.push(t!("track.check.narrow", width = format!("{median_width:.1}")));
    }
    if spacing > 5.0 {
        r.notes.push(t!("track.check.coarse", spacing = format!("{spacing:.1}")));
    }

    if let Some(out) = plot_dir {
        let file = out.join(format!("{}.png", r.name().replace(['(', ')', ' ', '/', '\\'], "_")));
        if plot(&pts, &per_point, widths != Widths::None, &file, None).is_ok() {
            r.plot = Some(file);
        }
        // uitvergroting rond de krapste bocht
        if let Some(apex) = (0..n).filter(|&i| pts[i].radius > 0.0).min_by(|&a, &b| pts[a].radius.total_cmp(&pts[b].radius)) {
            let detail = out.join(format!("{}_bocht.png", r.name().replace(['(', ')', ' ', '/', '\\'], "_")));
            let _ = plot(&pts, &per_point, widths != Widths::None, &detail, Some((pts[apex].pos, 90.0)));
        }
    }

    r.spline = Ok(SplineInfo {
        version,
        points: n,
        length_m: length,
        spacing_m: spacing,
        closed,
        widths,
        median_width_m: median_width,
        min_width_m: min_width,
        corners,
        tight_corners: tight,
        longest_straight_m: longest,
        radius_mismatch_pct: mismatch_pct,
        lanes,
        lanes_too_close_pct: close_pct,
        rec_lanes,
        rec_spacing_m: rec_spacing,
        rec_close_pct,
        rec_lane_change_s: rec_lane_change,
    });
    r
}

/// Bovenaanzicht: grijze randen, witte ideale lijn, gekleurde extra lijnen.
/// `focus`: alleen een vierkant van ±`r` m rond dit punt (uitvergroting).
fn plot(pts: &[SplinePt], lanes: &[Vec<f32>], edges: bool, file: &Path, focus: Option<([f32; 3], f32)>) -> Result<(), String> {
    use image::{Rgb, RgbImage};
    let size = 1400u32;
    let mut all: Vec<Vec<SplinePt>> = vec![pts.to_vec()];
    for l in lanes {
        all.push(ai_lanes::offset_spline_var(pts, l));
    }
    let mut edge_lines = Vec::new();
    if edges {
        edge_lines.push(ai_lanes::offset_spline_var(pts, &pts.iter().map(|p| p.room_right).collect::<Vec<_>>()));
        edge_lines.push(ai_lanes::offset_spline_var(pts, &pts.iter().map(|p| -p.room_left).collect::<Vec<_>>()));
    }
    let (mut x0, mut x1, mut z0, mut z1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for p in all.iter().chain(&edge_lines).flatten() {
        x0 = x0.min(p.pos[0]);
        x1 = x1.max(p.pos[0]);
        z0 = z0.min(p.pos[2]);
        z1 = z1.max(p.pos[2]);
    }
    if let Some((c, r)) = focus {
        (x0, x1, z0, z1) = (c[0] - r, c[0] + r, c[2] - r, c[2] + r);
    }
    let scale = (size as f32 - 40.0) / (x1 - x0).max(z1 - z0).max(1.0);
    let map = |p: [f32; 3]| ((p[0] - x0) * scale + 20.0, (p[2] - z0) * scale + 20.0);
    let mut img = RgbImage::from_pixel(size, size, Rgb([24, 26, 30]));
    let line = |img: &mut RgbImage, a: (f32, f32), b: (f32, f32), c: Rgb<u8>| {
        let steps = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) as usize).max(1);
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            if x >= 0.0 && y >= 0.0 && (x as u32) < size && (y as u32) < size {
                img.put_pixel(x as u32, y as u32, c);
            }
        }
    };
    let colors = [Rgb([90, 200, 120]), Rgb([230, 170, 60]), Rgb([90, 160, 240]), Rgb([220, 90, 200])];
    for e in &edge_lines {
        for w in e.windows(2) {
            line(&mut img, map(w[0].pos), map(w[1].pos), Rgb([110, 110, 110]));
        }
    }
    let thick = focus.is_some();
    for (li, l) in all.iter().enumerate().skip(1) {
        for w in l.windows(2) {
            let (a, b) = (map(w[0].pos), map(w[1].pos));
            line(&mut img, a, b, colors[(li - 1) % colors.len()]);
            if thick {
                line(&mut img, (a.0 + 1.0, a.1), (b.0 + 1.0, b.1), colors[(li - 1) % colors.len()]);
            }
        }
    }
    for w in all[0].windows(2) {
        line(&mut img, map(w[0].pos), map(w[1].pos), Rgb([240, 240, 240]));
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    img.save(file).map_err(|e| e.to_string())
}

/// Leesbare tekst voor de UI.
pub fn describe(r: &TrackReport) -> Vec<String> {
    let mut out = Vec::new();
    match &r.spline {
        Err(e) => out.push(t!("track.check.d_spline_err", e = e)),
        Ok(s) => {
            out.push(t!(
                "track.check.d_spline",
                version = s.version,
                points = s.points,
                spacing = format!("{:.1}", s.spacing_m),
                km = format!("{:.2}", s.length_m / 1000.0),
                shape = if s.closed { t!("track.check.d_closed") } else { t!("track.check.d_point_to_point") },
            ));
            let (median, min) = (format!("{:.1}", s.median_width_m), format!("{:.1}", s.min_width_m));
            out.push(match s.widths {
                Widths::Spline => t!("track.check.d_width", source = "fast_lane.ai", median = median, min = min),
                Widths::Csv => t!("track.check.d_width", source = "side_l/side_r.csv", median = median, min = min),
                Widths::None => t!("track.check.d_width_unknown").into(),
            });
            out.push(t!(
                "track.check.d_corners",
                corners = s.corners,
                tight = s.tight_corners,
                straight = format!("{:.0}", s.longest_straight_m),
                mismatch = format!("{:.1}", s.radius_mismatch_pct),
            ));
            out.push(t!(
                "track.check.d_lanes",
                lanes = CHECK_LANES,
                spacing = CHECK_SPACING,
                list = s.lanes.iter().map(|(o, p)| t!("track.check.d_lane", offset = format!("{o:+.0}"), pct = format!("{p:.0}"))).collect::<Vec<_>>().join(", "),
                gap = SIDE_GAP,
                pct = format!("{:.0}", s.lanes_too_close_pct),
            ));
            out.push(t!(
                "track.check.d_recommended",
                lanes = s.rec_lanes,
                spacing = format!("{:.1}", s.rec_spacing_m),
                pct = format!("{:.0}", s.rec_close_pct),
                times = s.rec_lane_change_s.iter().map(|t| format!("{t}")).collect::<Vec<_>>().join(" / "),
            ));
        }
    }
    out.push(t!("track.check.d_hints", hints = r.hints.clone().unwrap_or_else(|| t!("track.check.d_no_hints").into())));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_spline_is_reported_not_panicking() {
        let tmp = std::env::temp_dir().join(format!("rb_check_{}", std::process::id()));
        std::fs::create_dir_all(tmp.join("ai")).unwrap();
        let r = check(&tmp, "x", "", None);
        assert!(r.spline.is_err());
        assert_eq!(r.verdict(), "geen AI");
        std::fs::write(tmp.join("ai").join("fast_lane.ai"), [1u8, 2, 3]).unwrap();
        let r = check(&tmp, "x", "", None);
        assert!(r.spline.is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
