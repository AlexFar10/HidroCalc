//! Desenare egui în memorie, fără fereastră: imaginile exportate nu depind de mărimea ferestrei,
//! de zoom sau de ce se vede pe ecran.
//!
//! egui produce triunghiuri colorate, cu texturi (fonturi, dale de hartă); aici sunt desenate pe
//! procesor, ca în programul de umbrire al egui: culori premultiplicate, amestecate în spațiu gamma.

use eframe::egui::{self, epaint, Color32, ColorImage, Pos2, Rect, Ui, Vec2};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Cât se așteaptă conținutul care se încarcă (dalele hărții) înainte de a desena fără el.
const WAIT: Duration = Duration::from_secs(25);

/// Desenează `add` pe o suprafață de `size` puncte, cu `ppp` pixeli pe punct. `add` întoarce
/// `false` cât timp încă se încarcă ceva; imaginea finală e primul cadru complet.
pub fn render(size: Vec2, ppp: f32, mut add: impl FnMut(&mut Ui) -> bool) -> image::RgbaImage {
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    ctx.set_theme(egui::Theme::Light);
    ctx.set_pixels_per_point(ppp);
    let mut textures: HashMap<egui::TextureId, ColorImage> = HashMap::new();
    let start = Instant::now();
    let mut frame = 0;
    loop {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(start.elapsed().as_secs_f64()), ..Default::default() };
        let mut ready = true;
        let mut out = ctx.run_ui(input, |ui| ready = add(ui));
        for (id, deltas) in std::mem::take(&mut out.textures_delta.set) {
            deltas.into_iter().for_each(|d| apply(&mut textures, id, d));
        }
        frame += 1;
        // Primul cadru doar stabilește fonturile și scara.
        if frame > 2 && (ready || start.elapsed() > WAIT) {
            out.textures_delta.free.clear();
            let (w, h) = ((size.x * ppp).round() as u32, (size.y * ppp).round() as u32);
            return paint(&ctx.tessellate(out.shapes, out.pixels_per_point), &textures, out.pixels_per_point, w, h);
        }
        for id in std::mem::take(&mut out.textures_delta.free) {
            textures.remove(&id);
        }
        if !ready {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

pub fn png(img: &image::RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let enc = image::codecs::png::PngEncoder::new(&mut out);
    image::ImageEncoder::write_image(enc, img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())?;
    Ok(out)
}

fn apply(textures: &mut HashMap<egui::TextureId, ColorImage>, id: egui::TextureId, delta: epaint::ImageDelta) {
    let epaint::ImageData::Color(img) = delta.image;
    match (delta.pos, textures.get_mut(&id)) {
        (Some([x, y]), Some(tex)) => {
            for row in 0..img.size[1] {
                let (to, from) = ((y + row) * tex.size[0] + x, row * img.size[0]);
                tex.pixels[to..to + img.size[0]].copy_from_slice(&img.pixels[from..from + img.size[0]]);
            }
        }
        _ => {
            textures.insert(id, (*img).clone());
        }
    }
}

fn paint(prims: &[egui::ClippedPrimitive], textures: &HashMap<egui::TextureId, ColorImage>, ppp: f32, w: u32, h: u32) -> image::RgbaImage {
    let mut buf = vec![[1.0f32; 3]; w as usize * h as usize];
    for p in prims {
        let epaint::Primitive::Mesh(mesh) = &p.primitive else { continue };
        let clip = |v: f32, max: u32| (v * ppp).round().clamp(0.0, max as f32) as i64;
        let (x0, x1) = (clip(p.clip_rect.min.x, w), clip(p.clip_rect.max.x, w));
        let (y0, y1) = (clip(p.clip_rect.min.y, h), clip(p.clip_rect.max.y, h));
        let tex = textures.get(&mesh.texture_id);
        for t in mesh.indices.as_chunks::<3>().0 {
            triangle(&mut buf, w as i64, [x0, y0, x1, y1], t.map(|i| mesh.vertices[i as usize]), tex, ppp);
        }
    }
    let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    image::RgbaImage::from_fn(w, h, |x, y| {
        let [r, g, b] = buf[(y * w + x) as usize];
        image::Rgba([byte(r), byte(g), byte(b), 255])
    })
}

/// Un triunghi, cu regula „sus-stânga”: pixelii de pe latura comună a două triunghiuri se
/// desenează o singură dată (altfel transparențele ar lăsa dungi).
fn triangle(buf: &mut [[f32; 3]], w: i64, clip: [i64; 4], mut v: [epaint::Vertex; 3], tex: Option<&ColorImage>, ppp: f32) {
    const SUB: f32 = 256.0;
    // Coordonate mult în afara imaginii ar depăși aritmetica întreagă; nimic de desenat acolo.
    if v.iter().any(|q| !(q.pos.x.abs() < 1e6 && q.pos.y.abs() < 1e6)) {
        return;
    }
    let fixed = |p: Pos2| ((p.x * ppp * SUB).round() as i64, (p.y * ppp * SUB).round() as i64);
    let edge = |a: (i64, i64), b: (i64, i64), p: (i64, i64)| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    let mut q = v.map(|v| fixed(v.pos));
    let mut area = edge(q[0], q[1], q[2]);
    if area == 0 {
        return;
    }
    if area < 0 {
        v.swap(1, 2);
        q.swap(1, 2);
        area = -area;
    }
    let sub = SUB as i64;
    let low = |f: fn(&(i64, i64)) -> i64| q.iter().map(f).min().unwrap_or(0).div_euclid(sub);
    let high = |f: fn(&(i64, i64)) -> i64| q.iter().map(f).max().unwrap_or(0).div_euclid(sub) + 1;
    let (x0, x1) = (low(|p| p.0).max(clip[0]), high(|p| p.0).min(clip[2]));
    let (y0, y1) = (low(|p| p.1).max(clip[1]), high(|p| p.1).min(clip[3]));
    let sides = [(q[1], q[2]), (q[2], q[0]), (q[0], q[1])];
    let bias = sides.map(|(a, b)| if (a.1 == b.1 && b.0 > a.0) || b.1 < a.1 { 0 } else { -1 });
    let same_uv = v.iter().all(|a| a.uv == v[0].uv);
    let same_color = v.iter().all(|a| a.color == v[0].color);
    let colors = v.map(|v| v.color.to_array().map(|c| c as f32 / 255.0));
    let texel = |u: f32, t: f32| tex.map_or([1.0; 4], |x| sample(x, u, t));
    let blend = |dst: &mut [f32; 3], c: [f32; 4]| {
        for ch in 0..3 {
            dst[ch] = c[ch] + dst[ch] * (1.0 - c[3]);
        }
    };
    let first = texel(v[0].uv.x, v[0].uv.y);
    // Cât crește fiecare funcție de latură la un pixel spre dreapta.
    let step = sides.map(|(a, b)| -(b.1 - a.1) * sub);
    for y in y0..y1 {
        let start = [0, 1, 2].map(|i| edge(sides[i].0, sides[i].1, (x0 * sub + sub / 2, y * sub + sub / 2)));
        // Porțiunea din rând aflată de partea bună a tuturor laturilor.
        let (mut from, mut to) = (0, x1 - x0);
        for i in 0..3 {
            let e = start[i] + bias[i];
            match step[i] {
                0 if e < 0 => to = 0,
                0 => {}
                d if d > 0 => from = from.max((-e).div_euclid(d) + i64::from((-e).rem_euclid(d) != 0)),
                d => to = to.min(e.div_euclid(-d) + 1),
            }
        }
        if from >= to {
            continue;
        }
        let row = (y * w + x0) as usize;
        let span = &mut buf[row + from as usize..row + to as usize];
        if same_uv && same_color {
            let c = [0, 1, 2, 3].map(|ch| colors[0][ch] * first[ch]);
            if c[3] >= 1.0 {
                span.fill([c[0], c[1], c[2]]);
            } else {
                span.iter_mut().for_each(|d| blend(d, c));
            }
            continue;
        }
        for (x, dst) in (from..to).zip(span) {
            let k = [0, 1, 2].map(|i| (start[i] + step[i] * x) as f32 / area as f32);
            let mix = |a: f32, b: f32, c: f32| k[0] * a + k[1] * b + k[2] * c;
            let t = if same_uv { first } else { texel(mix(v[0].uv.x, v[1].uv.x, v[2].uv.x), mix(v[0].uv.y, v[1].uv.y, v[2].uv.y)) };
            blend(dst, [0, 1, 2, 3].map(|ch| mix(colors[0][ch], colors[1][ch], colors[2][ch]) * t[ch]));
        }
    }
}

fn sample(t: &ColorImage, u: f32, v: f32) -> [f32; 4] {
    let [w, h] = t.size;
    let (x, y) = ((u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32), (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32));
    let (i, j) = (x as usize, y as usize);
    let (fx, fy) = (x - i as f32, y - j as f32);
    let at = |i: usize, j: usize| -> Color32 { t.pixels[j.min(h - 1) * w + i.min(w - 1)] };
    let px = [(at(i, j), (1.0 - fx) * (1.0 - fy)), (at(i + 1, j), fx * (1.0 - fy)), (at(i, j + 1), (1.0 - fx) * fy), (at(i + 1, j + 1), fx * fy)];
    let mut out = [0.0; 4];
    for (c, k) in px {
        for (o, c) in out.iter_mut().zip(c.to_array()) {
            *o += c as f32 / 255.0 * k;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_text_and_transparency_are_drawn() {
        let mut calls = 0;
        let img = render(Vec2::new(100.0, 60.0), 2.0, |ui| {
            calls += 1;
            let p = ui.painter();
            p.rect_filled(Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 60.0)), 0.0, Color32::from_rgb(200, 0, 0));
            p.rect_filled(Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::splat(20.0)), 0.0, Color32::from_rgba_unmultiplied(0, 0, 200, 128));
            p.text(Pos2::new(60.0, 30.0), egui::Align2::CENTER_CENTER, "M", egui::FontId::proportional(30.0), Color32::WHITE);
            calls > 5
        });
        assert_eq!((img.width(), img.height()), (200, 120));
        assert!(calls > 5, "așteaptă conținutul care se încarcă");
        assert_eq!(img.get_pixel(2, 2).0, [200, 0, 0, 255]);
        // Interior uniform: nicio dungă pe diagonala comună a celor două triunghiuri.
        let inside = img.get_pixel(40, 40).0;
        assert!((95..=105).contains(&inside[0]) && (95..=105).contains(&inside[2]), "{inside:?}");
        assert!((24..56).all(|k| img.get_pixel(k, k).0 == inside));
        assert!(img.pixels().any(|p| p.0[1] > 240), "textul alb");
    }
}
