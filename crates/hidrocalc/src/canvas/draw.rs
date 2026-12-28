//! Desenarea elementelor schemei (tronsoane, simboluri, grilă, pictogramele instrumentelor).

use super::*;

/// Pictograma unui instrument (≈14 px, centrată în `c`).
pub(super) fn paint_tool_icon(p: &egui::Painter, c: Pos2, tool: Tool, col: Color32) {
    let s = Stroke::new(1.4, col);
    let at = |x: f32, y: f32| c + Vec2::new(x, y);
    match tool {
        Tool::Select => {
            // cursor
            p.add(egui::Shape::convex_polygon(vec![at(-4.0, -6.0), at(-4.0, 5.0), at(-1.0, 2.0), at(2.0, 7.0), at(4.0, 5.5), at(1.0, 0.5), at(5.0, 0.5)], col, Stroke::NONE));
        }
        Tool::Tronson => {
            p.line_segment([at(-6.0, 5.0), at(6.0, -5.0)], s);
            p.circle_filled(at(-6.0, 5.0), 2.0, col);
            p.circle_filled(at(6.0, -5.0), 2.0, col);
        }
        Tool::Polyline => {
            p.line_segment([at(-6.0, 5.0), at(-1.0, -3.0)], s);
            p.line_segment([at(-1.0, -3.0), at(2.0, 3.0)], s);
            p.line_segment([at(2.0, 3.0), at(6.0, -5.0)], s);
            for (x, y) in [(-6.0, 5.0), (-1.0, -3.0), (2.0, 3.0), (6.0, -5.0)] {
                p.circle_filled(at(x, y), 1.8, col);
            }
        }
        Tool::Rezervor => {
            p.rect_stroke(Rect::from_center_size(c, Vec2::new(12.0, 11.0)), 2.0, s, egui::StrokeKind::Middle);
            p.line_segment([at(-6.0, -0.5), at(6.0, -0.5)], Stroke::new(1.0, col));
            p.line_segment([at(-4.0, 2.5), at(4.0, 2.5)], Stroke::new(1.0, col));
        }
        Tool::Sursa => {
            // picătură
            p.add(egui::Shape::convex_polygon(vec![at(0.0, -7.0), at(-4.0, 0.0), at(-3.0, 3.5), at(0.0, 5.5), at(3.0, 3.5), at(4.0, 0.0)], col, Stroke::NONE));
        }
        Tool::Hidrant => {
            p.rect_filled(Rect::from_center_size(at(0.0, 1.0), Vec2::new(5.0, 10.0)), 1.0, col);
            p.circle_filled(at(0.0, -5.0), 3.0, col);
            p.line_segment([at(-6.0, 0.0), at(6.0, 0.0)], Stroke::new(2.0, col));
        }
        Tool::CaminGrav => {
            p.circle_stroke(c, 6.0, s);
            p.line_segment([at(0.0, -2.5), at(0.0, 3.0)], Stroke::new(1.2, col));
            p.line_segment([at(-2.5, 1.0), at(0.0, 3.5)], Stroke::new(1.2, col));
            p.line_segment([at(2.5, 1.0), at(0.0, 3.5)], Stroke::new(1.2, col));
        }
        Tool::CaminAer => {
            p.circle_stroke(c, 6.0, s);
            p.circle_filled(c, 2.0, col);
        }
        Tool::Subsistem => {
            let r = Rect::from_center_size(c, Vec2::new(13.0, 10.0));
            for (a, b) in [(r.left_top(), r.right_top()), (r.right_top(), r.right_bottom()), (r.right_bottom(), r.left_bottom()), (r.left_bottom(), r.left_top())] {
                p.extend(egui::Shape::dashed_line(&[a, b], Stroke::new(1.3, col), 3.0, 2.0));
            }
        }
        Tool::Text => {
            p.text(c, egui::Align2::CENTER_CENTER, "T", egui::FontId::proportional(15.0), col);
        }
        Tool::Measure => {
            p.line_segment([at(-7.0, 3.0), at(7.0, -3.0)], s);
            for k in -2..=2 {
                let x = k as f32 * 3.0;
                p.line_segment([at(x, 1.0 - x * 0.43), at(x + 0.8, -1.0 - x * 0.43 - 0.3)], Stroke::new(1.0, col));
            }
        }
        Tool::Eraser => {
            p.add(egui::Shape::convex_polygon(vec![at(-6.0, 2.0), at(0.0, -5.0), at(6.0, 0.0), at(0.0, 7.0)], Color32::TRANSPARENT, s));
            p.line_segment([at(-2.5, 5.5), at(3.0, -1.0)], Stroke::new(1.0, col));
        }
    }
}

/// Grila de fundal: linii la fiecare `step` pixeli de ecran, aliniate la originea `o` a schemei.
/// Sub 6 px grila ar fi prea deasă și nu se mai desenează.
pub(super) fn draw_grid(painter: &egui::Painter, rect: Rect, o: Pos2, step: f32, color: Color32) {
    if step < 6.0 {
        return;
    }
    let mut x = rect.left() + (o.x - rect.left()).rem_euclid(step);
    while x < rect.right() {
        painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], Stroke::new(1.0, color));
        x += step;
    }
    let mut y = rect.top() + (o.y - rect.top()).rem_euclid(step);
    while y < rect.bottom() {
        painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0, color));
        y += step;
    }
}

/// Desenează un element al schemei. `sp` = lume → ecran; `sc` = mărimea simbolurilor pe ecran,
/// `vs` = factorul lor de vizibilitate, `z` = zoom. Etichetele tronsoanelor: [`draw_label`].
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_element(painter: &egui::Painter, cl: Colors, el: &SchemaElement, sel: bool, warn: bool, sp: impl Fn(Pos2) -> Pos2 + Copy, sc: f32, vs: f32, z: f32) {
    let (x, y) = (el.x as f32, el.y as f32);
    let off = Vec2::new(el.label_offset_x.unwrap_or(0.0) as f32, el.label_offset_y.unwrap_or(0.0) as f32);
    match el.kind {
        SchemaKind::Tronson => {
            let base = if warn { cl.red } else { parse_color(el.color.as_deref(), cl).unwrap_or(cl.tronson) };
            draw_tronson(painter, cl, el, sp, sc, base, sel);
        }
        SchemaKind::Rezervor | SchemaKind::Sursa => {
            let color = if el.kind == SchemaKind::Rezervor { cl.rezervor } else { cl.sub_brd };
            let (w, h) = (el.w.map_or(BOX_W, |v| v as f32) * vs, el.h.map_or(BOX_H, |v| v as f32) * vs);
            let r = Rect::from_min_max(sp(Pos2::new(x - w / 2.0, y - h)), sp(Pos2::new(x + w / 2.0, y)));
            let round = CornerRadius::same((r.width() * 0.22).min(40.0) as u8);
            painter.rect(r.expand(3.0 * sc), round, cl.casing, Stroke::NONE, egui::StrokeKind::Middle);
            painter.rect(r, round, color, if sel { Stroke::new(3.0 * sc, cl.snap) } else { Stroke::NONE }, egui::StrokeKind::Outside);
            paint_tank(painter, r.center(), r.width().min(r.height()) * 0.27, cl.casing, el.kind == SchemaKind::Sursa);
            node(painter, cl, sp(Pos2::new(x + w / 2.0, y)), sc);
            if let Some(l) = &el.label {
                painter.text(sp(Pos2::new(x, y + DOT_R * vs + 3.0) + off), Align2::CENTER_TOP, l, FontId::proportional(13.0 * sc), cl.ink);
            }
        }
        SchemaKind::Hidrant | SchemaKind::CaminGrav | SchemaKind::CaminAer => {
            let base = match el.kind {
                SchemaKind::Hidrant => cl.hidrant,
                SchemaKind::CaminGrav => cl.camin_g,
                _ => cl.camin_a,
            };
            let c = base;
            if sel {
                painter.circle_filled(sp(Pos2::new(x, y)), (el.r.map_or(CIRCLE_R, |v| v as f32) * vs) * z + 5.0 * sc, cl.snap);
            }
            let r = el.r.map_or(CIRCLE_R, |v| v as f32) * vs;
            let center = sp(Pos2::new(x, y));
            painter.circle(center, r * z, cl.bg, Stroke::new(2.0 * sc, c));
            for d in [Vec2::new(-r, 0.0), Vec2::new(r, 0.0), Vec2::new(0.0, -r), Vec2::new(0.0, r)] {
                painter.circle_filled(center + d * z, 2.5 * sc, c);
            }
            if let Some(l) = &el.label {
                painter.text(sp(Pos2::new(x, y + r + 3.0) + off), Align2::CENTER_TOP, l, FontId::proportional(11.0 * sc), c);
            }
        }
        SchemaKind::Subsistem => {
            let (w, h) = (el.w.map_or(SUB_W, |v| v as f32), el.h.map_or(SUB_H, |v| v as f32));
            let r = Rect::from_min_max(sp(Pos2::new(x - w / 2.0, y - h / 2.0)), sp(Pos2::new(x + w / 2.0, y + h / 2.0)));
            let brd = if sel { cl.selected } else { cl.sub_brd };
            painter.rect(r, CornerRadius::same((8.0 * z).min(40.0) as u8), cl.sub_fill, Stroke::new(2.0 * sc, brd), egui::StrokeKind::Middle);
            if let Some(l) = &el.label {
                painter.text(sp(Pos2::new(x, y - h / 2.0 + 8.0) + off), Align2::CENTER_TOP, l, FontId::proportional(11.0 * sc), brd);
            }
            for (pp, left) in sub_ports(el) {
                let s = sp(pp);
                painter.rect_filled(Rect::from_center_size(s, Vec2::splat(5.0 * sc)), 0.0, brd);
                let dx = if left { -8.0 } else { 8.0 } * sc;
                painter.line_segment([s, s + Vec2::new(dx, 0.0)], Stroke::new(1.5 * sc, brd));
            }
            let n = el.children.as_ref().map_or(0, |c| c.iter().filter(|e| e.kind == SchemaKind::Tronson).count());
            let msg = if n > 0 { format!("{n} tronson{}", if n > 1 { "e" } else { "" }) } else { "dublu-click pt. a edita".into() };
            painter.text(sp(Pos2::new(x, y + 6.0)), Align2::CENTER_CENTER, msg, FontId::proportional(9.0 * sc), cl.sub_text);
        }
        SchemaKind::Text => {
            if let Some(txt) = &el.text {
                let fs = el.font_size.unwrap_or(12.0) as f32 * sc;
                let c = if sel { cl.selected } else { parse_color(el.color.as_deref(), cl).unwrap_or(cl.tronson) };
                let r = painter.text(sp(Pos2::new(x, y) + off), Align2::LEFT_TOP, txt, FontId::proportional(fs), c);
                if sel {
                    painter.rect_stroke(r.expand(2.0), 0.0, Stroke::new(1.0, cl.selected), egui::StrokeKind::Outside);
                }
            }
        }
    }
}

/// Capătul unei conducte: punct alb cu contur.
fn node(painter: &egui::Painter, cl: Colors, at: Pos2, sc: f32) {
    painter.circle(at, 5.0 * sc, cl.casing, Stroke::new(2.4 * sc, cl.ink));
}

/// Pictograma rezervorului (cilindru) sau a sursei (picătură), cu raza `r`.
fn paint_tank(p: &egui::Painter, c: Pos2, r: f32, color: Color32, drop: bool) {
    let s = Stroke::new((r * 0.2).max(1.0), color);
    if drop {
        let pts = [(0.0, -1.25), (0.62, -0.35), (0.85, 0.3), (0.6, 0.85), (0.0, 1.1), (-0.6, 0.85), (-0.85, 0.3), (-0.62, -0.35)];
        p.add(Shape::convex_polygon(pts.iter().map(|q| c + Vec2::new(q.0, q.1) * r).collect(), color, Stroke::NONE));
        return;
    }
    let arc = |cy: f32, from: f32, to: f32| -> Vec<Pos2> {
        let at = |k: i32| (from + (to - from) * k as f32 / 16.0) * std::f32::consts::PI;
        (0..=16).map(|k| c + Vec2::new(at(k).cos() * 0.95, cy + at(k).sin() * 0.32) * r).collect()
    };
    p.add(Shape::closed_line(arc(-0.75, 0.0, 2.0), s));
    p.add(Shape::line(arc(0.8, 0.0, 1.0), s));
    for x in [-0.95, 0.95] {
        p.line_segment([c + Vec2::new(x, -0.75) * r, c + Vec2::new(x, 0.8) * r], s);
    }
}

pub(super) fn paint_undo_icon(p: &egui::Painter, c: Pos2, col: Color32, undo: bool) {
    let m = if undo { 1.0 } else { -1.0 };
    let at = |x: f32, y: f32| c + Vec2::new(x * m, y);
    let s = Stroke::new(1.6, col);
    let bow: Vec<Pos2> = std::iter::once(at(-6.0, -2.5))
        .chain((0..=10).map(|k| {
            let a = (-90.0 + 180.0 * k as f32 / 10.0).to_radians();
            at(2.0 + 4.5 * a.cos(), 2.0 + 4.5 * a.sin())
        }))
        .chain([at(-2.0, 6.5)])
        .collect();
    p.add(Shape::line(bow, s));
    p.add(Shape::line(vec![at(-2.5, -6.0), at(-6.0, -2.5), at(-2.5, 1.0)], s));
}

/// Rețeaua simplificată: conductele, nodurile și rezervorul, fără texte.
pub(super) fn sketch_elements(
    painter: &egui::Painter,
    cl: Colors,
    level: &[SchemaElement],
    sp: impl Fn(Pos2) -> Pos2,
    k: f32,
    color: impl Fn(&SchemaElement) -> Option<Color32>,
    strong: impl Fn(&SchemaElement) -> bool,
) {
    let pipes: Vec<(&SchemaElement, Vec<Pos2>)> =
        level.iter().filter(|e| e.kind == SchemaKind::Tronson).map(|e| (e, e.path().iter().map(|q| sp(Pos2::new(q.0 as f32, q.1 as f32))).collect())).collect();
    for casing in [true, false] {
        for (e, path) in &pipes {
            let w = if strong(e) { 6.5 } else { 3.6 } * k;
            let c = color(e).or_else(|| parse_color(e.color.as_deref(), cl)).unwrap_or(cl.tronson);
            let stroke = if casing { Stroke::new(w + 3.6 * k, cl.casing) } else { Stroke::new(w, c) };
            painter.add(Shape::line(path.clone(), stroke));
        }
    }
    for (_, path) in &pipes {
        for q in [path.first(), path.last()].into_iter().flatten() {
            painter.circle(*q, 3.4 * k, cl.casing, Stroke::new(1.7 * k, cl.ink));
        }
    }
    for e in level {
        let c = sp(Pos2::new(e.x as f32, e.y as f32));
        match e.kind {
            SchemaKind::Rezervor | SchemaKind::Sursa => {
                painter.circle(c, 11.0 * k, if e.kind == SchemaKind::Rezervor { cl.rezervor } else { cl.sub_brd }, Stroke::new(2.0 * k, cl.casing));
                paint_tank(painter, c, 5.0 * k, cl.casing, e.kind == SchemaKind::Sursa);
            }
            SchemaKind::Hidrant => {
                painter.circle(c, 4.5 * k, cl.hidrant, Stroke::new(1.5 * k, cl.casing));
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_tronson(painter: &egui::Painter, cl: Colors, el: &SchemaElement, sp: impl Fn(Pos2) -> Pos2, sc: f32, color: Color32, selected: bool) {
    let world: Vec<Pos2> = el.path().iter().map(|q| Pos2::new(q.0 as f32, q.1 as f32)).collect();
    if el.path_length() < 2.0 {
        return;
    }
    let path: Vec<Pos2> = world.iter().map(|q| sp(*q)).collect();
    let width = if selected { 8.0 } else { 4.6 } * sc;
    painter.add(Shape::line(path.clone(), Stroke::new(width + 4.0 * sc, cl.casing)));
    painter.add(Shape::line(path.clone(), Stroke::new(width, color)));
    for q in &path[1..path.len() - 1] {
        painter.circle_filled(*q, width * 0.62, color);
    }
    // Săgeata de sens, la mijlocul traseului.
    let (mid, dir) = path_middle(&path);
    let (s, side) = (ARROW_SZ * 0.62 * sc + width * 0.35, dir.rot90());
    painter.add(Shape::convex_polygon(vec![mid + dir * s, mid - dir * s * 0.7 + side * s * 0.85, mid - dir * s * 0.7 - side * s * 0.85], color, Stroke::new(1.6 * sc, cl.casing)));
    for q in [path[0], path[path.len() - 1]] {
        node(painter, cl, q, sc);
    }
}

/// Eticheta unui tronson: denumirea, diametrul și lungimea sau, dacă nu încap, doar denumirea.
/// Nu se scrie peste cele din `placed`; ca să apară, desenul se mărește.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_label(painter: &egui::Painter, cl: Colors, el: &SchemaElement, sp: impl Fn(Pos2) -> Pos2, sc: f32, vs: f32, mpp: f64, selected: bool, de: Option<f64>, placed: &mut Vec<Rect>) {
    let Some(label) = el.label.as_ref().filter(|_| el.path_length() >= 2.0) else { return };
    let path: Vec<Pos2> = el.path().iter().map(|q| sp(Pos2::new(q.0 as f32, q.1 as f32))).collect();
    let (mid, dir) = path_middle(&path);
    let off = Vec2::new(el.label_offset_x.unwrap_or(0.0) as f32, el.label_offset_y.unwrap_or(0.0) as f32);
    let shown = el.override_length.unwrap_or(el.path_length() * mpp);
    let full = match de.filter(|d| *d > 0.0) {
        Some(d) => format!("{label} · De {} · {}", w::fmt(d, 0), format_dist(shown)),
        None => format!("{label} · {}", format_dist(shown)),
    };
    // O conductă scurtă pe ecran are doar denumirea: eticheta întreagă ar acoperi vecinele.
    let length: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    for (text, whole) in [(full, true), (label.clone(), false)] {
        let galley = painter.layout_no_wrap(text, w::medium(13.0 * sc), Color32::WHITE);
        let size = galley.size() + Vec2::new(18.0, 9.0) * sc;
        let at = mid + label_shift(dir, size.x / 2.0 / sc) * sc + off * (sc / vs);
        let r = Rect::from_center_size(at, size);
        if !selected && (whole && length < size.x * 0.5 || placed.iter().any(|o| o.intersects(r))) {
            continue;
        }
        painter.rect(r, CornerRadius::same((7.0 * sc).min(60.0) as u8), if selected { rgb(0x1F5F99) } else { cl.pill }, Stroke::NONE, egui::StrokeKind::Inside);
        painter.galley(r.min + Vec2::new(9.0, 4.5) * sc, galley, Color32::WHITE);
        placed.push(r);
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// În rețelele dese etichetele nu se calcă; cea aleasă apare oricum.
    #[test]
    fn labels_do_not_overlap() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let mut placed = Vec::new();
            for i in 0..40 {
                let y = i as f64 * 6.0;
                let el = SchemaElement { kind: SchemaKind::Tronson, x: 0.0, y, x2: Some(300.0), y2: Some(y), label: Some(format!("Tr{i}")), ..Default::default() };
                draw_label(ui.painter(), Colors::new(false), &el, |q| q, 1.0, 1.0, 0.26, false, Some(110.0), &mut placed);
            }
            assert!(placed.len() > 3 && placed.len() < 40, "{}", placed.len());
            assert!(placed.iter().enumerate().all(|(i, a)| placed[i + 1..].iter().all(|b| !a.intersects(*b))));
            let n = placed.len();
            let el = SchemaElement { kind: SchemaKind::Tronson, x2: Some(300.0), y2: Some(0.0), label: Some("Ales".into()), ..Default::default() };
            draw_label(ui.painter(), Colors::new(false), &el, |q| q, 1.0, 1.0, 0.26, true, None, &mut placed);
            assert_eq!(placed.len(), n + 1);
        });
        out.textures_delta.clear();
    }
}
