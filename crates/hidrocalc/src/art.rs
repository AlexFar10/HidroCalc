//! Desenele din pagini: rezervorul, hidrantul, traseul apei și graficele de debite. Se
//! actualizează odată cu cifrele proiectului.

use crate::theme::{art, palette, Art, Palette};
use crate::widgets::{fmt, medium, unit_text};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// Desen în coordonate proprii (`w` × `h`), încadrat întreg în dreptunghiul de pe ecran.
struct Sheet<'a> {
    p: &'a Painter,
    rect: Rect,
    origin: Pos2,
    k: f32,
    pal: &'static Palette,
    art: Art,
}

impl<'a> Sheet<'a> {
    fn new(p: &'a Painter, rect: Rect, w: f32, h: f32) -> Self {
        let k = (rect.width() / w).min(rect.height() / h);
        let ctx = p.ctx();
        Self { p, rect, origin: rect.center() - Vec2::new(w, h) * k / 2.0, k, pal: palette(ctx), art: art(ctx) }
    }

    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.origin + Vec2::new(x, y) * self.k
    }

    fn line(&self, pts: &[Pos2], width: f32, color: Color32) {
        self.p.add(Shape::line(pts.to_vec(), Stroke::new(width * self.k, color)));
    }

    fn poly(&self, pts: &[(f32, f32)], fill: Color32, width: f32, color: Color32) {
        self.p.add(Shape::convex_polygon(pts.iter().map(|q| self.at(q.0, q.1)).collect(), fill, Stroke::new(width * self.k, color)));
    }

    fn block(&self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Color32) {
        self.p.rect_filled(Rect::from_min_size(self.at(x, y), Vec2::new(w, h) * self.k), CornerRadius::same((r * self.k) as u8), fill);
    }

    #[allow(clippy::too_many_arguments)]
    fn text(&self, x: f32, y: f32, align: Align2, text: impl ToString, size: f32, strong: bool, color: Color32) {
        let size = (size * self.k).max(11.0);
        self.p.text(self.at(x, y), align, text, if strong { medium(size) } else { FontId::proportional(size) }, color);
    }

    /// Cerul și pământul de sub linia `ground`, prelungite până la marginile desenului.
    fn landscape(&self, ground: &[Pos2], grass: f32) {
        self.p.rect_filled(self.rect, 0.0, self.art.sky);
        let (Some(first), Some(last)) = (ground.first(), ground.last()) else { return };
        let mut line = vec![Pos2::new(self.rect.left().min(first.x) - 5.0, first.y)];
        line.extend_from_slice(ground);
        line.push(Pos2::new(self.rect.right().max(last.x) + 5.0, last.y));
        let mut mesh = egui::Mesh::default();
        for q in &line {
            mesh.colored_vertex(*q, self.art.earth);
            mesh.colored_vertex(Pos2::new(q.x, self.rect.bottom()), self.art.earth);
        }
        for i in 0..line.len() as u32 - 1 {
            mesh.add_triangle(2 * i, 2 * i + 1, 2 * i + 2);
            mesh.add_triangle(2 * i + 1, 2 * i + 2, 2 * i + 3);
        }
        self.p.add(Shape::mesh(mesh));
        self.line(&line, grass, self.art.grass);
    }

    fn curve(&self, c: [(f32, f32); 4]) -> Vec<Pos2> {
        (0..=24)
            .map(|i| {
                let t = i as f32 / 24.0;
                let u = 1.0 - t;
                let b = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                self.at((0..4).map(|k| b[k] * c[k].0).sum(), (0..4).map(|k| b[k] * c[k].1).sum())
            })
            .collect()
    }

    fn house(&self, x: f32, y: f32, w: f32) {
        let (h, o) = (w * 0.72, self.art.outline);
        self.poly(&[(x - w / 2.0, y - h), (x + w / 2.0, y - h), (x + w / 2.0, y), (x - w / 2.0, y)], self.art.wall, 4.0, o);
        self.poly(&[(x - w * 0.66, y - h), (x, y - h - w * 0.5), (x + w * 0.66, y - h)], self.art.wall, 4.0, o);
    }

    /// Rezervorul cu acoperiș; `levels` = straturile de apă, de sus în jos (parte din volum, culoare).
    fn tank(&self, r: [f32; 4], levels: &[(f32, Color32)]) {
        let [x, y, w, h] = r;
        self.block(x, y, w, h, 0.0, self.art.wall);
        let (top, room) = (y + h * 0.16, h * 0.84);
        let mut at = top;
        for (f, color) in levels {
            self.block(x, at, w, room * f, 0.0, *color);
            at += room * f;
        }
        self.p.rect_stroke(Rect::from_min_size(self.at(x, y), Vec2::new(w, h) * self.k), 0.0, Stroke::new(5.0 * self.k, self.art.outline), egui::StrokeKind::Middle);
        self.poly(&[(x - w * 0.05, y), (x + w / 2.0, y - w * 0.19), (x + w * 1.05, y)], self.art.roof, 0.0, self.art.roof);
    }
}

pub struct Reservoir {
    pub volume: f64,
    pub fire: f64,
    pub floor: f64,
    pub ground: f64,
    pub pressure: f64,
}

/// Rezervorul pe deal, conducta spre localitate și presiunea la branșament.
pub fn reservoir(p: &Painter, rect: Rect, d: &Reservoir, texts: [&str; 4]) {
    let s = Sheet::new(p, rect, 700.0, 700.0);
    let (ink, accent) = (s.pal.ink, s.pal.accent);
    let mut ground = s.curve([(0.0, 330.0), (120.0, 320.0), (240.0, 330.0), (300.0, 360.0)]);
    ground.extend(s.curve([(300.0, 360.0), (360.0, 390.0), (470.0, 560.0), (700.0, 575.0)]));
    s.landscape(&ground, 7.0);
    let mut pipe = vec![s.at(200.0, 333.0)];
    pipe.extend(s.curve([(200.0, 372.0), (330.0, 400.0), (420.0, 590.0), (575.0, 612.0)]));
    pipe.extend([s.at(615.0, 612.0), s.at(615.0, 572.0)]);
    s.line(&pipe, 9.0, s.art.water);
    let known = d.volume.is_finite() && d.volume > 0.0;
    let fire = if known { (d.fire / d.volume).clamp(0.12, 0.88) as f32 } else { 0.0 };
    let levels = [(1.0 - fire, s.art.water), (fire, s.art.water_deep)];
    s.tank([66.0, 128.0, 198.0, 205.0], if known { &levels } else { &[] });
    if known {
        let (top, room) = (128.0 + 205.0 * 0.16, 205.0 * 0.84);
        for (y, name, v) in [(top + room * (1.0 - fire) / 2.0, texts[0], d.volume - d.fire), (top + room * (1.0 - fire / 2.0), texts[1], d.fire)] {
            s.text(165.0, y, Align2::CENTER_CENTER, format!("{name} {} m³", fmt(v, 0)), 18.0, true, Color32::WHITE);
        }
        s.text(32.0, 26.0, Align2::LEFT_TOP, format!("{} m³", fmt(d.volume, 0)), 40.0, true, ink);
    }
    s.house(615.0, 572.0, 70.0);
    for q in Shape::dashed_line(&[s.at(264.0, 160.0), s.at(615.0, 330.0)], Stroke::new(2.5 * s.k, accent), 9.0 * s.k, 7.0 * s.k) {
        p.add(q);
    }
    if d.pressure > 0.0 {
        s.line(&[s.at(615.0, 336.0), s.at(615.0, 480.0)], 2.5, accent);
        s.line(&[s.at(608.0, 348.0), s.at(615.0, 335.0), s.at(622.0, 348.0)], 2.5, accent);
        s.line(&[s.at(608.0, 468.0), s.at(615.0, 481.0), s.at(622.0, 468.0)], 2.5, accent);
        s.text(602.0, 408.0, Align2::RIGHT_CENTER, format!("{} mH₂O", fmt(d.pressure, 1)), 21.0, true, ink);
        s.text(284.0, 308.0, Align2::LEFT_CENTER, format!("{} {} m", texts[2], fmt(d.floor, 2)), 21.0, true, ink);
    }
    if d.ground != 0.0 {
        s.text(676.0, 648.0, Align2::RIGHT_CENTER, format!("{} {} m", texts[3], fmt(d.ground, 2)), 21.0, true, ink);
    }
}

/// Hidrantul de pe stradă, cu rezerva de incendiu.
pub fn hydrant(p: &Painter, rect: Rect, title: &str, volume: &str, refill: &str) {
    let s = Sheet::new(p, rect, 500.0, 630.0);
    let street = [s.at(0.0, 500.0), s.at(500.0, 500.0)];
    s.landscape(&street, 12.0);
    s.p.hline(rect.x_range(), s.at(0.0, 500.0).y, Stroke::new(12.0 * s.k, s.art.outline));
    s.p.hline(rect.x_range(), s.at(0.0, 585.0).y, Stroke::new(18.0 * s.k, s.art.water));
    let (red, dark, light) = (Color32::from_rgb(0xC8, 0x44, 0x3C), Color32::from_rgb(0x8E, 0x2F, 0x2A), Color32::from_rgb(0xE9, 0x80, 0x78));
    let jet = s.curve([(318.0, 392.0), (380.0, 383.0), (430.0, 410.0), (468.0, 482.0)]);
    s.line(&jet, 13.0, Color32::from_rgb(0x5B, 0xB0, 0xE4));
    s.block(236.0, 490.0, 28.0, 90.0, 0.0, dark);
    s.block(238.0, 270.0, 24.0, 28.0, 4.0, red);
    let dome: Vec<(f32, f32)> = (0..=20).map(|i| (i as f32 / 20.0 * std::f32::consts::PI).sin_cos()).map(|(y, x)| (250.0 + 50.0 * x, 336.0 - 46.0 * y)).collect();
    s.poly(&dome, red, 0.0, red);
    s.block(205.0, 330.0, 90.0, 165.0, 8.0, red);
    s.block(178.0, 372.0, 144.0, 42.0, 8.0, red);
    s.block(190.0, 478.0, 120.0, 20.0, 5.0, red);
    s.block(208.0, 340.0, 8.0, 138.0, 4.0, light);
    s.p.circle_filled(s.at(250.0, 393.0), 24.0 * s.k, dark);
    s.p.circle_filled(s.at(250.0, 393.0), 11.0 * s.k, light);
    s.text(32.0, 38.0, Align2::LEFT_TOP, title, 19.0, false, s.pal.muted);
    s.text(32.0, 66.0, Align2::LEFT_TOP, volume, 50.0, true, s.pal.ink);
    s.text(32.0, 138.0, Align2::LEFT_TOP, refill, 19.0, false, s.pal.ink);
}

/// O oprire pe drumul apei: denumirea, debitul cu unitatea lui și debitul în l/s.
pub struct Stop<'a> {
    pub name: &'a str,
    pub value: f64,
    pub unit: &'a str,
    pub ls: f64,
}

/// Drumul apei: captare, tratare, rezervor, rețea. Grosimea conductelor urmează debitul.
pub fn water_path(p: &Painter, rect: Rect, stops: &[Stop; 4]) {
    let s = Sheet::new(p, rect, 1304.0, 640.0);
    let mut ground = s.curve([(0.0, 470.0), (160.0, 470.0), (210.0, 440.0), (420.0, 430.0)]);
    ground.extend(s.curve([(420.0, 430.0), (630.0, 420.0), (690.0, 330.0), (830.0, 330.0)]));
    ground.extend(s.curve([(830.0, 330.0), (970.0, 330.0), (1010.0, 440.0), (1304.0, 455.0)]));
    s.landscape(&ground, 7.0);
    let width = |i: usize| if stops[i].ls.is_finite() { (stops[i].ls as f32 * 1.05).clamp(4.0, 24.0) } else { 4.0 };
    let a = &s.art;
    let mut first = s.curve([(170.0, 520.0), (300.0, 520.0), (340.0, 480.0), (432.0, 480.0)]);
    first.push(s.at(432.0, 436.0));
    s.line(&first, width(0), a.water);
    let mut second = vec![s.at(465.0, 436.0)];
    second.extend(s.curve([(465.0, 480.0), (640.0, 478.0), (700.0, 390.0), (800.0, 390.0)]));
    second.push(s.at(800.0, 334.0));
    s.line(&second, width(1), a.water);
    let mut third = vec![s.at(860.0, 334.0)];
    third.extend(s.curve([(860.0, 385.0), (980.0, 390.0), (1010.0, 510.0), (1090.0, 515.0)]));
    third.extend([s.at(1203.0, 515.0), s.at(1203.0, 452.0)]);
    s.line(&third, width(3), a.water);
    s.line(&[s.at(1090.0, 515.0), s.at(1090.0, 448.0)], width(3), a.water);
    // Lacul captării, dintr-o singură suprafață: valurile sus, fundul rotunjit jos.
    let mut lake = egui::Mesh::default();
    for i in 0..=40 {
        let u = i as f32 / 40.0;
        let x = 70.0 + 150.0 * u;
        lake.colored_vertex(s.at(x, 474.0 + 5.0 * (u * 4.0 * std::f32::consts::PI).sin()), a.water);
        lake.colored_vertex(s.at(x, 530.0 + 16.0 * (1.0 - (2.0 * u - 1.0).powi(2)).max(0.0).sqrt()), a.water);
    }
    for i in 0..40 {
        lake.add_triangle(2 * i, 2 * i + 1, 2 * i + 2);
        lake.add_triangle(2 * i + 1, 2 * i + 2, 2 * i + 3);
    }
    p.add(Shape::mesh(lake));
    // Stația de tratare.
    for (x, y, w, h) in [(400.0, 350.0, 72.0, 82.0), (470.0, 320.0, 60.0, 112.0)] {
        s.poly(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], a.wall, 4.0, a.outline);
    }
    for (x, y) in [(420.0, 376.0), (420.0, 396.0), (486.0, 350.0), (486.0, 372.0)] {
        s.block(x, y - 3.0, 28.0, 6.0, 1.0, s.pal.accent);
    }
    s.tank([765.0, 220.0, 130.0, 112.0], &[(1.0, a.water)]);
    s.house(1090.0, 450.0, 60.0);
    s.house(1203.0, 455.0, 68.0);
    for (x, stop) in [145.0, 465.0, 830.0, 1150.0].into_iter().zip(stops) {
        if stop.name.is_empty() {
            continue;
        }
        s.text(x, 34.0, Align2::CENTER_TOP, stop.name, 20.0, true, s.pal.muted);
        s.text(x, 60.0, Align2::CENTER_TOP, fmt(stop.value, 1), 42.0, true, s.pal.ink);
        if stop.value.is_finite() {
            s.text(x, 114.0, Align2::CENTER_TOP, format!("{} · {} l/s", unit_text(p.ctx(), stop.unit), fmt(stop.ls, 2)), 18.0, false, s.pal.muted);
        }
    }
}

/// Același drum al apei, fără cifre: ilustrația ecranului de start.
pub fn landscape(p: &Painter, rect: Rect) {
    let stop = |ls| Stop { name: "", value: 0.0, unit: "", ls };
    water_path(p, rect, &[stop(6.0), stop(6.0), stop(15.0), stop(15.0)]);
}

/// Coloane crescătoare: populația pe ani. Ultima e cea folosită în calcul.
pub fn growth(p: &Painter, rect: Rect, values: &[(String, f64)]) {
    let (pal, a) = (palette(p.ctx()), art(p.ctx()));
    let most = values.iter().map(|v| v.1).fold(1.0, f64::max);
    let step = rect.width() / values.len().max(1) as f32;
    let (top, bottom) = (rect.top() + 26.0, rect.bottom() - 26.0);
    for (i, (label, v)) in values.iter().enumerate() {
        let x = rect.left() + step * (i as f32 + 0.5);
        let h = ((v / most) as f32 * (bottom - top)).max(2.0);
        let bar = Rect::from_min_max(Pos2::new(x - step * 0.38, bottom - h), Pos2::new(x + step * 0.38, bottom));
        p.rect_filled(bar, CornerRadius { nw: 7, ne: 7, sw: 2, se: 2 }, if i + 1 == values.len() { Color32::from_rgb(0x2F, 0x78, 0xAE) } else { a.quiet });
        p.text(bar.center_top() - Vec2::new(0.0, 4.0), Align2::CENTER_BOTTOM, fmt(*v, 0), medium(16.0), pal.ink);
        p.text(Pos2::new(x, bottom + 7.0), Align2::CENTER_TOP, label, FontId::proportional(13.0), pal.muted);
    }
}

pub const DOMESTIC: Color32 = Color32::from_rgb(0x2F, 0x78, 0xAE);
pub const PUBLIC: Color32 = Color32::from_rgb(0x16, 0x3F, 0x61);

/// Bară împărțită între gospodării și instituții, cu valorile scrise pe ea.
pub fn split_bar(p: &Painter, rect: Rect, domestic: f64, public: f64) {
    let pal = palette(p.ctx());
    p.rect_filled(rect, 8.0, pal.panel2);
    let total = domestic + public;
    if !(total.is_finite() && total > 0.0) {
        return;
    }
    // Partea instituțiilor rămâne destul de lată pentru cifra ei.
    let least = if public > 0.0 { 70.0 } else { 0.0 };
    let w = (rect.width() * (domestic / total) as f32).min(rect.width() - least).max(if domestic > 0.0 { 70.0 } else { 0.0 });
    let (left, right) = rect.split_left_right_at_x(rect.left() + w);
    let whole = public <= 0.0;
    p.rect_filled(left, CornerRadius { nw: 8, sw: 8, ne: if whole { 8 } else { 0 }, se: if whole { 8 } else { 0 } }, DOMESTIC);
    if !whole {
        p.rect_filled(right, CornerRadius { nw: 0, sw: 0, ne: 8, se: 8 }, PUBLIC);
        p.text(right.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, fmt(public, 2), medium(14.0), Color32::WHITE);
    }
    if domestic > 0.0 {
        p.text(left.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, fmt(domestic, 2), medium(14.0), Color32::WHITE);
    }
}

/// Cum se ajunge de la necesar la cerință: necesarul, ce se adaugă și totalul.
pub fn build_up(p: &Painter, rect: Rect, need: f64, losses: f64, safety: f64, names: [&str; 4]) {
    let (pal, a) = (palette(p.ctx()), art(p.ctx()));
    let total = need + losses + safety;
    let (top, bottom) = (rect.top() + 34.0, rect.bottom() - 30.0);
    p.hline(rect.x_range(), bottom, Stroke::new(1.5, pal.border_strong));
    if !(total.is_finite() && total > 0.0) {
        return;
    }
    let most = total.max(need).max(need + losses);
    let y = |v: f64| bottom - (v / most) as f32 * (bottom - top);
    let step = rect.width() / 4.0;
    let bars = [
        (0.0, need, a.quiet, fmt(need, 1)),
        (need, need + losses, Color32::from_rgb(0xD9, 0xA0, 0x4A), format!("{}{}", if losses < 0.0 { "" } else { "+" }, fmt(losses, 1))),
        (need + losses, total, Color32::from_rgb(0x6F, 0xA9, 0x8C), format!("{}{}", if safety < 0.0 { "" } else { "+" }, fmt(safety, 1))),
        (0.0, total, DOMESTIC, fmt(total, 1)),
    ];
    for (i, ((from, to, color, text), name)) in bars.into_iter().zip(names).enumerate() {
        let x = rect.left() + step * (i as f32 + 0.5);
        let half = (step * 0.34).min(75.0);
        let (hi, lo) = (y(from.max(to)), y(from.min(to)));
        p.rect_filled(Rect::from_min_max(Pos2::new(x - half, hi.min(lo - 4.0)), Pos2::new(x + half, lo)), 5.0, color);
        p.text(Pos2::new(x, hi - 6.0), Align2::CENTER_BOTTOM, text, medium(19.0), pal.ink);
        p.text(Pos2::new(x, bottom + 8.0), Align2::CENTER_TOP, name, FontId::proportional(14.0), pal.muted);
        if i < 3 {
            // Linia care leagă o treaptă de următoarea.
            let to_y = y(to);
            p.hline(x + half..=x + step - half, to_y, Stroke::new(1.0, pal.border_strong));
        }
    }
}

/// Pictograma sursei de apă (0 = conductă, 1 = foraj, 2 = râu), centrată în `c`.
pub fn source_icon(p: &Painter, c: Pos2, which: usize, color: Color32) {
    let s = Stroke::new(2.4, color);
    let at = |x: f32, y: f32| c + Vec2::new(x - 24.0, y - 21.0);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|q| at(q.0, q.1)).collect(), s));
    };
    match which {
        0 => {
            for y in [24.0, 32.0] {
                line(&[(2.0, y), (46.0, y)]);
            }
            line(&[(12.0, 20.0), (12.0, 36.0)]);
            line(&[(36.0, 20.0), (36.0, 36.0)]);
            line(&[(24.0, 24.0), (24.0, 8.0)]);
            line(&[(18.0, 8.0), (30.0, 8.0)]);
        }
        1 => {
            line(&[(4.0, 16.0), (44.0, 16.0)]);
            line(&[(18.0, 16.0), (18.0, 38.0), (30.0, 38.0), (30.0, 16.0)]);
            line(&[(18.0, 29.0), (30.0, 29.0)]);
            line(&[(24.0, 11.0), (24.0, 2.0)]);
            line(&[(20.0, 6.0), (24.0, 2.0), (28.0, 6.0)]);
        }
        _ => {
            for y in [26.0, 36.0] {
                let wave: Vec<(f32, f32)> = (0..=44).map(|i| (2.0 + i as f32, y - 4.0 * (i as f32 / 44.0 * 6.0 * std::f32::consts::PI).sin())).collect();
                line(&wave);
            }
            line(&[(24.0, 3.0), (24.0, 16.0)]);
            line(&[(19.0, 11.0), (24.0, 16.0), (29.0, 11.0)]);
        }
    }
}
