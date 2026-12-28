//! Editorul grafic al schemei rețelei (echivalentul `NetworkCanvas.tsx`).
//!
//! Coordonatele elementelor sunt în „pixeli lume”; ecran = origine + pan + lume × zoom.
//! Dimensiunile vizuale (grosimi, fonturi, simboluri) urmează regula din React:
//! `vs = clamp(1/zoom, 1, 8)`, deci la zoom mic simbolurile nu dispar.

use crate::i18n::I18n;
use crate::widgets::{self as w, pal};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use hidro_core::model::{ProjectData, SchemaElement, SchemaKind};
use hidro_core::schema::{self, meters_per_px};
use serde_json::{json, Value};

mod draw;
mod edit;
mod geometry;
use draw::*;
use edit::*;
use geometry::*;

const ZOOM_MIN: f32 = 0.05;
const ZOOM_MAX: f32 = 40.0;
const SNAP_PX: f32 = 14.0;
const HIT_PX: f32 = 10.0;
const DOT_R: f32 = 7.0;
// Dimensiunile simbolurilor sunt cele din `hidro_core::schema` (comune cu topologia și DXF-ul).
const BOX_W: f32 = schema::BOX_W as f32;
const BOX_H: f32 = schema::BOX_H as f32;
const CIRCLE_R: f32 = schema::CIRCLE_R as f32;
const ARROW_SZ: f32 = 14.0;
const SUB_W: f32 = schema::SUB_W as f32;
const SUB_H: f32 = schema::SUB_H as f32;
const UNDO_MAX: usize = 60;

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
/// Culorile desenului pentru tema curentă (luminoasă sau întunecată).
#[derive(Clone, Copy)]
struct Colors {
    bg: Color32,
    tronson: Color32,
    /// Doar pentru probleme (viteză, diametru, presiune, legătură).
    red: Color32,
    rezervor: Color32,
    hidrant: Color32,
    camin_g: Color32,
    camin_a: Color32,
    selected: Color32,
    grid: Color32,
    snap: Color32,
    sub_fill: Color32,
    sub_brd: Color32,
    sub_text: Color32,
    /// Textele și contururile neutre.
    ink: Color32,
    /// Conturul din jurul conductelor, ca să se vadă și peste hartă.
    casing: Color32,
    /// Fundalul etichetelor de pe conducte.
    pill: Color32,
}

impl Colors {
    fn new(dark: bool) -> Self {
        let c = |light: u32, dark_c: u32| rgb(if dark { dark_c } else { light });
        Self {
            bg: c(0xFBFBFA, 0x16191B),
            tronson: c(0x1F5F99, 0x84B4D8),
            red: c(0xC23A30, 0xE58A80),
            rezervor: c(0x1F5F99, 0x5BA3D9),
            hidrant: c(0xB8433B, 0xE08D86),
            camin_g: c(0x3F5F86, 0x8AA3C0),
            camin_a: c(0x5F82A6, 0x9DB5CC),
            selected: c(0x1F5F99, 0x84B4D8),
            grid: c(0xE1E5E8, 0x24292D),
            snap: c(0xB7791F, 0xDDBB74),
            sub_fill: c(0xF1F4F3, 0x1E2726),
            sub_brd: c(0x4F7F79, 0x7BA39D),
            sub_text: c(0x3F6B65, 0x9ABBB6),
            ink: c(0x1B1E21, 0xECEEF0),
            casing: c(0xFFFFFF, 0x16191B),
            pill: c(0x1B1E21, 0x343B40),
        }
    }
}

/// Culorile predefinite pentru tronsoane (cheile de traducere din `step8.*`).
pub const COLOR_PRESETS: &[(&str, &str)] = &[
    ("#1a1a1a", "colorDefault"),
    ("#1d4ed8", "colorPrimary"),
    ("#16a34a", "colorSecondary"),
    ("#ea580c", "colorTertiary"),
    ("#7c3aed", "colorType4"),
    ("#db2777", "colorType5"),
    ("#0891b2", "colorType6"),
    ("#ca8a04", "colorType7"),
];

pub const SCALE_PRESETS: &[f64] = &[50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0];
pub const GRID_SPACINGS: &[f64] = &[1.0, 5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 500.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Tronson,
    Polyline,
    Rezervor,
    Sursa,
    Hidrant,
    CaminGrav,
    CaminAer,
    Subsistem,
    Text,
    Measure,
    Eraser,
}

/// Numele scurt al unui instrument.
fn tool_name(t: &I18n, key: &str) -> &'static str {
    let short = if matches!(key, "rezervor" | "sursa") { key.to_string() } else { format!("{key}Short") };
    t.t(&format!("canvas.tools.{short}"))
}

impl Tool {
    const ALL: [(Tool, &'static str); 12] = [
        (Tool::Select, "select"),
        (Tool::Tronson, "tronson"),
        (Tool::Polyline, "polyline"),
        (Tool::Rezervor, "rezervor"),
        (Tool::Sursa, "sursa"),
        (Tool::Hidrant, "hidrant"),
        (Tool::CaminGrav, "caminGrav"),
        (Tool::CaminAer, "caminAer"),
        (Tool::Subsistem, "subsistem"),
        (Tool::Text, "text"),
        (Tool::Measure, "measure"),
        (Tool::Eraser, "eraser"),
    ];

    /// Litera scurtăturii de tastatură (cu focus pe desen).
    pub fn shortcut_key(self) -> egui::Key {
        match self {
            Tool::Select => egui::Key::V,
            Tool::Tronson => egui::Key::L,
            Tool::Polyline => egui::Key::P,
            Tool::Rezervor => egui::Key::R,
            Tool::Sursa => egui::Key::S,
            Tool::Hidrant => egui::Key::H,
            Tool::CaminGrav => egui::Key::G,
            Tool::CaminAer => egui::Key::A,
            Tool::Subsistem => egui::Key::U,
            Tool::Text => egui::Key::T,
            Tool::Measure => egui::Key::M,
            Tool::Eraser => egui::Key::E,
        }
    }

    /// Se poate plasa prin tragere din paletă direct pe desen.
    fn droppable(self) -> bool {
        self.kind().is_some() || matches!(self, Tool::Text | Tool::Subsistem)
    }

    fn kind(self) -> Option<SchemaKind> {
        Some(match self {
            Tool::Rezervor => SchemaKind::Rezervor,
            Tool::Sursa => SchemaKind::Sursa,
            Tool::Hidrant => SchemaKind::Hidrant,
            Tool::CaminGrav => SchemaKind::CaminGrav,
            Tool::CaminAer => SchemaKind::CaminAer,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hit {
    Start,
    End,
    Body,
}

#[derive(Debug, Clone)]
enum Drag {
    None,
    Pan,
    Move {
        id: String,
        hit: Hit,
        last: Pos2,
    },
    Label {
        id: String,
        last: Pos2,
    },
    Draw {
        start: Pos2,
        end: Pos2,
    },
    Resize {
        id: String,
    },
    /// Un punct de inflexiune al tronsonului ales.
    Vertex {
        id: String,
        idx: usize,
    },
    /// Selecție prin dreptunghi (cu Shift / Ctrl apăsat), în coordonate lume.
    Marquee {
        start: Pos2,
        end: Pos2,
    },
}

/// Comenzi din bara laterală pe care le execută aplicația.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    ImportLines,
    Reorient,
}

pub struct CanvasUi {
    pub request: Option<Request>,
    /// Id-urile tronsoanelor de calcul cu probleme, desenate cu roșu.
    pub problems: std::collections::HashSet<String>,
    /// Culorile tronsoanelor după criteriul ales, cu legenda lor.
    pub tints: crate::tint::Tints,
    zoom: f32,
    pan: Vec2,
    pub tool: Tool,
    pub selected: Option<String>,
    /// Elementele selectate în plus față de `selected` (selecție multiplă).
    multi: Vec<String>,
    /// Elementele copiate (clipboard-ul desenului).
    clipboard: Vec<SchemaElement>,
    /// „Mută”: următorul click stabilește noua poziție a selecției.
    pending_move: bool,
    /// Mesajul „harta nu se poate încărca” (tradus la fiecare cadru din `ui`).
    offline_text: &'static str,
    /// Textul afișat cât timp „Mută” așteaptă destinația.
    move_hint: &'static str,
    /// Istoric „refă” (Ctrl+Shift+Z / Ctrl+Y).
    redo: Vec<Vec<SchemaElement>>,
    /// Punctele măsurătorii în curs (instrumentul Riglă).
    measure: Vec<Pos2>,
    /// Selecția din cadrul anterior, ca grupurile să se extindă doar pentru elementele nou alese.
    prev_sel: Vec<String>,
    /// Ultimul punct al unei poliline în curs de desenare.
    poly_pts: Vec<Pos2>,
    /// Punctul (în schemă) în care s-a deschis meniul contextual.
    ctx_world: Pos2,
    drag: Drag,
    undo: Vec<Vec<SchemaElement>>,
    /// Subsistemul în care se editează (id-ul elementului din schema principală).
    active_sub: Option<String>,
    /// Snapshot luat la începutul unei tragere, împins în istoric doar dacă s-a schimbat ceva.
    pending_undo: Option<Vec<SchemaElement>>,
    /// Elementul mutat cu săgețile: o serie de apăsări consumă un singur pas de anulare.
    kb_move_id: Option<String>,
    fitted: bool,
    /// Dalele hărții de fundal (create la prima ancorare a hărții).
    tiles: Option<crate::tiles::TileCache>,
    pub map: crate::map_ui::MapWindow,
    last_rect: Rect,
    /// Se desenează imaginea exportată: tema luminoasă, fără indicatorii de interfață.
    capturing: bool,
    /// Cursorul de la tastatură (în coordonate de schemă), când se desenează fără mouse.
    kb_cursor: Option<Pos2>,
    /// Începutul unui tronson început cu tastatura (Enter), în așteptarea capătului.
    kb_tronson: Option<Pos2>,
    /// Mesaj pentru utilizator (text, eroare), preluat de aplicație ca notificare.
    pub notice: Option<(String, bool)>,
}

impl Default for CanvasUi {
    fn default() -> Self {
        Self {
            request: None,
            problems: Default::default(),
            tints: Default::default(),
            zoom: 1.0,
            pan: Vec2::new(60.0, 220.0),
            tool: Tool::Select,
            selected: None,
            multi: Vec::new(),
            clipboard: Vec::new(),
            pending_move: false,
            move_hint: "",
            offline_text: "",
            poly_pts: Vec::new(),
            redo: Vec::new(),
            measure: Vec::new(),
            prev_sel: Vec::new(),
            ctx_world: Pos2::ZERO,
            drag: Drag::None,
            undo: Vec::new(),
            active_sub: None,
            pending_undo: None,
            kb_move_id: None,
            fitted: false,
            tiles: None,
            map: Default::default(),
            last_rect: Rect::NOTHING,
            capturing: false,
            kb_cursor: None,
            kb_tronson: None,
            notice: None,
        }
    }
}

// ─── Setări (în `networkCanvasSettings`, păstrat ca JSON) ─────────────────────

fn setting_f64(p: &ProjectData, key: &str, default: f64) -> f64 {
    p.network_canvas_settings.get(key).and_then(Value::as_f64).unwrap_or(default)
}
fn setting_bool(p: &ProjectData, key: &str, default: bool) -> bool {
    p.network_canvas_settings.get(key).and_then(Value::as_bool).unwrap_or(default)
}
fn set_setting(p: &mut ProjectData, key: &str, v: Value) {
    p.network_canvas_settings.set(key, v);
}

pub fn scale_ratio(p: &ProjectData) -> f64 {
    setting_f64(p, "scaleRatio", 1000.0)
}

// ─── Geometrie ────────────────────────────────────────────────────────────────

impl CanvasUi {
    fn level<'a>(&self, p: &'a mut ProjectData) -> &'a mut Vec<SchemaElement> {
        if let Some(id) = &self.active_sub {
            if let Some(i) = p.network_schema.iter().position(|e| &e.id == id && e.kind == SchemaKind::Subsistem) {
                return p.network_schema[i].children.get_or_insert_with(Vec::new);
            }
        }
        &mut p.network_schema
    }

    fn checkpoint(&mut self, p: &ProjectData) {
        self.kb_move_id = None;
        self.redo.clear();
        self.undo.push(p.network_schema.clone());
        if self.undo.len() > UNDO_MAX {
            self.undo.remove(0);
        }
    }

    fn vs(&self) -> f32 {
        (1.0 / self.zoom).clamp(1.0, 8.0)
    }

    fn to_screen(&self, origin: Pos2, p: Pos2) -> Pos2 {
        origin + self.pan + p.to_vec2() * self.zoom
    }

    fn to_world(&self, origin: Pos2, s: Pos2) -> Pos2 {
        ((s - origin - self.pan) / self.zoom).to_pos2()
    }

    /// Încadrează schema în zona vizibilă (la prima afișare și la „Încadrează”), ferind panourile
    /// de deasupra desenului.
    fn fit(&mut self, level: &[SchemaElement], rect: Rect) {
        let inner = if self.capturing || rect.width() < 500.0 { rect } else { Rect::from_min_max(rect.min + Vec2::new(24.0, 84.0), rect.max - Vec2::new(24.0, 34.0)) };
        let Some(bb) = bounds(level) else {
            self.zoom = 1.0;
            self.pan = Vec2::new(60.0, rect.height() / 2.0);
            return;
        };
        // Marginea acoperă simbolurile și etichetele, care au dimensiune fixă pe ecran.
        let bb = bb.expand(90.0);
        (self.zoom, _) = fit_view(bb, inner);
        self.zoom = self.zoom.max(ZOOM_MIN);
        self.pan = inner.size() / 2.0 - bb.center().to_vec2() * self.zoom;
        self.pan += inner.min - rect.min;
    }

    fn snap(&self, p: &ProjectData, level: &[SchemaElement], world: Pos2, exclude: Option<&str>) -> (Pos2, bool) {
        if setting_bool(p, "snapToEndpoints", true) {
            let r = SNAP_PX / self.zoom;
            let mut best: Option<(f32, Pos2)> = None;
            for el in level.iter().filter(|e| Some(e.id.as_str()) != exclude) {
                for c in connection_points(el) {
                    let d = c.distance(world);
                    if d < r && best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, c));
                    }
                }
            }
            if let Some((_, c)) = best {
                return (c, true);
            }
        }
        if setting_bool(p, "snapToGrid", false) {
            let step = (setting_f64(p, "gridSpacing", 10.0) / meters_per_px(scale_ratio(p))) as f32;
            if step > 0.0 {
                return (Pos2::new((world.x / step).round() * step, (world.y / step).round() * step), true);
            }
        }
        (world, false)
    }

    /// Planul 2D ca imagine PNG: toată rețeaua încadrată, în tema luminoasă, cu titlu, nord și
    /// scară grafică. Se desenează în memorie, deci nu contează ce se vede pe ecran; dacă harta
    /// nu se încarcă în timp util, imaginea iese fără ea.
    pub fn plan_png(t: &I18n, p: &ProjectData, r: &hidro_core::pipeline::ProjectResults, source: crate::tiles::MapSource) -> Result<Vec<u8>, String> {
        let mut p = p.clone();
        // Harta blocată pe loc e un ajutor de desen; în imagine stă sub rețea.
        for key in ["mapLockPan", "mapLockZoom", "mapLockedState"] {
            set_setting(&mut p, key, Value::Null);
        }
        let mut c = Self { capturing: true, fitted: true, tints: crate::tint::compute(&p, r, t, false), problems: crate::check_ui::problem_sections(&p, r), ..Default::default() };
        c.map.source = source;
        let pts: Vec<Pos2> = p.network_schema.iter().flat_map(anchor_points).collect();
        let tall = !pts.is_empty() && Rect::from_points(&pts).aspect_ratio() < 0.9;
        let size = if tall { Vec2::new(990.0, 1400.0) } else { Vec2::new(1400.0, 990.0) };
        let head = if p.general.name.is_empty() { 0.0 } else { 56.0 };
        let img = crate::offscreen::render(size, 2.0, |ui| {
            let ctx = ui.ctx().clone();
            let (page, resp) = ui.allocate_exact_size(size, Sense::hover());
            let page = Rect::from_min_size(page.min, size);
            ui.painter().rect_filled(page, 0.0, Color32::WHITE);
            let rect = Rect::from_min_max(page.min + Vec2::new(0.0, head), page.max);
            if crate::map_ui::anchor(&p).is_some() {
                let source = c.map.source.clone();
                c.tiles.get_or_insert_with(|| crate::tiles::TileCache::new(&ctx, source)).poll(&ctx);
            }
            c.fit(&p.network_schema, rect);
            c.paint(ui, rect, &mut p, &resp);
            c.paint_frame(ui.painter(), page, rect, &p);
            !c.tiles.as_ref().is_some_and(|t| t.loading())
        });
        crate::offscreen::png(&img)
    }

    /// Vederea pe o zonă goală, foarte apropiată.
    #[cfg(test)]
    pub fn look_away_for_test(&mut self) {
        (self.zoom, self.pan, self.fitted) = (ZOOM_MAX, Vec2::splat(-1.0e5), true);
    }

    /// Titlul, nordul și scara grafică din jurul imaginii exportate.
    fn paint_frame(&self, painter: &egui::Painter, page: Rect, rect: Rect, p: &ProjectData) {
        let ink = rgb(0x1B1E21);
        let g = &p.general;
        let medium = |s: f32| FontId::new(s, egui::FontFamily::Name("Medium".into()));
        let title = painter.text(Pos2::new(page.left() + 24.0, (page.top() + rect.top()) / 2.0), Align2::LEFT_CENTER, &g.name, medium(20.0), ink);
        let place = [g.locality.as_str(), g.county.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        if rect.top() > page.top() {
            painter.text(Pos2::new((title.right() + 16.0).max(page.left()), title.center().y), Align2::LEFT_CENTER, place, FontId::proportional(14.0), rgb(0x535A61));
        }
        let plate = |r: Rect| painter.rect_filled(r, CornerRadius::same(6), Color32::from_white_alpha(225));

        // Nordul urmează rotirea hărții.
        let c = Pos2::new(rect.right() - 44.0, rect.top() + 78.0);
        plate(Rect::from_center_size(c + Vec2::new(0.0, 4.0), Vec2::new(52.0, 72.0)));
        let (s, co) = (crate::map_ui::rotation(p) as f32).to_radians().sin_cos();
        let at = |x: f32, y: f32| c + Vec2::new(x * co - y * s, x * s + y * co);
        painter.add(Shape::convex_polygon(vec![at(0.0, -24.0), at(9.0, 14.0), at(0.0, 6.0)], ink, Stroke::NONE));
        painter.add(Shape::closed_line(vec![at(0.0, -24.0), at(0.0, 6.0), at(-9.0, 14.0)], Stroke::new(1.2, ink)));
        painter.text(c + Vec2::new(0.0, 18.0), Align2::CENTER_TOP, "N", medium(14.0), ink);

        // Scara grafică: o lungime rotundă, de cel mult 220 de puncte.
        let px_per_m = self.zoom / meters_per_px(scale_ratio(p)) as f32;
        let most = 220.0 / px_per_m;
        let unit = 10f32.powf(most.log10().floor());
        let len = [5.0, 2.0, 1.0].into_iter().map(|k| k * unit).find(|l| *l <= most).unwrap_or(unit);
        let w = len * px_per_m;
        let a = Pos2::new(rect.right() - 40.0 - w, rect.bottom() - 26.0);
        plate(Rect::from_min_max(a - Vec2::new(16.0, 30.0), a + Vec2::new(w + 26.0, 14.0)));
        painter.rect_stroke(Rect::from_min_size(a, Vec2::new(w, 6.0)), 0.0, Stroke::new(1.2, ink), egui::StrokeKind::Middle);
        painter.rect_filled(Rect::from_min_size(a, Vec2::new(w / 2.0, 6.0)), 0.0, ink);
        for (k, text) in [(0.0, "0".to_string()), (1.0, if len >= 1000.0 { format!("{} km", len / 1000.0) } else { format!("{len} m") })] {
            painter.text(a + Vec2::new(w * k, -5.0), Align2::CENTER_BOTTOM, text, FontId::proportional(13.0), ink);
        }
    }

    /// Comenzile de la tastatură ale desenului (apelat doar când desenul are focus).
    fn keyboard(&mut self, ui: &mut Ui, rect: Rect, p: &mut ProjectData) {
        let origin = rect.min;
        let thr = HIT_PX / self.zoom;
        let (dx, dy, shift, alt, zin, zout, enter, next, prev, esc) = ui.input(|i| {
            let k = |key| i.key_pressed(key) as i32 as f32;
            (
                k(egui::Key::ArrowRight) - k(egui::Key::ArrowLeft),
                k(egui::Key::ArrowDown) - k(egui::Key::ArrowUp),
                i.modifiers.shift,
                i.modifiers.alt,
                i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals),
                i.key_pressed(egui::Key::Minus),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::PageDown),
                i.key_pressed(egui::Key::PageUp),
                i.key_pressed(egui::Key::Escape),
            )
        });
        // Litere = instrumente (V, L, R, S, H, G, A, U, T, E), doar fără modificatori.
        let plain = ui.input(|i| !i.modifiers.any());
        if plain {
            for (tool, _) in Tool::ALL {
                if ui.input(|i| i.key_pressed(tool.shortcut_key())) {
                    self.tool = tool;
                    self.kb_tronson = None;
                    self.drag = Drag::None;
                }
            }
        }
        if esc {
            self.kb_tronson = None;
            if matches!(self.drag, Drag::Draw { .. }) {
                self.drag = Drag::None;
            }
        }

        // Zoom pe centrul zonei.
        if zin || zout {
            let center = rect.center();
            let before = self.to_world(origin, center);
            self.zoom = (self.zoom * if zin { 1.25 } else { 1.0 / 1.25 }).clamp(ZOOM_MIN, ZOOM_MAX);
            self.pan = center - origin - before.to_vec2() * self.zoom;
        }

        // PageDown / PageUp: următorul / anteriorul element (și îl aduce în cadru).
        if next || prev {
            let level = self.level(p).clone();
            if !level.is_empty() {
                let cur = self.selected.as_ref().and_then(|id| level.iter().position(|e| &e.id == id));
                let i = match (cur, next) {
                    (None, true) => 0,
                    (None, false) => level.len() - 1,
                    (Some(i), true) => (i + 1) % level.len(),
                    (Some(i), false) => (i + level.len() - 1) % level.len(),
                };
                let e = &level[i];
                self.selected = Some(e.id.clone());
                let at = Pos2::new(e.x as f32, e.y as f32);
                let s = self.to_screen(origin, at);
                if !rect.shrink(30.0).contains(s) {
                    self.pan = rect.center() - origin - at.to_vec2() * self.zoom;
                }
            }
        }

        let step = Vec2::new(dx, dy);
        if matches!(self.tool, Tool::Select) {
            self.kb_select(p, step, shift, alt, enter);
        } else {
            self.kb_draw(p, rect, step, shift, enter, thr);
        }
    }

    /// Tastatura cu un instrument de desen: săgețile mută cursorul, Enter = click în acel punct.
    fn kb_draw(&mut self, p: &mut ProjectData, rect: Rect, dir: Vec2, shift: bool, enter: bool, thr: f32) {
        let origin = rect.min;
        let (dx, dy) = (dir.x, dir.y);
        // Cursor de tastatură: săgețile îl mută, Enter = click în acel punct.
        let cur = self.kb_cursor.unwrap_or_else(|| self.to_world(origin, rect.center()));
        let step = 20.0 / self.zoom * if shift { 5.0 } else { 1.0 };
        let moved = cur + Vec2::new(dx, dy) * step;
        self.kb_cursor = Some(moved);
        if let Some(start) = self.kb_tronson {
            self.drag = Drag::Draw { start, end: moved };
        }
        if enter {
            if self.tool == Tool::Tronson {
                match self.kb_tronson.take() {
                    None => {
                        let level = self.level(p).clone();
                        let (sp, _) = self.snap(p, &level, moved, None);
                        self.kb_tronson = Some(sp);
                        self.drag = Drag::Draw { start: sp, end: sp };
                    }
                    Some(start) => {
                        self.drag = Drag::None;
                        let level = self.level(p).clone();
                        let (end, _) = self.snap(p, &level, moved, None);
                        self.finish_tronson(p, start, end);
                    }
                }
            } else {
                self.click_at(p, moved, thr);
            }
        }
    }

    /// Tastatura cu instrumentul de selecție: săgețile mută elementul ales (sau vederea),
    /// Enter intră într-un subsistem.
    fn kb_select(&mut self, p: &mut ProjectData, dir: Vec2, shift: bool, alt: bool, enter: bool) {
        let (dx, dy) = (dir.x, dir.y);
        self.kb_cursor = None;
        let selected = self.selected.clone();
        if (dx != 0.0 || dy != 0.0) && !alt && selected.is_some() {
            // Element ales: săgețile îl mută (Shift = pas mare); cu Alt se deplasează vederea.
            let step = if shift { 50.0 } else { 10.0 };
            if self.kb_move_id != selected {
                self.checkpoint(p);
                self.kb_move_id = selected.clone();
            }
            if let Some(e) = self.level(p).iter_mut().find(|e| Some(&e.id) == selected.as_ref()) {
                shift_el(e, Vec2::new(dx * step, dy * step));
            }
        } else if dx != 0.0 || dy != 0.0 {
            let step = if shift { 160.0 } else { 40.0 };
            self.pan -= Vec2::new(dx, dy) * step;
        }
        // Enter pe un subsistem: intră în el (ca dublu-click).
        if enter {
            let level = self.level(p).clone();
            if self.active_sub.is_none() {
                if let Some(sub) = selected.as_ref().and_then(|id| level.iter().find(|e| &e.id == id && e.kind == SchemaKind::Subsistem)) {
                    self.active_sub = Some(sub.id.clone());
                    self.selected = None;
                    self.fitted = false;
                }
            }
        }
    }

    /// Adaugă un tronson `start → end` (dacă nu e prea scurt) și îl selectează.
    fn finish_tronson(&mut self, p: &mut ProjectData, start: Pos2, end: Pos2) {
        if start.distance(end) * self.zoom > 5.0 {
            self.checkpoint(p);
            let level = self.level(p).clone();
            let id = uuid::Uuid::new_v4().to_string();
            self.level(p).push(SchemaElement {
                id: id.clone(),
                kind: SchemaKind::Tronson,
                x: start.x as f64,
                y: start.y as f64,
                x2: Some(end.x as f64),
                y2: Some(end.y as f64),
                label: next_label(SchemaKind::Tronson, &level),
                ..Default::default()
            });
            self.selected = Some(id);
        }
    }

    /// Dublu-click pe un tronson: adaugă un punct de inflexiune sau îl scoate pe cel de sub cursor.
    fn edit_vertex(&mut self, p: &mut ProjectData, wp: Pos2, thr: f32) -> bool {
        let near = |b: &(f64, f64)| Pos2::new(b.0 as f32, b.1 as f32).distance(wp) < thr * 1.5;
        let level = self.level(p).clone();
        let Some(el) = level.iter().rev().find(|e| e.kind == SchemaKind::Tronson && (hit_test(e, wp, thr) == Some(Hit::Body) || e.bends().iter().any(near))) else {
            return false;
        };
        let mut bends = el.bends();
        if let Some(i) = bends.iter().position(near) {
            bends.remove(i);
        } else {
            let path = el.path();
            let pt = |i: usize| Pos2::new(path[i].0 as f32, path[i].1 as f32);
            let seg = (0..path.len() - 1).min_by(|a, b| dist_to_segment(wp, pt(*a), pt(a + 1)).total_cmp(&dist_to_segment(wp, pt(*b), pt(b + 1)))).unwrap_or(0);
            let (a, b) = (pt(seg), pt(seg + 1));
            let ab = b - a;
            let tt = if ab.length_sq() > 0.0 { ((wp - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
            let q = a + ab * tt;
            bends.insert(seg, (q.x as f64, q.y as f64));
        }
        let id = el.id.clone();
        self.checkpoint(p);
        if let Some(e) = self.level(p).iter_mut().find(|e| e.id == id) {
            e.set_bends(&bends);
        }
        self.set_selection(vec![id]);
        true
    }

    /// Punctul de inflexiune al tronsonului ales aflat sub cursor.
    fn bend_hit(&self, level: &[SchemaElement], wp: Pos2, thr: f32) -> Option<(String, usize)> {
        let el = level.iter().find(|e| self.selected.as_ref() == Some(&e.id) && e.kind == SchemaKind::Tronson)?;
        let i = el.bends().iter().position(|b| Pos2::new(b.0 as f32, b.1 as f32).distance(wp) < thr * 1.5)?;
        Some((el.id.clone(), i))
    }

    /// Încheie polilinia: un singur tronson cu puncte de inflexiune.
    fn finish_polyline(&mut self, p: &mut ProjectData) {
        let pts = std::mem::take(&mut self.poly_pts);
        let (Some(first), Some(last)) = (pts.first().copied(), pts.last().copied()) else { return };
        let length: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        if pts.len() < 2 || length * self.zoom <= 5.0 {
            return;
        }
        self.checkpoint(p);
        let level = self.level(p).clone();
        let mut el = SchemaElement {
            id: uuid::Uuid::new_v4().to_string(),
            kind: SchemaKind::Tronson,
            x: first.x as f64,
            y: first.y as f64,
            x2: Some(last.x as f64),
            y2: Some(last.y as f64),
            label: next_label(SchemaKind::Tronson, &level),
            ..Default::default()
        };
        let bends: Vec<(f64, f64)> = pts[1..pts.len() - 1].iter().map(|q| (q.x as f64, q.y as f64)).collect();
        el.set_bends(&bends);
        self.selected = Some(el.id.clone());
        self.level(p).push(el);
    }

    /// Un „click” în punctul `wp` al schemei, cu instrumentul curent (mouse sau tastatură).
    fn click_at(&mut self, p: &mut ProjectData, wp: Pos2, thr: f32) {
        let level = self.level(p).clone();
        match self.tool {
            Tool::Select => {
                let hit = level.iter().rev().find(|e| hit_test(e, wp, thr).is_some()).map(|e| e.id.clone());
                self.set_selection(hit.into_iter().collect());
            }
            Tool::Measure => {
                let (sp, _) = self.snap(p, &level, wp, None);
                self.measure.push(sp);
            }
            Tool::Polyline => {
                let (sp, _) = self.snap(p, &level, wp, None);
                if self.poly_pts.last() != Some(&sp) {
                    self.poly_pts.push(sp);
                }
            }
            Tool::Eraser => {
                if let Some(id) = level.iter().rev().find(|e| hit_test(e, wp, thr).is_some()).map(|e| e.id.clone()) {
                    self.checkpoint(p);
                    self.level(p).retain(|e| e.id != id);
                }
            }
            Tool::Text => {
                self.checkpoint(p);
                let id = uuid::Uuid::new_v4().to_string();
                self.level(p).push(SchemaElement { id: id.clone(), kind: SchemaKind::Text, x: wp.x as f64, y: wp.y as f64, text: Some("Text".into()), font_size: Some(14.0), ..Default::default() });
                self.selected = Some(id);
                self.tool = Tool::Select;
            }
            Tool::Subsistem => {
                if self.active_sub.is_some() {
                    self.tool = Tool::Select;
                    return;
                }
                self.checkpoint(p);
                let id = uuid::Uuid::new_v4().to_string();
                let label = next_label(SchemaKind::Subsistem, &p.network_schema);
                let ports = vec![json!({"id": uuid::Uuid::new_v4().to_string(), "side": "L"}), json!({"id": uuid::Uuid::new_v4().to_string(), "side": "R"})];
                p.network_schema.push(SchemaElement {
                    id: id.clone(),
                    kind: SchemaKind::Subsistem,
                    x: wp.x as f64,
                    y: wp.y as f64,
                    label,
                    children: Some(Vec::new()),
                    ports: Some(ports),
                    ..Default::default()
                });
                self.selected = Some(id);
                self.tool = Tool::Select;
            }
            tool => {
                if let Some(kind) = tool.kind() {
                    self.checkpoint(p);
                    let (sp, _) = self.snap(p, &level, wp, None);
                    let id = uuid::Uuid::new_v4().to_string();
                    let label = next_label(kind, &level);
                    self.level(p).push(SchemaElement { id: id.clone(), kind, x: sp.x as f64, y: sp.y as f64, label, ..Default::default() });
                    self.selected = Some(id);
                    self.tool = Tool::Select;
                }
            }
        }
    }

    /// Dalele hărții, dacă proiectul are hartă: create la nevoie, cu cele sosite preluate.
    fn poll_tiles(&mut self, ctx: &egui::Context, p: &ProjectData) {
        if crate::map_ui::anchor(p).is_none() {
            return;
        }
        if self.tiles.as_ref().is_some_and(|c| c.source() != &self.map.source) {
            self.tiles = None;
        }
        let source = &self.map.source;
        self.tiles.get_or_insert_with(|| crate::tiles::TileCache::new(ctx, source.clone())).poll(ctx);
    }

    /// Desenul, pe toată suprafața `rect`.
    pub fn ui(&mut self, ui: &mut Ui, t: &I18n, p: &mut ProjectData, rect: Rect) {
        self.map.poll(p);
        self.offline_text = t.t("native.mapOffline");
        if self.selected.is_none() {
            self.multi.clear();
        }
        if self.tool != Tool::Polyline {
            self.poly_pts.clear();
        }
        if self.tool != Tool::Measure {
            self.measure.clear();
        }
        self.poll_tiles(&ui.ctx().clone(), p);
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        // La redimensionarea zonei, centrul vederii rămâne pe loc.
        if self.last_rect.is_positive() && self.last_rect.size() != rect.size() && self.fitted {
            self.pan += (rect.size() - self.last_rect.size()) / 2.0;
        }
        if !self.fitted {
            let lvl = self.level(p).clone();
            self.fit(&lvl, rect);
            self.fitted = true;
        }
        self.last_rect = rect;
        self.interact(ui, &resp, rect, p);
        self.expand_groups(p);
        if let Some(tool) = resp.dnd_release_payload::<Tool>() {
            // Componentă trasă din bară: se plasează unde a fost lăsată.
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                let wp = self.to_world(rect.min, pos);
                self.tool = *tool;
                self.click_at(p, wp, HIT_PX / self.zoom);
            }
        }
        self.paint(ui, rect, p, &resp);
        self.context_menu(&resp, t, p);
        w::describe(&resp, egui::Role::Canvas, t.t("canvas.a11yLabel"));
        // Numele tronsoanelor de calcul urmează etichetele din desen.
        schema::sync_section_names(&p.network_schema, &mut p.network_sections);
        // Ancora nouă se pune în punctul din centrul vederii curente.
        let center = self.to_world(rect.min, rect.center());
        let live = crate::map_ui::View { origin: rect.min, pan: self.pan, zoom: self.zoom };
        self.map.view = Some(((center.x as f64, center.y as f64), live));
    }

    /// Rețeaua în mic, fără interacțiune: încadrată toată sau în jurul tronsonului de calcul
    /// `focus`, cu harta dedesubt dacă `map`.
    pub fn preview(&mut self, ui: &Ui, rect: Rect, p: &ProjectData, map: bool, focus: Option<&str>) {
        let painter = ui.painter_at(rect);
        let anchor = crate::map_ui::anchor(p).filter(|_| map);
        let dark = ui.visuals().dark_mode && anchor.is_none();
        let cl = Colors::new(dark);
        painter.rect_filled(rect, 0.0, cl.bg);
        let Some(all) = bounds(&p.network_schema) else { return };
        let index = schema::SectionIndex::new(&p.network_sections);
        let is_focus = |e: &SchemaElement| focus.is_some() && index.get(e).map(|s| s.id.as_str()) == focus;
        let target = p.network_schema.iter().find(|e| is_focus(e)).and_then(|e| bounds(std::slice::from_ref(e)));
        // Tronsonul ales se vede cu vecinii lui.
        let bb = target.map_or(all.expand(all.size().max_elem() * 0.06 + 30.0), |b| b.expand(b.size().max_elem() * 0.35 + 60.0).intersect(all.expand(120.0)));
        let (zoom, pan) = fit_view(bb, rect);
        let view = crate::map_ui::View { origin: rect.min, pan, zoom };
        if let Some(a) = anchor {
            self.poll_tiles(&ui.ctx().clone(), p);
            if let Some(tiles) = &mut self.tiles {
                crate::map_ui::draw_tiles(&painter, rect, view, &a, crate::map_ui::rotation(p), crate::map_ui::opacity(p), tiles);
            }
        }
        let colors = |e: &SchemaElement| index.get(e).and_then(|s| self.tints.colors.get(&s.id)).copied();
        sketch_elements(&painter, cl, &p.network_schema, |q| rect.min + pan + q.to_vec2() * zoom, (rect.width() / 420.0).clamp(0.7, 1.3), colors, is_focus);
    }

    /// Harta localității (pasul Date generale): locul ales sau, dacă lipsește, căutarea lui.
    pub fn locality_map(&mut self, ui: &mut Ui, t: &I18n, p: &mut ProjectData, height: f32) {
        self.map.poll(p);
        let pl = pal(ui);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        w::describe(&resp, egui::Role::Image, t.t("step1.mapEmpty"));
        let painter = ui.painter_at(rect);
        if let Some(a) = crate::map_ui::anchor(p) {
            self.poll_tiles(&ui.ctx().clone(), p);
            painter.rect_filled(rect, 0.0, Color32::from_rgb(0xEC, 0xEE, 0xE8));
            // Cam un kilometru și jumătate pe lățime, oricare ar fi scara desenului.
            let zoom = 2f64.powf(15.4 - a.tile_zoom) as f32;
            let mid = bounds(&p.network_schema).map_or(Pos2::new(a.world_x as f32, a.world_y as f32), |b| b.center());
            let view = crate::map_ui::View { origin: rect.min, pan: rect.size() / 2.0 - mid.to_vec2() * zoom, zoom };
            if let Some(tiles) = &mut self.tiles {
                crate::map_ui::draw_tiles(&painter, rect, view, &a, crate::map_ui::rotation(p), 1.0, tiles);
            }
            if p.network_schema.is_empty() {
                pin(&painter, rect.center());
            } else {
                sketch_elements(&painter, Colors::new(false), &p.network_schema, |q| rect.min + view.pan + q.to_vec2() * zoom, 0.8, |_| None, |_| false);
            }
        } else {
            painter.rect_filled(rect, 0.0, pl.panel2);
            draw_grid(&painter, rect, rect.min, 32.0, pl.border);
            let inner = Rect::from_center_size(rect.center(), Vec2::new((rect.width() - 40.0).min(400.0), 300.0f32.min(rect.height())));
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Center)), |ui| {
                pin(ui.painter(), inner.center_top() + Vec2::new(0.0, 72.0));
                ui.add_space(88.0);
                ui.label(RichText::new(t.t("step1.mapEmpty")).font(w::medium(19.0)));
                ui.add(egui::Label::new(RichText::new(t.t("step1.mapHint")).size(14.5).color(pl.muted)).wrap());
                ui.add_space(8.0);
                self.map.place_search(ui, t, p, bounds(&p.network_schema).map(|b| (b.center().x as f64, b.center().y as f64)).unwrap_or_default());
            });
        }
        w::round_corners(ui.painter(), rect, 12.0, pl.bg);
        ui.painter().rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0, pl.border), egui::StrokeKind::Inside);
    }

    /// Rețeaua pe hârtie albă, pentru previzualizarea planșei.
    pub fn preview_sheet(&self, ui: &Ui, rect: Rect, p: &ProjectData) {
        let Some(bb) = bounds(&p.network_schema) else { return };
        let (zoom, pan) = fit_view(bb.expand(bb.size().max_elem() * 0.06 + 20.0), rect);
        let to = |q: Pos2| rect.min + pan + q.to_vec2() * zoom;
        sketch_elements(&ui.painter_at(rect), Colors::new(false), &p.network_schema, to, (rect.width() / 420.0).clamp(0.55, 1.4), |_| None, |_| false);
    }

    /// Rețeaua ca noduri legate prin linii drepte, cum o vede EPANET.
    pub fn preview_nodes(&self, ui: &Ui, rect: Rect, p: &ProjectData) {
        let (painter, pl) = (ui.painter_at(rect), pal(ui));
        let Some(bb) = bounds(&p.network_schema) else { return };
        let (zoom, pan) = fit_view(bb.expand(bb.size().max_elem() * 0.08 + 20.0), rect);
        let to = |x: f64, y: f64| rect.min + pan + Vec2::new(x as f32, y as f32) * zoom;
        for e in p.network_schema.iter().filter(|e| e.kind == SchemaKind::Tronson) {
            let (a, b) = (to(e.x, e.y), to(e.x2.unwrap_or(e.x), e.y2.unwrap_or(e.y)));
            painter.line_segment([a, b], Stroke::new(1.6, pl.muted));
            for q in [a, b] {
                painter.circle_filled(q, 4.0, pl.accent);
            }
        }
        for e in p.network_schema.iter().filter(|e| e.kind == SchemaKind::Rezervor) {
            painter.rect_filled(Rect::from_center_size(to(e.x, e.y), Vec2::splat(12.0)), 1.0, pl.accent);
        }
    }

    /// Meniul de la click dreapta: copiere, mutare, lipire, ștergere.
    fn context_menu(&mut self, resp: &egui::Response, t: &I18n, p: &mut ProjectData) {
        let has_sel = self.selected.is_some();
        resp.context_menu(|ui| {
            let can_paste = !self.clipboard.is_empty();
            let item = |ui: &mut Ui, key: &str, enabled: bool| ui.add_enabled(enabled, egui::Button::new(w::keys_text(ui.ctx(), t.t(key))).min_size(Vec2::new(150.0, 0.0))).clicked();
            if item(ui, "canvas.menu.copy", has_sel) {
                self.copy_selection(p);
                ui.close();
            }
            if item(ui, "canvas.menu.cut", has_sel) {
                self.copy_selection(p);
                self.delete_selected(p);
                ui.close();
            }
            if item(ui, "canvas.menu.paste", can_paste) {
                self.paste_at(p, self.ctx_world);
                ui.close();
            }
            if item(ui, "canvas.menu.duplicate", has_sel) {
                self.copy_selection(p);
                let at = self.ctx_world;
                let first = self.clipboard.iter().flat_map(anchor_points).collect::<Vec<_>>();
                let min = if first.is_empty() { at } else { Rect::from_points(&first).min };
                self.paste_at(p, min + Vec2::splat(30.0));
                ui.close();
            }
            ui.separator();
            if item(ui, "canvas.menu.move", has_sel) {
                self.pending_move = true;
                self.move_hint = t.t("canvas.menu.moveHint");
                ui.close();
            }
            if item(ui, "canvas.menu.selectAll", true) {
                let ids = self.level(p).iter().map(|e| e.id.clone()).collect();
                self.set_selection(ids);
                ui.close();
            }
            ui.separator();
            let n_sel = self.selection().len();
            ui.add_enabled_ui(n_sel >= 2, |ui| {
                ui.menu_button(t.t("canvas.menu.align"), |ui| {
                    for (key, how, min) in [
                        ("canvas.menu.alignLeft", Align::Left, 2),
                        ("canvas.menu.alignRight", Align::Right, 2),
                        ("canvas.menu.alignTop", Align::Top, 2),
                        ("canvas.menu.alignBottom", Align::Bottom, 2),
                        ("canvas.menu.alignCenterH", Align::CenterH, 2),
                        ("canvas.menu.alignCenterV", Align::CenterV, 2),
                        ("canvas.menu.distributeH", Align::DistributeH, 3),
                        ("canvas.menu.distributeV", Align::DistributeV, 3),
                    ] {
                        if item(ui, key, n_sel >= min) {
                            self.align(p, how);
                            ui.close();
                        }
                    }
                });
            });
            for (key, how) in [("canvas.menu.rotate", Xform::Rotate), ("canvas.menu.mirrorH", Xform::MirrorH), ("canvas.menu.mirrorV", Xform::MirrorV)] {
                if item(ui, key, has_sel) {
                    self.transform(p, how);
                    ui.close();
                }
            }
            if item(ui, "canvas.menu.group", n_sel >= 2) {
                self.set_group(p, true);
                ui.close();
            }
            if item(ui, "canvas.menu.ungroup", has_sel) {
                self.set_group(p, false);
                ui.close();
            }
            ui.separator();
            if item(ui, "canvas.menu.delete", has_sel) {
                self.delete_selected(p);
                ui.close();
            }
        });
    }

    /// Instrumentele, pe un rând, deasupra desenului.
    pub fn toolbar(&mut self, ui: &mut Ui, t: &I18n, p: &mut ProjectData) {
        ui.spacing_mut().item_spacing = Vec2::new(1.0, 1.0);
        ui.horizontal(|ui| {
            let divider = |ui: &mut Ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(11.0, 40.0), Sense::hover());
                ui.painter().vline(r.center().x, r.shrink2(Vec2::new(0.0, 8.0)).y_range(), Stroke::new(1.0, pal(ui).border));
            };
            for (i, (tool, key)) in Tool::ALL.into_iter().enumerate() {
                if matches!(i, 3 | 9) {
                    divider(ui);
                }
                let name = tool_name(t, key);
                let resp = w::tool_icon(ui, name, self.tool == tool, |p, ctr, col| paint_tool_icon(p, ctr, tool, col));
                if tool.droppable() {
                    if resp.drag_started() {
                        egui::DragAndDrop::set_payload(ui.ctx(), tool);
                    }
                    if resp.dragged() {
                        // Fantoma componentei urmărește cursorul până e lăsată pe desen.
                        if let Some(pos) = ui.ctx().pointer_latest_pos() {
                            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::NULL.with("dnd_ghost")));
                            painter.circle_filled(pos, 17.0, pal(ui).accent_soft);
                            paint_tool_icon(&painter, pos, tool, pal(ui).accent);
                        }
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    }
                }
                let mut tip = format!("{} ({})", t.t(&format!("canvas.tools.{key}")), tool.shortcut_key().name());
                if tool.droppable() {
                    tip = format!("{tip} · {}", t.t("canvas.dragHint"));
                }
                if resp.on_hover_text(tip).clicked() {
                    self.tool = tool;
                }
            }
            divider(ui);
            for (undo, key, available) in [(true, "canvas.undoTitle", !self.undo.is_empty()), (false, "canvas.redoTitle", !self.redo.is_empty())] {
                let tip = w::keys_text(ui.ctx(), t.t(key));
                let resp = ui.add_enabled_ui(available, |ui| w::tool_icon(ui, &tip, false, |p, c, col| paint_undo_icon(p, c, col, undo))).inner;
                if resp.on_hover_text(&tip).clicked() {
                    if undo {
                        self.undo_once(p);
                    } else {
                        self.redo_once(p);
                    }
                }
            }
        });
    }

    /// Butoanele de mărire: −, „Încadrează”, +.
    pub fn zoom_buttons(&mut self, ui: &mut Ui, t: &I18n) {
        ui.spacing_mut().item_spacing.x = 4.0;
        let around = self.last_rect.size() / 2.0;
        let mut scale = |f: f32| {
            let z = (self.zoom * f).clamp(ZOOM_MIN, ZOOM_MAX);
            self.pan = around + (self.pan - around) * (z / self.zoom);
            self.zoom = z;
        };
        if w::secondary_button(ui, "−").on_hover_text(t.t("canvas.zoomOut")).clicked() {
            scale(1.0 / 1.25);
        }
        if w::secondary_button(ui, t.t("native.fit")).clicked() {
            self.fitted = false;
        }
        if w::secondary_button(ui, "+").on_hover_text(t.t("canvas.zoomIn")).clicked() {
            scale(1.25);
        }
    }

    /// Alt desen: se păstrează doar harta.
    pub fn start_over(&mut self) {
        *self = Self { map: std::mem::take(&mut self.map), tiles: self.tiles.take(), ..Default::default() };
    }

    /// Înainte ca altcineva să schimbe desenul (import): starea lui intră în „Anulează”.
    pub fn before_external_change(&mut self, p: &ProjectData) {
        self.checkpoint(p);
        self.set_selection(Vec::new());
        self.active_sub = None;
        self.fitted = false;
    }

    /// Opțiunile de afișare: colorare, scară, grilă, prindere.
    pub fn view_section(&mut self, ui: &mut Ui, t: &I18n, p: &mut ProjectData) {
        let options: Vec<(String, String)> = crate::tint::ColorBy::ALL.iter().map(|(_, k)| (k.to_string(), t.t(&format!("tint.{k}")).to_string())).collect();
        let now = crate::tint::ColorBy::of(p);
        let mut key = crate::tint::ColorBy::ALL.iter().find(|x| x.0 == now).map_or("none", |x| x.1).to_string();
        if w::combo(ui, t.t("tint.title"), &mut key, &options) {
            if let Some((mode, _)) = crate::tint::ColorBy::ALL.iter().find(|x| x.1 == key) {
                mode.store(p);
            }
        }
        ui.add_space(4.0);
        let sr = scale_ratio(p);
        let opts: Vec<(String, String)> = SCALE_PRESETS.iter().map(|r| (format!("{r}"), format!("1:{r}"))).collect();
        let mut cur = format!("{sr}");
        if w::combo(ui, t.t("canvas.scale"), &mut cur, &opts) {
            if let Ok(v) = cur.parse::<f64>() {
                let live = crate::map_ui::View { origin: Pos2::ZERO, pan: self.pan, zoom: self.zoom };
                if let Some(view) = crate::map_ui::change_scale(p, v, live) {
                    // Istoricul e în coordonatele scării vechi, deci nu mai poate fi folosit.
                    self.undo.clear();
                    self.redo.clear();
                    self.clipboard.clear();
                    self.kb_move_id = None;
                    (self.zoom, self.pan) = (view.zoom, view.pan);
                    if !(ZOOM_MIN..=ZOOM_MAX).contains(&self.zoom) {
                        self.fitted = false;
                    }
                }
            }
        }
        ui.add_space(4.0);
        for (key, label) in [("gridVisible", "canvas.grid"), ("snapToGrid", "native.snapGrid"), ("snapToEndpoints", "canvas.snap")] {
            let mut v = setting_bool(p, key, key == "snapToEndpoints");
            if ui.checkbox(&mut v, RichText::new(t.t(label)).size(14.5)).changed() {
                set_setting(p, key, json!(v));
            }
        }
        if setting_bool(p, "gridVisible", false) || setting_bool(p, "snapToGrid", false) {
            ui.add_space(4.0);
            let gs = setting_f64(p, "gridSpacing", 10.0);
            let opts: Vec<(String, String)> = GRID_SPACINGS.iter().map(|g| (format!("{g}"), format!("{g} m"))).collect();
            let mut cur = format!("{gs}");
            if w::combo(ui, t.t("canvas.gridStep"), &mut cur, &opts) {
                if let Ok(v) = cur.parse::<f64>() {
                    set_setting(p, "gridSpacing", json!(v));
                }
            }
        }
    }

    /// Se editează interiorul unui subsistem.
    pub fn in_subsystem(&self) -> bool {
        self.active_sub.is_some()
    }

    /// Unde suntem în desen (doar într-un subsistem) și drumul înapoi.
    pub fn breadcrumb(&mut self, ui: &mut Ui, t: &I18n, p: &ProjectData) {
        let Some(id) = &self.active_sub else { return };
        let label = p.network_schema.iter().find(|e| &e.id == id).and_then(|e| e.label.clone()).unwrap_or_default();
        ui.horizontal(|ui| {
            if w::link(ui, &format!("← {}", t.t("step8.mainSchema"))).clicked() {
                self.leave_sub();
            }
            ui.label(RichText::new(label).font(w::medium(14.5)));
        });
    }

    fn leave_sub(&mut self) {
        self.active_sub = None;
        self.selected = None;
        self.fitted = false;
    }

    fn undo_once(&mut self, p: &mut ProjectData) {
        if let Some(prev) = self.undo.pop() {
            self.kb_move_id = None;
            self.redo.push(std::mem::replace(&mut p.network_schema, prev));
            self.selected = None;
            if let Some(id) = &self.active_sub {
                if !p.network_schema.iter().any(|e| &e.id == id) {
                    self.leave_sub();
                }
            }
        }
    }

    fn redo_once(&mut self, p: &mut ProjectData) {
        if let Some(next) = self.redo.pop() {
            self.kb_move_id = None;
            self.undo.push(std::mem::replace(&mut p.network_schema, next));
            self.selected = None;
            if let Some(id) = &self.active_sub {
                if !p.network_schema.iter().any(|e| &e.id == id) {
                    self.leave_sub();
                }
            }
        }
    }

    fn delete_selected(&mut self, p: &mut ProjectData) {
        let ids = self.selection();
        self.selected = None;
        self.multi.clear();
        if ids.is_empty() {
            return;
        }
        self.checkpoint(p);
        self.level(p).retain(|e| !ids.contains(&e.id));
    }

    fn interact(&mut self, ui: &mut Ui, resp: &egui::Response, rect: Rect, p: &mut ProjectData) {
        let origin = rect.min;
        // Cu Shift / Ctrl apăsat harta stă pe loc (fără zoom sau deplasare), iar elementele se selectează.
        let multi_mode = ui.input(|i| i.modifiers.shift || i.modifiers.command) && (resp.hovered() || matches!(self.drag, Drag::Marquee { .. }));
        // Zoom cu rotița / pinch, centrat pe cursor.
        if let Some(hover) = resp.hover_pos().filter(|_| !multi_mode) {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = pinch * (scroll / 400.0).exp();
            if (factor - 1.0).abs() > 1e-4 {
                let before = self.to_world(origin, hover);
                self.zoom = (self.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
                self.pan = hover - origin - before.to_vec2() * self.zoom;
            }
        }
        // Tastatură (doar când canvas-ul e sub cursor sau are focus).
        if resp.hovered() || resp.has_focus() {
            let (del, esc, undo, redo) = ui.input(|i| {
                let z = i.modifiers.command && i.key_pressed(egui::Key::Z);
                (
                    i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
                    i.key_pressed(egui::Key::Escape),
                    z && !i.modifiers.shift,
                    (z && i.modifiers.shift) || (i.modifiers.command && i.key_pressed(egui::Key::Y)),
                )
            });
            let typing = ui.memory(|m| m.focused().is_some()) && !resp.has_focus();
            if del && !typing {
                self.delete_selected(p);
            }
            if self.tool == Tool::Polyline && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.finish_polyline(p);
            }
            if esc {
                self.poly_pts.clear();
                self.measure.clear();
                if self.pending_move {
                    self.pending_move = false;
                } else if self.selected.is_some() {
                    self.selected = None;
                } else if self.active_sub.is_some() {
                    self.leave_sub();
                }
                self.tool = Tool::Select;
            }
            if undo && !typing {
                self.undo_once(p);
            }
            if redo && !typing {
                self.redo_once(p);
            }
            if !typing && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::G)) {
                let group = !ui.input(|i| i.modifiers.shift);
                self.set_group(p, group);
            }
            // Ctrl/Cmd + C / X / V: egui le transmite ca evenimente Copy / Cut / Paste.
            if !typing {
                let (copy, cut, paste) = ui.input(|i| {
                    let has = |f: fn(&egui::Event) -> bool| i.events.iter().any(f);
                    (has(|e| matches!(e, egui::Event::Copy)), has(|e| matches!(e, egui::Event::Cut)), has(|e| matches!(e, egui::Event::Paste(_))))
                });
                if (copy || cut) && self.selected.is_some() {
                    self.copy_selection(p);
                    if cut {
                        self.delete_selected(p);
                    }
                }
                if paste {
                    let at = resp.hover_pos().map_or(self.ctx_world, |h| self.to_world(origin, h));
                    self.paste_at(p, at);
                }
            }
        }
        // Tastatura, cu focus pe desen (accesibilitate): fără mouse se pot alege, muta și desena elemente.
        if resp.has_focus() {
            // Săgețile rămân la desen (nu mută focusul între widgeturi).
            ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
            self.keyboard(ui, rect, p);
        }

        let thr = HIT_PX / self.zoom;
        let vs = self.vs();

        if resp.double_clicked() {
            // (dublu-click: încheie polilinia, adaugă sau scoate un punct de inflexiune, intră în subsistem)
            if let Some(pos) = resp.interact_pointer_pos() {
                let wp = self.to_world(origin, pos);
                if self.tool == Tool::Polyline {
                    // Dublu-click încheie polilinia.
                    self.finish_polyline(p);
                    return;
                }
                if self.tool == Tool::Select && self.edit_vertex(p, wp, thr) {
                    return;
                }
                if self.tool == Tool::Measure {
                    self.measure.clear();
                    return;
                }
                if self.active_sub.is_none() {
                    if let Some(sub) = p.network_schema.iter().rev().find(|e| e.kind == SchemaKind::Subsistem && hit_test(e, wp, thr).is_some()) {
                        self.active_sub = Some(sub.id.clone());
                        self.selected = None;
                        self.fitted = false;
                        return;
                    }
                }
            }
        }

        if resp.clicked() {
            let Some(pos) = resp.interact_pointer_pos() else { return };
            let wp = self.to_world(origin, pos);
            if self.pending_move {
                self.pending_move = false;
                self.move_selection_to(p, wp);
            } else if multi_mode {
                if let Some(id) = self.level(p).iter().rev().find(|e| hit_test(e, wp, thr).is_some()).map(|e| e.id.clone()) {
                    self.toggle_selected(&id);
                }
            } else {
                self.click_at(p, wp, thr);
            }
            return;
        }

        if resp.secondary_clicked() {
            // Click dreapta: ținta meniului contextual (elementul de sub cursor devine selecția).
            if let Some(pos) = resp.interact_pointer_pos() {
                let wp = self.to_world(origin, pos);
                self.ctx_world = wp;
                self.poly_pts.clear();
                self.pending_move = false;
                if let Some(id) = self.level(p).iter().rev().find(|e| hit_test(e, wp, thr).is_some()).map(|e| e.id.clone()) {
                    if !self.is_selected(&id) {
                        self.set_selection(vec![id]);
                    }
                }
            }
        }

        if resp.drag_started() {
            self.drag_start(ui, p, origin, thr, vs);
        }
        if resp.dragged() {
            let cur = resp.interact_pointer_pos().map(|s| self.to_world(origin, s));
            self.drag_update(p, cur, resp.drag_delta(), vs);
        }
        if resp.drag_stopped() {
            self.drag_end(p);
        }
    }

    /// Începutul unei trageri: ce se trage depinde de instrument și de ce e sub cursor.
    fn drag_start(&mut self, ui: &Ui, p: &mut ProjectData, origin: Pos2, thr: f32, vs: f32) {
        let Some(start) = ui.input(|i| i.pointer.press_origin()) else { return };
        let wp = self.to_world(origin, start);
        let level = self.level(p).clone();
        let middle = ui.input(|i| i.pointer.middle_down() || i.pointer.secondary_down());
        let multi_mode = ui.input(|i| i.modifiers.shift || i.modifiers.command);
        self.drag = if middle {
            Drag::Pan
        } else if multi_mode {
            Drag::Marquee { start: wp, end: wp }
        } else {
            match self.tool {
                Tool::Tronson => {
                    let (sp, _) = self.snap(p, &level, wp, None);
                    Drag::Draw { start: sp, end: sp }
                }
                Tool::Select if self.selected.as_ref().and_then(|id| level.iter().find(|e| &e.id == id)).and_then(|e| resize_handle(e, vs)).is_some_and(|h| h.distance(wp) < thr * 1.5) => {
                    self.pending_undo = Some(p.network_schema.clone());
                    Drag::Resize { id: self.selected.clone().unwrap_or_default() }
                }
                Tool::Select if self.bend_hit(&level, wp, thr).is_some() => {
                    let (id, idx) = self.bend_hit(&level, wp, thr).unwrap_or_default();
                    self.pending_undo = Some(p.network_schema.clone());
                    Drag::Vertex { id, idx }
                }
                Tool::Select => {
                    let label_hit = level.iter().rev().find(|e| hit_test(e, wp, thr).is_none() && label_pos(e, vs).is_some_and(|lp| lp.distance(wp) < thr * 2.5));
                    if let Some(e) = label_hit {
                        self.set_selection(vec![e.id.clone()]);
                        self.pending_undo = Some(p.network_schema.clone());
                        Drag::Label { id: e.id.clone(), last: wp }
                    } else if let Some((e, hit)) = level.iter().rev().find_map(|e| hit_test(e, wp, thr).map(|h| (e, h))) {
                        if !self.is_selected(&e.id) {
                            self.set_selection(vec![e.id.clone()]);
                        }
                        self.pending_undo = Some(p.network_schema.clone());
                        Drag::Move { id: e.id.clone(), hit, last: wp }
                    } else {
                        self.set_selection(Vec::new());
                        Drag::Pan
                    }
                }
                _ => Drag::Pan,
            }
        };
    }

    /// O tragere în curs: `cur` = poziția cursorului în schemă, `delta` = deplasarea pe ecran.
    fn drag_update(&mut self, p: &mut ProjectData, cur: Option<Pos2>, delta: Vec2, vs: f32) {
        match self.drag.clone() {
            Drag::Pan => self.pan += delta,
            Drag::Marquee { start, .. } => {
                if let Some(c) = cur {
                    self.drag = Drag::Marquee { start, end: c };
                }
            }
            Drag::Draw { start, .. } => {
                if let Some(c) = cur {
                    let level = self.level(p).clone();
                    let (sp, _) = self.snap(p, &level, c, None);
                    self.drag = Drag::Draw { start, end: sp };
                }
            }
            Drag::Label { id, last } => {
                if let Some(c) = cur {
                    if let Some(e) = self.level(p).iter_mut().find(|e| e.id == id) {
                        e.label_offset_x = Some(e.label_offset_x.unwrap_or(0.0) + (c.x - last.x) as f64);
                        e.label_offset_y = Some(e.label_offset_y.unwrap_or(0.0) + (c.y - last.y) as f64);
                    }
                    self.drag = Drag::Label { id, last: c };
                }
            }
            Drag::Move { id, hit, last } => {
                if let Some(c) = cur {
                    let level = self.level(p).clone();
                    if hit == Hit::Body {
                        let d = c - last;
                        // Un element din selecția multiplă trage după el întreaga selecție.
                        let ids = if self.is_selected(&id) { self.selection() } else { vec![id.clone()] };
                        for e in self.level(p).iter_mut().filter(|e| ids.contains(&e.id)) {
                            shift_el(e, d);
                        }
                    } else {
                        let (sp, _) = self.snap(p, &level, c, Some(&id));
                        if let Some(e) = self.level(p).iter_mut().find(|e| e.id == id) {
                            if hit == Hit::Start {
                                e.x = sp.x as f64;
                                e.y = sp.y as f64;
                            } else {
                                e.x2 = Some(sp.x as f64);
                                e.y2 = Some(sp.y as f64);
                            }
                        }
                    }
                    self.drag = Drag::Move { id, hit, last: c };
                }
            }
            Drag::Vertex { id, idx } => {
                if let Some(c) = cur {
                    let level = self.level(p).clone();
                    let (sp, _) = self.snap(p, &level, c, Some(&id));
                    if let Some(e) = self.level(p).iter_mut().find(|e| e.id == id) {
                        let mut b = e.bends();
                        if let Some(slot) = b.get_mut(idx) {
                            *slot = (sp.x as f64, sp.y as f64);
                        }
                        e.set_bends(&b);
                    }
                }
            }
            Drag::Resize { id } => {
                if let Some(c) = cur {
                    if let Some(e) = self.level(p).iter_mut().find(|e| e.id == id) {
                        apply_resize(e, c, vs);
                    }
                }
            }
            Drag::None => {}
        }
    }

    /// Sfârșitul tragerii: tronsonul desenat se adaugă, iar modificarea intră în istoric.
    fn drag_end(&mut self, p: &mut ProjectData) {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Draw { start, end } => self.finish_tronson(p, start, end),
            Drag::Marquee { start, end } => {
                let area = Rect::from_two_pos(start, end);
                let mut ids = self.selection();
                for e in self.level(p).iter() {
                    if !ids.contains(&e.id) && anchor_points(e).iter().any(|q| area.contains(*q)) {
                        ids.push(e.id.clone());
                    }
                }
                self.set_selection(ids);
            }
            _ => {}
        }
        if let Some(before) = self.pending_undo.take() {
            if before != p.network_schema {
                self.redo.clear();
                self.undo.push(before);
                if self.undo.len() > UNDO_MAX {
                    self.undo.remove(0);
                }
            }
        }
        self.drag = Drag::None;
    }

    fn paint(&mut self, ui: &mut Ui, rect: Rect, p: &mut ProjectData, resp: &egui::Response) {
        let painter = ui.painter_at(rect);
        // Captura PNG se face mereu în tema luminoasă.
        // La fel peste hartă, care e luminoasă.
        let on_map = self.active_sub.is_none() && crate::map_ui::anchor(p).is_some();
        let cl = Colors::new(ui.visuals().dark_mode && !self.capturing && !on_map);
        painter.rect_filled(rect, CornerRadius::ZERO, cl.bg);
        let origin = rect.min;
        let view = crate::map_ui::View { origin, pan: self.pan, zoom: self.zoom };
        if let (Some(a), Some(tiles)) = (crate::map_ui::anchor(p).filter(|_| on_map), self.tiles.as_mut()) {
            let mv = crate::map_ui::map_view(p, view);
            crate::map_ui::draw_tiles(&painter, rect, mv, &a, crate::map_ui::rotation(p), crate::map_ui::opacity(p), tiles);
            if tiles.failing() && !self.capturing {
                painter.text(rect.center_bottom() - Vec2::new(0.0, 30.0), Align2::CENTER_BOTTOM, self.offline_text, FontId::proportional(14.0), cl.red);
            }
        }
        let mpp = meters_per_px(scale_ratio(p));
        let z = self.zoom;
        let vs = self.vs();
        let sc = vs * z; // dimensiune lume → ecran pentru simboluri

        if setting_bool(p, "gridVisible", false) {
            let step = (setting_f64(p, "gridSpacing", 10.0) / mpp) as f32 * z;
            draw_grid(&painter, rect, origin + self.pan, step, cl.grid);
        }

        if self.active_sub.is_none() {
            if let Some(a) = crate::map_ui::anchor(p) {
                crate::map_ui::draw_topo(&painter, view, &a, crate::map_ui::rotation(p), crate::map_ui::topo_points(p));
            }
        }
        let level: Vec<SchemaElement> = match &self.active_sub {
            Some(id) => p.network_schema.iter().find(|e| &e.id == id).and_then(|e| e.children.clone()).unwrap_or_default(),
            None => p.network_schema.clone(),
        };
        let sp = |wp: Pos2| self.to_screen(origin, wp);

        let index = schema::SectionIndex::new(&p.network_sections);
        for el in &level {
            let sel = self.is_selected(&el.id);
            let section = index.get(el);
            // Tronsoanele cu probleme se colorează în roșu.
            let warn = el.kind == SchemaKind::Tronson && section.is_some_and(|s| self.problems.contains(&s.id));
            let tint = section.filter(|_| el.kind == SchemaKind::Tronson).and_then(|s| self.tints.colors.get(&s.id));
            if let Some(c) = tint {
                let mut el = el.clone();
                el.color = Some(format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()));
                draw_element(&painter, cl, &el, sel, false, sp, sc, vs, z);
            } else {
                draw_element(&painter, cl, el, sel, warn, sp, sc, vs, z);
            }
        }
        // Etichetele, peste conducte: întâi cele alese, apoi ale tronsoanelor lungi.
        let mut named: Vec<(&SchemaElement, bool, f64)> = level.iter().filter(|e| e.kind == SchemaKind::Tronson && e.label.is_some()).map(|e| (e, self.is_selected(&e.id), e.path_length())).collect();
        named.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.total_cmp(&a.2)));
        let mut placed = Vec::new();
        for (el, sel, _) in named {
            draw_label(&painter, cl, el, sp, sc, vs, mpp, sel, index.get(el).map(|s| s.d_std_ext), &mut placed);
        }

        // Mânerul de redimensionare al elementului selectat
        if let Some(h) = self.selected.as_ref().and_then(|id| level.iter().find(|e| &e.id == id)).and_then(|e| resize_handle(e, vs)) {
            if !self.capturing {
                let r = Rect::from_center_size(sp(h), Vec2::splat(9.0));
                painter.rect(r, 0.0, cl.bg, Stroke::new(1.5, cl.selected), egui::StrokeKind::Middle);
            }
        }

        // Mânerele punctelor de inflexiune ale tronsonului ales
        if let Some(el) = self.selected.as_ref().and_then(|id| level.iter().find(|e| &e.id == id && e.kind == SchemaKind::Tronson)) {
            if !self.capturing {
                for b in el.bends() {
                    let r = Rect::from_center_size(sp(Pos2::new(b.0 as f32, b.1 as f32)), Vec2::splat(9.0));
                    painter.rect(r, 0.0, cl.bg, Stroke::new(1.5, cl.selected), egui::StrokeKind::Middle);
                }
            }
        }

        // Previzualizarea tronsonului în desenare
        if let Drag::Draw { start, end } = &self.drag {
            let preview = SchemaElement { kind: SchemaKind::Tronson, x: start.x as f64, y: start.y as f64, x2: Some(end.x as f64), y2: Some(end.y as f64), ..Default::default() };
            draw_tronson(&painter, cl, &preview, sp, sc, rgb(0x9CA4AC), false);
            let len = start.distance(*end) as f64 * mpp;
            painter.text(sp(*end) + Vec2::new(10.0, -10.0), Align2::LEFT_BOTTOM, format_dist(len), FontId::proportional(12.0), cl.snap);
        }

        // Polilinia în curs: traseul de până acum și segmentul până la cursor.
        if let (Some(last), Some(h)) = (self.poly_pts.last().copied(), resp.hover_pos()) {
            if self.tool == Tool::Polyline && !self.capturing {
                let (end, _) = self.snap(p, &level, self.to_world(origin, h), None);
                let first = self.poly_pts[0];
                let mut preview = SchemaElement { kind: SchemaKind::Tronson, x: first.x as f64, y: first.y as f64, x2: Some(end.x as f64), y2: Some(end.y as f64), ..Default::default() };
                let bends: Vec<(f64, f64)> = self.poly_pts[1..].iter().map(|q| (q.x as f64, q.y as f64)).collect();
                preview.set_bends(&bends);
                draw_tronson(&painter, cl, &preview, sp, sc, rgb(0x9CA4AC), false);
                for q in &self.poly_pts {
                    painter.circle_filled(sp(*q), 4.0, cl.snap);
                }
                let total = preview.path_length();
                painter.text(
                    sp(end) + Vec2::new(10.0, -10.0),
                    Align2::LEFT_BOTTOM,
                    format!("{}  (+{})", format_dist(total * mpp), format_dist(last.distance(end) as f64 * mpp)),
                    FontId::proportional(12.0),
                    cl.snap,
                );
            }
        }

        // Rigla: segmentele măsurate, lungimea fiecăruia și totalul până la cursor.
        if self.tool == Tool::Measure && !self.measure.is_empty() && !self.capturing {
            let mut pts = self.measure.clone();
            if let Some(h) = resp.hover_pos() {
                pts.push(self.snap(p, &level, self.to_world(origin, h), None).0);
            }
            let mut total = 0.0;
            for w2 in pts.windows(2) {
                let d = w2[0].distance(w2[1]) as f64 * mpp;
                total += d;
                painter.line_segment([sp(w2[0]), sp(w2[1])], Stroke::new(2.0, cl.snap));
                painter.text(sp(w2[0]).lerp(sp(w2[1]), 0.5) + Vec2::new(0.0, -8.0), Align2::CENTER_BOTTOM, format_dist(d), FontId::proportional(11.5), cl.snap);
            }
            for q in &pts {
                painter.circle_filled(sp(*q), 3.5, cl.snap);
            }
            if let Some(last) = pts.last() {
                painter.text(sp(*last) + Vec2::new(10.0, 12.0), Align2::LEFT_TOP, format!("Σ {}", format_dist(total)), FontId::proportional(13.0), cl.snap);
            }
        }

        // Dreptunghiul de selecție (Shift / Ctrl + tragere)
        if let Drag::Marquee { start, end } = &self.drag {
            let r = Rect::from_two_pos(sp(*start), sp(*end));
            painter.rect(r, 0.0, cl.selected.gamma_multiply(0.12), Stroke::new(1.0, cl.selected), egui::StrokeKind::Middle);
        }
        if self.pending_move && !self.capturing {
            painter.text(rect.center_top() + Vec2::new(0.0, 12.0), Align2::CENTER_TOP, self.move_hint, FontId::proportional(12.5), cl.snap);
        }

        // Componenta trasă din paletă: previzualizare sub cursor
        if let (Some(tool), Some(h)) = (resp.dnd_hover_payload::<Tool>(), resp.hover_pos()) {
            painter.circle_filled(h, 15.0, cl.selected.gamma_multiply(0.18));
            paint_tool_icon(&painter, h, *tool, cl.selected);
        }

        self.paint_legend(&painter, rect, cl);

        // Cursorul de tastatură (doar cu focus pe desen și un instrument de desen ales)
        if resp.has_focus() && !self.capturing && self.tool != Tool::Select {
            if let Some(k) = self.kb_cursor {
                let s = sp(k);
                let col = cl.snap;
                painter.line_segment([s - Vec2::new(12.0, 0.0), s + Vec2::new(12.0, 0.0)], Stroke::new(1.5, col));
                painter.line_segment([s - Vec2::new(0.0, 12.0), s + Vec2::new(0.0, 12.0)], Stroke::new(1.5, col));
                painter.circle_stroke(s, 5.0, Stroke::new(1.5, col));
            }
        }

        // Indicator de snap + coordonate cursor (nu și pe captura PNG)
        if let Some(h) = resp.hover_pos().filter(|_| !self.capturing) {
            let wp = self.to_world(origin, h);
            if matches!(self.tool, Tool::Tronson | Tool::Polyline | Tool::Measure) || matches!(self.drag, Drag::Move { hit: Hit::Start | Hit::End, .. }) {
                let exclude = if let Drag::Move { id, .. } = &self.drag { Some(id.as_str()) } else { None };
                let (s, snapped) = self.snap(p, &level, wp, exclude);
                if snapped {
                    painter.circle_stroke(sp(s), 7.0, Stroke::new(2.0, cl.snap));
                }
            }
            let txt = format!("x {}   y {}", format_dist(wp.x as f64 * mpp), format_dist(wp.y as f64 * mpp));
            painter.text(rect.left_bottom() + Vec2::new(16.0, -6.0), Align2::LEFT_BOTTOM, txt, FontId::proportional(12.0), rgb(0x7A8087));
        }
    }

    /// Legenda culorilor, în colțul din stânga jos.
    fn paint_legend(&self, painter: &egui::Painter, rect: Rect, cl: Colors) {
        if self.tints.legend.is_empty() {
            return;
        }
        const ROW: f32 = 24.0;
        let title = painter.layout_no_wrap(self.tints.title.clone(), w::medium(14.0), cl.ink);
        let rows: Vec<_> = self.tints.legend.iter().map(|(c, text)| (*c, painter.layout_no_wrap(text.clone(), FontId::proportional(14.0), cl.ink))).collect();
        let w = rows.iter().map(|(_, g)| g.size().x + 38.0).fold(title.size().x, f32::max) + 32.0;
        let size = Vec2::new(w, (rows.len() + 1) as f32 * ROW + 18.0);
        let area = Rect::from_min_size(rect.left_bottom() + Vec2::new(16.0, -size.y - 26.0), size);
        painter.rect(area, CornerRadius::same(12), cl.bg, Stroke::new(1.0, cl.grid), egui::StrokeKind::Inside);
        painter.galley(area.min + Vec2::new(16.0, 11.0), title, cl.ink);
        for (i, (c, text)) in rows.into_iter().enumerate() {
            let y = area.top() + 22.0 + (i + 1) as f32 * ROW;
            painter.rect_filled(Rect::from_center_size(Pos2::new(area.left() + 29.0, y), Vec2::new(26.0, 6.0)), 3.0, c);
            painter.galley(Pos2::new(area.left() + 52.0, y - text.size().y / 2.0), text, cl.ink);
        }
    }

    /// Panoul elementului ales: rezultatele tronsonului și ce se poate schimba la el. Întoarce
    /// tronsonul de calcul pentru care s-a cerut dimensionarea.
    pub fn properties(&mut self, ui: &mut Ui, t: &I18n, p: &mut ProjectData) -> Option<String> {
        let id = self.selected.clone()?;
        let mpp = meters_per_px(scale_ratio(p));
        // Porturile implicite ale unui subsistem se completează fără intrare în istoric.
        if let Some(el) = self.level(p).iter_mut().find(|e| e.id == id && e.kind == SchemaKind::Subsistem && e.ports.is_none()) {
            el.ports = Some(vec![serde_json::json!({"id": format!("{}-L", el.id), "side": "L"}), serde_json::json!({"id": format!("{}-R", el.id), "side": "R"})]);
        }
        let section = {
            let el = self.level(p).iter().find(|e| e.id == id).cloned();
            el.and_then(|e| schema::section_for(&e, &p.network_sections).cloned())
        };
        let before = p.network_schema.clone();
        let mut delete = false;
        let mut resize = None;
        let pl = pal(ui);
        ui.spacing_mut().item_spacing.y = 8.0;
        {
            let level = self.level(p);
            let Some(el) = level.iter_mut().find(|e| e.id == id) else {
                self.selected = None;
                return None;
            };
            let kind = Tool::ALL.into_iter().find(|(x, _)| {
                x.kind() == Some(el.kind)
                    || (el.kind == SchemaKind::Tronson && *x == Tool::Tronson)
                    || (el.kind == SchemaKind::Text && *x == Tool::Text)
                    || (el.kind == SchemaKind::Subsistem && *x == Tool::Subsistem)
            });
            let title = kind.map_or("", |(_, key)| tool_name(t, key));
            ui.label(RichText::new(format!("{title} {}", el.label.as_deref().unwrap_or_default())).font(w::medium(19.0)).color(pl.ink));
            if el.kind == SchemaKind::Tronson {
                let drawn = el.path_length() * mpp;
                w::kv(ui, t.t("sizing.length"), &format_dist(el.override_length.unwrap_or(drawn)), false);
                if let Some(s) = section.as_ref().filter(|s| s.d_std_ext > 0.0) {
                    w::kv(ui, t.t("sizing.diameter"), &format!("{} mm", w::fmt(s.d_std_ext, 0)), false);
                    w::kv(ui, t.t("sizing.flow"), &format!("{} l/s", w::fmt(s.q_c, 2)), false);
                    w::kv(ui, t.t("sizing.velocity"), &format!("{} m/s", w::fmt(s.v_real, 2)), s.needs_attention());
                }
                if let Some(s) = &section {
                    if w::secondary_button(ui, t.t("sizing.change")).clicked() {
                        resize = Some(s.id.clone());
                    }
                }
            }
            if el.kind == SchemaKind::Text {
                w::text_field(ui, "Text", el.text.get_or_insert_with(String::new), "");
                let mut fs = el.font_size.unwrap_or(12.0);
                if w::num_field(ui, t.t("canvas.fontSize"), &mut fs, None, None) {
                    el.font_size = Some(fs.clamp(6.0, 96.0));
                }
            } else {
                let mut label = el.label.clone().unwrap_or_default();
                if w::text_field(ui, t.t("native.labelField"), &mut label, "") {
                    el.label = Some(label);
                }
            }
            if el.kind == SchemaKind::Tronson {
                let mut ov = el.override_length.unwrap_or(0.0);
                if w::num_field_optional(ui, t.t("native.overrideLength"), &mut ov, Some("m")) {
                    el.override_length = (ov > 0.0).then_some(ov);
                }
            }
            if matches!(el.kind, SchemaKind::Tronson | SchemaKind::Text) {
                let cl = Colors::new(ui.visuals().dark_mode);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (hex, key) in COLOR_PRESETS {
                        let c = parse_color(Some(hex), cl).unwrap_or(cl.tronson);
                        let cur = el.color.as_deref().unwrap_or("#1a1a1a") == *hex;
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        ui.painter().circle(r.center(), 8.0, c, Stroke::NONE);
                        if cur {
                            ui.painter().circle_stroke(r.center(), 11.0, Stroke::new(2.0, pl.accent));
                        }
                        let name = t.t(&format!("step8.{key}"));
                        w::describe(&resp, egui::Role::Button, name);
                        if resp.on_hover_text(name).clicked() {
                            el.color = (*hex != "#1a1a1a").then(|| hex.to_string());
                        }
                    }
                });
            }
            if el.kind == SchemaKind::Subsistem {
                ports_editor(ui, t, el);
            }
            ui.horizontal(|ui| {
                if w::danger_button(ui, t.t("common.delete"), false).clicked() {
                    delete = true;
                }
                if el.label_offset_x.is_some() && w::link(ui, t.t("native.resetLabel")).clicked() {
                    el.label_offset_x = None;
                    el.label_offset_y = None;
                }
            });
        }
        if delete {
            self.delete_selected(p);
        } else if before != p.network_schema && !ui.ctx().egui_is_using_pointer() {
            // Modificările din panou intră în istoric (o intrare pe modificare).
            self.redo.clear();
            self.undo.push(before);
            if self.undo.len() > UNDO_MAX {
                self.undo.remove(0);
            }
        }
        resize
    }
}

/// Rețeaua simplificată, încadrată în `rect`, pentru lista de proiecte.
pub fn sketch(painter: &egui::Painter, rect: Rect, schema: &[SchemaElement], dark: bool) {
    let pl = crate::theme::palette(painter.ctx());
    painter.rect_filled(rect, 0.0, pl.panel2);
    let cl = Colors { casing: pl.panel2, ..Colors::new(dark) };
    let k = (rect.width() / 420.0).clamp(0.8, 1.4);
    match bounds(schema) {
        Some(bb) => {
            let (zoom, pan) = fit_view(bb.expand(bb.size().max_elem() * 0.04 + 10.0), rect.shrink(18.0 * k));
            let min = rect.min + Vec2::splat(18.0 * k) + pan;
            sketch_elements(painter, cl, schema, |q| min + q.to_vec2() * zoom, k, |_| None, |_| false);
        }
        None => {
            // Fără desen: doar locul lui, abia vizibil.
            let c = rect.center();
            let s = Stroke::new(4.0 * k, pl.border);
            painter.add(Shape::line(vec![c + Vec2::new(-60.0, -18.0) * k, c + Vec2::new(0.0, -18.0) * k, c + Vec2::new(0.0, 24.0) * k, c + Vec2::new(60.0, 24.0) * k], s));
        }
    }
}

/// Acul de hartă, cu vârful în `at`.
fn pin(painter: &egui::Painter, at: Pos2) {
    let (r, c) = (26.0, at - Vec2::new(0.0, 48.0));
    let blue = rgb(0x1F5F99);
    for (grow, color) in [(4.0, Color32::WHITE), (0.0, blue)] {
        painter.circle_filled(c, r + grow, color);
        painter.add(Shape::convex_polygon(vec![c + Vec2::new(-r * 0.86 - grow, r * 0.5), c + Vec2::new(r * 0.86 + grow, r * 0.5), at + Vec2::new(0.0, grow)], color, Stroke::NONE));
    }
    painter.circle_filled(c, 9.0, Color32::WHITE);
}

/// Porturile unui subsistem: intrări (stânga) și ieșiri (dreapta), cu etichete.
fn ports_editor(ui: &mut Ui, t: &I18n, el: &mut SchemaElement) {
    let ports = el.ports.get_or_insert_with(|| vec![serde_json::json!({"id": format!("{}-L", el.id), "side": "L"}), serde_json::json!({"id": format!("{}-R", el.id), "side": "R"})]);
    ui.vertical(|ui| {
        w::heading(ui, t.t("canvas.ports"));
        let mut remove = None;
        for (side, title, empty) in [("L", "canvas.portsLeft", "canvas.noInputs"), ("R", "canvas.portsRight", "canvas.noOutputs")] {
            let title_id = ui
                .horizontal(|ui| {
                    let id = ui.label(RichText::new(t.t(title)).size(12.0)).id;
                    if ui.small_button(format!("+ {}", t.t("canvas.addPort"))).clicked() {
                        ports.push(serde_json::json!({"id": uuid::Uuid::new_v4().to_string(), "side": side}));
                    }
                    id
                })
                .inner;
            let mut any = false;
            for (i, port) in ports.iter_mut().enumerate().filter(|(_, p)| p.get("side").and_then(Value::as_str) == Some(side)) {
                any = true;
                ui.horizontal(|ui| {
                    let mut label = port.get("label").and_then(Value::as_str).unwrap_or("").to_string();
                    let resp = ui.add(egui::TextEdit::singleline(&mut label).hint_text(t.t("canvas.portLabel")).desired_width(140.0));
                    let resp = resp.labelled_by(title_id);
                    if resp.changed() {
                        if let Some(o) = port.as_object_mut() {
                            if label.is_empty() {
                                o.remove("label");
                            } else {
                                o.insert("label".into(), Value::String(label));
                            }
                        }
                    }
                    if ui.small_button("✕").on_hover_text(t.t("common.delete")).clicked() {
                        remove = Some(i);
                    }
                });
            }
            if !any {
                ui.label(RichText::new(t.t(empty)).size(12.0).italics());
            }
        }
        if let Some(i) = remove {
            ports.remove(i);
        }
    });
}

#[cfg(test)]
mod tests;
