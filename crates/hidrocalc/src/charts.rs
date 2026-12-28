//! Grafice simple desenate direct cu egui (bare, bare stivuite, puncte, profiluri).

use crate::widgets::{fmt, pal};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};

pub const CYAN: Color32 = Color32::from_rgb(0x3F, 0x8F, 0xC9);
pub const AMBER: Color32 = Color32::from_rgb(0xD9, 0xA0, 0x4A);
pub const GREEN: Color32 = Color32::from_rgb(0x6F, 0xA9, 0x8C);
pub const RED: Color32 = Color32::from_rgb(0xC8, 0x5F, 0x55);

/// Valoare „rotundă” ≥ v pentru capătul axei Y.
fn nice_max(v: f64) -> f64 {
    if v <= 0.0 || !v.is_finite() {
        return 1.0;
    }
    let p = 10f64.powf(v.log10().floor());
    for m in [1.0, 2.0, 2.5, 5.0, 10.0] {
        if v <= m * p {
            return m * p;
        }
    }
    10.0 * p
}

struct Frame {
    plot: Rect,
    y_max: f64,
}

fn axes(ui: &mut Ui, height: f32, y_max: f64, decimals: usize) -> (egui::Response, egui::Painter, Frame) {
    let p = pal(ui);
    let (resp, painter) = ui.allocate_painter(Vec2::new(ui.available_width(), height), Sense::hover());
    let r = resp.rect;
    let plot = Rect::from_min_max(Pos2::new(r.left() + 48.0, r.top() + 6.0), Pos2::new(r.right() - 28.0, r.bottom() - 22.0));
    let y_max = nice_max(y_max);
    let grid = Stroke::new(1.0, p.border);
    for i in 0..=4 {
        let f = i as f32 / 4.0;
        let y = plot.bottom() - f * plot.height();
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], grid);
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, fmt(y_max * f as f64, decimals), FontId::proportional(12.0), p.muted);
    }
    (resp, painter, Frame { plot, y_max })
}

/// Bare (eventual stivuite): `series` = (valori, culoare, nume), câte o valoare pe etichetă.
pub fn bars(ui: &mut Ui, labels: &[String], series: &[(Vec<f64>, Color32, String)], unit: &str, height: f32) {
    let p = pal(ui);
    let totals: Vec<f64> = (0..labels.len()).map(|i| series.iter().map(|s| s.0[i].max(0.0)).sum()).collect();
    let max = totals.iter().cloned().fold(0.0, f64::max);
    let (resp, painter, f) = axes(ui, height, max, if max < 1.0 { 3 } else { 1 });
    let n = labels.len().max(1);
    let slot = f.plot.width() / n as f32;
    let bar_w = (slot * 0.6).min(42.0);
    let mut hovered = None;
    for (i, label) in labels.iter().enumerate() {
        let cx = f.plot.left() + slot * (i as f32 + 0.5);
        let mut base = 0.0;
        for (vals, color, _) in series {
            let v = vals[i].max(0.0);
            let y0 = f.plot.bottom() - (base / f.y_max) as f32 * f.plot.height();
            let y1 = f.plot.bottom() - ((base + v) / f.y_max) as f32 * f.plot.height();
            let rect = Rect::from_min_max(Pos2::new(cx - bar_w / 2.0, y1), Pos2::new(cx + bar_w / 2.0, y0));
            painter.rect_filled(rect, 2.0, *color);
            base += v;
        }
        if n <= 30 || i % (n / 30 + 1) == 0 {
            painter.text(Pos2::new(cx, f.plot.bottom() + 4.0), Align2::CENTER_TOP, label, FontId::proportional(12.0), p.muted);
        }
        let col = Rect::from_min_max(Pos2::new(cx - slot / 2.0, f.plot.top()), Pos2::new(cx + slot / 2.0, f.plot.bottom()));
        if resp.hover_pos().is_some_and(|h| col.contains(h)) {
            hovered = Some(i);
        }
    }
    if let Some(i) = hovered {
        resp.on_hover_ui_at_pointer(|ui| {
            ui.label(egui::RichText::new(&labels[i]).strong());
            for (vals, color, name) in series {
                ui.label(egui::RichText::new(format!("{name}: {} {unit}", fmt(vals[i], 4))).color(*color));
            }
        });
    }
}

/// Viteza reală vs. diametrul interior, cu benzile 0–0.5 / 0.5–2.5 / > 2.5 m/s.
pub fn velocity_scatter(ui: &mut Ui, points: &[(String, f64, f64)], height: f32) {
    let p = pal(ui);
    let v_max = points.iter().map(|x| x.2).fold(3.0, f64::max);
    let d_max = nice_max(points.iter().map(|x| x.1).fold(0.0, f64::max) * 1.05);
    let (resp, painter, f) = axes(ui, height, v_max, 2);
    let y_of = |v: f64| f.plot.bottom() - (v / f.y_max) as f32 * f.plot.height();
    for (lo, hi, c) in [(0.0, 0.5, AMBER), (0.5, 2.5, GREEN), (2.5, f.y_max, RED)] {
        let rect = Rect::from_min_max(Pos2::new(f.plot.left(), y_of(hi.min(f.y_max))), Pos2::new(f.plot.right(), y_of(lo)));
        painter.rect_filled(rect, 0.0, c.gamma_multiply(0.10));
    }
    for i in 0..=4 {
        let d = d_max * i as f64 / 4.0;
        let x = f.plot.left() + (d / d_max) as f32 * f.plot.width();
        painter.text(Pos2::new(x, f.plot.bottom() + 4.0), Align2::CENTER_TOP, format!("{d:.0} mm"), FontId::proportional(12.0), p.muted);
    }
    let mut hovered = None;
    for (i, (_, d, v)) in points.iter().enumerate() {
        let pos = Pos2::new(f.plot.left() + (*d / d_max) as f32 * f.plot.width(), y_of(*v));
        painter.circle_filled(pos, 4.5, CYAN);
        if resp.hover_pos().is_some_and(|h| h.distance(pos) < 7.0) {
            hovered = Some(i);
        }
    }
    if let Some(i) = hovered {
        let (name, d, v) = &points[i];
        resp.on_hover_ui_at_pointer(|ui| {
            ui.label(egui::RichText::new(name).strong());
            ui.label(format!("Di = {} mm", fmt(*d, 1)));
            ui.label(format!("v = {} m/s", fmt(*v, 3)));
        });
    }
}

/// Profil longitudinal: terenul (`ground`, perechi distanță–cotă, în ordine) și axul conductei
/// la adâncimea `depth` sub teren. Segmentele neconsecutive (tronsoane fără cote între ele) se unesc.
pub fn profile(ui: &mut Ui, ground: &[(f64, f64)], depth: f64, ground_name: &str, pipe_name: &str, height: f32) {
    let p = pal(ui);
    let (x_max, z_min, z_max) = ground.iter().fold((0.0f64, f64::MAX, f64::MIN), |(x, lo, hi), (gx, gz)| (x.max(*gx), lo.min(*gz - depth), hi.max(*gz)));
    let span = (z_max - z_min).max(1.0);
    let (lo, hi) = (z_min - span * 0.1, z_max + span * 0.1);
    let (resp, painter) = ui.allocate_painter(Vec2::new(ui.available_width(), height), Sense::hover());
    let r = resp.rect;
    let plot = Rect::from_min_max(Pos2::new(r.left() + 56.0, r.top() + 6.0), Pos2::new(r.right() - 28.0, r.bottom() - 22.0));
    let pos = |x: f64, z: f64| Pos2::new(plot.left() + (x / x_max.max(1e-9)) as f32 * plot.width(), plot.bottom() - ((z - lo) / (hi - lo)) as f32 * plot.height());
    for i in 0..=4 {
        let f = i as f64 / 4.0;
        let z = lo + (hi - lo) * f;
        let y = pos(0.0, z).y;
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0, p.border));
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, fmt(z, 1), FontId::proportional(12.0), p.muted);
        let x = x_max * f;
        painter.text(Pos2::new(pos(x, lo).x, plot.bottom() + 4.0), Align2::CENTER_TOP, format!("{x:.0} m"), FontId::proportional(12.0), p.muted);
    }
    let ground_pts: Vec<Pos2> = ground.iter().map(|(x, z)| pos(*x, *z)).collect();
    let pipe_pts: Vec<Pos2> = ground.iter().map(|(x, z)| pos(*x, *z - depth)).collect();
    painter.add(egui::Shape::line(ground_pts, Stroke::new(2.0, GREEN)));
    painter.add(egui::Shape::line(pipe_pts, Stroke::new(2.0, CYAN)));
    // Legenda, în culorile liniilor.
    let mut at = plot.right_top() + Vec2::new(-4.0, 2.0);
    for (name, color) in [(pipe_name, CYAN), (ground_name, GREEN)] {
        let r = painter.text(at, Align2::RIGHT_TOP, name, FontId::proportional(12.0), p.ink2);
        let y = r.center().y;
        painter.line_segment([Pos2::new(r.left() - 22.0, y), Pos2::new(r.left() - 6.0, y)], Stroke::new(3.0, color));
        at.x = r.left() - 38.0;
    }
}

/// Un tronson de pe traseul profilului de presiune.
pub struct PressureLeg {
    pub name: String,
    pub length: f64,
    /// Cota terenului la capete.
    pub ground: (f64, f64),
    /// Cota piezometrică la capătul aval.
    pub head: f64,
    pub pressure: f64,
    pub low: bool,
}

/// Traseul de la rezervor: terenul, conducta îngropată și nivelul presiunii deasupra lor.
pub fn pressure_profile(ui: &mut Ui, start_head: f64, depth: f64, legs: &[PressureLeg], texts: [&str; 2], height: f32) {
    let p = pal(ui);
    let a = crate::theme::art(ui.ctx());
    let (resp, painter) = ui.allocate_painter(Vec2::new(ui.available_width(), height), Sense::hover());
    let r = resp.rect;
    let total: f64 = legs.iter().map(|l| l.length).sum::<f64>().max(1e-9);
    let all = || legs.iter().flat_map(|l| [l.ground.0, l.ground.1, l.head]).chain([start_head]);
    let (lo, hi) = (all().fold(f64::MAX, f64::min), all().fold(f64::MIN, f64::max));
    let span = (hi - lo).max(5.0);
    let (lo, hi) = (lo - span * 0.35, hi + span * 0.12);
    let plot = Rect::from_min_max(r.min + Vec2::new(12.0, 6.0), r.max - Vec2::new(24.0, 26.0));
    let at = |x: f64, z: f64| Pos2::new(plot.left() + (x / total) as f32 * plot.width(), plot.bottom() - ((z - lo) / (hi - lo)) as f32 * plot.height());

    let (mut x, mut ground, mut head) = (0.0, Vec::new(), vec![at(0.0, start_head)]);
    let mut ends = Vec::new();
    for l in legs {
        ground.push((x, l.ground.0));
        x += l.length;
        ground.push((x, l.ground.1));
        head.push(at(x, l.head));
        ends.push((x, l));
    }
    // Terenul umplut, pe fâșii (forma poate fi concavă).
    for w in ground.windows(2) {
        let quad = vec![at(w[0].0, w[0].1), at(w[1].0, w[1].1), at(w[1].0, lo), at(w[0].0, lo)];
        painter.add(egui::Shape::convex_polygon(quad, a.earth, Stroke::NONE));
    }
    let dy = (span * 0.02).max(depth);
    painter.add(egui::Shape::line(ground.iter().map(|g| at(g.0, g.1 - dy)).collect(), Stroke::new(4.0, a.water)));
    painter.extend(egui::Shape::dashed_line(&head, Stroke::new(2.5, p.accent), 9.0, 6.0));
    // Pe trasee cu multe tronsoane se scriu doar valorile care încap.
    let mut free = f32::MIN;
    for (i, (x, l)) in ends.iter().enumerate() {
        let (top, bottom) = (at(*x, l.head), at(*x, l.ground.1));
        let last = i + 1 == ends.len();
        painter.extend(egui::Shape::dashed_line(&[top, bottom], Stroke::new(1.2, p.accent), 3.0, 4.0));
        painter.circle_filled(top, 4.5, p.accent);
        if top.x - free < 96.0 && !last {
            continue;
        }
        let color = if l.low { p.warning } else { p.ink };
        painter.text(top.lerp(bottom, 0.45) - Vec2::new(9.0, 0.0), Align2::RIGHT_CENTER, format!("{} mH₂O", fmt(l.pressure, 1)), crate::widgets::medium(15.0), color);
        let align = if last { Align2::RIGHT_TOP } else { Align2::CENTER_TOP };
        painter.text(Pos2::new(top.x + if last { 20.0 } else { 0.0 }, plot.bottom() + 6.0), align, format!("{} · {} m", l.name, fmt(*x, 0)), FontId::proportional(13.0), p.muted);
        free = top.x;
    }
    let mid = head[0].lerp(head[1], 0.5);
    painter.text(Pos2::new((mid.x).max(plot.left() + 70.0), mid.y - 10.0), Align2::CENTER_BOTTOM, texts[0], FontId::proportional(14.0), p.ink2);
    painter.text(Pos2::new(plot.center().x, plot.bottom() - 10.0), Align2::CENTER_BOTTOM, texts[1], FontId::proportional(14.0), p.ink);
}
