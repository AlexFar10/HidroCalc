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
/// `vs` = factorul lor de vizibilitate, `z` = zoom, `q` = debitul de calcul al tronsonului.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_element(painter: &egui::Painter, cl: Colors, el: &SchemaElement, sel: bool, q: Option<f64>, warn: bool, sp: impl Fn(Pos2) -> Pos2 + Copy, sc: f32, vs: f32, z: f32, mpp: f64) {
    let (x, y) = (el.x as f32, el.y as f32);
    let off = Vec2::new(el.label_offset_x.unwrap_or(0.0) as f32, el.label_offset_y.unwrap_or(0.0) as f32);
    match el.kind {
        SchemaKind::Tronson => {
            let base = if warn { cl.red } else { parse_color(el.color.as_deref(), cl).unwrap_or(cl.tronson) };
            draw_tronson(painter, cl, el, sp, sc, vs, z, mpp, if sel { cl.selected } else { base }, sel, q, off);
        }
        SchemaKind::Rezervor | SchemaKind::Sursa => {
            let color = if sel {
                cl.selected
            } else if el.kind == SchemaKind::Rezervor {
                cl.red
            } else {
                cl.tronson
            };
            let (w, h) = (el.w.map_or(BOX_W, |v| v as f32) * vs, el.h.map_or(BOX_H, |v| v as f32) * vs);
            let r = Rect::from_min_max(sp(Pos2::new(x - w / 2.0, y - h)), sp(Pos2::new(x + w / 2.0, y)));
            painter.rect_filled(r, 0.0, cl.bg);
            painter.rect_stroke(r, 0.0, Stroke::new(2.0 * sc, color), egui::StrokeKind::Middle);
            let letter = if el.kind == SchemaKind::Rezervor { "R" } else { "S" };
            painter.text(r.center(), Align2::CENTER_CENTER, letter, FontId::proportional((h * 0.55 * z).max(4.0)), cl.tronson);
            painter.circle_filled(sp(Pos2::new(x + w / 2.0, y)), DOT_R * sc, color);
            if let Some(l) = &el.label {
                painter.text(sp(Pos2::new(x, y + DOT_R * vs + 3.0) + off), Align2::CENTER_TOP, l, FontId::proportional(13.0 * sc), color);
            }
        }
        SchemaKind::Hidrant | SchemaKind::CaminGrav | SchemaKind::CaminAer => {
            let base = match el.kind {
                SchemaKind::Hidrant => cl.red,
                SchemaKind::CaminGrav => cl.camin_g,
                _ => cl.camin_a,
            };
            let c = if sel { cl.selected } else { base };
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

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_tronson(
    painter: &egui::Painter,
    cl: Colors,
    el: &SchemaElement,
    sp: impl Fn(Pos2) -> Pos2,
    sc: f32,
    vs: f32,
    zoom: f32,
    mpp: f64,
    color: Color32,
    selected: bool,
    q: Option<f64>,
    off: Vec2,
) {
    let a = Pos2::new(el.x as f32, el.y as f32);
    let (ex, ey) = end_of(el);
    let b = Pos2::new(ex, ey);
    let d = b - a;
    let len = d.length();
    if len < 2.0 {
        return;
    }
    let (sa, sb) = (sp(a), sp(b));
    let path: Vec<Pos2> = el.path().iter().map(|q| Pos2::new(q.0 as f32, q.1 as f32)).collect();
    for w in path.windows(2) {
        painter.line_segment([sp(w[0]), sp(w[1])], Stroke::new(2.0 * sc, color));
    }
    for q in &path[1..path.len() - 1] {
        painter.circle_filled(sp(*q), 3.0 * sc, color);
    }
    // Săgeata de sens, la mijlocul celui mai lung segment
    let seg = path.windows(2).max_by(|x, y| x[0].distance(x[1]).total_cmp(&y[0].distance(y[1]))).map_or([a, b], |w| [w[0], w[1]]);
    let mid = sp(seg[0]).lerp(sp(seg[1]), 0.5);
    let sd = seg[1] - seg[0];
    let ang = sd.y.atan2(sd.x);
    let s = ARROW_SZ * sc;
    let sp6 = std::f32::consts::PI / 6.0;
    let p1 = mid - Vec2::new((ang - sp6).cos(), (ang - sp6).sin()) * s;
    let p2 = mid - Vec2::new((ang + sp6).cos(), (ang + sp6).sin()) * s;
    painter.add(Shape::convex_polygon(vec![mid, p1, p2], color, Stroke::NONE));
    painter.circle_filled(sa, DOT_R * sc, color);
    painter.circle_filled(sb, DOT_R * sc, color);

    if let Some(label) = &el.label {
        let perp = Vec2::new(-d.y / len, d.x / len);
        let step = 15.0 * vs;
        let wmid = a + d / 2.0;
        let name_pos = sp(wmid + perp * step + off);
        let dim_pos = sp(wmid - perp * step + off);
        let shown = el.override_length.unwrap_or(el.path_length() * mpp);
        let name_color = if selected { cl.selected } else { parse_color(el.color.as_deref(), cl).unwrap_or(cl.tr_label) };
        // Textul e orizontal: pe tronsoane verticale îl aliniem dinspre linie spre exterior.
        let side = |v: f32| {
            if perp.x.abs() > 0.7 {
                if v < 0.0 {
                    Align2::RIGHT_CENTER
                } else {
                    Align2::LEFT_CENTER
                }
            } else {
                Align2::CENTER_CENTER
            }
        };
        painter.text(name_pos, side(perp.x), label, FontId::proportional(13.0 * sc), name_color);
        painter.text(dim_pos, side(-perp.x), format_dist(shown), FontId::proportional(12.0 * sc), if selected { cl.selected } else { cl.tronson });
        if let Some(q) = q.filter(|q| *q > 0.0) {
            // Pe tronsoanele aproape verticale, Q stă sub nume (textul e orizontal).
            let q_pos = if perp.x.abs() > 0.7 { name_pos + Vec2::new(0.0, 14.0 * sc) } else { sp(wmid + perp * step * 2.0 + off) };
            let align = if perp.x.abs() > 0.7 {
                if perp.x < 0.0 {
                    Align2::RIGHT_CENTER
                } else {
                    Align2::LEFT_CENTER
                }
            } else {
                Align2::CENTER_CENTER
            };
            painter.text(q_pos, align, format!("Q={q:.2} l/s"), FontId::proportional(11.0 * sc), cl.q);
        }
    }
    let _ = zoom;
}
