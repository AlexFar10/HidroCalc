//! Pasul 8 (tronsoane, constante, diametre PEHD, inspector) și pasul 9 (rezultate).

use crate::charts;
use crate::i18n::I18n;
use crate::widgets::{self as w, fmt, pal};
use eframe::egui::{self, RichText, Stroke, Ui};
use hidro_core::calculations::network::{velocity_out_of_range, NetworkSection, PEHD_DIAMETERS, VELOCITY_MAX, VELOCITY_MIN};
use hidro_core::model::ProjectData;
use hidro_core::pipeline::{NetworkError, ProjectResults};
use hidro_core::schema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Sections,
    Constants,
    Diameters,
}

/// Taburile paginii de rezultate (pasul 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResultsTab {
    #[default]
    Summary,
    Network,
    Cost,
    Export,
}

/// Starea de interfață a pasului 8 (nu se salvează în proiect).
#[derive(Default)]
pub struct NetworkUi {
    pub tab: Tab,
    pub results_tab: ResultsTab,
    /// Capătul traseului din profilul longitudinal (`None` = traseul critic).
    pub profile_end: Option<String>,
    /// Cerere de a derula pagina la cardul de verificare.
    pub scroll_to_check: bool,
    /// Debit distribuit de adăugat la toate tronsoanele; îl aplică aplicația, cu anulare.
    pub fill_flow: Option<f64>,
    pub selected: Option<String>,
    pub error: Option<NetworkError>,
    pub notice: Option<(String, std::time::Instant)>,
    pub canvas: crate::canvas::CanvasUi,
    pub view3d: crate::view3d::View3D,
    pub show_3d: bool,
    /// Ecran complet: zona de desen ocupă toată fereastra (fără bara laterală și pași).
    pub expanded: bool,
    /// Exporturile bifate în panoul de export (pasul 9).
    pub export_sel: std::collections::BTreeSet<ExportId>,
    /// Export cerut din panou (unul sau mai multe); îl execută aplicația.
    pub export_req: Option<Vec<ExportId>>,
    /// Modelele 3D se exportă fără teren.
    pub model_without_terrain: bool,
    /// Un export rulează (butoanele se blochează).
    pub export_busy: bool,
    /// Numele variantei de salvat (pasul 9).
    pub variant_name: String,
}

/// Tipurile de export din panoul de la pasul 9.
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

const AREA_ID: &str = "hidrocalc-area-height";
pub const AREA_MIN: f32 = 300.0;
const AREA_DEFAULT: f32 = 520.0;

/// Înălțimea zonei de desen (2D și 3D): reglată de utilizator și păstrată între sesiuni;
/// în ecran complet, tot spațiul vertical disponibil.
pub fn area_height(ui: &Ui, expanded: bool) -> f32 {
    if expanded {
        return (ui.ctx().content_rect().height() - 250.0).max(AREA_MIN);
    }
    ui.ctx().data_mut(|d| d.get_persisted::<f32>(egui::Id::unique(AREA_ID))).unwrap_or(AREA_DEFAULT)
}

/// Mânerul de sub zona de desen: tras în sus/jos o micșorează/mărește.
fn resize_grip(ui: &mut Ui, t: &I18n) {
    let pl = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 12.0), egui::Sense::drag());
    let resp = resp.on_hover_cursor(egui::CursorIcon::ResizeVertical).on_hover_text(t.t("native.resizeArea"));
    let c = if resp.hovered() || resp.dragged() { pl.accent } else { pl.border_strong };
    let mid = rect.center();
    for dy in [-2.0, 2.0] {
        ui.painter().line_segment([mid + egui::vec2(-24.0, dy), mid + egui::vec2(24.0, dy)], Stroke::new(1.5, c));
    }
    if resp.dragged() {
        let id = egui::Id::unique(AREA_ID);
        let cur = ui.ctx().data_mut(|d| d.get_persisted::<f32>(id)).unwrap_or(AREA_DEFAULT);
        let h = (cur + resp.drag_delta().y).clamp(AREA_MIN, 3000.0);
        ui.ctx().data_mut(|d| d.insert_persisted(id, h));
    }
    if resp.double_clicked() {
        ui.ctx().data_mut(|d| d.insert_persisted(egui::Id::unique(AREA_ID), AREA_DEFAULT));
    }
}

pub fn error_text(t: &I18n, e: &NetworkError) -> String {
    match e {
        NetworkError::Cycle => t.t("errors.ERR_CYCLE_DETECTED").to_string(),
        NetworkError::InvalidConstants(c) => format!("{} {}", t.t("native.invalidConstants"), c.join(", ")),
    }
}

fn regime(t: &I18n, r: &str) -> String {
    if r.is_empty() {
        "-".into()
    } else {
        let k = format!("network.regime.{r}");
        let s = t.t(&k);
        if s == k {
            r.into()
        } else {
            s.to_string()
        }
    }
}

/// Celulă cu override manual: gol = valoarea calculată (afișată ca indiciu).
fn override_cell(ui: &mut Ui, id: egui::Id, ov: &mut Option<f64>, computed: f64, dec: usize) {
    let p = pal(ui);
    let edit_id = id.with("e");
    let focused = ui.memory(|m| m.has_focus(edit_id));
    let mut buf = if focused { ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default() } else { ov.map(w::display_num).unwrap_or_default() };
    let color = if ov.is_some() { p.accent } else { p.muted };
    let resp = ui.add_sized(
        [74.0, 30.0],
        egui::TextEdit::singleline(&mut buf)
            .id(edit_id)
            .align(egui::Align2::LEFT_CENTER)
            .font(egui::TextStyle::Monospace)
            .text_color(color)
            .hint_text(fmt(computed, dec))
            .margin(egui::Margin::symmetric(7, 4)),
    );
    if resp.changed() {
        if buf.trim().is_empty() {
            *ov = None;
        } else if let Some(v) = w::parse_decimal(&buf).filter(|v| *v >= 0.0) {
            *ov = Some(v);
        }
    }
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, buf));
    }
}

/// Câmp numeric opțional: gol = fără valoare.
fn opt_num(ui: &mut Ui, id: egui::Id, v: &mut Option<f64>) -> bool {
    let edit_id = id.with("e");
    let focused = ui.memory(|m| m.has_focus(edit_id));
    let mut buf = if focused { ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default() } else { v.map(w::display_num).unwrap_or_default() };
    let resp = ui.add(egui::TextEdit::singleline(&mut buf).id(edit_id).desired_width(ui.available_width() - 20.0).font(egui::TextStyle::Monospace).hint_text("—"));
    let mut changed = false;
    if resp.changed() {
        let nv = if buf.trim().is_empty() { None } else { w::parse_decimal(&buf).map(|x| (x * 100.0).round() / 100.0) };
        if buf.trim().is_empty() || nv.is_some() {
            changed = nv != *v;
            *v = nv;
        }
    }
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, buf));
    }
    changed
}

fn header(ui: &mut Ui, text: &str, tip: Option<&str>) {
    let p = pal(ui);
    let r = ui.label(RichText::new(text).size(12.0).strong().color(p.muted));
    if let Some(tip) = tip {
        r.on_hover_text(tip);
    }
}

/// Tabelul de rezultate hidraulice. Editabil la pasul 8, doar citire la pasul 9.
fn results_table(ui: &mut Ui, t: &I18n, p: &mut ProjectData, st: Option<&mut NetworkUi>) {
    let pl = pal(ui);
    let editable = st.is_some();
    let mut selected = st.as_ref().and_then(|s| s.selected.clone());
    let mut remove = None;
    let mut swap: Option<(usize, usize)> = None;
    let mut length_changes: Vec<(Option<String>, String, f64)> = Vec::new();
    let mut renames: Vec<(String, String)> = Vec::new();
    let cols = [
        ("colNrCrt", false),
        ("colSection", false),
        ("colQi", true),
        ("colQf", true),
        ("colQie", true),
        ("colQc", true),
        ("colL", true),
        ("colDp", true),
        ("colDiStas", true),
        ("colDeStas", true),
        ("colVef", true),
        ("colRe", true),
        ("colDOverK", true),
        ("colLambda", true),
        ("colRegim", true),
    ];
    let n = p.network_sections.len();
    let groups: Vec<String> = p.network_sections.iter().map(|s| s.group.clone().unwrap_or_default()).collect();
    let starts_group = |i: usize| if i == 0 { !groups[0].is_empty() } else { groups[i] != groups[i - 1] };
    // Aceeași înălțime în ambele grile, altfel rândurile fixe nu se mai aliniază cu restul.
    let row_h = ui.spacing().interact_size.y;
    let title = |ui: &mut Ui, (k, tip): (&str, bool)| {
        let tip = tip.then(|| t.t(&format!("step8.{k}Tip"))).filter(|s| !s.starts_with("step8."));
        header(ui, t.t(&format!("step8.{k}")), tip);
    };
    // Numărul și numele tronsonului stau pe loc; restul coloanelor se derulează.
    ui.horizontal_top(|ui| {
        egui::Grid::new(("net_grid_fixed", editable)).striped(true).spacing([8.0, 4.0]).min_row_height(row_h).show(ui, |ui| {
            if editable {
                ui.label("");
            }
            cols[..2].iter().for_each(|c| title(ui, *c));
            ui.end_row();
            for i in 0..n {
                if starts_group(i) {
                    if editable {
                        ui.label("");
                    }
                    ui.label("");
                    let g = if groups[i].is_empty() { t.t("step8.mainSchema") } else { groups[i].as_str() };
                    ui.label(RichText::new(g.to_uppercase()).size(12.0).strong().color(pl.muted));
                    ui.end_row();
                }
                let s = &mut p.network_sections[i];
                let is_sel = selected.as_deref() == Some(s.id.as_str());
                if editable {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let up = i > 0 && groups[i - 1] == groups[i];
                        let down = i + 1 < n && groups[i + 1] == groups[i];
                        if ui.add_enabled(up, egui::Button::new("▲").small().frame(false)).clicked() {
                            swap = Some((i, i - 1));
                        }
                        if ui.add_enabled(down, egui::Button::new("▼").small().frame(false)).clicked() {
                            swap = Some((i, i + 1));
                        }
                    });
                }
                let nr = ui.selectable_label(is_sel, RichText::new(format!("{}", i + 1)).monospace());
                if nr.clicked() {
                    selected = if is_sel { None } else { Some(s.id.clone()) };
                }
                if editable {
                    let r = ui.add_sized([84.0, 30.0], egui::TextEdit::singleline(&mut s.name).align(egui::Align2::LEFT_CENTER));
                    if r.changed() {
                        // Redenumirea din tabel se vede și pe desen (legătura e prin id).
                        if let Some(sid) = &s.schema_id {
                            renames.push((sid.clone(), s.name.clone()));
                        }
                    }
                    if r.gained_focus() {
                        selected = Some(s.id.clone());
                    }
                } else {
                    ui.label(RichText::new(&s.name).strong());
                }
                ui.end_row();
            }
        });
        egui::ScrollArea::horizontal().id_salt(("net_table", editable)).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded).auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new(("net_grid", editable)).striped(true).spacing([8.0, 4.0]).min_row_height(row_h).show(ui, |ui| {
                cols[2..].iter().for_each(|c| title(ui, *c));
                ui.end_row();
                for (i, s) in p.network_sections.iter_mut().enumerate() {
                    if starts_group(i) {
                        ui.label("");
                        ui.end_row();
                    }
                    let id = egui::Id::unique(("sec", &s.id));
                    if editable {
                        override_cell(ui, id.with("qi"), &mut s.q_i_override, s.q_i, 3);
                        override_cell(ui, id.with("qf"), &mut s.q_f_override, s.q_f, 3);
                        override_cell(ui, id.with("qie"), &mut s.q_ie_override, s.q_ie, 3);
                        override_cell(ui, id.with("qc"), &mut s.q_c_override, s.q_c, 3);
                        let before = s.length;
                        ui.allocate_ui_with_layout(egui::vec2(74.0, ui.spacing().interact_size.y), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            w::num_input(ui, id.with("l"), &mut s.length);
                        });
                        if s.length != before {
                            length_changes.push((s.schema_id.clone(), s.name.clone(), s.length));
                        }
                        override_cell(ui, id.with("dp"), &mut s.d_calc_override, s.d_calc, 2);
                        override_cell(ui, id.with("di"), &mut s.d_std_int_override, s.d_std_int, 1);
                    } else {
                        for (v, d) in [(s.q_i, 3), (s.q_f, 3)] {
                            ui.label(RichText::new(fmt(v, d)).monospace().color(pl.muted));
                        }
                        ui.label(RichText::new(if s.q_ie > 0.0 { fmt(s.q_ie, 3) } else { "-".into() }).monospace().color(pl.muted));
                        ui.label(RichText::new(fmt(s.q_c, 3)).monospace().color(pl.ink));
                        for (v, d) in [(s.length, 1), (s.d_calc, 2), (s.d_std_int, 1)] {
                            ui.label(RichText::new(fmt(v, d)).monospace().color(pl.muted));
                        }
                    }
                    let v_warn = velocity_out_of_range(s.v_real);
                    ui.label(RichText::new(fmt(s.d_std_ext, 1)).monospace().color(pl.muted));
                    ui.label(RichText::new(fmt(s.v_real, 3)).monospace().color(if v_warn { pl.warning } else { pl.muted }));
                    ui.label(RichText::new(fmt(s.re, 0)).monospace().color(pl.muted));
                    ui.label(RichText::new(if s.d_over_k > 0.0 { fmt(s.d_over_k, 0) } else { "-".into() }).monospace().color(pl.muted));
                    ui.label(RichText::new(fmt(s.lambda, 4)).monospace().color(pl.muted));
                    ui.label(RichText::new(regime(t, &s.regime)).color(if s.is_oversized() { pl.danger } else { pl.muted }));
                    if editable && w::confirm_delete(ui, id.with("del"), t.t("common.delete"), t.t("home.deleteConfirm")) {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
        });
    });
    for (schema_id, name, len) in length_changes {
        schema::set_tronson_override_length(&mut p.network_schema, schema_id.as_deref(), &name, (len > 0.0).then_some(len));
    }
    for (schema_id, name) in renames {
        if let Some(el) = schema::find_element_mut(&mut p.network_schema, &schema_id) {
            el.label = Some(name);
        }
    }
    if let Some((a, b)) = swap {
        p.network_sections.swap(a, b);
    }
    if let Some(i) = remove {
        let id = p.network_sections.remove(i).id;
        for s in &mut p.network_sections {
            if s.parent_section_id.as_deref() == Some(id.as_str()) {
                s.parent_section_id = None;
            }
        }
        if selected.as_deref() == Some(id.as_str()) {
            selected = None;
        }
    }
    if let Some(st) = st {
        st.selected = selected;
    }
}

fn inspector(ui: &mut Ui, t: &I18n, p: &mut ProjectData, st: &mut NetworkUi) {
    let pl = pal(ui);
    let Some(sel) = st.selected.clone() else { return };
    let Some(idx) = p.network_sections.iter().position(|s| s.id == sel) else {
        st.selected = None;
        return;
    };
    let others: Vec<(String, String)> =
        std::iter::once((String::new(), t.t("step8.sourceReservoir").to_string())).chain(p.network_sections.iter().filter(|s| s.id != sel).map(|s| (s.id.clone(), s.name.clone()))).collect();
    let s = &mut p.network_sections[idx];
    w::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(t.t("step8.selected")).size(12.0).strong().color(pl.muted));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new("✕").frame(false)).on_hover_text(t.t("common.close")).clicked() {
                    st.selected = None;
                }
            });
        });
        ui.label(RichText::new(&s.name).size(15.0).strong());
        ui.add_space(4.0);
        let kpi = |ui: &mut Ui, label: &str, val: String, warn: bool| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).size(12.0).color(pl.muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(val).monospace().size(12.0).color(if warn { pl.warning } else { pl.ink2 }));
                });
            });
        };
        let v_warn = velocity_out_of_range(s.v_real);
        kpi(ui, "Qc", format!("{} l/s", fmt(s.q_c, 4)), false);
        if s.is_oversized() {
            w::alert(ui, &t.tf("check.oversized", &[("names", &s.name)]), true);
        }
        kpi(ui, "D ext", format!("{} mm", fmt(s.d_std_ext, 0)), false);
        kpi(ui, "v", format!("{} m/s", fmt(s.v_real, 3)), v_warn);
        kpi(ui, "Re", fmt(s.re, 0), false);
        kpi(ui, "h_tot", format!("{} m", fmt(s.h_tot, 4)), false);
        if v_warn {
            let low = s.v_real < VELOCITY_MIN;
            let limit = if low { VELOCITY_MIN } else { VELOCITY_MAX };
            let msg = t.tf(if low { "native.velocityLow" } else { "native.velocityHigh" }, &[("v", &fmt(s.v_real, 3)), ("limit", &w::display_num(limit))]);
            w::alert(ui, &msg, false);
        }
        ui.separator();
        let id = egui::Id::unique(("insp", &sel));
        let mut parent = s.parent_section_id.clone().unwrap_or_default();
        if w::combo(ui, t.t("native.parent"), &mut parent, &others) {
            s.parent_section_id = (!parent.is_empty()).then_some(parent);
        }
        w::num_field(ui, t.t("native.qExtern"), &mut s.q_extern, Some("l/s"), None);
        w::num_field(ui, t.t("native.qLinear"), &mut s.q_linear, Some("l/s·m"), None);
        w::num_field(ui, t.t("native.zeta"), &mut s.zeta, None, None);
        ui.checkbox(&mut s.has_hydrant, t.t("native.hasHydrant"));
        ui.separator();
        for (label, val, src) in [(t.t("terrain.cotaUp"), &mut s.cota_up, &mut s.cota_up_source), (t.t("terrain.cotaDown"), &mut s.cota_down, &mut s.cota_down_source)] {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).size(12.0).color(pl.ink2).strong());
                let badge = match (src.as_deref(), val.is_some()) {
                    (Some("dem"), true) => Some((t.t("terrain.demBadge"), pl.muted)),
                    (Some("topo"), true) => Some((t.t("terrain.topoBadge"), pl.muted)),
                    (_, true) => Some((t.t("terrain.manualBadge"), pl.muted)),
                    _ => None,
                };
                if let Some((b, c)) = badge {
                    ui.label(RichText::new(b).size(12.0).color(c));
                }
            });
            ui.horizontal(|ui| {
                if opt_num(ui, id.with(label), val) {
                    *src = val.map(|_| "manual".to_string());
                }
                ui.label(RichText::new("m").size(12.0).color(pl.muted));
            });
        }
    });
}

/// Bara de deasupra desenului (2D / 3D, ecran complet): rămâne vizibilă la derularea paginii.
pub fn step8_bar(ui: &mut Ui, t: &I18n, p: &ProjectData, r: &ProjectResults, st: &mut NetworkUi) {
    ui.horizontal(|ui| {
        let labels = [t.t("view3d.mode2D"), t.t("view3d.mode3D")];
        if let Some(i) = w::segmented(ui, &labels, st.show_3d as usize) {
            st.show_3d = i == 1;
        }
        if !p.network_sections.is_empty() {
            let error = st.error.as_ref().map(|e| error_text(t, e));
            if crate::check_ui::summary(ui, t, p, r, error) {
                st.tab = Tab::Sections;
                st.expanded = false;
                st.scroll_to_check = true;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let key = if st.expanded { "native.exitFullscreen" } else { "native.fullscreen" };
            if ui.add(egui::Button::new(format!("⛶ {}", t.t(key))).selected(st.expanded)).on_hover_text(t.t("native.fullscreenTip")).clicked() {
                st.expanded = !st.expanded;
            }
        });
    });
    if st.expanded && ui.input(|i| i.key_pressed(egui::Key::Escape)) && st.canvas.selected.is_none() {
        st.expanded = false;
    }
    ui.add_space(4.0);
}

pub fn step8(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults, st: &mut NetworkUi) {
    let pl = pal(ui);
    // Fără titlu: pasul e marcat în bara de sus, iar locul rămâne desenului.
    let area_h = area_height(ui, st.expanded);
    st.canvas.problems = crate::check_ui::problem_sections(p, r);
    st.canvas.tints = crate::tint::compute(p, r, t, ui.visuals().dark_mode);
    w::card(ui, |ui| {
        if st.show_3d {
            st.view3d.ui(ui, t, p, area_h);
            if !st.expanded {
                resize_grip(ui, t);
            }
        } else {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(68.0);
                    st.canvas.toolbar(ui, t, p);
                });
                ui.vertical(|ui| st.canvas.ui(ui, t, p, area_h));
            });
            if !st.expanded {
                resize_grip(ui, t);
            }
            ui.label(RichText::new(t.t("native.canvasHint")).size(12.0).color(pl.muted));
        }
    });
    let n_schema = schema::count_tronsoane(&p.network_schema);
    ui.add_space(10.0);

    let tabs = [Tab::Sections, Tab::Constants, Tab::Diameters];
    let current = tabs.iter().position(|x| *x == st.tab).unwrap_or(0);
    if let Some(i) = w::tabs(ui, &[t.t("step8.tabSections"), t.t("step8.tabConstants"), t.t("step8.tabDiameters")], current) {
        st.tab = tabs[i];
    }
    ui.add_space(6.0);

    match st.tab {
        Tab::Constants => {
            let c = &mut p.network_constants;
            w::card(ui, |ui| {
                w::section_title(ui, t.t("step8.tabConstants"));
                w::cols(ui, 3, 230.0, |col| {
                    w::num_field(
                        &mut col[0],
                        t.t("step8.roughness"),
                        &mut c.roughness,
                        Some("m"),
                        Some(t.tip("Rugozitatea absolută a peretelui conductei (k), folosită în Darcy-Weisbach. Pentru PEHD: ~0,0001 m.")),
                    );
                    w::num_field(
                        &mut col[1],
                        t.t("step8.viscosity"),
                        &mut c.viscosity,
                        Some("m²/s"),
                        Some(t.tip("Vâscozitatea cinematică a apei, folosită la numărul Reynolds. La 10°C: 1,31×10⁻⁶ m²/s.")),
                    );
                    w::num_field(
                        &mut col[2],
                        t.t("step8.economicVelocity"),
                        &mut c.economic_velocity,
                        Some("m/s"),
                        Some(t.tip("Viteza economică folosită pentru predimensionarea diametrului D_calc. Sursă: NP 133 (uzual 0,7–1,5 m/s).")),
                    );
                });
            });
        }
        Tab::Diameters => {
            w::card(ui, |ui| {
                w::section_title(ui, t.t("step8.pehdTitle"));
                egui::Grid::new("pehd").striped(true).spacing([40.0, 4.0]).show(ui, |ui| {
                    for h in ["D_ext [mm]".to_string(), format!("{} [mm]", t.t("native.wallThickness")), "D_int [mm]".to_string()] {
                        header(ui, &h, None);
                    }
                    ui.end_row();
                    for d in PEHD_DIAMETERS {
                        ui.label(RichText::new(fmt(d.d_ext, 0)).monospace());
                        ui.label(RichText::new(fmt(d.thickness(), 1)).monospace().color(pl.muted));
                        ui.label(RichText::new(fmt(d.d_int, 1)).monospace().color(pl.ink));
                        ui.end_row();
                    }
                });
            });
        }
        Tab::Sections => {
            if let Some(e) = &st.error {
                w::alert(ui, &error_text(t, e), true);
                ui.add_space(6.0);
            }
            if schema::table_is_stale(&p.network_schema, &p.network_sections, crate::canvas::scale_ratio(p)) {
                w::alert(ui, t.t("check.tableStale"), false);
                ui.add_space(6.0);
            }
            // Panoul tronsonului ales stă lângă tabel sau, în ferestre mici, sub el.
            let has_sel = st.selected.is_some();
            let beside = has_sel && ui.available_width() >= 860.0;
            ui.horizontal_top(|ui| {
                let table_w = if beside { ui.available_width() - 278.0 - 2.0 * ui.spacing().item_spacing.x } else { ui.available_width() };
                ui.vertical(|ui| {
                    ui.set_width(table_w);
                    w::card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(t.t("step8.hydraulicResults")).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if w::primary_button(ui, t.t("step8.addSection")).clicked() {
                                    let name = format!("Tr{}", p.network_sections.len() + 1);
                                    let s = NetworkSection::new(uuid::Uuid::new_v4().to_string(), name);
                                    st.selected = Some(s.id.clone());
                                    p.network_sections.push(s);
                                }
                                if w::secondary_button(ui, t.t("step8.importFromCanvas")).on_hover_text(t.t("step8.importFromCanvasTip")).clicked() {
                                    if n_schema == 0 {
                                        st.notice = Some((t.t("step8.noCanvasSections").to_string(), std::time::Instant::now()));
                                    } else {
                                        p.network_sections =
                                            schema::build_sections_from_schema(&p.network_schema, &p.network_sections, crate::canvas::scale_ratio(p), || uuid::Uuid::new_v4().to_string());
                                    }
                                }
                            });
                        });
                        if let Some((msg, at)) = &st.notice {
                            if at.elapsed().as_secs() < 4 {
                                ui.label(RichText::new(msg).size(12.0).color(pl.danger));
                                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                            } else {
                                st.notice = None;
                            }
                        }
                        ui.label(RichText::new(t.t("native.canvasPending")).size(12.0).color(pl.muted));
                        if p.network_sections.is_empty() {
                            ui.add_space(16.0);
                            ui.vertical_centered(|ui| ui.label(RichText::new(t.t("step8.noSections")).color(pl.muted)));
                            ui.add_space(16.0);
                        } else {
                            ui.label(RichText::new(t.t("step8.overrideHint")).size(12.0).color(pl.muted));
                            ui.add_space(4.0);
                            results_table(ui, t, p, Some(st));
                        }
                    });
                });
                if beside {
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.set_width(268.0);
                        inspector(ui, t, p, st);
                    });
                }
            });
            if has_sel && !beside {
                ui.add_space(10.0);
                inspector(ui, t, p, st);
            }
            if st.error.is_none() {
                ui.add_space(10.0);
                let card = ui.scope(|ui| crate::check_ui::card(ui, t, p, r));
                st.fill_flow = card.inner.or(st.fill_flow);
                let card = card.response;
                if std::mem::take(&mut st.scroll_to_check) {
                    card.scroll_to_me(Some(egui::Align::TOP));
                }
            }
        }
    }
}

pub fn step9(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults, net: &mut NetworkUi) -> Option<u32> {
    let mut go = None;
    w::centered(ui, 960.0, |ui| {
        w::step_header(ui, t.t("step9.title"), t.t("step9.subtitle"));
        let tabs = [ResultsTab::Summary, ResultsTab::Network, ResultsTab::Cost, ResultsTab::Export];
        let current = tabs.iter().position(|x| *x == net.results_tab).unwrap_or(0);
        if let Some(i) = w::tabs(ui, &[t.t("step9.tabSummary"), t.t("step9.tabNetwork"), t.t("step9.tabCost"), t.t("step9.tabExport")], current) {
            net.results_tab = tabs[i];
        }
        ui.add_space(8.0);
        if matches!(net.results_tab, ResultsTab::Summary | ResultsTab::Export) {
            let error = net.error.as_ref().map(|e| error_text(t, e));
            let issues = crate::check_ui::open_issues(t, p, r, error);
            if let Some(step) = crate::check_ui::issues_card(ui, t, &issues) {
                go = Some(step);
            }
        }
        if net.results_tab == ResultsTab::Summary {
            summary_metrics(ui, t, p, r, net.error.is_none());
            ui.add_space(12.0);
        }
        if net.results_tab == ResultsTab::Export {
            export_panel(ui, t, p, net);
        } else if p.network_sections.is_empty() {
            if w::guide_banner(ui, t.t("native.noSections"), t.t("native.noSectionsHint"), t.t("native.goToStep8")) {
                go = Some(8);
            }
        } else {
            match net.results_tab {
                ResultsTab::Network => network_results(ui, t, p, r, net),
                ResultsTab::Cost => {
                    crate::estimate::cost_card(ui, t, p, r);
                    ui.add_space(10.0);
                    if crate::estimate::variants_card(ui, t, p, r, &mut net.variant_name) {
                        // Alt desen: istoricul „Anulează” și selecția nu mai sunt valabile.
                        net.canvas = Default::default();
                        net.selected = None;
                    }
                }
                _ => match &net.error {
                    Some(e) => w::alert(ui, &error_text(t, e), true),
                    None => net.fill_flow = crate::check_ui::card(ui, t, p, r),
                },
            }
        }
    });
    go
}

/// Indicatorii principali ai proiectului; „-” pentru ce nu se poate calcula încă.
fn summary_metrics(ui: &mut Ui, t: &I18n, p: &ProjectData, r: &ProjectResults, network_ok: bool) {
    let check = (network_ok && !p.network_sections.is_empty()).then(|| hidro_core::check::check_network(p, r));
    let shown = hidro_core::progress::display_results(p, r);
    let n = p.network_sections.len();
    let rows = [
        [
            ("step9.qZiMax", Some(shown.water_demand.q_s_zi_max), "m³/zi", 1),
            ("step9.maxHourlyFlow", Some(shown.water_demand.q_s_or_max_ls), "l/s", 2),
            ("step9.designFlow", Some(shown.design_flows.q_dim_network / 3.6), "l/s", 2),
            ("step9.reservoirVolume", Some(shown.reservoir.v_total), "m³", 1),
        ],
        [
            ("step9.sectionsCount", (n > 0).then_some(n as f64), "", 0),
            ("step9.totalNetworkLength", (n > 0).then(|| p.total_network_length()), "m", 1),
            ("step9.totalNetworkLoss", check.as_ref().and_then(|c| c.critical.as_ref()).map(|c| c.head_loss), "m", 2),
            ("step9.minPressure", check.as_ref().and_then(|c| c.min_pressure()), "mH₂O", 2),
        ],
    ];
    w::card(ui, |ui| {
        for (i, row) in rows.into_iter().enumerate() {
            if i > 0 {
                ui.add_space(14.0);
            }
            w::cols(ui, 4, 170.0, |c| {
                for (k, (key, value, unit, dec)) in row.into_iter().enumerate() {
                    let value = value.filter(|v| v.is_finite());
                    let both;
                    let unit = match value {
                        Some(v) if key == "step9.designFlow" => {
                            both = format!("{unit}  ·  {} m³/h", fmt(v * 3.6, 2));
                            both.as_str()
                        }
                        _ => unit,
                    };
                    w::metric_centered(&mut c[k], t.t(key), value, unit, dec);
                }
            });
        }
    });
}

/// Graficele, tabelul hidraulic și profilul longitudinal.
fn network_results(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults, net: &mut NetworkUi) {
    let pl = pal(ui);
    let secs = &p.network_sections;
    let labels: Vec<String> = secs.iter().map(|s| s.name.clone()).collect();
    w::cols(ui, 2, 320.0, |c| {
        w::card(&mut c[0], |ui| {
            ui.label(RichText::new(t.t("step9.chartFlows")).strong());
            charts::bars(ui, &labels, &[(secs.iter().map(|s| s.q_c).collect(), charts::CYAN, "Qc".into())], "l/s", 230.0);
        });
        w::card(&mut c[1], |ui| {
            ui.label(RichText::new(t.t("step9.chartHeadloss")).strong());
            let series = [
                (secs.iter().map(|s| s.h_lin).collect(), charts::CYAN, t.t("charts.linearLosses").to_string()),
                (secs.iter().map(|s| s.h_loc).collect(), charts::AMBER, t.t("charts.localLosses").to_string()),
            ];
            charts::bars(ui, &labels, &series, "m", 230.0);
        });
    });
    ui.add_space(10.0);
    w::card(ui, |ui| {
        ui.label(RichText::new(t.t("step9.chartVelocity")).strong());
        ui.label(RichText::new(t.t("step9.velocityLegend")).size(12.0).color(pl.muted));
        let pts: Vec<(String, f64, f64)> = secs.iter().filter(|s| s.d_std_int > 0.0).map(|s| (s.name.clone(), s.d_std_int, s.v_real)).collect();
        charts::velocity_scatter(ui, &pts, 240.0);
    });
    ui.add_space(10.0);
    w::card(ui, |ui| {
        ui.label(RichText::new(t.t("step8.hydraulicResults")).strong());
        ui.add_space(4.0);
        results_table(ui, t, p, None);
    });
    ui.add_space(10.0);
    if crate::estimate::profile_card(ui, t, p, r, &mut net.profile_end) {
        net.export_req = Some(vec![ExportId::DxfProfile]);
    }
}

/// Panoul de export (pasul 9): secțiuni, bifare pentru export multiplu, rânduri blocate
/// când exportul nu e disponibil.
fn export_panel(ui: &mut Ui, t: &I18n, p: &ProjectData, st: &mut NetworkUi) {
    #[derive(Clone, Copy, PartialEq)]
    enum Avail {
        Yes,
        No,
    }
    let pl = pal(ui);
    let has_schema = !p.network_schema.is_empty();
    let when = |ok: bool| if ok { Avail::Yes } else { Avail::No };
    let drawing = when(has_schema);
    let network = when(!p.network_sections.is_empty());
    // (secțiune, id, cheie text, disponibilitate)
    type ExportRow = (ExportId, &'static str, Avail);
    let sections: [(&str, Vec<ExportRow>); 3] = [
        ("exp.sectionProject", vec![(ExportId::Json, "json", Avail::Yes)]),
        (
            "exp.sectionDocuments",
            vec![
                (ExportId::DocMemoriu, "docMemoriu", Avail::Yes),
                (ExportId::PdfReport, "pdfReport", Avail::Yes),
                (ExportId::PdfPlan, "pdfPlan", drawing),
                (ExportId::Xlsx, "xlsx", Avail::Yes),
                (ExportId::Inp, "inp", network),
                (ExportId::DxfProfile, "dxfProfile", network),
            ],
        ),
        (
            "exp.sectionDrawing",
            vec![
                (ExportId::Png2d, "png2d", drawing),
                (ExportId::Dxf2d, "dxf2d", drawing),
                (ExportId::Png3d, "png3d", drawing),
                (ExportId::Dxf3d, "dxf3d", drawing),
                (ExportId::Glb, "glb", drawing),
                (ExportId::Stl, "stl", drawing),
            ],
        ),
    ];
    let available: Vec<ExportId> = sections.iter().flat_map(|(_, rows)| rows.iter()).filter(|(_, _, a)| *a == Avail::Yes).map(|(id, _, _)| *id).collect();
    st.export_sel.retain(|id| available.contains(id));
    let busy = st.export_busy;

    w::card(ui, |ui| {
        ui.label(RichText::new(t.t("exp.title")).size(16.0).color(pl.ink));
        ui.label(RichText::new(t.t("exp.hint")).size(12.0).color(pl.muted));
        ui.add_space(8.0);
        // Pe rândul lor, ca să treacă dedesubt în ferestre mici.
        ui.horizontal_wrapped(|ui| {
            let n = st.export_sel.len();
            ui.add_enabled_ui(n > 0 && !busy, |ui| {
                if w::primary_button(ui, &t.tf("exp.exportSelected", &[("n", &n.to_string())])).clicked() {
                    st.export_req = Some(st.export_sel.iter().copied().collect());
                }
            });
            let dossier: Vec<ExportId> = [ExportId::DocMemoriu, ExportId::PdfPlan, ExportId::Xlsx].into_iter().filter(|id| available.contains(id)).collect();
            ui.add_enabled_ui(!busy, |ui| {
                if w::secondary_button(ui, t.t("exp.dossier")).on_hover_text(t.t("exp.dossierTip")).clicked() {
                    st.export_req = Some(dossier);
                }
            });
            let all = !available.is_empty() && st.export_sel.len() == available.len();
            if w::secondary_button(ui, t.t(if all { "exp.clear" } else { "exp.selectAll" })).clicked() {
                if all {
                    st.export_sel.clear();
                } else {
                    st.export_sel = available.iter().copied().collect();
                }
            }
        });
        if busy {
            ui.label(RichText::new(t.t("exp.busy")).size(12.0).color(pl.accent));
        }

        for (title, rows) in &sections {
            ui.add_space(14.0);
            w::section_title(ui, t.t(title));
            for (id, key, avail) in rows {
                let on = *avail == Avail::Yes;
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(on && !busy, |ui| {
                        let mut sel = st.export_sel.contains(id);
                        let label = t.t(&format!("exp.{key}"));
                        let cb = ui.checkbox(&mut sel, "");
                        let enabled = cb.enabled();
                        cb.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, sel, label));
                        if cb.changed() {
                            if sel {
                                st.export_sel.insert(*id);
                            } else {
                                st.export_sel.remove(id);
                            }
                        }
                    });
                    ui.add_enabled_ui(on, |ui| {
                        ui.vertical(|ui| {
                            ui.set_max_width((ui.available_width() - 150.0).max(120.0));
                            ui.label(RichText::new(t.t(&format!("exp.{key}"))).color(pl.ink));
                            ui.label(RichText::new(t.t(&format!("exp.{key}Desc"))).size(12.0).color(pl.muted));
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(on && !busy, |ui| {
                            if w::secondary_button(ui, t.t("exp.exportOne")).clicked() {
                                st.export_req = Some(vec![*id]);
                            }
                        });
                        ui.label(RichText::new(format!(".{}", id.ext())).monospace().size(12.0).color(pl.muted));
                    });
                });
                ui.add_space(4.0);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;
    use egui_kittest::Harness;

    #[test]
    fn dragging_the_grip_resizes_the_area() {
        let t = I18n::new(Lang::Ro);
        let mut h = Harness::new_ui_state(
            |ui, height: &mut f32| {
                ui.add_space(100.0);
                resize_grip(ui, &t);
                *height = area_height(ui, false);
            },
            0.0_f32,
        );
        h.run();
        assert_eq!(*h.state(), AREA_DEFAULT);
        // Mânerul are 12 px înălțime, imediat sub spațiul de 100 px.
        let grip = egui::pos2(200.0, 100.0 + 8.0 + 6.0);
        h.hover_at(grip);
        h.run();
        h.drag_at(grip);
        h.run();
        for i in 1..=4 {
            h.hover_at(grip + egui::vec2(0.0, 30.0 * i as f32));
            h.run();
        }
        h.drop_at(grip + egui::vec2(0.0, 120.0));
        h.run();
        assert!((*h.state() - (AREA_DEFAULT + 120.0)).abs() < 2.0, "înălțime: {}", h.state());
        // Nu sub minim (mânerul rămâne la aceeași poziție în acest test)
        h.hover_at(grip);
        h.run();
        h.drag_at(grip);
        h.run();
        for i in 1..=4 {
            h.hover_at(grip - egui::vec2(0.0, 300.0 * i as f32));
            h.run();
        }
        h.drop_at(grip + egui::vec2(0.0, -1100.0));
        h.run();
        assert_eq!(*h.state(), AREA_MIN);
    }
}
