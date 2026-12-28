//! Geometria elementelor: puncte de legătură, atingere, mânere, etichete, ajutoare.

use super::*;

pub(super) fn parse_color(s: Option<&str>, cl: Colors) -> Option<Color32> {
    let h = s?.strip_prefix('#')?;
    let col = (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok().map(rgb)).flatten()?;
    // Culoarea implicită (aproape negru) urmează tema, ca să se vadă și pe fundal închis.
    Some(if col == rgb(0x1A1A1A) { cl.tronson } else { col })
}

pub(super) fn end_of(el: &SchemaElement) -> (f32, f32) {
    (el.x2.unwrap_or(el.x) as f32, el.y2.unwrap_or(el.y) as f32)
}

pub(super) fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 == 0.0 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

pub(super) fn sub_ports(el: &SchemaElement) -> Vec<(Pos2, bool)> {
    schema::subsystem_ports(el).into_iter().map(|(x, y, left)| (Pos2::new(x as f32, y as f32), left)).collect()
}

/// Punctele la care se pot lega capetele tronsoanelor.
pub(super) fn connection_points(el: &SchemaElement) -> Vec<Pos2> {
    let (x, y) = (el.x as f32, el.y as f32);
    match el.kind {
        SchemaKind::Tronson => {
            let (ex, ey) = end_of(el);
            vec![Pos2::new(x, y), Pos2::new(ex, ey)]
        }
        SchemaKind::Text => vec![],
        SchemaKind::Subsistem => sub_ports(el).into_iter().map(|p| p.0).collect(),
        SchemaKind::Rezervor | SchemaKind::Sursa => vec![Pos2::new(x + el.w.map_or(BOX_W, |v| v as f32) / 2.0, y)],
        SchemaKind::Hidrant | SchemaKind::CaminGrav | SchemaKind::CaminAer => {
            let r = el.r.map_or(CIRCLE_R, |v| v as f32);
            vec![Pos2::new(x - r, y), Pos2::new(x + r, y), Pos2::new(x, y - r), Pos2::new(x, y + r)]
        }
    }
}

pub(super) fn hit_test(el: &SchemaElement, p: Pos2, t: f32) -> Option<Hit> {
    let (x, y) = (el.x as f32, el.y as f32);
    match el.kind {
        SchemaKind::Tronson => {
            let (ex, ey) = end_of(el);
            if p.distance(Pos2::new(x, y)) < t * 1.8 {
                Some(Hit::Start)
            } else if p.distance(Pos2::new(ex, ey)) < t * 1.8 {
                Some(Hit::End)
            } else if el.path().windows(2).any(|w| dist_to_segment(p, Pos2::new(w[0].0 as f32, w[0].1 as f32), Pos2::new(w[1].0 as f32, w[1].1 as f32)) < t) {
                Some(Hit::Body)
            } else {
                None
            }
        }
        SchemaKind::Rezervor | SchemaKind::Sursa => {
            let (w, h) = (el.w.map_or(BOX_W, |v| v as f32), el.h.map_or(BOX_H, |v| v as f32));
            let r = Rect::from_min_size(Pos2::new(x - w / 2.0, y - h), Vec2::new(w, h));
            (r.contains(p) || p.distance(Pos2::new(x, y)) < t).then_some(Hit::Body)
        }
        SchemaKind::Hidrant | SchemaKind::CaminGrav | SchemaKind::CaminAer => (p.distance(Pos2::new(x, y)) < el.r.map_or(CIRCLE_R, |v| v as f32) + t).then_some(Hit::Body),
        SchemaKind::Text => {
            let fs = el.font_size.unwrap_or(12.0) as f32;
            ((p.x - x).abs() < 60.0 && p.y >= y - 4.0 && p.y <= y + fs + 4.0).then_some(Hit::Body)
        }
        SchemaKind::Subsistem => {
            let (w, h) = (el.w.map_or(SUB_W, |v| v as f32), el.h.map_or(SUB_H, |v| v as f32));
            Rect::from_center_size(Pos2::new(x, y), Vec2::new(w, h)).contains(p).then_some(Hit::Body)
        }
    }
}

/// Dreptunghiul care cuprinde elementele (fără etichete); `None` dacă nu e niciunul.
pub(super) fn bounds(level: &[SchemaElement]) -> Option<Rect> {
    let mut r = Rect::NOTHING;
    for e in level {
        let c = Pos2::new(e.x as f32, e.y as f32);
        r.extend_with(c);
        let size = |w: f32, h: f32| Vec2::new(e.w.map_or(w, |v| v as f32), e.h.map_or(h, |v| v as f32));
        match e.kind {
            SchemaKind::Tronson => e.path().iter().for_each(|q| r.extend_with(Pos2::new(q.0 as f32, q.1 as f32))),
            SchemaKind::Rezervor | SchemaKind::Sursa => {
                let s = size(BOX_W, BOX_H);
                r = r.union(Rect::from_min_max(c - Vec2::new(s.x / 2.0, s.y), c + Vec2::new(s.x / 2.0, 20.0)));
            }
            SchemaKind::Subsistem => r = r.union(Rect::from_center_size(c, size(SUB_W, SUB_H))),
            _ => {}
        }
    }
    r.is_finite().then_some(r)
}

/// Zoom-ul și deplasarea (față de colțul lui `rect`) care arată tot dreptunghiul `bb`.
pub(super) fn fit_view(bb: Rect, rect: Rect) -> (f32, Vec2) {
    let zoom = (rect.width() / bb.width().max(1.0)).min(rect.height() / bb.height().max(1.0)).clamp(ZOOM_MIN, 4.0);
    (zoom, rect.size() / 2.0 - bb.center().to_vec2() * zoom)
}

/// Mijlocul traseului (după lungime) și direcția segmentului pe care se află.
pub(super) fn path_middle(path: &[Pos2]) -> (Pos2, Vec2) {
    let mut left = path.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>() / 2.0;
    for w in path.windows(2) {
        let len = w[0].distance(w[1]);
        if left <= len && len > 0.0 {
            return (w[0].lerp(w[1], left / len), (w[1] - w[0]) / len);
        }
        left -= len;
    }
    (path.first().copied().unwrap_or_default(), Vec2::new(1.0, 0.0))
}

/// Distanța de la conductă la centrul etichetei ei, în unități de simbol: deasupra traseelor
/// orizontale, în dreapta celor verticale (`half` = jumătate din lățimea etichetei).
pub(super) fn label_shift(dir: Vec2, half: f32) -> Vec2 {
    if dir.y.abs() > 0.75 {
        Vec2::new(half + 14.0, 0.0)
    } else {
        // Pe trasee oblice eticheta se depărtează cât să nu acopere linia.
        Vec2::new(0.0, -(24.0 + half * (dir.y / dir.x.abs().max(0.3)).abs() * 0.55))
    }
}

/// Poziția etichetei (în coordonate lume), pentru tragerea ei.
pub(super) fn label_pos(el: &SchemaElement, vs: f32) -> Option<Pos2> {
    let (x, y) = (el.x as f32, el.y as f32);
    let off = Vec2::new(el.label_offset_x.unwrap_or(0.0) as f32, el.label_offset_y.unwrap_or(0.0) as f32);
    let label = el.label.as_ref()?;
    Some(match el.kind {
        SchemaKind::Tronson => {
            let path: Vec<Pos2> = el.path().iter().map(|q| Pos2::new(q.0 as f32, q.1 as f32)).collect();
            let (mid, dir) = path_middle(&path);
            // Lățimea aproximativă: numele, diametrul și lungimea.
            mid + label_shift(dir, (label.chars().count() + 18) as f32 * 3.6) * vs + off
        }
        SchemaKind::Rezervor | SchemaKind::Sursa => Pos2::new(x, y + DOT_R * vs + 3.0 + 6.0 * vs) + off,
        SchemaKind::Hidrant | SchemaKind::CaminGrav | SchemaKind::CaminAer => Pos2::new(x, y + el.r.map_or(CIRCLE_R, |v| v as f32) * vs + 3.0 + 6.0 * vs) + off,
        SchemaKind::Subsistem => Pos2::new(x, y - el.h.map_or(SUB_H, |v| v as f32) / 2.0 + 14.0) + off,
        SchemaKind::Text => return None,
    })
}

/// Mânerul de redimensionare (coordonate lume): colțul dreapta-sus al cutiilor,
/// vârful cercurilor. `vs` = factorul de vizibilitate al simbolurilor.
pub(super) fn resize_handle(el: &SchemaElement, vs: f32) -> Option<Pos2> {
    let (x, y) = (el.x as f32, el.y as f32);
    match el.kind {
        SchemaKind::Rezervor | SchemaKind::Sursa => {
            let (w, h) = (el.w.map_or(BOX_W, |v| v as f32) * vs, el.h.map_or(BOX_H, |v| v as f32) * vs);
            Some(Pos2::new(x + w / 2.0, y - h))
        }
        SchemaKind::Hidrant | SchemaKind::CaminGrav | SchemaKind::CaminAer => Some(Pos2::new(x, y - el.r.map_or(CIRCLE_R, |v| v as f32) * vs)),
        _ => None,
    }
}

/// Aplică poziția mânerului tras: dimensiunile noi ale simbolului (minim 20 / 5 px).
pub(super) fn apply_resize(el: &mut SchemaElement, to: Pos2, vs: f32) {
    let (x, y) = (el.x as f32, el.y as f32);
    match el.kind {
        SchemaKind::Rezervor | SchemaKind::Sursa => {
            el.w = Some(((to.x - x) * 2.0 / vs).max(20.0) as f64);
            el.h = Some(((y - to.y) / vs).max(20.0) as f64);
        }
        SchemaKind::Hidrant | SchemaKind::CaminGrav | SchemaKind::CaminAer => el.r = Some(((y - to.y) / vs).max(5.0) as f64),
        _ => {}
    }
}

/// Punctele de reper ale unui element (pentru selecția cu dreptunghi și lipire).
pub(super) fn anchor_points(el: &SchemaElement) -> Vec<Pos2> {
    let mut v = vec![Pos2::new(el.x as f32, el.y as f32)];
    if el.kind == SchemaKind::Tronson {
        let (ex, ey) = end_of(el);
        v.push(Pos2::new(ex, ey));
    }
    v
}

/// Punctul de reper al unui element: mijlocul tronsonului sau poziția simbolului.
pub(super) fn ref_point(el: &SchemaElement) -> Pos2 {
    let pts = anchor_points(el);
    Rect::from_points(&pts).center()
}

pub(super) fn shift_el(e: &mut SchemaElement, d: Vec2) {
    e.x += d.x as f64;
    e.y += d.y as f64;
    e.x2 = e.x2.map(|v| v + d.x as f64);
    e.y2 = e.y2.map(|v| v + d.y as f64);
    let bends = e.bends();
    if !bends.is_empty() {
        e.set_bends(&bends.iter().map(|(x, y)| (x + d.x as f64, y + d.y as f64)).collect::<Vec<_>>());
    }
}

/// Identificatori noi (elementul și copiii lui), pentru copii independente.
pub(super) fn reid(el: &mut SchemaElement) {
    el.id = uuid::Uuid::new_v4().to_string();
    for c in el.children.iter_mut().flatten() {
        reid(c);
    }
}

pub(super) fn prefix(kind: SchemaKind) -> &'static str {
    match kind {
        SchemaKind::Tronson => "Tr",
        SchemaKind::Rezervor => "R",
        SchemaKind::Sursa => "S",
        SchemaKind::Hidrant => "He",
        SchemaKind::CaminGrav => "Cvg",
        SchemaKind::CaminAer => "Cae",
        SchemaKind::Subsistem => "Loc",
        SchemaKind::Text => "",
    }
}

pub(super) fn next_label(kind: SchemaKind, level: &[SchemaElement]) -> Option<String> {
    let p = prefix(kind);
    (!p.is_empty()).then(|| schema::next_free_label(p, level, kind))
}

pub(super) fn format_dist(m: f64) -> String {
    if m >= 1000.0 {
        format!("{} km", w::fmt(m / 1000.0, 2))
    } else if m >= 1.0 {
        format!("{} m", w::fmt(m, 1))
    } else {
        format!("{:.0} cm", m * 100.0)
    }
}
