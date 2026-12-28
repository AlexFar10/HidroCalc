//! Harta OSM de fundal, punctele topo pe plan și fereastra de setări a hărții
//! (ancorare cu căutare Nominatim, opacitate, rotire, cote teren, import topo).

use crate::i18n::I18n;
use crate::tiles::{MapSource, TileCache, USER_AGENT};
use crate::widgets::{self as w, pal};
use eframe::egui::{self, Align2, Color32, FontId, Mesh, Pos2, Rect, RichText, Stroke, Ui, Vec2};
use hidro_core::geo::{compute_tile_zoom, lat_to_osm_py, latlng_to_world, lng_to_osm_px, MapAnchor, TILE_SIZE};
use hidro_core::model::ProjectData;
use hidro_core::topo::{self, Crs, TopoPoint};
use serde_json::{json, Value};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

const TOPO_COLOR: Color32 = Color32::from_rgb(0x4E, 0x8F, 0x6E);

// ─── Setări din `networkCanvasSettings` ──────────────────────────────────────

pub fn anchor(p: &ProjectData) -> Option<MapAnchor> {
    let mut a = p.network_canvas_settings.map_anchor?;
    // Nivelul de zoom decurge din scara curentă; cel salvat poate fi de la altă scară.
    a.tile_zoom = compute_tile_zoom(a.lat, crate::canvas::scale_ratio(p));
    Some(a)
}
pub fn rotation(p: &ProjectData) -> f64 {
    p.network_canvas_settings.get("mapRotation").and_then(Value::as_f64).unwrap_or(0.0)
}
pub fn opacity(p: &ProjectData) -> f64 {
    p.network_canvas_settings.get("mapOpacity").and_then(Value::as_f64).unwrap_or(0.7)
}
fn flag(p: &ProjectData, key: &str) -> bool {
    p.network_canvas_settings.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Vederea folosită pentru hartă: cu blocare, zoom-ul/pan-ul salvate la blocare
/// înlocuiesc pe cele curente (harta stă pe loc, schema se mișcă peste ea).
pub fn map_view(p: &ProjectData, live: View) -> View {
    let locked = p.network_canvas_settings.get("mapLockedState");
    let mut v = live;
    if let Some(ls) = locked {
        if flag(p, "mapLockZoom") {
            if let Some(z) = ls.get("zoom").and_then(Value::as_f64) {
                v.zoom = z as f32;
            }
        }
        if flag(p, "mapLockPan") {
            if let (Some(x), Some(y)) = (ls["pan"].get("x").and_then(Value::as_f64), ls["pan"].get("y").and_then(Value::as_f64)) {
                v.pan = Vec2::new(x as f32, y as f32);
            }
        }
    }
    v
}

/// Schimbă scara desenului. Cu harta ancorată, desenul se redimensionează față de ancoră, ca
/// tronsoanele să rămână pe străzile lor și cu aceleași lungimi; întoarce vederea care arată
/// la fel ca înainte. Fără hartă se schimbă doar scara (deci lungimile din desen).
pub fn change_scale(p: &mut ProjectData, new: f64, live: View) -> Option<View> {
    let old = crate::canvas::scale_ratio(p);
    set(p, "scaleRatio", json!(new));
    let a = anchor(p)?;
    p.network_canvas_settings.map_anchor = Some(a);
    let f = old / new;
    hidro_core::schema::scale_drawing(&mut p.network_schema, f, a.world_x, a.world_y);
    let center = Vec2::new(a.world_x as f32, a.world_y as f32);
    let moved = |zoom: f32, pan: Vec2| (zoom / f as f32, pan + center * (zoom - zoom / f as f32));
    if let Some(ls) = p.network_canvas_settings.get("mapLockedState") {
        let n = |v: &Value| v.as_f64().map(|x| x as f32);
        if let (Some(z), Some(x), Some(y)) = (n(&ls["zoom"]), n(&ls["pan"]["x"]), n(&ls["pan"]["y"])) {
            let (z, pan) = moved(z, Vec2::new(x, y));
            set(p, "mapLockedState", json!({ "zoom": z, "pan": { "x": pan.x, "y": pan.y } }));
        }
    }
    let (zoom, pan) = moved(live.zoom, live.pan);
    Some(View { zoom, pan, ..live })
}

pub fn auto_terrain(p: &ProjectData) -> bool {
    p.network_canvas_settings.get("autoTerrainCota").and_then(Value::as_bool) != Some(false)
}
pub fn topo_points(p: &ProjectData) -> &[TopoPoint] {
    &p.network_canvas_settings.topo_points
}
pub fn topo_radius(p: &ProjectData) -> f64 {
    p.network_canvas_settings.get("topoRadius").and_then(Value::as_f64).unwrap_or(hidro_core::terrain::DEFAULT_TOPO_RADIUS_M)
}
fn set(p: &mut ProjectData, key: &str, v: Value) {
    p.network_canvas_settings.set(key, v);
}

// ─── Desenare ────────────────────────────────────────────────────────────────

/// Transformarea vizualizării: ecran = origine + pan + lume × zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub origin: Pos2,
    pub pan: Vec2,
    pub zoom: f32,
}

impl View {
    fn to_screen(self, x: f64, y: f64) -> Pos2 {
        self.origin + self.pan + Vec2::new(x as f32, y as f32) * self.zoom
    }
    fn to_world(self, s: Pos2) -> (f64, f64) {
        let v = (s - self.origin - self.pan) / self.zoom;
        (v.x as f64, v.y as f64)
    }
}

pub fn draw_tiles(painter: &egui::Painter, rect: Rect, view: View, a: &MapAnchor, rot_deg: f64, alpha: f64, cache: &mut TileCache) {
    let eff_z = (a.tile_zoom + (view.zoom as f64).log2()).floor().clamp(cache.zoom_range().0, cache.zoom_range().1);
    let ax = lng_to_osm_px(a.lng, eff_z);
    let ay = lat_to_osm_py(a.lat, eff_z);
    let osm_per_world = 2f64.powf(eff_z - a.tile_zoom);
    let (s, c) = rot_deg.to_radians().sin_cos();
    let rotate = |wx: f64, wy: f64| {
        let (dx, dy) = (wx - a.world_x, wy - a.world_y);
        (a.world_x + dx * c - dy * s, a.world_y + dx * s + dy * c)
    };
    let unrotate = |wx: f64, wy: f64| {
        let (dx, dy) = (wx - a.world_x, wy - a.world_y);
        (a.world_x + dx * c + dy * s, a.world_y - dx * s + dy * c)
    };
    let corners: Vec<(f64, f64)> = [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()]
        .iter()
        .map(|p| {
            let (x, y) = view.to_world(*p);
            unrotate(x, y)
        })
        .collect();
    let (wl, wr) = corners.iter().fold((f64::MAX, f64::MIN), |(l, r), p| (l.min(p.0), r.max(p.0)));
    let (wt, wb) = corners.iter().fold((f64::MAX, f64::MIN), |(t, b), p| (t.min(p.1), b.max(p.1)));
    let to_tile = |w: f64, anchor_w: f64, anchor_osm: f64| ((anchor_osm + (w - anchor_w) * osm_per_world) / TILE_SIZE).floor() as i64;
    let (tl, tr) = (to_tile(wl, a.world_x, ax) - 1, to_tile(wr, a.world_x, ax) + 1);
    let (tt, tb) = (to_tile(wt, a.world_y, ay) - 1, to_tile(wb, a.world_y, ay) + 1);
    let max = 2i64.pow(eff_z as u32);
    if (tr - tl) * (tb - tt) > 600 {
        return; // zoom prea mic pentru nivelul de dale: evităm mii de cereri
    }
    let tint = Color32::from_white_alpha((alpha.clamp(0.0, 1.0) * 255.0) as u8);
    let z = eff_z as u8;
    for tx in tl..=tr {
        for ty in tt..=tb {
            if tx < 0 || ty < 0 || tx >= max || ty >= max {
                continue;
            }
            let wx0 = a.world_x + (tx as f64 * TILE_SIZE - ax) / osm_per_world;
            let wy0 = a.world_y + (ty as f64 * TILE_SIZE - ay) / osm_per_world;
            let size = TILE_SIZE / osm_per_world;
            let quad = [(wx0, wy0), (wx0 + size, wy0), (wx0 + size, wy0 + size), (wx0, wy0 + size)].map(|(x, y)| {
                let (rx, ry) = rotate(x, y);
                view.to_screen(rx, ry)
            });
            let key = (z, tx as u32, ty as u32);
            let (tex, uv) = match cache.get(key) {
                Some(t) => (Some(t), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))),
                None if z > 0 => {
                    let parent = cache.peek((z - 1, (tx / 2) as u32, (ty / 2) as u32));
                    let (ox, oy) = ((tx % 2) as f32 * 0.5, (ty % 2) as f32 * 0.5);
                    (parent, Rect::from_min_size(Pos2::new(ox, oy), Vec2::splat(0.5)))
                }
                None => (None, Rect::NOTHING),
            };
            if let Some(tex) = tex {
                let mut mesh = Mesh::with_texture(tex);
                let uvs = [uv.left_top(), uv.right_top(), uv.right_bottom(), uv.left_bottom()];
                for (p, u) in quad.iter().zip(uvs) {
                    mesh.vertices.push(egui::epaint::Vertex { pos: *p, uv: u, color: tint });
                }
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(0, 2, 3);
                painter.add(egui::Shape::mesh(mesh));
            }
        }
    }
    let attrib = cache.attribution().to_string();
    if attrib.is_empty() {
        return;
    }
    let galley = painter.layout_no_wrap(attrib, FontId::proportional(11.0), Color32::from_gray(50));
    let bg = Rect::from_min_size(rect.center_bottom() - Vec2::new(galley.size().x / 2.0, galley.size().y + 3.0), galley.size()).expand2(Vec2::new(7.0, 3.0));
    painter.rect_filled(bg, 4.0, Color32::from_white_alpha(220));
    painter.galley(bg.min + Vec2::new(7.0, 3.0), galley, Color32::from_gray(50));
}

pub fn draw_topo(painter: &egui::Painter, view: View, a: &MapAnchor, rot: f64, pts: &[TopoPoint]) {
    for p in pts {
        let (x, y) = latlng_to_world(p.lat, p.lng, a, rot);
        let s = view.to_screen(x, y);
        let r = 4.0;
        let st = Stroke::new(1.5, TOPO_COLOR);
        painter.line_segment([s + Vec2::new(-r, -r), s + Vec2::new(r, r)], st);
        painter.line_segment([s + Vec2::new(-r, r), s + Vec2::new(r, -r)], st);
        if view.zoom > 0.4 {
            let label = w::fmt(p.z, 2);
            let pos = s + Vec2::new(r * 1.3, -r * 0.3);
            for d in [Vec2::new(1.0, 0.0), Vec2::new(-1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(0.0, -1.0)] {
                painter.text(pos + d, Align2::LEFT_BOTTOM, &label, FontId::proportional(10.0), Color32::WHITE);
            }
            painter.text(pos, Align2::LEFT_BOTTOM, &label, FontId::proportional(10.0), TOPO_COLOR);
        }
    }
}

// ─── Cereri HTTP (Nominatim) ─────────────────────────────────────────────────

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn get_json(url: &str) -> Result<Value, String> {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .user_agent(USER_AGENT)
        .build()
        .get(url)
        .set("Accept-Language", "ro,en")
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())
        .and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
}

fn spawn<T: Send + 'static>(ctx: &egui::Context, f: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(f());
        ctx.request_repaint();
    });
    rx
}

/// Informațiile de localitate pentru o coordonată (căutare inversă Nominatim).
fn reverse_geocode(lat: f64, lng: f64) -> Option<Value> {
    let d = get_json(&format!("https://nominatim.openstreetmap.org/reverse?lat={lat}&lon={lng}&format=json&addressdetails=1")).ok()?;
    let a = d.get("address")?;
    let pick = |keys: &[&str]| keys.iter().find_map(|k| a.get(*k).and_then(Value::as_str)).unwrap_or("").to_string();
    let locality = pick(&["village", "town", "city", "municipality"]);
    let county = pick(&["county", "state"]).trim_start_matches("Județul ").trim_start_matches("Judetul ").to_string();
    Some(json!({ "locality": locality, "county": county, "country": pick(&["country"]) }))
}

// ─── Fereastra hărții ────────────────────────────────────────────────────────

/// Rezultatele căutării: (denumire, lat, lng).
type SearchHits = Vec<(String, f64, f64)>;

#[derive(Default)]
pub struct MapWindow {
    open: bool,
    /// Sursa hărții (setare a aplicației, nu a proiectului).
    pub source: MapSource,
    /// Adresa în curs de editare; se aplică la „Folosește”.
    draft: Option<(String, String)>,
    query: String,
    lat: String,
    lng: String,
    error: Option<String>,
    results: SearchHits,
    /// S-a căutat ceva (ca să se poată spune că nu s-a găsit).
    searched: bool,
    search: Option<Receiver<Result<SearchHits, String>>>,
    reverse: Option<Receiver<Option<Value>>>,
    crs: Option<Crs>,
    pub notice: Option<String>,
    /// Centrul și transformarea vederii canvasului, actualizate la fiecare cadru de canvas.
    pub view: Option<((f64, f64), View)>,
}

impl MapWindow {
    fn open_for(&mut self, p: &ProjectData) {
        self.open = true;
        if let Some(a) = anchor(p) {
            self.lat = format!("{:.6}", a.lat);
            self.lng = format!("{:.6}", a.lng);
        }
    }

    /// Rezultatele cererilor în fundal (căutare, localitate).
    pub fn poll(&mut self, p: &mut ProjectData) {
        if let Some(rx) = &self.search {
            if let Ok(res) = rx.try_recv() {
                self.search = None;
                match res {
                    Ok(r) => self.results = r,
                    Err(e) => self.error = Some(e),
                }
            }
        }
        if let Some(rx) = &self.reverse {
            if let Ok(info) = rx.try_recv() {
                self.reverse = None;
                if let Some(info) = info {
                    set(p, "mapLocationInfo", info);
                }
            }
        }
    }

    /// Panoul hărții, deschis din butonul „Hartă”.
    pub fn panel(&mut self, ui: &mut Ui, t: &I18n, p: &mut ProjectData) {
        if !self.open {
            self.open_for(p);
        }
        let Some((center, live)) = self.view else { return };
        ui.add_space(6.0);
        self.anchor_section(ui, t, p, center);
        if anchor(p).is_some() {
            ui.add_space(8.0);
            w::fold(ui, "fold_map_view", t.t("native.mapDisplay"), true, |ui| self.display_section(ui, t, p, live));
            ui.add_space(4.0);
            w::fold(ui, "fold_topo", t.t("topo.title"), !topo_points(p).is_empty(), |ui| self.topo_section(ui, t, p));
        }
        ui.add_space(8.0);
    }

    /// Caută pe hartă textul din `query`.
    fn start_search(&mut self, ctx: &egui::Context) {
        let q = url_encode(self.query.trim());
        self.results.clear();
        self.error = None;
        self.searched = true;
        self.search = Some(spawn(ctx, move || {
            let d = get_json(&format!("https://nominatim.openstreetmap.org/search?q={q}&format=json&limit=5&addressdetails=0"))?;
            Ok(d.as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|r| {
                            let lat = r.get("lat")?.as_str()?.parse().ok()?;
                            let lon = r.get("lon")?.as_str()?.parse().ok()?;
                            Some((r.get("display_name")?.as_str()?.to_string(), lat, lon))
                        })
                        .collect()
                })
                .unwrap_or_default())
        }));
    }

    /// Pune harta în proiect, cu punctul ales în `center` (coordonate de desen).
    fn set_anchor(&mut self, ctx: &egui::Context, p: &mut ProjectData, lat: f64, lng: f64, center: (f64, f64)) {
        let sr = crate::canvas::scale_ratio(p);
        p.network_canvas_settings.map_anchor = Some(MapAnchor { lat, lng, world_x: center.0, world_y: center.1, tile_zoom: compute_tile_zoom(lat, sr) });
        set(p, "mapLocationInfo", Value::Null);
        self.error = None;
        self.reverse = Some(spawn(ctx, move || reverse_geocode(lat, lng)));
    }

    /// Căutarea localității proiectului; locul ales devine harta rețelei.
    pub fn place_search(&mut self, ui: &mut Ui, t: &I18n, p: &mut ProjectData, center: (f64, f64)) {
        let pl = pal(ui);
        let name = p.general.locality.trim().to_string();
        if self.search.is_some() {
            ui.spinner();
        } else if name.chars().count() >= 2 && self.results.is_empty() && w::primary_button(ui, &t.tf("step1.findPlace", &[("name", &name)])).clicked() {
            self.query = [name.as_str(), p.general.county.trim()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
            self.start_search(ui.ctx());
        }
        if let Some(e) = &self.error {
            ui.add(egui::Label::new(RichText::new(e).size(13.0).color(pl.danger)).wrap());
        } else if self.searched && self.search.is_none() && self.results.is_empty() {
            ui.label(RichText::new(t.t("step1.mapNone")).size(14.0).color(pl.warning));
        }
        if !self.results.is_empty() {
            ui.label(RichText::new(t.t("step1.mapPick")).size(14.0).color(pl.muted));
        }
        let picked =
            self.results.iter().find(|(name, ..)| ui.add(egui::Button::new(RichText::new(name).size(13.5).color(pl.ink)).wrap().min_size(egui::vec2(ui.available_width(), 0.0))).clicked()).cloned();
        if let Some((_, lat, lng)) = picked {
            self.results.clear();
            self.searched = false;
            self.set_anchor(ui.ctx(), p, lat, lng, center);
        }
    }

    fn anchor_section(&mut self, ui: &mut Ui, t: &I18n, p: &mut ProjectData, center: (f64, f64)) {
        let pl = pal(ui);
        ui.label(RichText::new(t.t("native.mapSearch")).size(12.5).color(pl.ink2));
        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("ex: Timișoara…").desired_width(ui.available_width() - 78.0));
            go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.add_enabled(self.search.is_none() && self.query.trim().len() >= 2, egui::Button::new(t.t("native.search"))).clicked() {
                go = true;
            }
        });
        if go && self.query.trim().len() >= 2 {
            self.start_search(ui.ctx());
        }
        if self.search.is_some() {
            ui.add_space(4.0);
            ui.spinner();
        }
        // Sugestiile: rânduri pe toată lățimea, cu același aspect ca un câmp.
        let mut picked = None;
        for (name, lat, lng) in &self.results {
            ui.add_space(3.0);
            let b = egui::Button::new(RichText::new(name).size(12.0).color(pl.ink)).wrap().min_size(egui::vec2(ui.available_width(), 0.0));
            if ui.add(b).clicked() {
                picked = Some((name.clone(), *lat, *lng));
            }
        }
        if let Some((name, lat, lng)) = picked {
            self.lat = format!("{lat:.6}");
            self.lng = format!("{lng:.6}");
            self.query = name.split(',').take(2).collect::<Vec<_>>().join(",");
            self.results.clear();
        }
        ui.add_space(8.0);
        ui.columns(2, |c| {
            w::text_field(&mut c[0], t.t("native.latitude"), &mut self.lat, "45.748900");
            w::text_field(&mut c[1], t.t("native.longitude"), &mut self.lng, "21.208700");
        });
        if let Some(e) = &self.error {
            ui.label(RichText::new(e).size(12.0).color(pl.danger));
        }
        ui.add_space(8.0);
        let full = egui::vec2(ui.available_width(), 28.0);
        if ui.add_sized(full, egui::Button::new(RichText::new(t.t("native.mapConfirm")).color(pl.accent_fg)).fill(pl.accent).stroke(egui::Stroke::NONE)).clicked() {
            match (w::parse_decimal(&self.lat), w::parse_decimal(&self.lng)) {
                (Some(lat), Some(lng)) if lat.abs() <= 90.0 && lng.abs() <= 180.0 => {
                    self.set_anchor(ui.ctx(), p, lat, lng, center);
                }
                _ => self.error = Some(t.t("native.invalidCoords").to_string()),
            }
        }
        if anchor(p).is_some() {
            ui.add_space(4.0);
            if ui.add_sized(full, egui::Button::new(RichText::new(t.t("native.mapDisable")).color(pl.ink2))).clicked() {
                p.network_canvas_settings.map_anchor = None;
                set(p, "mapLocationInfo", Value::Null);
            }
        }
    }

    /// Alegerea sursei: OpenStreetMap, un serviciu de dale al utilizatorului sau un fișier MBTiles.
    fn source_section(&mut self, ui: &mut Ui, t: &I18n) {
        let pl = pal(ui);
        let options: Vec<(String, String)> = ["osm", "url", "file"].iter().map(|k| (k.to_string(), t.t(&format!("mapSource.{k}")).to_string())).collect();
        let now = if self.draft.is_some() { "url" } else { self.source.key() };
        let mut key = now.to_string();
        if w::combo(ui, t.t("mapSource.title"), &mut key, &options) {
            self.draft = None;
            match key.as_str() {
                "osm" => self.source = MapSource::Osm,
                "url" => self.draft = Some(Default::default()),
                _ => {
                    if let Some(path) = rfd::FileDialog::new().add_filter("MBTiles", &["mbtiles"]).pick_file() {
                        match crate::tiles::check_mbtiles(&path) {
                            Ok(()) => self.source = MapSource::File { path },
                            Err(e) => self.error = Some(format!("{}: {e}", t.t("mapSource.badFile"))),
                        }
                    }
                }
            }
        }
        if let MapSource::Url { url, attribution } = &self.source {
            if self.draft.is_none() {
                self.draft = Some((url.clone(), attribution.clone()));
            }
        }
        if let Some((url, attribution)) = &mut self.draft {
            w::text_field(ui, t.t("mapSource.address"), url, "https://…/{z}/{x}/{y}.jpg");
            w::text_field(ui, t.t("mapSource.attribution"), attribution, "© …");
            let next = MapSource::Url { url: url.trim().to_string(), attribution: attribution.trim().to_string() };
            if !url.trim().is_empty() && !next.is_valid() {
                ui.add(egui::Label::new(RichText::new(t.t("mapSource.badAddress")).size(12.0).color(pl.danger)).wrap());
            }
            ui.add_enabled_ui(next.is_valid() && next != self.source, |ui| {
                if w::secondary_button(ui, t.t("mapSource.use")).clicked() {
                    self.source = next;
                }
            });
        }
        if let MapSource::File { path } = &self.source {
            ui.add(egui::Label::new(RichText::new(path.file_name().unwrap_or_default().to_string_lossy()).size(12.0).color(pl.ink2)).truncate());
        }
        ui.add(egui::Label::new(RichText::new(t.t(&format!("mapSource.{}Hint", if self.draft.is_some() { "url" } else { self.source.key() }))).size(12.0).color(pl.muted)).wrap());
        ui.add_space(8.0);
    }

    fn display_section(&mut self, ui: &mut Ui, t: &I18n, p: &mut ProjectData, live: View) {
        let pl = pal(ui);
        self.source_section(ui, t);
        ui.label(RichText::new(t.t("native.mapLock")).size(12.5).color(pl.ink2));
        ui.add_space(2.0);
        ui.columns(3, |c| {
            for (i, (key, label)) in [("mapLockPan", "native.lockPan"), ("mapLockZoom", "native.lockZoom"), ("mapLockRotation", "native.lockRotation")].into_iter().enumerate() {
                let on = flag(p, key);
                if w::tool_button_w(&mut c[i], t.t(label), on).clicked() {
                    let on = !on;
                    set(p, key, json!(on));
                    let pan_or_zoom = flag(p, "mapLockPan") || flag(p, "mapLockZoom");
                    if on && key != "mapLockRotation" {
                        // starea vederii din momentul blocării
                        set(p, "mapLockedState", json!({ "zoom": live.zoom, "pan": { "x": live.pan.x, "y": live.pan.y } }));
                    } else if !pan_or_zoom {
                        set(p, "mapLockedState", Value::Null);
                    }
                }
            }
        });
        ui.add_space(10.0);
        // Glisoarele ocupă toată lățimea; valoarea apare în dreapta lor.
        ui.spacing_mut().slider_width = (ui.available_width() - 64.0).max(60.0);
        let mut op = opacity(p);
        ui.label(RichText::new(t.t("native.mapOpacity")).size(12.5).color(pl.ink2));
        if ui.add(egui::Slider::new(&mut op, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))).changed() {
            set(p, "mapOpacity", json!(op));
        }
        ui.add_space(8.0);
        let mut rot = rotation(p);
        let unlocked = !flag(p, "mapLockRotation");
        ui.horizontal(|ui| {
            ui.label(RichText::new(t.t("native.mapRotation")).size(12.5).color(pl.ink2));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(unlocked, egui::Button::new(RichText::new(t.t("canvas.resetRotation")).size(13.0)).small()).clicked() {
                    set(p, "mapRotation", json!(0.0));
                }
            });
        });
        if ui.add_enabled(unlocked, egui::Slider::new(&mut rot, -180.0..=180.0).suffix("°").step_by(0.5)).changed() {
            set(p, "mapRotation", json!(rot));
        }
        ui.add_space(10.0);
        let mut auto = auto_terrain(p);
        if ui.checkbox(&mut auto, RichText::new(t.t("terrain.autoToggle")).size(12.5)).changed() {
            set(p, "autoTerrainCota", json!(auto));
        }
        ui.add(egui::Label::new(RichText::new(t.t("terrain.attribution")).size(12.0).color(pl.muted)).wrap());
        ui.add_space(8.0);
        let mut depth = hidro_core::export::pipe_depth(p);
        if w::num_field(ui, t.t("native.pipeDepth"), &mut depth, Some("m"), None) {
            set(p, "pipeDepth", json!(depth.clamp(0.3, 5.0)));
        }
    }

    fn topo_section(&mut self, ui: &mut Ui, t: &I18n, p: &mut ProjectData) {
        let pl = pal(ui);
        let n_pts = topo_points(p).len();
        ui.add(egui::Label::new(RichText::new(t.t("topo.formats")).size(12.0).color(pl.muted)).wrap());
        ui.label(RichText::new(t.tf("native.topoCount", &[("n", &n_pts.to_string())])).size(12.0).color(pl.muted));
        ui.add_space(6.0);
        let crs_opts = [(Crs::Auto, "topo.crsAuto"), (Crs::Stereo70, "topo.crsStereo70"), (Crs::Stereo70En, "topo.crsStereo70en"), (Crs::Wgs84, "topo.crsWgs84")];
        let cur = self.crs.unwrap_or(Crs::Auto);
        let options: Vec<(String, String)> = crs_opts.iter().map(|(c, k)| (format!("{}", *c as u8), t.t(k).to_string())).collect();
        let mut sel = format!("{}", cur as u8);
        if w::combo(ui, t.t("topo.crs"), &mut sel, &options) {
            if let Some((c, _)) = crs_opts.iter().find(|(c, _)| format!("{}", *c as u8) == sel) {
                self.crs = Some(*c);
            }
        }
        ui.add_space(6.0);
        let mut radius = topo_radius(p);
        if w::num_field(ui, t.t("topo.radius"), &mut radius, Some("m"), None) {
            set(p, "topoRadius", json!(radius.clamp(0.5, 100.0)));
        }
        ui.add_space(8.0);
        let full = egui::vec2(ui.available_width(), 28.0);
        if ui.add_sized(full, egui::Button::new(RichText::new(t.t("topo.chooseFile")).color(pl.ink2))).clicked() {
            self.import_topo(t, p);
        }
        if n_pts > 0 {
            ui.add_space(4.0);
            if ui.add_sized(full, egui::Button::new(RichText::new(t.t("topo.clear")).color(pl.ink2))).clicked() {
                p.network_canvas_settings.topo_points.clear();
                // Cotele preluate din topo devin din nou eligibile pentru DEM.
                for s in &mut p.network_sections {
                    if s.cota_up_source.as_deref() == Some("topo") {
                        s.cota_up = None;
                        s.cota_up_source = None;
                    }
                    if s.cota_down_source.as_deref() == Some("topo") {
                        s.cota_down = None;
                        s.cota_down_source = None;
                    }
                }
            }
        }
        if let Some(n) = &self.notice {
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(n).size(12.0).color(pl.ink2)).wrap());
        }
    }

    pub fn import_topo(&mut self, t: &I18n, p: &mut ProjectData) {
        let Some(path) = rfd::FileDialog::new().add_filter("Topo", &["csv", "txt", "gpx", "kml"]).pick_file() else { return };
        let text = match std::fs::read(&path) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                self.notice = Some(e.to_string());
                return;
            }
        };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let res = topo::parse_file(&name, &text, self.crs.unwrap_or(Crs::Auto));
        let mut pts = topo_points(p).to_vec();
        let mut duplicates = 0;
        for (name, ll, z) in &res.points {
            // Același punct importat a doua oară (ex. același fișier) nu se dublează.
            if pts.iter().any(|q| (q.lat - ll.lat).abs() < 1e-9 && (q.lng - ll.lng).abs() < 1e-9 && (q.z - z).abs() < 1e-6) {
                duplicates += 1;
                continue;
            }
            pts.push(TopoPoint { id: uuid::Uuid::new_v4().to_string(), lat: ll.lat, lng: ll.lng, z: *z, name: name.clone() });
        }
        p.network_canvas_settings.topo_points = pts;
        self.notice = Some(t.tf("native.topoImported", &[("n", &(res.points.len() - duplicates).to_string()), ("noz", &res.skipped_no_z.to_string()), ("bad", &res.skipped_invalid.to_string())]));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn url_encoding() {
        assert_eq!(super::url_encode("Cluj-Napoca, România"), "Cluj-Napoca%2C%20Rom%C3%A2nia");
    }
}

#[cfg(test)]
mod scale_tests {
    use super::*;
    use hidro_core::geo::world_to_latlng;
    use hidro_core::model::{SchemaElement, SchemaKind};
    use hidro_core::schema::meters_per_px;

    #[test]
    fn changing_the_scale_keeps_the_network_on_the_map() {
        let mut p = ProjectData::default();
        // tile_zoom greșit, ca în proiectele salvate la 1:500 de versiunile vechi
        p.network_canvas_settings.map_anchor = Some(MapAnchor { lat: 45.75, lng: 21.23, world_x: 100.0, world_y: 50.0, tile_zoom: 19.0 });
        p.network_schema = vec![SchemaElement { kind: SchemaKind::Tronson, x: 0.0, y: 0.0, x2: Some(400.0), y2: Some(300.0), ..Default::default() }];
        let state = |p: &ProjectData, v: View| {
            let e = &p.network_schema[0];
            let end = (e.x2.unwrap(), e.y2.unwrap());
            (world_to_latlng(end.0, end.1, &anchor(p).unwrap(), 0.0), e.path_length() * meters_per_px(crate::canvas::scale_ratio(p)), v.to_screen(end.0, end.1))
        };
        let live = View { origin: Pos2::ZERO, pan: Vec2::new(10.0, 20.0), zoom: 1.0 };
        let before = state(&p, live);
        let v = change_scale(&mut p, 200.0, live).unwrap();
        let after = state(&p, v);
        assert!((before.0.lat - after.0.lat).abs() < 1e-9 && (before.0.lng - after.0.lng).abs() < 1e-9);
        assert!((before.1 - after.1).abs() < 1e-6, "lungimea nu se schimbă");
        assert!(before.2.distance(after.2) < 0.01, "imaginea rămâne pe loc");
    }
}

#[cfg(test)]
mod lock_tests {
    use super::*;

    #[test]
    fn locked_view_overrides_live_zoom_and_pan() {
        let mut p = ProjectData::default();
        let live = View { origin: Pos2::ZERO, pan: Vec2::new(10.0, 20.0), zoom: 2.0 };
        assert_eq!(map_view(&p, live), live);
        set(&mut p, "mapLockedState", json!({"zoom": 0.5, "pan": {"x": 1.0, "y": 2.0}}));
        set(&mut p, "mapLockZoom", json!(true));
        let v = map_view(&p, live);
        assert_eq!((v.zoom, v.pan), (0.5, Vec2::new(10.0, 20.0)));
        set(&mut p, "mapLockPan", json!(true));
        assert_eq!(map_view(&p, live).pan, Vec2::new(1.0, 2.0));
    }
}
