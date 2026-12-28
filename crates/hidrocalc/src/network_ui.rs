//! Starea paginilor de rețea (Traseu, Dimensionare, Rezultate, Documente) și pasul Traseu:
//! desenul pe toată fereastra, cu panouri plutitoare deasupra.

use crate::i18n::I18n;
use crate::widgets::{self as w, pal};
use eframe::egui::{self, Align2, RichText, Ui, Vec2};
use hidro_core::model::ProjectData;
use hidro_core::pipeline::{NetworkError, ProjectResults};
use hidro_core::progress::SIZING;
use hidro_core::schema;

/// Ce arată panoul din dreapta tabelului de la Dimensionare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SideTab {
    Section,
    #[default]
    Pipes,
    Constants,
}

/// Taburile paginii de rezultate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResultsTab {
    #[default]
    Summary,
    Charts,
    Cost,
    Variants,
}

/// Panoul deschis din butoanele de deasupra desenului.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutePanel {
    Map,
    View,
}

/// Starea de interfață a paginilor de rețea (nu se salvează în proiect).
#[derive(Default)]
pub struct NetworkUi {
    pub side_tab: SideTab,
    pub results_tab: ResultsTab,
    pub route_panel: Option<RoutePanel>,
    /// Tabelul de dimensionare arată toate mărimile, cu valori care se pot impune.
    pub all_columns: bool,
    /// Capătul traseului din profilul longitudinal (`None` = traseul critic).
    pub profile_end: Option<String>,
    /// Debit distribuit de adăugat la toate tronsoanele; îl aplică aplicația, cu anulare.
    pub fill_flow: Option<f64>,
    /// Tronsonul de calcul ales la Dimensionare.
    pub selected: Option<String>,
    pub error: Option<NetworkError>,
    pub canvas: crate::canvas::CanvasUi,
    pub view3d: crate::view3d::View3D,
    pub show_3d: bool,
    /// Export cerut (unul sau mai multe fișiere); îl execută aplicația.
    pub export_req: Option<Vec<ExportId>>,
    /// Modelele 3D se exportă fără teren.
    pub model_without_terrain: bool,
    /// Un export rulează (butoanele se blochează).
    pub export_busy: bool,
    /// Documentul previzualizat în mare.
    pub preview: Option<crate::results_ui::Thumb>,
    /// Numele variantei de salvat.
    pub variant_name: String,
}

impl NetworkUi {
    /// Problemele și culorile tronsoanelor, pentru desen și previzualizări.
    pub fn refresh_drawing(&mut self, ui: &Ui, t: &I18n, p: &ProjectData, r: &ProjectResults) {
        let on_map = crate::map_ui::anchor(p).is_some();
        self.canvas.problems = crate::check_ui::problem_sections(p, r);
        self.canvas.tints = crate::tint::compute(p, r, t, ui.visuals().dark_mode && !on_map);
    }
}

/// Fișierele care se pot exporta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExportId {
    Json,
    Png2d,
    Dxf2d,
    Png3d,
    Dxf3d,
    Glb,
    Stl,
    DocMemoriu,
    PdfReport,
    PdfPlan,
    Xlsx,
    Inp,
    DxfProfile,
}

impl ExportId {
    /// Imaginile și modelele 3D pot aștepta harta sau terenul: se fac pe alt fir de execuție.
    pub fn is_slow(self) -> bool {
        matches!(self, ExportId::Png2d | ExportId::Png3d | ExportId::Dxf3d | ExportId::Glb | ExportId::Stl)
    }
    pub fn ext(self) -> &'static str {
        match self {
            ExportId::Json => "json",
            ExportId::Png2d | ExportId::Png3d => "png",
            ExportId::Dxf2d | ExportId::Dxf3d | ExportId::DxfProfile => "dxf",
            ExportId::Glb => "glb",
            ExportId::Stl => "stl",
            ExportId::DocMemoriu => "docx",
            ExportId::PdfReport | ExportId::PdfPlan => "pdf",
            ExportId::Xlsx => "xlsx",
            ExportId::Inp => "inp",
        }
    }
    /// Sufixul numelui de fișier (după numele proiectului).
    pub fn file_suffix(self) -> &'static str {
        match self {
            ExportId::Json => "",
            ExportId::Png2d | ExportId::Dxf2d => " - plan 2D",
            ExportId::DocMemoriu => " - Memoriu tehnic",
            ExportId::PdfReport => " - Raport",
            ExportId::PdfPlan => " - Plansa",
            ExportId::Xlsx => " - Deviz si tabele",
            ExportId::Inp => " - EPANET",
            ExportId::DxfProfile => " - Profil longitudinal",
            _ => " - 3D",
        }
    }
}

pub fn error_text(t: &I18n, e: &NetworkError) -> String {
    match e {
        NetworkError::Cycle => t.t("errors.ERR_CYCLE_DETECTED").to_string(),
        NetworkError::InvalidConstants(c) => {
            let names: Vec<&str> = c.iter().map(|k| t.t(&format!("step8.{k}"))).collect();
            format!("{} {}", t.t("native.invalidConstants"), names.join(", "))
        }
    }
}

/// Reface tabelul de calcul din desen, păstrând ce a introdus utilizatorul.
pub fn sections_from_drawing(p: &mut ProjectData) {
    p.network_sections = schema::build_sections_from_schema(&p.network_schema, &p.network_sections, crate::canvas::scale_ratio(p), || uuid::Uuid::new_v4().to_string());
}

/// Marginea dintre panourile plutitoare și fereastră.
const PAD: f32 = 16.0;

/// Pasul Traseu. Întoarce pasul la care s-a cerut să se meargă.
pub fn route(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults, st: &mut NetworkUi) -> Option<u32> {
    let mut go = None;
    let rect = ui.available_rect_before_wrap();
    let ctx = ui.ctx().clone();
    st.refresh_drawing(ui, t, p, r);
    if st.show_3d {
        st.view3d.ui(ui, t, p, rect);
    } else {
        st.canvas.ui(ui, t, p, rect);
    }
    if st.route_panel.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        st.route_panel = None;
    }

    // Instrumentele, în stânga sus.
    let tools = w::floating(&ctx, "route_tools", Align2::LEFT_TOP, rect.min + Vec2::splat(PAD), 6, |ui| {
        if st.show_3d {
            ui.set_height(40.0);
            ui.horizontal_centered(|ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(t.t("view3d.dragHint")).size(14.0).color(pal(ui).muted));
                ui.add_space(4.0);
                if w::secondary_button(ui, t.t("native.fit")).clicked() {
                    st.view3d.reset();
                }
            });
        } else {
            st.canvas.toolbar(ui, t, p);
        }
    });

    // Butoanele de hartă, afișare și import; în ferestre înguste coboară sub instrumente.
    let menus_w = ctx.data(|d| d.get_temp::<f32>(egui::Id::NULL.with("route_menus_w"))).unwrap_or(380.0);
    let below = tools.right() + 12.0 + menus_w + PAD > rect.right();
    let top = if below { tools.bottom() + 10.0 } else { rect.top() + PAD };
    let menus = w::floating(&ctx, "route_menus", Align2::RIGHT_TOP, egui::pos2(rect.right() - PAD, top), 6, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.spacing_mut().interact_size.y = 40.0;
            for (panel, key) in [(RoutePanel::Map, "native.mapButton"), (RoutePanel::View, "route.view")] {
                let on = st.route_panel == Some(panel);
                let b = egui::Button::new(RichText::new(format!("{} ▾", t.t(key))).font(w::medium(14.5)))
                    .selected(on)
                    .stroke(egui::Stroke::new(1.0, if on { pal(ui).accent } else { pal(ui).border_strong }));
                if ui.add_enabled(panel != RoutePanel::Map || !st.show_3d, b).clicked() {
                    st.route_panel = (!on).then_some(panel);
                }
            }
            let import = ui.add(egui::Button::new(RichText::new(format!("{} ▾", t.t("route.import"))).font(w::medium(14.5))).stroke(egui::Stroke::new(1.0, pal(ui).border_strong)));
            egui::Popup::menu(&import).align(egui::RectAlign::BOTTOM_END).width(320.0).show(|ui| {
                egui::Frame::new().inner_margin(6).show(ui, |ui| import_menu(ui, t, p, st));
            });
            if if st.show_3d { w::primary_button(ui, t.t("route.backToPlan")) } else { w::secondary_button(ui, "3D") }.clicked() {
                st.show_3d = !st.show_3d;
                st.route_panel = None;
            }
        });
    });
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("route_menus_w"), menus.width()));

    // Sub ele: panoul deschis sau elementul ales.
    let selected = !st.show_3d && st.canvas.selected.is_some();
    if st.route_panel.is_some() || selected {
        let at = egui::pos2(rect.right() - PAD, menus.bottom() + 10.0);
        w::floating(&ctx, "route_panel", Align2::RIGHT_TOP, at, 18, |ui| {
            let width = 290.0;
            ui.set_width(width);
            // Lasă loc butoanelor de mărire din colț.
            let room = (rect.bottom() - at.y - 36.0 - 84.0).max(140.0);
            egui::ScrollArea::vertical().id_salt(("route_panel", st.route_panel.map(|x| x as u8))).max_height(room).min_scrolled_height(room).show(ui, |ui| {
                ui.set_width(width - 10.0);
                match st.route_panel {
                    Some(RoutePanel::Map) => {
                        ui.label(RichText::new(t.t("native.mapButton")).font(w::medium(19.0)));
                        st.canvas.map.panel(ui, t, p);
                    }
                    Some(RoutePanel::View) => {
                        ui.label(RichText::new(t.t("route.view")).font(w::medium(19.0)));
                        if st.show_3d {
                            st.view3d.options(ui, t, p);
                        } else {
                            st.canvas.view_section(ui, t, p);
                        }
                    }
                    None => {
                        if let Some(id) = st.canvas.properties(ui, t, p) {
                            st.selected = Some(id);
                            go = Some(SIZING);
                        }
                    }
                }
            });
        });
    }

    if !st.show_3d {
        let corner = rect.right_bottom() - Vec2::new(PAD, 26.0);
        w::floating(&ctx, "route_zoom", Align2::RIGHT_BOTTOM, corner, 6, |ui| {
            ui.horizontal(|ui| {
                if !p.network_sections.is_empty() {
                    let error = st.error.as_ref().map(|e| error_text(t, e));
                    if crate::check_ui::summary(ui, t, p, r, error) {
                        go = Some(SIZING);
                    }
                }
                st.canvas.zoom_buttons(ui, t);
            });
        });
        if st.canvas.in_subsystem() {
            w::floating(&ctx, "route_sub", Align2::CENTER_BOTTOM, rect.center_bottom() - Vec2::new(0.0, 30.0), 10, |ui| st.canvas.breadcrumb(ui, t, p));
        } else if p.network_schema.is_empty() && st.route_panel.is_none() && st.canvas.tool == crate::canvas::Tool::Select {
            empty_hint(&ctx, rect, t, p, st);
        }
    }
    go
}

/// Îndrumarea de pe un desen gol.
fn empty_hint(ctx: &egui::Context, rect: egui::Rect, t: &I18n, p: &ProjectData, st: &mut NetworkUi) {
    w::floating(ctx, "route_empty", Align2::CENTER_CENTER, rect.center(), 24, |ui| {
        ui.set_width(400.0);
        ui.vertical_centered(|ui| {
            let pl = pal(ui);
            ui.label(RichText::new(t.t("route.emptyTitle")).font(w::medium(19.0)));
            ui.add(egui::Label::new(RichText::new(t.t("route.emptyHint")).size(14.5).color(pl.muted)).wrap());
            ui.add_space(8.0);
        });
        ui.vertical_centered_justified(|ui| {
            if w::primary_button(ui, t.t("route.startDrawing")).clicked() {
                st.canvas.tool = crate::canvas::Tool::Tronson;
            }
            if crate::map_ui::anchor(p).is_none() && w::secondary_button(ui, t.t("route.addMap")).clicked() {
                st.route_panel = Some(RoutePanel::Map);
            }
            if w::secondary_button(ui, t.t("route.importLines")).clicked() {
                st.canvas.request = Some(crate::canvas::Request::ImportLines);
            }
        });
    });
}

fn import_menu(ui: &mut Ui, t: &I18n, p: &mut ProjectData, st: &mut NetworkUi) {
    use crate::canvas::Request;
    let pl = pal(ui);
    ui.set_width(308.0);
    ui.spacing_mut().button_padding = Vec2::new(10.0, 8.0);
    let item = |ui: &mut Ui, title: &str, hint: &str, enabled: bool| {
        let mut job = egui::text::LayoutJob::default();
        job.append(t.t(title), 0.0, egui::text::TextFormat::simple(w::medium(14.5), if enabled { pl.ink } else { pl.muted }));
        job.append(&format!("\n{}", t.t(hint)), 0.0, egui::text::TextFormat::simple(egui::FontId::proportional(13.0), pl.muted));
        let b = egui::Button::new(job).wrap().fill(egui::Color32::TRANSPARENT).stroke(egui::Stroke::NONE).min_size(Vec2::new(ui.available_width(), 0.0));
        let clicked = ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| ui.add_enabled(enabled, b)).inner.clicked();
        if clicked {
            ui.close();
        }
        clicked
    };
    if item(ui, "route.importLines", "route.importLinesHint", true) {
        st.canvas.request = Some(Request::ImportLines);
    }
    if item(ui, "import.reorient", "import.reorientTip", !p.network_schema.is_empty()) {
        st.canvas.request = Some(Request::Reorient);
    }
    let anchored = crate::map_ui::anchor(p).is_some();
    if item(ui, "topo.title", if anchored { "topo.formats" } else { "route.topoNeedsMap" }, anchored) {
        st.canvas.map.import_topo(t, p);
        st.route_panel = Some(RoutePanel::Map);
    }
}
