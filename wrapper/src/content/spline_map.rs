//! Spline-check: de AI-lijn (fast_lane.ai) over de baankaart (map.png + data/map.ini) van de layout.
//! Zo zie je of de spline bij de gekozen layout hoort; dat is online een veelgemaakte fout.

use std::path::{Path, PathBuf};

pub struct SplineMap {
    /// Spline-punten in pixels van map.png (of in meters x/z als er geen kaart is).
    pub points: Vec<[f32; 2]>,
    /// RGBA-pixels van map.png.
    pub image: Option<(usize, usize, Vec<u8>)>,
    pub length_m: f32,
    /// Afstand tussen laatste en eerste punt.
    pub gap_m: f32,
    /// Deel van de punten dat op de getekende baan van map.png valt (0..1).
    pub fit: Option<f32>,
    /// Deel van de getekende baan op map.png dat de spline afdekt (0..1). Laag = de kaart heeft stukken zonder AI-lijn.
    pub coverage: Option<f32>,
    /// Spline-punten in wereldmeters (x, y = hoogte, z), voor de 3D-weergave en het hoogteprofiel.
    pub world: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct MapIni {
    width: f32,
    scale: f32,
    x_offset: f32,
    z_offset: f32,
}

fn read_map_ini(path: &Path) -> Option<MapIni> {
    let text = std::fs::read_to_string(path).ok()?;
    let get = |k: &str| {
        text.lines()
            .filter_map(|l| l.split_once('='))
            .find(|(a, _)| a.trim().eq_ignore_ascii_case(k))
            .and_then(|(_, v)| v.split(';').next()?.trim().parse::<f32>().ok())
    };
    Some(MapIni { width: get("WIDTH")?, scale: get("SCALE_FACTOR").filter(|s| *s > 0.0)?, x_offset: get("X_OFFSET")?, z_offset: get("Z_OFFSET")? })
}

/// Map van de layout in de AC-installatie (of de trackmap zonder layout).
pub fn layout_dir(ac_track_dir: &Path, layout: &str) -> PathBuf {
    if layout.trim().is_empty() {
        ac_track_dir.to_path_buf()
    } else {
        ac_track_dir.join(layout.trim())
    }
}

/// Is er rond (x, y) een getekende (niet-transparante) pixel?
fn on_track(img: &(usize, usize, Vec<u8>), x: f32, y: f32, r: i32) -> bool {
    let (w, h, px) = img;
    let (cx, cy) = (x.round() as i32, y.round() as i32);
    for dy in -r..=r {
        for dx in -r..=r {
            let (xx, yy) = (cx + dx, cy + dy);
            if xx < 0 || yy < 0 || xx >= *w as i32 || yy >= *h as i32 {
                continue;
            }
            if px[(yy as usize * w + xx as usize) * 4 + 3] > 40 {
                return true;
            }
        }
    }
    false
}

/// Welk deel van de getekende pixels binnen `r` px van een spline-punt ligt.
fn coverage(img: &(usize, usize, Vec<u8>), points: &[[f32; 2]], r: i32) -> f32 {
    let (w, h, px) = img;
    let mut near = vec![false; w * h];
    for p in points {
        let (cx, cy) = (p[0].round() as i32, p[1].round() as i32);
        for dy in -r..=r {
            for dx in -r..=r {
                let (x, y) = (cx + dx, cy + dy);
                if x >= 0 && y >= 0 && x < *w as i32 && y < *h as i32 && dx * dx + dy * dy <= r * r {
                    near[y as usize * w + x as usize] = true;
                }
            }
        }
    }
    let (mut drawn, mut hit) = (0usize, 0usize);
    for i in 0..w * h {
        if px[i * 4 + 3] > 40 {
            drawn += 1;
            hit += near[i] as usize;
        }
    }
    if drawn == 0 {
        return 0.0;
    }
    hit as f32 / drawn as f32
}

pub fn load(spline: &Path, layout_dir: &Path) -> Result<SplineMap, String> {
    let pts = crate::ai::ai_lanes::read_spline(spline)?;
    if pts.len() < 2 {
        return Err(t!("aim.err_empty").to_string());
    }
    let dist = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    let length_m = pts.windows(2).map(|w| dist(w[0].pos, w[1].pos)).sum();
    let gap_m = dist(pts[0].pos, pts[pts.len() - 1].pos);

    let ini = read_map_ini(&layout_dir.join("data").join("map.ini"));
    let image = image::open(layout_dir.join("map.png")).ok().map(|i| {
        let i = i.to_rgba8();
        (i.width() as usize, i.height() as usize, i.into_raw())
    });
    let (points, image, fit, coverage) = match (ini, image) {
        (Some(m), Some(img)) => {
            // map.png kan groter of kleiner zijn opgeslagen dan WIDTH; schaal mee.
            let k = if m.width > 0.0 { img.0 as f32 / m.width } else { 1.0 };
            let points: Vec<[f32; 2]> = pts.iter().map(|p| [(p.pos[0] + m.x_offset) / m.scale * k, (p.pos[2] + m.z_offset) / m.scale * k]).collect();
            let step = (points.len() / 2000).max(1);
            let sample: Vec<&[f32; 2]> = points.iter().step_by(step).collect();
            let hits = sample.iter().filter(|p| on_track(&img, p[0], p[1], 3)).count();
            let fit = Some(hits as f32 / sample.len() as f32);
            let coverage = Some(coverage(&img, &points, 9));
            (points, Some(img), fit, coverage)
        }
        _ => (pts.iter().map(|p| [p.pos[0], p.pos[2]]).collect(), None, None, None),
    };
    let world = pts.iter().map(|p| p.pos).collect();
    Ok(SplineMap { points, image, length_m, gap_m, fit, coverage, world })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_ini_with_comments() {
        let t = crate::test_util::TempDir::new("spline_map_ini");
        std::fs::write(t.path().join("map.ini"), "[PARAMETERS]\nWIDTH=600 ; px\nHEIGHT=256\nSCALE_FACTOR=2\nX_OFFSET=20\nZ_OFFSET=-5\n").unwrap();
        assert_eq!(read_map_ini(&t.path().join("map.ini")), Some(MapIni { width: 600.0, scale: 2.0, x_offset: 20.0, z_offset: -5.0 }));
        std::fs::write(t.path().join("map.ini"), "WIDTH=600\nSCALE_FACTOR=0\nX_OFFSET=1\nZ_OFFSET=1\n").unwrap();
        assert_eq!(read_map_ini(&t.path().join("map.ini")), None);
    }

    #[test]
    fn on_track_looks_around() {
        let mut px = vec![0u8; 10 * 10 * 4];
        px[(5 * 10 + 5) * 4 + 3] = 255;
        let img = (10, 10, px);
        assert!(on_track(&img, 7.0, 5.0, 3));
        assert!(!on_track(&img, 9.0, 9.0, 3));
        assert!(!on_track(&img, -50.0, 5.0, 3));
    }

    /// `SPLINE=...fast_lane.ai LAYOUT=...\nordschleife cargo test --release real_spline_map -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_spline_map() {
        let m = load(Path::new(&std::env::var("SPLINE").unwrap()), Path::new(&std::env::var("LAYOUT").unwrap())).unwrap();
        println!("points={} length={:.0} m gap={:.1} m fit={:?} cov={:?} image={:?}", m.points.len(), m.length_m, m.gap_m, m.fit, m.coverage, m.image.as_ref().map(|i| (i.0, i.1)));
    }
}
