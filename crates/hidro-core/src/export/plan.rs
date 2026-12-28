//! Planșa de tipărit: planul rețelei pe format A3, la o scară rotundă, cu cartuș, legendă și nord.

use super::pdf::{Align, Font, Pdf, Rgb};
use super::Tr;
use crate::model::{ProjectData, SchemaElement, SchemaKind};
use crate::schema::{meters_per_px, section_for, BOX_H, BOX_W, SUB_H, SUB_W};
use serde_json::Value;

const W: f64 = 420.0;
const H: f64 = 297.0;
const MARGIN: f64 = 10.0;
/// Marginea din stânga, pentru îndosariere.
const BINDING: f64 = 20.0;
const TITLE_W: f64 = 180.0;
const TITLE_H: f64 = 56.0;

const SCALES: [f64; 13] = [100.0, 200.0, 250.0, 500.0, 1000.0, 2000.0, 2500.0, 5000.0, 10_000.0, 20_000.0, 25_000.0, 50_000.0, 100_000.0];

const INK: Rgb = (27, 30, 33);
const MUTED: Rgb = (83, 90, 97);
const PIPE: Rgb = (31, 63, 91);
const HYDRANT: Rgb = (163, 67, 60);

/// Cea mai mare scară standard la care desenul (în metri) încape în zona dată (în mm).
fn choose_scale(w_m: f64, h_m: f64, w_mm: f64, h_mm: f64) -> f64 {
    let need = (w_m * 1000.0 / w_mm).max(h_m * 1000.0 / h_mm);
    SCALES.into_iter().find(|s| *s >= need).unwrap_or_else(|| (need / 10_000.0).ceil() * 10_000.0)
}

/// Grosimea liniei după diametrul exterior [mm pe hârtie].
fn pipe_width(de: f64) -> f64 {
    0.35 + (de / 400.0).clamp(0.0, 1.0) * 0.9
}

/// `None` dacă schema e goală.
pub fn export(p: &ProjectData, today: &str, t: Tr) -> Option<Result<Vec<u8>, String>> {
    let els: Vec<&SchemaElement> = p.network_schema.iter().collect();
    let pts: Vec<(f64, f64)> = els.iter().flat_map(|e| if e.kind == SchemaKind::Tronson { e.path() } else { vec![(e.x, e.y)] }).collect();
    if pts.is_empty() {
        return None;
    }
    Some(draw(p, &els, &pts, today, t))
}

fn draw(p: &ProjectData, els: &[&SchemaElement], pts: &[(f64, f64)], today: &str, t: Tr) -> Result<Vec<u8>, String> {
    let ratio = p.network_canvas_settings.get("scaleRatio").and_then(Value::as_f64).unwrap_or(1000.0);
    let m = meters_per_px(ratio);
    let (x0, x1) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.0), b.max(q.0)));
    let (y0, y1) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.1), b.max(q.1)));
    // Zona desenului: tot chenarul, mai puțin banda de jos cu cartușul și legenda.
    let (ax, ay) = (BINDING + 12.0, MARGIN + 14.0);
    let (aw, ah) = (W - MARGIN - 12.0 - ax, H - MARGIN - TITLE_H - 10.0 - ay);
    let scale = choose_scale((x1 - x0) * m, (y1 - y0) * m, aw, ah);
    let k = m * 1000.0 / scale;
    let (cx, cy) = (ax + aw / 2.0, ay + ah / 2.0);
    let at = |x: f64, y: f64| (cx + (x - (x0 + x1) / 2.0) * k, cy + (y - (y0 + y1) / 2.0) * k);

    let mut d = Pdf::new()?;
    d.page(W, H);
    d.rect(BINDING, MARGIN, W - BINDING - MARGIN, H - 2.0 * MARGIN, None, Some((0.7, INK)));

    let mut sizes: Vec<f64> = Vec::new();
    let mut unsized_pipes = false;
    // Locurile ocupate de etichete: una care ar cădea peste alta nu se mai scrie.
    let mut placed: Vec<[f64; 4]> = Vec::new();
    for e in els.iter().filter(|e| e.kind == SchemaKind::Tronson) {
        let sec = section_for(e, &p.network_sections);
        let de = sec.map_or(0.0, |s| s.d_std_ext);
        unsized_pipes |= de <= 0.0;
        if de > 0.0 && !sizes.contains(&de) {
            sizes.push(de);
        }
        let path: Vec<(f64, f64)> = e.path().into_iter().map(|(x, y)| at(x, y)).collect();
        d.polyline(&path, pipe_width(de), 0.0, PIPE);
        // Eticheta stă lângă mijlocul celui mai lung segment, dacă e loc pentru ea.
        let Some(seg) = path.windows(2).max_by(|a, b| dist(a[0], a[1]).total_cmp(&dist(b[0], b[1]))) else { continue };
        let len = sec.map_or(e.path_length() * m, |s| s.length);
        let name = e.label.as_deref().unwrap_or("");
        let len = format!("{len:.1}").replace('.', &t("export.decimal", &[]));
        let text = if de > 0.0 { format!("{name} · De {de} · {len} m") } else { format!("{name} · {len} m") };
        let (mx, my) = ((seg[0].0 + seg[1].0) / 2.0, (seg[0].1 + seg[1].1) / 2.0);
        let (dx, dy) = (seg[1].0 - seg[0].0, seg[1].1 - seg[0].1);
        let w = d.width(&text, Font::Regular, 7.0);
        // Lângă conductele abrupte eticheta stă în dreapta; la celelalte deasupra, destul de sus
        // cât să nu taie linia.
        let left = if dx.abs() >= dy.abs() { (mx - w / 2.0, my - 1.4 - (dy / dx).abs() * w / 2.0) } else { (mx + 1.6, my + 0.9) };
        let area = [left.0, left.1 - 2.6, left.0 + w, left.1 + 0.8];
        let free = !placed.iter().any(|o: &[f64; 4]| area[0] < o[2] && o[0] < area[2] && area[1] < o[3] && o[1] < area[3]);
        if dist(seg[0], seg[1]) > 4.0 && free {
            placed.push(area);
            d.text(left.0, left.1, &text, Font::Regular, 7.0, Align::Left, INK);
        }
    }
    for e in els {
        let (x, y) = at(e.x, e.y);
        match e.kind {
            SchemaKind::Tronson => {}
            SchemaKind::Text => d.text(x, y + 2.0, e.text.as_deref().unwrap_or(""), Font::Regular, 8.0, Align::Left, INK),
            SchemaKind::Subsistem => {
                let (w, h) = (e.w.unwrap_or(SUB_W) * k, e.h.unwrap_or(SUB_H) * k);
                d.rect(x - w / 2.0, y - h / 2.0, w, h, Some((241, 244, 243)), Some((0.3, MUTED)));
                d.text(x, y + 1.0, e.label.as_deref().unwrap_or(""), Font::Medium, 8.0, Align::Center, INK);
            }
            kind => {
                // La scară mare simbolul rezervorului ar fi mai mic decât un punct: are minimum 6 mm.
                let shift = if matches!(kind, SchemaKind::Rezervor | SchemaKind::Sursa) { (e.w.unwrap_or(BOX_W).min(e.h.unwrap_or(BOX_H)) * k / 2.0).min(3.0) } else { 0.0 };
                symbol(&mut d, kind, x, y - shift);
                d.text(x + 3.2, y - 2.6, e.label.as_deref().unwrap_or(""), Font::Regular, 7.0, Align::Left, MUTED);
            }
        }
    }

    north(&mut d, W - MARGIN - 16.0, MARGIN + 20.0, p.network_canvas_settings.get("mapRotation").and_then(Value::as_f64).unwrap_or(0.0));
    scale_bar(&mut d, W - MARGIN - 70.0, H - MARGIN - TITLE_H - 6.0, scale);
    legend(&mut d, els, &mut sizes, unsized_pipes, t);
    title_block(&mut d, p, scale, today, t);
    d.finish()
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn symbol(d: &mut Pdf, kind: SchemaKind, x: f64, y: f64) {
    let white = Some((255, 255, 255));
    match kind {
        SchemaKind::Rezervor | SchemaKind::Sursa => {
            d.rect(x - 3.0, y - 3.0, 6.0, 6.0, white, Some((0.5, PIPE)));
            d.text(x, y + 1.4, if kind == SchemaKind::Rezervor { "R" } else { "S" }, Font::Medium, 9.0, Align::Center, INK);
        }
        SchemaKind::Hidrant => {
            d.circle(x, y, 1.5, white, Some((0.4, HYDRANT)));
            d.circle(x, y, 0.6, Some(HYDRANT), None);
        }
        _ => {
            d.rect(x - 1.3, y - 1.3, 2.6, 2.6, white, Some((0.4, INK)));
            if kind == SchemaKind::CaminAer {
                d.line(x - 1.3, y + 1.3, x + 1.3, y - 1.3, 0.3, INK);
            }
        }
    }
}

/// Săgeata nordului; `rotation` = rotirea hărții față de desen, în grade.
fn north(d: &mut Pdf, x: f64, y: f64, rotation: f64) {
    let (s, c) = rotation.to_radians().sin_cos();
    let p = |dx: f64, dy: f64| (x + dx * c - dy * s, y + dx * s + dy * c);
    d.polygon(&[p(0.0, -9.0), p(3.2, 6.0), p(0.0, 3.0)], Some(INK), None);
    d.polygon(&[p(0.0, -9.0), p(-3.2, 6.0), p(0.0, 3.0)], None, Some((0.3, INK)));
    let (tx, ty) = p(0.0, -12.0);
    d.text(tx, ty + 1.4, "N", Font::Medium, 11.0, Align::Center, INK);
}

fn scale_bar(d: &mut Pdf, x: f64, y: f64, scale: f64) {
    // Patru diviziuni de 10 mm pe hârtie.
    for i in 0..4 {
        let fill = if i % 2 == 0 { INK } else { (255, 255, 255) };
        d.rect(x + i as f64 * 10.0, y, 10.0, 1.4, Some(fill), Some((0.2, INK)));
    }
    let meters = scale * 0.01;
    d.text(x, y - 1.0, "0", Font::Regular, 7.0, Align::Center, INK);
    d.text(x + 20.0, y - 1.0, &format!("{}", meters * 2.0), Font::Regular, 7.0, Align::Center, INK);
    d.text(x + 40.0, y - 1.0, &format!("{} m", meters * 4.0), Font::Regular, 7.0, Align::Center, INK);
}

fn legend(d: &mut Pdf, els: &[&SchemaElement], sizes: &mut [f64], unsized_pipes: bool, t: Tr) {
    let (x, top) = (BINDING + 6.0, H - MARGIN - TITLE_H);
    d.text(x, top + 6.0, &t("export.plan.legend", &[]), Font::Medium, 10.0, Align::Left, INK);
    let mut row = 0;
    let mut place = |d: &mut Pdf, text: &str, draw: &dyn Fn(&mut Pdf, f64, f64)| {
        // Șase rânduri pe coloană, câte trei coloane.
        let (cx, cy) = (x + (row / 6) as f64 * 62.0, top + 14.0 + (row % 6) as f64 * 7.0);
        if row < 18 {
            draw(d, cx + 5.0, cy - 1.2);
            d.text(cx + 13.0, cy, text, Font::Regular, 8.0, Align::Left, INK);
        }
        row += 1;
    };
    for (kind, key) in [(SchemaKind::Rezervor, "reservoir"), (SchemaKind::Sursa, "source"), (SchemaKind::Hidrant, "hydrant"), (SchemaKind::CaminGrav, "manhole"), (SchemaKind::CaminAer, "airManhole")]
    {
        if els.iter().any(|e| e.kind == kind) {
            place(d, &t(&format!("export.plan.{key}"), &[]), &|d, x, y| symbol(d, kind, x, y));
        }
    }
    sizes.sort_by(f64::total_cmp);
    for de in sizes.iter() {
        place(d, &t("export.plan.pipe", &[("de", &de.to_string())]), &|d, x, y| d.line(x - 5.0, y, x + 5.0, y, pipe_width(*de), PIPE));
    }
    if unsized_pipes {
        place(d, &t("export.plan.pipeUnsized", &[]), &|d, x, y| d.line(x - 5.0, y, x + 5.0, y, pipe_width(0.0), PIPE));
    }
}

fn title_block(d: &mut Pdf, p: &ProjectData, scale: f64, today: &str, t: Tr) {
    let (x, y) = (W - MARGIN - TITLE_W, H - MARGIN - TITLE_H);
    let g = &p.general;
    d.rect(x, y, TITLE_W, TITLE_H, Some((255, 255, 255)), Some((0.7, INK)));
    let place = [g.locality.as_str(), g.county.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
    let rows = [("project", g.name.as_str()), ("place", place.as_str()), ("beneficiary", g.beneficiary.as_str()), ("designer", g.designer.as_str())];
    let row_h = 8.5;
    for (i, (key, value)) in rows.into_iter().enumerate() {
        let ry = y + i as f64 * row_h;
        d.line(x, ry + row_h, x + TITLE_W, ry + row_h, 0.25, INK);
        d.text(x + 2.0, ry + 5.6, &t(&format!("export.plan.{key}"), &[]), Font::Regular, 7.5, Align::Left, MUTED);
        // Un nume prea lung se scrie mai mic, nu iese din cartuș.
        let size = (10.0 * (TITLE_W - 36.0) / d.width(value, Font::Medium, 10.0).max(1.0)).clamp(5.0, 10.0);
        d.text(x + 32.0, ry + 5.8, value, Font::Medium, size, Align::Left, INK);
    }
    d.line(x + 30.0, y, x + 30.0, y + 4.0 * row_h, 0.25, INK);
    let by = y + 4.0 * row_h;
    let widths = [84.0, 32.0, 32.0, 32.0];
    let cells = [("sheet", t("export.plan.title", &[])), ("scale", format!("1:{scale}")), ("date", today.to_string()), ("number", "1".to_string())];
    let mut cx = x;
    for (w, (key, value)) in widths.into_iter().zip(cells) {
        d.rect(cx, by, w, TITLE_H - 4.0 * row_h, None, Some((0.25, INK)));
        d.text(cx + 2.0, by + 5.0, &t(&format!("export.plan.{key}"), &[]), Font::Regular, 7.0, Align::Left, MUTED);
        let size = (11.0 * (w - 4.0) / d.width(&value, Font::Medium, 11.0).max(1.0)).clamp(5.0, 11.0);
        d.text(cx + 2.0, by + 14.0, &value, Font::Medium, size, Align::Left, INK);
        cx += w;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_is_the_largest_standard_one_that_fits() {
        assert_eq!(choose_scale(300.0, 100.0, 370.0, 200.0), 1000.0);
        assert_eq!(choose_scale(371.0, 100.0, 370.0, 200.0), 2000.0);
        assert_eq!(choose_scale(0.0, 0.0, 370.0, 200.0), 100.0);
        assert_eq!(choose_scale(80_000.0, 10.0, 370.0, 200.0), 220_000.0);
        let tr = |k: &str, _: &[(&str, &str)]| k.to_string();
        let mut p = ProjectData::default();
        assert!(export(&p, "azi", &tr).is_none());
        p.network_schema = vec![SchemaElement { kind: SchemaKind::Hidrant, ..Default::default() }];
        assert!(export(&p, "azi", &tr).unwrap().unwrap().starts_with(b"%PDF"));
    }
}
