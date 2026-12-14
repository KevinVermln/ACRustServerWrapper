//! 3D-weergave van de AI-lijn met kleur op hoogte, plus een hoogteprofiel eronder.
//! Getekend met de egui-painter (geen GPU-code): draaien met slepen, zoomen met scrollen.

use crate::theme;
use eframe::egui::{self, Color32, Pos2, Stroke};

/// Zoveel punten tekenen we maximaal; meer voegt niets toe op het scherm.
const MAX_PTS: usize = 1500;

#[derive(Clone, Copy)]
struct View {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    /// Overdrijving van de hoogte; 0 = nog niet gezet (dan automatisch).
    exag: f32,
}

impl Default for View {
    fn default() -> Self {
        View { yaw: 0.6, pitch: 0.75, zoom: 1.0, exag: 0.0 }
    }
}

/// Voorbereide punten: gecentreerd, hoogte vanaf het laagste punt, met afstand langs de lijn.
pub(crate) struct Prepared {
    pts: Vec<[f32; 3]>,
    dist: Vec<f32>,
    min_y: f32,
    max_y: f32,
    radius: f32,
}

pub(crate) fn prepare(world: &[[f32; 3]]) -> Option<Prepared> {
    if world.len() < 2 {
        return None;
    }
    let step = (world.len() / MAX_PTS).max(1);
    let raw: Vec<[f32; 3]> = world.iter().step_by(step).copied().collect();
    let n = raw.len() as f32;
    let cx = raw.iter().map(|p| p[0]).sum::<f32>() / n;
    let cz = raw.iter().map(|p| p[2]).sum::<f32>() / n;
    let min_y = raw.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
    let max_y = raw.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
    let pts: Vec<[f32; 3]> = raw.iter().map(|p| [p[0] - cx, p[1] - min_y, p[2] - cz]).collect();
    let radius = pts.iter().map(|p| (p[0] * p[0] + p[2] * p[2]).sqrt()).fold(1.0, f32::max);
    let mut dist = Vec::with_capacity(pts.len());
    let mut d = 0.0;
    for (i, p) in pts.iter().enumerate() {
        if i > 0 {
            let q = pts[i - 1];
            d += ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
        }
        dist.push(d);
    }
    Some(Prepared { pts, dist, min_y, max_y, radius })
}

impl Prepared {
    pub(crate) fn range(&self) -> f32 {
        (self.max_y - self.min_y).max(0.0)
    }

    /// Overdrijving zodat het hoogteverschil ongeveer 12% van de baangrootte wordt (1x tot 10x).
    fn auto_exag(&self) -> f32 {
        if self.range() < 0.5 {
            return 1.0;
        }
        (0.24 * self.radius / self.range()).clamp(1.0, 10.0)
    }
}

/// Kleur op hoogte: laag donkerblauw, midden ijsblauw, hoog bijna wit.
fn height_color(t: f32) -> Color32 {
    let stops = [(0.0, [38, 70, 110]), (0.55, [110, 193, 240]), (1.0, [240, 236, 214])];
    let t = t.clamp(0.0, 1.0);
    let (a, b) = if t <= stops[1].0 { (stops[0], stops[1]) } else { (stops[1], stops[2]) };
    let k = (t - a.0) / (b.0 - a.0);
    let mix = |i: usize| (a.1[i] as f32 + (b.1[i] as f32 - a.1[i] as f32) * k).round() as u8;
    Color32::from_rgb(mix(0), mix(1), mix(2))
}

/// Id voor de gedeelde muispositie tussen profiel en 3D.
fn hover_id(id: egui::Id) -> egui::Id {
    id.with("hover_idx")
}

/// De 3D-weergave. `id` per server, zodat de stand van de camera bewaard blijft.
pub(crate) fn track_view(ui: &mut egui::Ui, id: egui::Id, prep: &Prepared, height: f32) {
    let p = theme::palette();
    let view_id = id.with("view");
    let mut v: View = ui.data(|d| d.get_temp(view_id)).unwrap_or_default();
    if v.exag == 0.0 {
        v.exag = prep.auto_exag();
    }
    let size = egui::vec2(ui.available_width(), height);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    if resp.dragged() {
        let d = resp.drag_delta();
        v.yaw -= d.x * 0.01;
        v.pitch = (v.pitch + d.y * 0.01).clamp(0.15, 1.5);
    }
    if resp.hovered() {
        let s = ui.input(|i| i.smooth_scroll_delta.y);
        if s != 0.0 {
            v.zoom = (v.zoom * (1.0 + s * 0.002)).clamp(0.5, 4.0);
        }
    }
    if resp.double_clicked() {
        v = View { exag: prep.auto_exag(), ..Default::default() };
    }

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, theme::RADIUS, Color32::from_gray(24));

    let (sy, cy) = v.yaw.sin_cos();
    let (sp, cp) = v.pitch.sin_cos();
    let scale = 0.42 * rect.width().min(rect.height() * 1.6) / prep.radius * v.zoom;
    let center = rect.center() + egui::vec2(0.0, rect.height() * 0.06);
    let cam = 3.0 * prep.radius;
    // Wereld naar scherm, plus diepte (groter = dichter bij de kijker).
    let project = |q: [f32; 3], y: f32| -> (Pos2, f32) {
        let x1 = q[0] * cy - q[2] * sy;
        let z1 = q[0] * sy + q[2] * cy;
        let yy = y * v.exag;
        let depth = z1 * cp + yy * sp;
        let f = cam / (cam - depth).max(cam * 0.2);
        (center + egui::vec2(x1 * scale * f, (z1 * sp - yy * cp) * scale * f), depth)
    };

    let range = prep.range().max(0.01);
    let n = prep.pts.len();
    // Schaduw op de grond en een paar loodlijnen voor diepte.
    let ground: Vec<Pos2> = prep.pts.iter().map(|q| project(*q, 0.0).0).collect();
    painter.add(egui::Shape::line(ground, Stroke::new(1.0_f32, Color32::from_gray(60))));
    for q in prep.pts.iter().step_by((n / 60).max(1)) {
        if q[1] > range * 0.02 {
            painter.line_segment([project(*q, 0.0).0, project(*q, q[1]).0], Stroke::new(1.0_f32, Color32::from_gray(48)));
        }
    }
    // De lijn zelf, verre stukken eerst.
    let mut segs: Vec<(f32, Pos2, Pos2, Color32)> = (1..n)
        .map(|i| {
            let (a, da) = project(prep.pts[i - 1], prep.pts[i - 1][1]);
            let (b, db) = project(prep.pts[i], prep.pts[i][1]);
            let t = (prep.pts[i - 1][1] + prep.pts[i][1]) * 0.5 / range;
            ((da + db) * 0.5, a, b, height_color(t))
        })
        .collect();
    segs.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, a, b, c) in segs {
        painter.line_segment([a, b], Stroke::new(3.0_f32, c));
    }
    painter.circle_filled(project(prep.pts[0], prep.pts[0][1]).0, 5.0, p.success);
    if let Some(i) = ui.data(|d| d.get_temp::<usize>(hover_id(id))).filter(|&i| i < n) {
        let q = prep.pts[i];
        painter.circle_stroke(project(q, q[1]).0, 6.0, Stroke::new(2.0_f32, Color32::WHITE));
    }
    // Legenda rechtsonder: kleurbalk met laagste en hoogste punt.
    let bar = egui::Rect::from_min_size(rect.right_bottom() + egui::vec2(-132.0, -26.0), egui::vec2(80.0, 6.0));
    for k in 0..20 {
        let x0 = bar.left() + bar.width() * k as f32 / 20.0;
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(x0, bar.top()), egui::pos2(x0 + bar.width() / 20.0 + 0.5, bar.bottom())), 0.0, height_color(k as f32 / 19.0));
    }
    let mono = egui::FontId::monospace(11.0);
    painter.text(bar.left_center() - egui::vec2(6.0, 0.0), egui::Align2::RIGHT_CENTER, "0 m", mono.clone(), p.muted_fg);
    painter.text(bar.right_center() + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, format!("{:.0} m", prep.range()), mono.clone(), p.muted_fg);
    painter.text(rect.left_bottom() + egui::vec2(10.0, -10.0), egui::Align2::LEFT_BOTTOM, t!("t3d.help", x = format!("{:.1}", v.exag)), egui::FontId::proportional(11.0), p.muted_fg);

    ui.data_mut(|d| d.insert_temp(view_id, v));
    resp.on_hover_cursor(egui::CursorIcon::Grab);
}

/// Hoogteprofiel over de afstand. Muis erover toont hoogte en afstand en markeert het punt in 3D.
pub(crate) fn elevation_profile(ui: &mut egui::Ui, id: egui::Id, prep: &Prepared, length_m: f32) {
    let p = theme::palette();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 120.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let plot = egui::Rect::from_min_max(rect.min + egui::vec2(44.0, 8.0), rect.max - egui::vec2(8.0, 20.0));
    let total = prep.dist.last().copied().unwrap_or(1.0).max(1.0);
    let range = prep.range().max(1.0);
    let to = |d: f32, y: f32| egui::pos2(plot.left() + d / total * plot.width(), plot.bottom() - y / range * plot.height());
    // Raster: onder, midden, boven.
    let mono = egui::FontId::monospace(11.0);
    for k in 0..3 {
        let y = range * k as f32 / 2.0;
        let py = to(0.0, y).y;
        painter.line_segment([egui::pos2(plot.left(), py), egui::pos2(plot.right(), py)], Stroke::new(1.0_f32, p.border));
        painter.text(egui::pos2(plot.left() - 6.0, py), egui::Align2::RIGHT_CENTER, format!("{y:.0} m"), mono.clone(), p.muted_fg);
    }
    painter.text(plot.left_bottom() + egui::vec2(0.0, 4.0), egui::Align2::LEFT_TOP, "0 km", mono.clone(), p.muted_fg);
    painter.text(plot.right_bottom() + egui::vec2(0.0, 4.0), egui::Align2::RIGHT_TOP, format!("{:.2} km", length_m / 1000.0), mono.clone(), p.muted_fg);
    // Vlak onder de lijn, als smalle verticale strepen in de hoogtekleur.
    let n = prep.pts.len();
    let cols = (plot.width() as usize).max(2);
    let mut j = 0;
    for c in 0..cols {
        let d = total * c as f32 / (cols - 1) as f32;
        while j + 1 < n && prep.dist[j + 1] < d {
            j += 1;
        }
        let y = prep.pts[j][1];
        let top = to(d, y);
        painter.line_segment([top, egui::pos2(top.x, plot.bottom())], Stroke::new(1.0_f32, height_color(y / range).gamma_multiply(0.35)));
    }
    let line: Vec<Pos2> = (0..n).map(|i| to(prep.dist[i], prep.pts[i][1])).collect();
    painter.add(egui::Shape::line(line, Stroke::new(2.0_f32, p.signal)));

    let hid = hover_id(id);
    match resp.hover_pos().filter(|h| plot.x_range().contains(h.x)) {
        Some(h) => {
            let d = (h.x - plot.left()) / plot.width() * total;
            let i = prep.dist.partition_point(|x| *x < d).min(n - 1);
            let at = to(prep.dist[i], prep.pts[i][1]);
            painter.line_segment([egui::pos2(at.x, plot.top()), egui::pos2(at.x, plot.bottom())], Stroke::new(1.0_f32, p.muted_fg));
            painter.circle_filled(at, 4.0, Color32::WHITE);
            // Afstand langs de getekende punten, geschaald naar de echte lengte.
            let km = prep.dist[i] / total * length_m / 1000.0;
            let label = format!("{km:.2} km · {:.0} m", prep.pts[i][1]);
            let anchor = if at.x > plot.center().x { egui::Align2::RIGHT_BOTTOM } else { egui::Align2::LEFT_BOTTOM };
            let off = if at.x > plot.center().x { -8.0 } else { 8.0 };
            painter.text(egui::pos2(at.x + off, plot.top() + 12.0), anchor, label, mono, p.foreground);
            ui.data_mut(|d| d.insert_temp(hid, i));
        }
        None => ui.data_mut(|d| d.remove::<usize>(hid)),
    }
}

/// Steilste stijging en daling over ongeveer 100 m, in procenten.
pub(crate) fn steepest(prep: &Prepared) -> (f32, f32) {
    let (mut up, mut down) = (0.0_f32, 0.0_f32);
    let mut j = 0;
    for i in 0..prep.pts.len() {
        while j < prep.pts.len() && prep.dist[j] - prep.dist[i] < 100.0 {
            j += 1;
        }
        if j >= prep.pts.len() {
            break;
        }
        let g = (prep.pts[j][1] - prep.pts[i][1]) / (prep.dist[j] - prep.dist[i]) * 100.0;
        up = up.max(g);
        down = down.min(g);
    }
    (up, -down)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_centers_and_measures_height() {
        let world: Vec<[f32; 3]> = (0..=200).map(|i| [i as f32, 50.0 + i as f32 * 0.1, 0.0]).collect();
        let p = prepare(&world).unwrap();
        assert!((p.range() - 20.0).abs() < 0.01);
        assert_eq!(p.pts[0][1], 0.0);
        assert!((p.dist.last().unwrap() - 201.0).abs() < 1.0);
        let (up, down) = steepest(&p);
        assert!((up - 10.0).abs() < 0.2, "{up}");
        assert_eq!(down, 0.0);
        assert!(prepare(&world[..1]).is_none());
    }

    #[test]
    fn height_color_runs_dark_to_light() {
        let lo = height_color(0.0);
        let hi = height_color(1.0);
        assert!(lo.r() < hi.r() && lo.g() < hi.g());
        assert_eq!(height_color(-1.0), lo);
    }
}

#[cfg(test)]
mod real {
    /// `SPLINE=...fast_lane.ai cargo test --release real_elevation -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_elevation() {
        let pts = crate::ai::ai_lanes::read_spline(std::path::Path::new(&std::env::var("SPLINE").unwrap())).unwrap();
        let world: Vec<[f32; 3]> = pts.iter().map(|p| p.pos).collect();
        let p = super::prepare(&world).unwrap();
        let (up, down) = super::steepest(&p);
        println!("range {:.0} m, up {up:.1}%, down {down:.1}%, exag {:.1}, len {:.0} m", p.range(), p.auto_exag(), p.dist.last().unwrap());
    }
}
