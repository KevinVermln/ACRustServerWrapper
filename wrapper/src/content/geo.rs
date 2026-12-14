//! Interactieve wereldbol: gestippelde continenten (Natural Earth 110m, public domain),
//! slepen om te draaien, scrollen om te zoomen, pins voor tracks.

use crate::theme;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use std::f32::consts::PI;
use std::sync::OnceLock;

const LAND_GEOJSON: &str = include_str!("../../assets/ne_110m_land.geojson");
const DOT_STEP_DEG: f32 = 1.6;

struct Polygon {
    ring: Vec<[f32; 2]>, // (lon, lat) in graden
    min: [f32; 2],
    max: [f32; 2],
}

fn polygons() -> Vec<Polygon> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(LAND_GEOJSON) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let features = v.get("features").and_then(|f| f.as_array()).cloned().unwrap_or_default();
    for f in features {
        let geom = &f["geometry"];
        let polys: Vec<&serde_json::Value> = match geom["type"].as_str() {
            Some("Polygon") => vec![&geom["coordinates"]],
            Some("MultiPolygon") => geom["coordinates"].as_array().map(|a| a.iter().collect()).unwrap_or_default(),
            _ => continue,
        };
        for poly in polys {
            // Alleen de buitenring; gaten zijn op deze schaal verwaarloosbaar.
            let Some(outer) = poly.get(0).and_then(|r| r.as_array()) else { continue };
            let ring: Vec<[f32; 2]> = outer
                .iter()
                .filter_map(|pt| Some([pt.get(0)?.as_f64()? as f32, pt.get(1)?.as_f64()? as f32]))
                .collect();
            if ring.len() < 3 {
                continue;
            }
            let mut min = [f32::MAX; 2];
            let mut max = [f32::MIN; 2];
            for p in &ring {
                min[0] = min[0].min(p[0]);
                min[1] = min[1].min(p[1]);
                max[0] = max[0].max(p[0]);
                max[1] = max[1].max(p[1]);
            }
            out.push(Polygon { ring, min, max });
        }
    }
    out
}

fn inside(poly: &Polygon, lon: f32, lat: f32) -> bool {
    if lon < poly.min[0] || lon > poly.max[0] || lat < poly.min[1] || lat > poly.max[1] {
        return false;
    }
    let r = &poly.ring;
    let mut c = false;
    let mut j = r.len() - 1;
    for i in 0..r.len() {
        let (xi, yi) = (r[i][0], r[i][1]);
        let (xj, yj) = (r[j][0], r[j][1]);
        if (yi > lat) != (yj > lat) && lon < (xj - xi) * (lat - yi) / (yj - yi) + xi {
            c = !c;
        }
        j = i;
    }
    c
}

/// Landpunten als eenheidsvectoren op de bol (x, y, z).
fn land_dots() -> &'static [[f32; 3]] {
    static DOTS: OnceLock<Vec<[f32; 3]>> = OnceLock::new();
    DOTS.get_or_init(|| {
        let polys = polygons();
        let mut dots = Vec::new();
        let mut lat = -84.0_f32;
        while lat <= 84.0 {
            let step_lon = DOT_STEP_DEG / lat.to_radians().cos().max(0.15);
            let mut lon = -180.0_f32;
            while lon < 180.0 {
                if polys.iter().any(|p| inside(p, lon, lat)) {
                    dots.push(to_vec(lat, lon));
                }
                lon += step_lon;
            }
            lat += DOT_STEP_DEG;
        }
        dots
    })
}

fn to_vec(lat_deg: f32, lon_deg: f32) -> [f32; 3] {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    [la.cos() * lo.sin(), la.sin(), la.cos() * lo.cos()]
}

pub struct Pin {
    pub lat: f64,
    pub lon: f64,
    pub label: String,
    pub detail: String,
    pub color: Color32,
    /// Gedimd tekenen (bijv. buiten de zoekfilter).
    pub dimmed: bool,
}

pub struct Globe {
    /// Middelpunt van het beeld in radialen.
    pub lon0: f32,
    pub lat0: f32,
    pub zoom: f32,
    spin: Vec2,
    target: Option<(f32, f32)>,
    pub auto_rotate: bool,
}

impl Default for Globe {
    fn default() -> Self {
        Self {
            lon0: 10f32.to_radians(),
            lat0: 30f32.to_radians(),
            zoom: 1.0,
            spin: Vec2::ZERO,
            target: None,
            auto_rotate: true,
        }
    }
}

impl Globe {
    /// Draai de bol (geanimeerd) naar deze plek.
    pub fn fly_to(&mut self, lat: f64, lon: f64) {
        self.target = Some((lat as f32 * PI / 180.0, lon as f32 * PI / 180.0));
        self.auto_rotate = false;
    }

    /// Roteert een eenheidsvector zodat (lat0, lon0) naar de kijker wijst.
    fn rotate(&self, v: [f32; 3]) -> [f32; 3] {
        let (sl, cl) = self.lon0.sin_cos();
        // rond de y-as (lengtegraad)
        let x1 = v[0] * cl - v[2] * sl;
        let z1 = v[0] * sl + v[2] * cl;
        let y1 = v[1];
        let (sa, ca) = self.lat0.sin_cos();
        // rond de x-as (breedtegraad)
        let y2 = y1 * ca - z1 * sa;
        let z2 = y1 * sa + z1 * ca;
        [x1, y2, z2]
    }

    fn project(&self, v: [f32; 3], center: Pos2, r: f32) -> Option<(Pos2, f32)> {
        let p = self.rotate(v);
        if p[2] <= 0.0 {
            return None;
        }
        Some((Pos2::new(center.x + p[0] * r, center.y - p[1] * r), p[2]))
    }

    /// Tekent de bol; geeft de index van een aangeklikte pin terug.
    pub fn show(&mut self, ui: &mut egui::Ui, size: Vec2, pins: &[Pin], selected: Option<usize>) -> Option<usize> {
        let p = theme::palette();
        let dark = p.background.r() < 128;
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        let center = rect.center();
        let base_r = rect.width().min(rect.height()) / 2.0 - 10.0;
        let r = base_r * self.zoom;
        let dt = ui.input(|i| i.stable_dt).min(0.05);

        // Interactie
        if resp.dragged() {
            let d = resp.drag_delta();
            self.lon0 -= d.x / r;
            self.lat0 += d.y / r;
            self.spin = Vec2::new(-d.x / r, d.y / r) / dt.max(0.001);
            self.target = None;
            self.auto_rotate = false;
        } else if self.spin.length() > 0.01 {
            self.lon0 += self.spin.x * dt;
            self.lat0 += self.spin.y * dt;
            self.spin *= 0.92;
            ui.ctx().request_repaint();
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.zoom = (self.zoom * (scroll * 0.003).exp()).clamp(0.9, 8.0);
            }
        }
        if let Some((tlat, tlon)) = self.target {
            let mut dlon = tlon - self.lon0;
            while dlon > PI {
                dlon -= 2.0 * PI;
            }
            while dlon < -PI {
                dlon += 2.0 * PI;
            }
            let dlat = tlat - self.lat0;
            let k = (dt * 6.0).min(1.0);
            self.lon0 += dlon * k;
            self.lat0 += dlat * k;
            if dlon.abs() < 0.002 && dlat.abs() < 0.002 {
                self.target = None;
            }
            ui.ctx().request_repaint();
        } else if self.auto_rotate && !resp.hovered() {
            self.lon0 += dt * 0.12;
            ui.ctx().request_repaint();
        }
        self.lat0 = self.lat0.clamp(-1.45, 1.45);

        // Bol en gloed
        let ocean = if dark { Color32::from_rgb(0x10, 0x10, 0x12) } else { Color32::from_rgb(0xf4, 0xf4, 0xf5) };
        painter.circle_filled(center, r + 6.0, p.info.gamma_multiply(if dark { 0.06 } else { 0.05 }));
        painter.circle_filled(center, r, ocean);
        painter.circle_stroke(center, r, Stroke::new(1.0_f32, p.border));

        // Graticule (meridianen en parallellen)
        let grid = p.muted_fg.gamma_multiply(if dark { 0.12 } else { 0.18 });
        for lat in (-60..=60).step_by(30) {
            self.polyline(&painter, center, r, (0..=120).map(|i| (lat as f32, -180.0 + i as f32 * 3.0)), grid);
        }
        for lon in (-180..180).step_by(30) {
            self.polyline(&painter, center, r, (0..=60).map(|i| (-90.0 + i as f32 * 3.0, lon as f32)), grid);
        }

        // Landpunten
        let land = if dark { Color32::from_rgb(0xd4, 0xd4, 0xd8) } else { Color32::from_rgb(0x3f, 0x3f, 0x46) };
        let dot_r = (r * DOT_STEP_DEG.to_radians() * 0.32).clamp(0.6, 3.5);
        for d in land_dots() {
            if let Some((pos, depth)) = self.project(*d, center, r) {
                if rect.contains(pos) {
                    painter.circle_filled(pos, dot_r, land.gamma_multiply(0.25 + 0.6 * depth));
                }
            }
        }

        // Pins
        let pointer = resp.hover_pos();
        let mut hovered: Option<(usize, f32)> = None;
        let mut screen: Vec<Option<Pos2>> = Vec::with_capacity(pins.len());
        for (i, pin) in pins.iter().enumerate() {
            let pos = self.project(to_vec(pin.lat as f32, pin.lon as f32), center, r).map(|(pos, _)| pos);
            if let (Some(pos), Some(ptr)) = (pos, pointer) {
                let dist = pos.distance(ptr);
                if dist < 10.0 && hovered.map(|(_, d)| dist < d).unwrap_or(true) {
                    hovered = Some((i, dist));
                }
            }
            screen.push(pos);
        }
        // Eerst gedimde, dan normale, dan geselecteerde/gehoverde pin bovenop.
        let mut order: Vec<usize> = (0..pins.len()).collect();
        order.sort_by_key(|&i| (!pins[i].dimmed as u8, (Some(i) == selected) as u8, (Some(i) == hovered.map(|h| h.0)) as u8));
        for i in order {
            let Some(pos) = screen[i] else { continue };
            let pin = &pins[i];
            let is_sel = Some(i) == selected;
            let is_hov = Some(i) == hovered.map(|h| h.0);
            let alpha = if pin.dimmed { 0.25 } else { 1.0 };
            let size = if is_sel || is_hov { 7.0 } else { 4.5 };
            if is_sel {
                let t = ui.input(|i| i.time) as f32;
                let pulse = 10.0 + (t * 3.0).sin().abs() * 6.0;
                painter.circle_stroke(pos, pulse, Stroke::new(1.5_f32, pin.color.gamma_multiply(0.5)));
                ui.ctx().request_repaint();
            }
            painter.circle_filled(pos, size + 2.0, ocean.gamma_multiply(alpha));
            painter.circle_filled(pos, size, pin.color.gamma_multiply(alpha));
            if is_sel || is_hov {
                painter.circle_stroke(pos, size + 2.0, Stroke::new(1.5_f32, p.foreground));
            }
        }

        let mut clicked = None;
        if let Some((i, _)) = hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            egui::show_tooltip_at_pointer(ui.ctx(), egui::Id::new("globe_tip"), |ui| {
                ui.label(egui::RichText::new(&pins[i].label).font(theme::semibold(14.0)));
                ui.label(theme::muted(&pins[i].detail).size(12.0));
            });
            if resp.clicked() {
                clicked = Some(i);
            }
        }

        // Zoomknoppen rechtsonder
        let btn = |ui: &mut egui::Ui, at: Pos2, text: &str| -> bool {
            let r = Rect::from_center_size(at, Vec2::splat(26.0));
            ui.put(r, egui::Button::new(text).rounding(theme::RADIUS - 2.0)).clicked()
        };
        let corner = rect.right_bottom() - Vec2::new(20.0, 20.0);
        if btn(ui, corner - Vec2::new(0.0, 60.0), "+") {
            self.zoom = (self.zoom * 1.4).min(8.0);
        }
        if btn(ui, corner - Vec2::new(0.0, 30.0), "−") {
            self.zoom = (self.zoom / 1.4).max(0.9);
        }
        if btn(ui, corner, "\u{E939}") {
            *self = Globe::default();
        }
        clicked
    }

    fn polyline(&self, painter: &egui::Painter, center: Pos2, r: f32, pts: impl Iterator<Item = (f32, f32)>, color: Color32) {
        let mut seg: Vec<Pos2> = Vec::new();
        for (lat, lon) in pts {
            match self.project(to_vec(lat, lon), center, r) {
                Some((pos, _)) => seg.push(pos),
                None => {
                    if seg.len() > 1 {
                        painter.add(egui::Shape::line(std::mem::take(&mut seg), Stroke::new(1.0_f32, color)));
                    }
                    seg.clear();
                }
            }
        }
        if seg.len() > 1 {
            painter.add(egui::Shape::line(seg, Stroke::new(1.0_f32, color)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn land_data_loads() {
        let polys = polygons();
        assert!(polys.len() > 100, "polygonen: {}", polys.len());
        let dots = land_dots();
        assert!(dots.len() > 3000, "landpunten: {}", dots.len());
        // Mettet (België) ligt op land, midden in de Atlantische Oceaan niet.
        assert!(polys.iter().any(|p| inside(p, 4.66, 50.32)));
        assert!(!polys.iter().any(|p| inside(p, -30.0, 30.0)));
    }

    #[test]
    fn projection_faces_viewer() {
        let mut g = Globe { lon0: 0.0, lat0: 0.0, ..Default::default() };
        let c = Pos2::new(100.0, 100.0);
        let (pos, depth) = g.project(to_vec(0.0, 0.0), c, 50.0).unwrap();
        assert!((pos - c).length() < 0.01 && (depth - 1.0).abs() < 1e-4);
        assert!(g.project(to_vec(0.0, 180.0), c, 50.0).is_none());
        g.lon0 = 90f32.to_radians();
        let (pos, _) = g.project(to_vec(0.0, 90.0), c, 50.0).unwrap();
        assert!((pos - c).length() < 0.01, "lengtegraad 90 moet in het midden staan bij lon0=90");
    }
}
