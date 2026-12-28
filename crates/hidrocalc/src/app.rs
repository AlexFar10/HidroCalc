//! Starea aplicației, ecranul de start și cadrul unui proiect deschis
//! (bara laterală cu pașii, antetul cu pașii și conținutul pasului curent).

use crate::db::{Db, IndexEntry};
use crate::i18n::{I18n, Lang};
use crate::network_ui::{self, ExportId, NetworkUi};
use crate::steps;
use crate::theme;
use crate::widgets::{self, pal};
use eframe::egui::{self, Align, CornerRadius, Layout, Margin, RichText, Stroke};
use hidro_core::model::ProjectData;
use hidro_core::pipeline::{self, ProjectResults};
use hidro_core::progress::{display_results, step_states, StepState, RESULTS, ROUTE, STEPS};
use std::time::{Duration, Instant};

mod data_ui;
mod home;
mod import_ui;
mod shell;

/// Scurtături globale de tastatură (⌘ pe macOS, Ctrl în rest).
const SC_PREV: egui::KeyboardShortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::OpenBracket);
const SC_NEXT: egui::KeyboardShortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::CloseBracket);
const SC_HELP: egui::KeyboardShortcut = egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::F1);
/// Tastele 1–9: primii nouă pași (⌘0 rămâne la mărimea implicită a interfeței).
const NUM_KEYS: [egui::Key; 9] = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5, egui::Key::Num6, egui::Key::Num7, egui::Key::Num8, egui::Key::Num9];

/// Textul unei scurtături pentru afișare („Ctrl+]”, „⌘B”, „F1”), cu parantezele drepte scrise ca atare.
fn shortcut_text(ctx: &egui::Context, sc: &egui::KeyboardShortcut) -> String {
    let key = match sc.logical_key {
        egui::Key::OpenBracket => "[".to_string(),
        egui::Key::CloseBracket => "]".to_string(),
        k => k.name().to_string(),
    };
    if sc.modifiers.is_none() {
        key
    } else {
        format!("{}+{key}", ctx.format_modifiers(sc.modifiers))
    }
}

/// Locul barei de derulare, luat din marginea dreaptă a paginii.
const SCROLL_W: f32 = 14.0;
/// Marginea de sus și de jos a paginilor.
const PAGE_PAD: f32 = 22.0;
const SAVE_DEBOUNCE: Duration = Duration::from_millis(300);
/// Intervalul minim dintre două comparări ale proiectului cu varianta salvată.
const DIRTY_CHECK: Duration = Duration::from_millis(150);
/// Pauza dintre reîncercările automate după o salvare eșuată.
const SAVE_RETRY: Duration = Duration::from_secs(5);
/// Cât timp a doua comandă de închidere confirmă renunțarea la modificările nesalvate.
const LEAVE_CONFIRM: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub lang: Lang,
    pub dark: bool,
    /// Contrast ridicat (paleta AAA).
    pub high_contrast: bool,
    /// Fără animații.
    pub reduce_motion: bool,
    /// Dimensiunea interfeței în procente (0 = implicit 100%).
    pub ui_scale_pct: u16,
    /// De unde vine harta de fundal.
    pub map_source: crate::tiles::MapSource,
}

type ExportWork = (ExportId, std::sync::mpsc::Receiver<Result<Vec<u8>, String>>);

/// Un export în desfășurare: coada și rezultatele.
struct ExportJob {
    /// Folderul ales (export multiplu); `None` = dialog „Salvează ca” pentru fiecare fișier.
    folder: Option<std::path::PathBuf>,
    queue: std::collections::VecDeque<ExportId>,
    ok: Vec<std::path::PathBuf>,
    errs: Vec<String>,
    /// Fișierul care se pregătește pe alt fir de execuție.
    work: Option<ExportWork>,
}

/// Ce se poate anula din mesajul care anunță o acțiune.
enum Undo {
    Delete(String),
    /// Debitele distribuite dinainte: (tronson, valoare).
    Flow(Vec<(String, f64)>),
}

struct Toast {
    undo: Option<Undo>,
    text: String,
    error: bool,
    since: Instant,
    closed: bool,
}

pub struct HidroApp {
    pub t: I18n,
    settings: Settings,
    db: Option<Db>,
    db_error: Option<String>,
    projects: Vec<IndexEntry>,
    /// Stadiul proiectelor din listă, după id.
    progress: std::collections::HashMap<String, home::Progress>,
    pub project: Option<ProjectData>,
    /// Ultima variantă salvată, pentru a detecta modificările.
    saved: Option<ProjectData>,
    dirty_since: Option<Instant>,
    /// Utilizatorul a fost avertizat că modificările nu se pot salva; dacă repetă curând
    /// comanda, proiectul se închide fără salvare.
    leave_armed: Option<Instant>,
    /// Ultima eroare de salvare și momentul ei: mesajul apare o singură dată, iar
    /// reîncercarea automată se face rar (nu la fiecare cadru).
    save_error: Option<(String, Instant)>,
    /// Ultima comparare a proiectului cu varianta salvată (se face rar, nu la fiecare cadru).
    last_dirty_check: Instant,
    pub results: Option<ProjectResults>,
    /// Proiectele șterse, care se mai pot recupera.
    trash: Vec<IndexEntry>,
    home_query: String,
    home_sort: home::Sort,
    history: Option<data_ui::HistoryUi>,
    backups: Option<data_ui::BackupsUi>,
    import: Option<import_ui::ImportUi>,
    toasts: Vec<Toast>,
    net_ui: NetworkUi,
    terrain: crate::terrain_sync::TerrainSync,
    export_job: Option<ExportJob>,
    show_help: bool,
    /// Cerere de a muta focusul de la tastatură pe conținut („Sari la conținut”).
    focus_content: bool,
    page_overflow: f32,
    logo: Option<egui::TextureHandle>,
}

pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

impl HidroApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings: Settings = cc.storage.and_then(|s| eframe::get_value(s, "settings")).unwrap_or_default();
        Self::with_db(cc, settings, Db::open_default())
    }

    pub fn with_db(cc: &eframe::CreationContext<'_>, settings: Settings, db: Result<Db, String>) -> Self {
        theme::install(&cc.egui_ctx);
        theme::set_high_contrast(&cc.egui_ctx, settings.high_contrast);
        theme::set_reduce_motion(&cc.egui_ctx, settings.reduce_motion);
        if settings.ui_scale_pct > 0 {
            cc.egui_ctx.set_zoom_factor(settings.ui_scale_pct as f32 / 100.0);
        }
        cc.egui_ctx.set_theme(if settings.dark { egui::Theme::Dark } else { egui::Theme::Light });
        let (db, db_error) = match db {
            Ok(db) => (Some(db), None),
            Err(e) => (None, Some(e)),
        };
        let mut app = Self {
            t: I18n::new(settings.lang),
            settings,
            db,
            db_error,
            projects: Vec::new(),
            progress: Default::default(),
            project: None,
            saved: None,
            dirty_since: None,
            leave_armed: None,
            save_error: None,
            last_dirty_check: Instant::now(),
            results: None,
            trash: Vec::new(),
            home_query: String::new(),
            home_sort: Default::default(),
            history: None,
            backups: None,
            import: None,
            toasts: Vec::new(),
            net_ui: NetworkUi::default(),
            terrain: Default::default(),
            export_job: None,
            show_help: false,
            focus_content: false,
            page_overflow: 0.0,
            logo: None,
        };
        app.reload_list();
        app
    }

    fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toasts.push(Toast { undo: None, text: text.into(), error, since: Instant::now(), closed: false });
    }

    /// Mesaj cu buton „Anulează”.
    fn toast_undo(&mut self, text: impl Into<String>, undo: Undo) {
        self.toasts.push(Toast { undo: Some(undo), text: text.into(), error: false, since: Instant::now(), closed: false });
    }

    fn undo(&mut self, action: Undo) {
        match action {
            Undo::Delete(id) => self.restore_deleted(&id),
            Undo::Flow(old) => {
                let Some(p) = &mut self.project else { return };
                for (id, q) in old {
                    if let Some(s) = p.network_sections.iter_mut().find(|s| s.id == id) {
                        s.q_linear = q;
                    }
                }
            }
        }
    }

    fn reload_list(&mut self) {
        if let Some(db) = &self.db {
            self.trash = db.trash().unwrap_or_default();
            match db.list() {
                Ok(l) => self.projects = l,
                Err(e) => self.toast(e, true),
            }
        }
    }

    fn open(&mut self, mut p: ProjectData) {
        p.current_step = 1;
        self.net_ui = NetworkUi::default();
        self.terrain = Default::default();
        self.saved = Some(p.clone());
        self.project = Some(p);
        self.dirty_since = None;
        self.leave_armed = None;
        self.save_error = None;
    }

    pub fn create_project(&mut self) {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let p = ProjectData::new(uuid::Uuid::new_v4().to_string(), now_iso(), today);
        if let Some(db) = &self.db {
            if let Err(e) = db.save(&p) {
                self.toast(e, true);
                return;
            }
        }
        self.open(p);
    }

    fn open_by_id(&mut self, id: &str) {
        let Some(db) = &self.db else { return };
        match db.load(id) {
            Ok(Some(p)) => self.open(p),
            Ok(None) => self.reload_list(),
            Err(e) => self.toast(e, true),
        }
    }

    /// Mută proiectul în coș; mesajul permite anularea pe loc.
    fn delete(&mut self, id: &str) {
        let name = self.projects.iter().find(|e| e.id == id).map(|e| e.name.clone()).unwrap_or_default();
        match self.db.as_ref().map(|db| db.delete(id)) {
            Some(Ok(())) => self.toast_undo(self.t.tf("data.deleted", &[("name", &name)]), Undo::Delete(id.to_string())),
            Some(Err(e)) => self.toast(e, true),
            None => {}
        }
        self.reload_list();
    }

    /// Salvează imediat modificările în așteptare. Întoarce `false` dacă au rămas nesalvate.
    pub fn flush(&mut self) -> bool {
        self.ignore_step_change();
        let Some(p) = &mut self.project else { return true };
        if self.saved.as_ref() == Some(p) {
            self.dirty_since = None;
            return true;
        }
        let Some(db) = &self.db else { return false };
        p.updated_at = now_iso();
        match db.save(p) {
            Ok(()) => {
                self.saved = Some(p.clone());
                self.dirty_since = None;
                self.save_error = None;
                self.reload_list();
                true
            }
            Err(e) => {
                self.dirty_since = None;
                // Același mesaj nu se repetă la fiecare reîncercare.
                let repeated = self.save_error.as_ref().is_some_and(|(prev, _)| prev == &e);
                self.save_error = Some((e.clone(), Instant::now()));
                if !repeated {
                    self.toast(format!("{}: {e}", self.t.t("app.saveFailed")), true);
                }
                false
            }
        }
    }

    /// Pasul deschis nu e o modificare a proiectului: simpla navigare nu îl salvează din nou
    /// și nu îi schimbă data.
    fn ignore_step_change(&mut self) {
        if let (Some(p), Some(s)) = (&self.project, &mut self.saved) {
            s.current_step = p.current_step;
        }
    }

    /// Proiectul curent se poate închide: e salvat sau utilizatorul a confirmat, repetând
    /// comanda, că renunță la modificările care nu se pot salva.
    fn can_leave(&mut self) -> bool {
        if self.flush() {
            return true;
        }
        if self.leave_armed.take().is_some_and(|at| at.elapsed() < LEAVE_CONFIRM) {
            return true;
        }
        self.leave_armed = Some(Instant::now());
        self.toast(self.t.t("app.leaveUnsaved"), true);
        false
    }

    /// Proiectul diferă de varianta salvată. Compararea întregului proiect e costisitoare,
    /// deci se face cel mult o dată la `DIRTY_CHECK`; odată găsită o modificare, nu se mai
    /// compară până la salvare (`flush` verifică oricum înainte să scrie).
    fn is_dirty(&mut self, ctx: &egui::Context) -> bool {
        if self.dirty_since.is_some() {
            return true;
        }
        if self.last_dirty_check.elapsed() < DIRTY_CHECK {
            ctx.request_repaint_after(DIRTY_CHECK);
            return false;
        }
        self.last_dirty_check = Instant::now();
        self.ignore_step_change();
        self.project != self.saved
    }

    #[cfg(test)]
    pub fn close_project_for_test(&mut self) {
        self.close_project();
    }

    fn close_project(&mut self) {
        if !self.can_leave() {
            return;
        }
        self.project = None;
        self.saved = None;
        self.results = None;
        self.reload_list();
    }

    fn import_json(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("HidroCalc, EPANET", &["json", "inp"]).pick_file() else { return };
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("inp")) {
            return self.import_epanet(&path);
        }
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > hidro_core::model::MAX_IMPORT_BYTES) {
            return self.toast(self.t.t("home.tooLarge"), true);
        }
        let parsed = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<serde_json::Value>(&s).map_err(|e| e.to_string()));
        let value = match parsed {
            Ok(v) => v,
            Err(_) => return self.toast(self.t.t("home.invalidJson"), true),
        };
        let mut p = match ProjectData::from_export_value(value) {
            Ok(p) => p,
            Err(hidro_core::model::ExportImportError::NewerFormat(_)) => return self.toast(self.t.t("home.newerFormat"), true),
            Err(hidro_core::model::ExportImportError::TooLarge) => return self.toast(self.t.t("home.tooLarge"), true),
            Err(_) => return self.toast(self.t.t("home.invalidFile"), true),
        };
        p.id = uuid::Uuid::new_v4().to_string();
        p.updated_at = now_iso();
        if let Some(db) = &self.db {
            if let Err(e) = db.save(&p) {
                return self.toast(e, true);
            }
        }
        self.open(p);
    }

    fn set_settings(&mut self, ctx: &egui::Context, s: Settings) {
        self.t.lang = s.lang;
        let old = std::mem::replace(&mut self.settings, s);
        if old.high_contrast != self.settings.high_contrast {
            theme::set_high_contrast(ctx, self.settings.high_contrast);
            ctx.request_discard("contrast schimbat");
        }
        if old.reduce_motion != self.settings.reduce_motion {
            theme::set_reduce_motion(ctx, self.settings.reduce_motion);
        }
        if old.ui_scale_pct != self.settings.ui_scale_pct {
            ctx.set_zoom_factor(if self.settings.ui_scale_pct == 0 { 1.0 } else { self.settings.ui_scale_pct as f32 / 100.0 });
        }
        let theme = if self.settings.dark { egui::Theme::Dark } else { egui::Theme::Light };
        if ctx.theme() != theme {
            ctx.set_theme(theme);
            // Refă cadrul cu tema nouă, ca nimic din el să nu rămână în culorile vechi.
            ctx.request_discard("tema schimbată");
        }
    }

    // ───────────────────────────── UI ─────────────────────────────

    /// Picătura (iconița aplicației) ca textură, încărcată o singură dată.
    fn logo_id(&mut self, ctx: &egui::Context) -> egui::TextureId {
        if self.logo.is_none() {
            let img =
                image::load_from_memory_with_format(include_bytes!("../../../assets/icons/logo.png"), image::ImageFormat::Png).map(|i| i.to_rgba8()).unwrap_or_else(|_| image::RgbaImage::new(1, 1));
            let size = [img.width() as usize, img.height() as usize];
            let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
            self.logo = Some(ctx.load_texture("logo", color, egui::TextureOptions::LINEAR));
        }
        self.logo.as_ref().map(|t| t.id()).unwrap_or_default()
    }

    /// Scurtături globale: pași, ajutor. Se consumă înainte de desenare.
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_shortcut(&SC_HELP)) {
            self.show_help = !self.show_help;
        }
        if self.project.is_none() {
            return;
        }
        let mut go: Option<u32> = None;
        let step = self.project.as_ref().map_or(1, |p| p.current_step);
        if ctx.input_mut(|i| i.consume_shortcut(&SC_PREV)) && step > 1 {
            go = Some(step - 1);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&SC_NEXT)) && step < STEPS as u32 {
            go = Some(step + 1);
        }
        for (n, key) in NUM_KEYS.iter().enumerate() {
            if ctx.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, *key))) {
                go = Some(n as u32 + 1);
            }
        }
        if let (Some(g), Some(p)) = (go, &mut self.project) {
            p.current_step = g;
        }
    }

    /// Contur de focus pentru elementul activ de la tastatură (butoane, bife, liste, desenul).
    /// Se desenează deasupra, deci apare și la widgeturile cu stil propriu.
    fn paint_focus_ring(&self, ctx: &egui::Context) {
        let Some(id) = ctx.memory(|m| m.focused()) else { return };
        let Some(r) = ctx.read_response(id) else { return };
        if !r.has_focus() || !r.rect.is_positive() {
            return;
        }
        let p = theme::palette(ctx);
        ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::NULL.with("focus_ring"))).rect_stroke(
            r.rect.expand(2.0),
            CornerRadius::same(8),
            Stroke::new(2.0, p.accent),
            egui::StrokeKind::Outside,
        );
    }

    /// Fereastra „Ajutor și accesibilitate” (F1 sau butonul „?”).
    fn help_window(&mut self, ctx: &egui::Context) {
        if !self.show_help {
            return;
        }
        let p = theme::palette(ctx);
        let t = &self.t;
        let sc = |s: &egui::KeyboardShortcut| shortcut_text(ctx, s);
        let cmd = |k: &str| format!("{}+{k}", ctx.format_modifiers(egui::Modifiers::COMMAND));
        let v = |items: &[&str]| -> Vec<String> { items.iter().map(|s| s.to_string()).collect() };
        // (titlu, [(taste, descriere)])
        type HelpRow = (Vec<String>, String);
        let sections: Vec<(&str, Vec<HelpRow>)> = vec![
            (
                "help.general",
                vec![
                    (v(&["Tab", "Shift+Tab"]), t.t("help.tab").to_string()),
                    (v(&["Enter", "Space"]), t.t("help.activate").to_string()),
                    (vec![sc(&SC_PREV), sc(&SC_NEXT)], format!("{} / {}", t.t("help.prev"), t.t("help.next"))),
                    (vec![cmd("1…9")], t.t("help.jump").to_string()),
                    (vec![sc(&SC_HELP)], t.t("help.help").to_string()),
                ],
            ),
            (
                "help.plan",
                vec![
                    (v(&["←", "↑", "→", "↓"]), t.t("help.planMove").to_string()),
                    (v(&["PageDown", "PageUp"]), t.t("help.planCycle").to_string()),
                    (v(&["V", "L", "P", "R", "S", "H", "G", "A", "U", "T", "M", "E"]), t.t("help.planTools").to_string()),
                    (vec!["Shift".into(), widgets::keys_text(ctx, "Ctrl")], widgets::keys_text(ctx, t.t("help.planMulti"))),
                    (vec![t.t("help.mouse").to_string()], t.t("help.planMouse").to_string()),
                    (vec![cmd("C"), cmd("X"), cmd("V")], t.t("help.planCopy").to_string()),
                    (vec![format!("{}+Shift+Z", ctx.format_modifiers(egui::Modifiers::COMMAND))], t.t("help.planRedo").to_string()),
                    (vec![cmd("G"), format!("{}+Shift+G", ctx.format_modifiers(egui::Modifiers::COMMAND))], t.t("help.planGroup").to_string()),
                    (v(&["Enter"]), t.t("help.planEnter").to_string()),
                    (v(&["+", "−"]), t.t("help.planZoom").to_string()),
                    (v(&["Delete"]), t.t("help.planDel").to_string()),
                    (vec![cmd("Z")], t.t("help.planUndo").to_string()),
                    (v(&["Esc"]), t.t("help.planEsc").to_string()),
                ],
            ),
            (
                "help.view3d",
                vec![
                    (v(&["←", "↑", "→", "↓"]), t.t("help.rotate").to_string()),
                    (v(&["Shift", "←", "↑", "→", "↓"]), t.t("help.pan3d").to_string()),
                    (v(&["+", "−"]), t.t("help.zoom3d").to_string()),
                    (v(&["Home"]), t.t("help.reset3d").to_string()),
                ],
            ),
        ];
        let key_cap = |ui: &mut egui::Ui, k: &str| {
            egui::Frame::new().fill(p.panel2).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(5)).inner_margin(Margin::symmetric(6, 2)).show(ui, |ui| {
                ui.label(RichText::new(k).monospace().size(12.0).color(p.ink));
            });
        };
        let mut s = self.settings.clone();
        let open = widgets::dialog(ctx, t.t("help.title"), t.t("common.close"), egui::vec2(600.0, 720.0), |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                // Accesibilitate: setările, primele.
                widgets::section_title(ui, t.t("help.a11yTitle"));
                widgets::card(ui, |ui| {
                    let pct = if s.ui_scale_pct == 0 { 100 } else { s.ui_scale_pct };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t.t("help.uiSize")).color(p.ink));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(t.t("help.reset")).clicked() {
                                s.ui_scale_pct = 100;
                            }
                            if ui.add_enabled(pct < 200, egui::Button::new("+")).clicked() {
                                s.ui_scale_pct = (pct + 10).min(200);
                            }
                            ui.label(RichText::new(format!("{pct}%")).monospace().color(p.ink));
                            if ui.add_enabled(pct > 70, egui::Button::new("−")).clicked() {
                                s.ui_scale_pct = pct.saturating_sub(10).max(70);
                            }
                        });
                    });
                    ui.label(RichText::new(t.t("help.zoomHint")).size(12.0).color(p.muted));
                    ui.add_space(6.0);
                    ui.checkbox(&mut s.high_contrast, t.t("help.contrast"));
                    ui.checkbox(&mut s.reduce_motion, t.t("help.motion"));
                });
                for (title, rows) in &sections {
                    ui.add_space(8.0);
                    widgets::section_title(ui, t.t(title));
                    widgets::card(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        for (keys, desc) in rows {
                            ui.horizontal_top(|ui| {
                                ui.allocate_ui_with_layout(egui::vec2(190.0, 0.0), Layout::left_to_right(Align::Min).with_main_wrap(true), |ui| {
                                    ui.set_width(190.0);
                                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                    for (i, k) in keys.iter().enumerate() {
                                        // Tastele instrumentelor nu încap pe un rând.
                                        if i > 0 && i % 6 == 0 {
                                            ui.end_row();
                                        }
                                        key_cap(ui, k);
                                    }
                                });
                                ui.vertical(|ui| {
                                    // La nivelul textului din taste.
                                    ui.add_space(3.0);
                                    ui.add(egui::Label::new(RichText::new(desc).size(13.0).color(p.ink2)).wrap());
                                });
                            });
                        }
                    });
                }
                ui.add_space(8.0);
                ui.add(egui::Label::new(RichText::new(t.t("help.focusHint")).size(12.0).color(p.muted)).wrap());
                ui.add_space(4.0);
                ui.label(RichText::new(format!("HidroCalc {}", env!("CARGO_PKG_VERSION"))).size(12.0).color(p.muted));
            });
        });
        if s != self.settings {
            self.set_settings(ctx, s);
        }
        self.show_help = open;
    }

    fn project_view(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        // Calcule: populația de perspectivă + lanțul complet (microsecunde, deci la fiecare cadru).
        if let Some(project) = &mut self.project {
            let n = pipeline::perspective_inhabitants(project);
            if n.is_finite() && n != project.consumers.perspective_inhabitants {
                project.consumers.perspective_inhabitants = n;
            }
            self.results = Some(pipeline::compute(project));
            // Calculul hidraulic al rețelei, live, direct în tronsoane (idempotent).
            self.net_ui.error = pipeline::compute_network(project).err();
        }

        self.app_bar(ui);
        let step = self.project.as_ref().map_or(1, |p| p.current_step);
        // Desenul ocupă toată fereastra; celelalte pagini au margini.
        let margin = if step == ROUTE { Margin::ZERO } else { Margin { left: 28, right: 28 - SCROLL_W as i8, top: 0, bottom: 0 } };
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.bg).inner_margin(margin)).show(ui, |ui| {
            // Ancoră invizibilă la începutul conținutului: țintă pentru „Sari la conținut”.
            let anchor = ui.interact(egui::Rect::from_min_size(ui.cursor().min, egui::vec2(1.0, 1.0)), egui::Id::NULL.with("content_anchor"), egui::Sense::focusable_noninteractive());
            if std::mem::take(&mut self.focus_content) {
                ui.memory_mut(|m| m.request_focus(anchor.id));
            }
            // Fără bază de date nimic nu se salvează: avertisment permanent, în orice pas.
            if self.db.is_none() {
                widgets::alert(ui, self.t.t("app.notSaved"), true);
            }
            let (Some(project), Some(results)) = (&mut self.project, &self.results) else { return };
            if step == ROUTE {
                if let Some(go) = network_ui::route(ui, &self.t, project, results, &mut self.net_ui) {
                    project.current_step = go;
                }
                self.page_overflow = 0.0;
                return;
            }
            // Dacă un ecran e mai lat decât fereastra, conținutul se derulează orizontal (bară vizibilă),
            // în loc să iasă din fereastră.
            ui.spacing_mut().scroll = egui::style::ScrollStyle::thin();
            // Bara de derulare stă în marginea din dreapta, în afara paginii.
            let width = ui.available_width() - SCROLL_W;
            widgets::set_page_height(ui.ctx(), ui.available_height() - 2.0 * PAGE_PAD);
            let page = egui::ScrollArea::both().id_salt(("step", step)).auto_shrink(false).show(ui, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                ui.add_space(PAGE_PAD - 8.0);
                widgets::mark_page_top(ui);
                if let Some(go) = steps::show(ui, &self.t, project, results, &mut self.net_ui) {
                    project.current_step = go;
                }
                ui.add_space(PAGE_PAD - 8.0);
            });
            // Cu cât iese pagina din fereastră pe orizontală (testele cer zero la orice lățime).
            self.page_overflow = page.content_size.x - width;
        });
    }

    // ─────────────────────────── Exporturi (pasul 9) ───────────────────────────

    /// Pornește exportul: un singur element → dialog „Salvează ca”; mai multe → alegi un folder.
    fn start_export(&mut self, ids: Vec<ExportId>) {
        if ids.is_empty() || self.export_job.is_some() || self.project.is_none() {
            return;
        }
        self.flush();
        let folder = if ids.len() > 1 {
            match rfd::FileDialog::new().set_title(self.t.t("exp.title")).pick_folder() {
                Some(f) => Some(f),
                None => return self.toast(self.t.t("exp.cancelled"), false),
            }
        } else {
            None
        };
        self.export_job = Some(ExportJob { folder, queue: ids.into(), ok: Vec::new(), errs: Vec::new(), work: None });
    }

    /// Pornește un export lent (imagini, modele 3D), pe o copie a proiectului.
    fn export_in_background(&self, ctx: &egui::Context, id: ExportId) -> std::sync::mpsc::Receiver<Result<Vec<u8>, String>> {
        use crate::export3d::ModelFormat;
        let (tx, rx) = std::sync::mpsc::channel();
        let (Some(p), Some(r)) = (self.project.clone().filter(|p| !p.network_schema.is_empty()), self.results.clone()) else {
            let _ = tx.send(Err(self.t.t("canvas.exportEmptySchema").to_string()));
            return rx;
        };
        let (t, ctx) = (I18n::new(self.t.lang), ctx.clone());
        let source = self.settings.map_source.clone();
        let (angle, labels, network_only) = (self.net_ui.view3d.angle(), self.net_ui.view3d.labels, self.net_ui.model_without_terrain);
        std::thread::spawn(move || {
            use crate::view3d::View3D;
            widgets::set_decimal_comma(t.lang == Lang::Ro);
            let res = match id {
                ExportId::Png2d => crate::canvas::CanvasUi::plan_png(&t, &p, &r, source),
                ExportId::Png3d => View3D::image_png(&p, angle, labels),
                ExportId::Glb => View3D::model_bytes(&p, ModelFormat::Glb, network_only),
                ExportId::Stl => View3D::model_bytes(&p, ModelFormat::Stl, network_only),
                _ => View3D::model_bytes(&p, ModelFormat::Dxf, network_only),
            };
            let _ = tx.send(res);
            ctx.request_repaint();
        });
        rx
    }

    /// Conținutul exporturilor rapide; `Err` cu un mesaj scurt.
    fn export_bytes(&self, id: ExportId) -> Result<Vec<u8>, String> {
        let p = self.project.as_ref().ok_or_else(|| self.t.t("exp.unavailable"))?;
        match id {
            ExportId::Json => serde_json::to_vec_pretty(&p.to_export_json(env!("CARGO_PKG_VERSION"), &now_iso())).map_err(|e| e.to_string()),
            ExportId::Dxf2d => {
                hidro_core::export::dxf::export(&p.network_schema, crate::canvas::scale_ratio(p)).map(String::into_bytes).ok_or_else(|| self.t.t("canvas.exportEmptySchema").to_string())
            }
            ExportId::DocMemoriu => {
                use hidro_core::export::{document, docx, MEMORIU_TEMPLATE};
                let res = self.results.as_ref().ok_or_else(|| self.t.t("exp.unavailable"))?;
                let today = chrono::Local::now().format("%d.%m.%Y").to_string();
                let t = &self.t;
                let tr = |k: &str, args: &[(&str, &str)]| t.tf(k, args);
                let data = document::build(p, res, &p.network_sections, &today, &tr);
                docx::render(MEMORIU_TEMPLATE, &data).map(|(bytes, _missing)| bytes)
            }
            _ => self.export_document(id, p),
        }
    }

    /// Exporturile care au nevoie de rezultate: PDF, Excel, EPANET, profil.
    fn export_document(&self, id: ExportId, p: &ProjectData) -> Result<Vec<u8>, String> {
        use hidro_core::export::{epanet, plan, profile, report};
        let r = self.results.as_ref().ok_or_else(|| self.t.t("exp.unavailable"))?;
        let today = chrono::Local::now().format("%d.%m.%Y").to_string();
        let t = &self.t;
        let tr = |k: &str, args: &[(&str, &str)]| t.tf(k, args);
        match id {
            ExportId::PdfReport => {
                let warnings = match &self.net_ui.error {
                    Some(e) => vec![(network_ui::error_text(t, e), true)],
                    None => crate::check_ui::messages(t, &hidro_core::check::check_network(p, r)),
                };
                report::pdf(p, r, &warnings, &today, &tr)
            }
            ExportId::PdfPlan => plan::export(p, &today, &tr).unwrap_or_else(|| Err(t.t("canvas.exportEmptySchema").to_string())),
            ExportId::Xlsx => {
                let prices = crate::estimate::prices(p);
                report::workbook(p, r, &|it| crate::estimate::price_of(&prices, it), &tr)
            }
            ExportId::Inp => match &self.net_ui.error {
                Some(e) => Err(network_ui::error_text(t, e)),
                None if p.network_sections.is_empty() => Err(t.t("canvas.exportEmptySchema").to_string()),
                None => epanet::export(p, r, crate::canvas::scale_ratio(p)).map(String::into_bytes).map_err(|names| t.tf("exp.inpUnsized", &[("names", &names.join(", "))])),
            },
            ExportId::DxfProfile => {
                if let Some(e) = &self.net_ui.error {
                    return Err(network_ui::error_text(t, e));
                }
                let path = crate::estimate::profile_path(p, r, self.net_ui.profile_end.as_deref()).unwrap_or_default();
                let oversized: Vec<&str> = p.network_sections.iter().filter(|s| s.is_oversized()).map(|s| s.name.as_str()).collect();
                if path.is_empty() && !oversized.is_empty() {
                    return Err(t.tf("exp.inpUnsized", &[("names", &oversized.join(", "))]));
                }
                profile::export(p, &path, &tr).map(String::into_bytes).ok_or_else(|| t.t("profile.noElevations").to_string())
            }
            _ => Err(t.t("exp.unavailable").to_string()),
        }
    }

    /// Scrie un export: în folderul ales (multiplu) sau după un dialog „Salvează ca” (singular).
    fn write_export(&mut self, job: &mut ExportJob, id: ExportId, bytes: Result<Vec<u8>, String>) {
        let base = self.project.as_ref().map_or("proiect".to_string(), |p| hidro_core::export::safe_file_name(&p.general.name, "proiect"));
        let name = format!("{base}{}.{}", id.file_suffix(), id.ext());
        let bytes = match bytes {
            Ok(b) => b,
            Err(e) => return job.errs.push(format!("{name}: {e}")),
        };
        let path = match &job.folder {
            Some(f) => f.join(&name),
            None => match rfd::FileDialog::new().add_filter(id.ext().to_uppercase(), &[id.ext()]).set_file_name(&name).save_file() {
                Some(p) => p,
                None => return,
            },
        };
        match std::fs::write(&path, bytes) {
            Ok(()) => job.ok.push(path),
            Err(e) => job.errs.push(format!("{name}: {e}")),
        }
    }

    /// Rulează coada de exporturi, câte un fișier pe cadru; cele lente se așteaptă fără a bloca
    /// interfața.
    fn drive_export(&mut self, ctx: &egui::Context) {
        use std::sync::mpsc::TryRecvError;
        let Some(mut job) = self.export_job.take() else { return };
        if let Some((id, rx)) = &job.work {
            let id = *id;
            match rx.try_recv() {
                Ok(res) => {
                    job.work = None;
                    self.write_export(&mut job, id, res);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    job.work = None;
                    job.errs.push(format!("{}: {}", id.ext(), self.t.t("exp.unavailable")));
                }
            }
        } else if let Some(id) = job.queue.pop_front() {
            if id.is_slow() {
                job.work = Some((id, self.export_in_background(ctx, id)));
            } else {
                let bytes = self.export_bytes(id);
                self.write_export(&mut job, id, bytes);
            }
        } else {
            return self.finish_export_report(&job);
        }
        ctx.request_repaint_after(Duration::from_millis(if job.work.is_some() { 100 } else { 0 }));
        self.export_job = Some(job);
    }

    fn finish_export_report(&mut self, job: &ExportJob) {
        match (&job.folder, job.ok.as_slice()) {
            (None, [path]) => self.toast(format!("{} ✓  {}", path.extension().map_or(String::new(), |e| e.to_string_lossy().to_uppercase()), path.display()), false),
            (Some(dir), ok) if !ok.is_empty() => self.toast(self.t.tf("exp.done", &[("n", &ok.len().to_string()), ("dir", &dir.display().to_string())]), false),
            _ => {}
        }
        if !job.errs.is_empty() {
            let first = job.errs.first().cloned().unwrap_or_default();
            self.toast(format!("{}: {first}", self.t.tf("exp.failed", &[("n", &job.errs.len().to_string())])), true);
        }
    }

    fn toasts_ui(&mut self, ctx: &egui::Context) {
        // Erorile rămân până sunt închise; celelalte mesaje dispar după 8 secunde.
        self.toasts.retain(|t| !t.closed && (t.error || t.since.elapsed() < Duration::from_secs(if t.undo.is_some() { 15 } else { 8 })));
        if self.toasts.is_empty() {
            return;
        }
        let p = theme::palette(ctx);
        let mut undone = None;
        egui::Area::new(egui::Id::unique("toasts")).order(egui::Order::Tooltip).anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -20.0)).show(ctx, |ui| {
            let close_tip = self.t.t("common.close");
            for (i, t) in self.toasts.iter_mut().enumerate() {
                let fg = if t.error { p.danger } else { p.ink };
                egui::Frame::new()
                    .fill(p.panel)
                    .stroke(Stroke::new(1.0, if t.error { p.danger } else { p.border_strong }))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_max_width(400.0);
                        ui.horizontal(|ui| {
                            let text = if t.error { format!("⚠  {}", t.text) } else { t.text.clone() };
                            ui.add(egui::Label::new(RichText::new(text).color(fg)).wrap());
                            if t.undo.is_some() && widgets::secondary_button(ui, self.t.t("data.undo")).clicked() {
                                undone = Some(i);
                            }
                            let r = ui.add(egui::Button::new(RichText::new("✕").color(p.muted)).frame(false));
                            widgets::describe(&r, egui::Role::Button, close_tip);
                            if r.on_hover_text(close_tip).clicked() {
                                t.closed = true;
                            }
                        });
                    });
                ui.add_space(6.0);
            }
        });
        if let Some(action) = undone.and_then(|i| self.toasts.remove(i).undo) {
            self.undo(action);
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}

impl eframe::App for HidroApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx0 = ui.ctx().clone();
        // Ctrl/⌘ +/− schimbă zoom-ul din egui: îl păstrăm în setări.
        let pct = (ctx0.zoom_factor() * 100.0).round() as u16;
        if pct != self.settings.ui_scale_pct && !(pct == 100 && self.settings.ui_scale_pct == 0) {
            self.settings.ui_scale_pct = pct;
        }
        // Fereastra nu se închide peste modificări care nu s-au putut salva (a doua oară, da).
        if ctx0.input(|i| i.viewport().close_requested()) && !self.can_leave() {
            ctx0.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        widgets::set_decimal_comma(self.t.lang == Lang::Ro);
        self.handle_shortcuts(&ctx0);
        let label = (self.t.t("common.showFormulas"), self.t.t("common.hideFormulas"));
        let invalid_msg = self.t.t("a11y.invalidNumber");
        let negative_msg = self.t.t("a11y.negativeNumber");
        let computed_label = self.t.t("common.computed");
        let english = self.t.lang == Lang::En;
        ui.ctx().data_mut(|d| {
            d.insert_temp(egui::Id::NULL.with("formulas_label"), label);
            d.insert_temp(egui::Id::NULL.with("invalid_number_msg"), invalid_msg);
            d.insert_temp(egui::Id::NULL.with("negative_number_msg"), negative_msg);
            d.insert_temp(egui::Id::NULL.with("computed_label"), computed_label);
            d.insert_temp(egui::Id::NULL.with("english_units"), english);
            d.insert_temp(egui::Id::NULL.with("formula_step"), self.project.as_ref().map_or(0, |p| p.current_step));
        });
        if self.project.is_some() {
            self.net_ui.canvas.map.source.clone_from(&self.settings.map_source);
            self.project_view(ui);
        } else {
            self.home(ui);
        }
        if let Some(project) = &mut self.project {
            if let Some(err) = self.terrain.tick(ui.ctx(), project) {
                self.toast(format!("{}: {err}", self.t.t("terrain.fetchFailed")), true);
            }
        }
        if let Some((msg, err)) = self.net_ui.canvas.notice.take() {
            self.toast(msg, err);
        }
        match self.net_ui.canvas.request.take() {
            Some(crate::canvas::Request::ImportLines) => self.pick_lines(),
            Some(crate::canvas::Request::Reorient) => self.reorient(),
            None => {}
        }
        if self.project.is_some() && self.net_ui.canvas.map.source != self.settings.map_source {
            self.settings.map_source = self.net_ui.canvas.map.source.clone();
        }
        if let (Some(extra), Some(p)) = (self.net_ui.fill_flow.take(), &mut self.project) {
            let old = p.network_sections.iter().map(|s| (s.id.clone(), s.q_linear)).collect();
            p.network_sections.iter_mut().for_each(|s| s.q_linear += extra);
            self.toast_undo(self.t.tf("check.flowFilled", &[("extra", &widgets::fmt(extra, 5))]), Undo::Flow(old));
        }
        if let Some(ids) = self.net_ui.export_req.take() {
            self.start_export(ids);
        }
        self.drive_export(ui.ctx());
        self.net_ui.export_busy = self.export_job.is_some();
        let ctx = ui.ctx().clone();
        self.help_window(&ctx);
        self.history_window(&ctx);
        self.backups_window(&ctx);
        self.import_window(&ctx);
        if let Some(p) = &self.project {
            crate::results_ui::preview_window(&ctx, &self.t, p, &mut self.net_ui);
        }
        self.paint_focus_ring(&ctx);
        self.toasts_ui(&ctx);

        // Salvare cu debounce (ca `saveProject()` din store-ul React).
        // Fără bază de date nu există unde salva (avertismentul e afișat în pagină); după o
        // eroare de salvare se reîncearcă rar, nu la fiecare cadru.
        let retry_wait = self.save_error.as_ref().is_some_and(|(_, at)| at.elapsed() < SAVE_RETRY);
        if retry_wait {
            ctx.request_repaint_after(SAVE_RETRY);
        } else if self.db.is_some() && self.project.is_some() && self.is_dirty(&ctx) {
            let since = *self.dirty_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= SAVE_DEBOUNCE {
                self.flush();
            } else {
                ctx.request_repaint_after(SAVE_DEBOUNCE);
            }
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "settings", &self.settings);
    }

    fn on_exit(&mut self) {
        self.flush();
    }
}

/// Randări fără fereastră ale ecranelor principale (verificare vizuală).
/// `cargo test -p hidrocalc snapshots -- --nocapture` → PNG-uri în `target/ui-snapshots/`.
#[cfg(test)]
mod demo;
#[cfg(test)]
mod snapshots;
