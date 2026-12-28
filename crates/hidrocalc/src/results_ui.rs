//! Pașii Rezultate (sumar, grafice, deviz, variante) și Documente (fișierele de predat).

use crate::charts::{self, PressureLeg};
use crate::i18n::I18n;
use crate::network_ui::{error_text, ExportId, NetworkUi, ResultsTab};
use crate::widgets::{self as w, fmt, pal};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, Ui, Vec2};
use hidro_core::check::{check_network, NetworkCheck};
use hidro_core::model::ProjectData;
use hidro_core::pipeline::ProjectResults;
use hidro_core::progress::{display_results, ROUTE};

/// Pasul Rezultate; întoarce pasul la care s-a cerut să se meargă.
pub fn results(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults, net: &mut NetworkUi) -> Option<u32> {
    let mut go = None;
    let error = net.error.as_ref().map(|e| error_text(t, e));
    let issues = crate::check_ui::open_issues(t, p, r, error);
    let tabs = [ResultsTab::Summary, ResultsTab::Charts, ResultsTab::Cost, ResultsTab::Variants];
    let current = tabs.iter().position(|x| *x == net.results_tab).unwrap_or(0);
    let names = [t.t("step9.tabSummary"), t.t("results.tabCharts"), t.t("results.tabCost"), t.t("results.tabVariants")];
    if let Some(i) = w::tabs(ui, &names, current, (!issues.is_empty()).then_some(0)) {
        net.results_tab = tabs[i];
    }
    ui.add_space(10.0);
    if net.results_tab == ResultsTab::Summary {
        return summary(ui, t, p, r, net, &issues);
    }
    if p.network_sections.is_empty() {
        if w::guide_banner(ui, t.t("native.noSections"), t.t("native.noSectionsHint"), t.t("native.goToRoute")) {
            go = Some(ROUTE);
        }
        return go;
    }
    match net.results_tab {
        ResultsTab::Charts => chart_tab(ui, t, p, r, net),
        ResultsTab::Cost => crate::estimate::cost_card(ui, t, p, r),
        _ => {
            if crate::estimate::variants_card(ui, t, p, r, &mut net.variant_name) {
                // Alt desen: istoricul „Anulează” și selecția nu mai sunt valabile.
                net.canvas.start_over();
                net.selected = None;
            }
        }
    }
    go
}

fn summary(ui: &mut Ui, t: &I18n, p: &ProjectData, r: &ProjectResults, net: &NetworkUi, issues: &[(u32, String, bool)]) -> Option<u32> {
    let pl = pal(ui);
    let go = crate::check_ui::issues_list(ui, t, issues);
    let shown = display_results(p, r);
    let c = (net.error.is_none() && !p.network_sections.is_empty()).then(|| check_network(p, r));
    let num = |v: Option<f64>, d: usize| v.filter(|v| v.is_finite()).map_or("-".to_string(), |v| fmt(v, d));
    let length = p.total_network_length();
    w::metrics(
        ui,
        &[
            (t.t("step9.minPressure"), num(c.as_ref().and_then(NetworkCheck::min_pressure), 1), "mH₂O", c.as_ref().is_some_and(|c| c.below_minimum() > 0)),
            (t.t("step9.designFlow"), num(Some(shown.design_flows.q_dim_network / 3.6), 2), "l/s", false),
            (t.t("step9.reservoirVolume"), num(Some(shown.reservoir.v_total), 1), "m³", false),
            (t.t("step9.totalNetworkLength"), num((length > 0.0).then_some(length), 0), "m", false),
        ],
    );
    w::metrics(
        ui,
        &[
            (t.t("step9.qZiMax"), num(Some(shown.water_demand.q_s_zi_max), 1), "m³/zi", false),
            (t.t("step9.maxHourlyFlow"), num(Some(shown.water_demand.q_s_or_max_ls), 2), "l/s", false),
            (t.t("step9.totalNetworkLoss"), num(c.as_ref().and_then(|c| c.critical.as_ref()).map(|c| c.head_loss), 2), "m", false),
            (t.t("step9.sectionsCount"), num((!p.network_sections.is_empty()).then_some(p.network_sections.len() as f64), 0), "", false),
        ],
    );
    ui.add_space(4.0);
    let Some(c) = c else { return go };
    w::card(ui, |ui| {
        let names = c.critical.as_ref().map(|x| x.names.join(" → ")).unwrap_or_default();
        w::heading(ui, &t.tf("results.criticalPath", &[("path", &names)]));
        match legs(p, &c) {
            Some(legs) => {
                let h = (w::rest_height(ui, 260.0) - if issues.is_empty() { 80.0 } else { 24.0 }).clamp(240.0, 460.0);
                charts::pressure_profile(ui, r.reservoir.cota_radier, hidro_core::export::pipe_depth(p), &legs, [t.t("results.headLine"), t.t("results.groundLine")], h);
            }
            None => {
                ui.add(egui::Label::new(RichText::new(t.t("profile.noElevations")).color(pl.muted)).wrap());
            }
        }
    });
    if issues.is_empty() {
        w::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 36.0;
                for k in ["results.okPressures", "results.okVelocities", "results.okFlow", "results.okReservoir"] {
                    let note = (k == "results.okVelocities").then(|| crate::check_ui::velocity_note(t, p)).flatten();
                    let color = if note.is_some() { pl.warning } else { pl.ok };
                    ui.label(RichText::new(note.unwrap_or_else(|| format!("✓ {}", t.t(k)))).font(w::medium(14.5)).color(color));
                }
            });
        });
    }
    go
}

/// Tronsoanele traseului critic, cu cote și presiuni; `None` dacă lipsește vreo cotă.
fn legs(p: &ProjectData, c: &NetworkCheck) -> Option<Vec<PressureLeg>> {
    let path = &c.critical.as_ref()?.sections;
    path.iter()
        .map(|&i| {
            let (s, n) = (&p.network_sections[i], &c.nodes[i]);
            Some(PressureLeg { name: s.name.clone(), length: s.length, ground: (s.cota_up?, s.cota_down?), head: n.values.h_piez_down?, pressure: n.values.pressure_down?, low: n.ok() == Some(false) })
        })
        .collect()
}

/// Graficele, tabelul hidraulic complet și profilul longitudinal.
fn chart_tab(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults, net: &mut NetworkUi) {
    let pl = pal(ui);
    let secs = &p.network_sections;
    let labels: Vec<String> = secs.iter().map(|s| s.name.clone()).collect();
    w::cols(ui, 2, 320.0, |c| {
        w::card(&mut c[0], |ui| {
            w::heading(ui, t.t("step9.chartFlows"));
            charts::bars(ui, &labels, &[(secs.iter().map(|s| s.q_c).collect(), charts::CYAN, "Qc".into())], "l/s", 230.0);
        });
        w::card(&mut c[1], |ui| {
            w::heading(ui, t.t("step9.chartHeadloss"));
            let series = [
                (secs.iter().map(|s| s.h_lin).collect(), charts::CYAN, t.t("charts.linearLosses").to_string()),
                (secs.iter().map(|s| s.h_loc).collect(), charts::AMBER, t.t("charts.localLosses").to_string()),
            ];
            charts::bars(ui, &labels, &series, "m", 230.0);
        });
    });
    ui.add_space(10.0);
    w::card(ui, |ui| {
        w::heading(ui, t.t("step9.chartVelocity"));
        ui.label(RichText::new(t.t("step9.velocityLegend")).size(12.0).color(pl.muted));
        let pts: Vec<(String, f64, f64)> = secs.iter().filter(|s| s.d_std_int > 0.0).map(|s| (s.name.clone(), s.d_std_int, s.v_real)).collect();
        charts::velocity_scatter(ui, &pts, 240.0);
    });
    ui.add_space(10.0);
    w::card(ui, |ui| {
        w::heading(ui, t.t("step8.tabSections"));
        ui.add_space(4.0);
        crate::sizing_ui::results_table(ui, t, p, None);
    });
    ui.add_space(10.0);
    if crate::estimate::profile_card(ui, t, p, r, &mut net.profile_end) {
        net.export_req = Some(vec![ExportId::DxfProfile]);
    }
}

/// Previzualizările care se pot deschide în mare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thumb {
    Text,
    Table,
    Sheet,
    Plan,
    Model,
    Profile,
    Nodes,
}

/// Pasul Documente.
pub fn documents(ui: &mut Ui, t: &I18n, p: &ProjectData, r: &ProjectResults, net: &mut NetworkUi) {
    use ExportId::*;
    net.refresh_drawing(ui, t, p, r);
    let (drawing, network) = (!p.network_schema.is_empty(), !p.network_sections.is_empty());
    let busy = net.export_busy;
    let mut request = None;
    w::page_title(ui, t.t("docs.title"), |ui| {
        ui.add_enabled_ui(!busy, |ui| {
            let b = egui::Button::new(RichText::new(t.t("docs.all")).font(w::medium(16.0)).color(pal(ui).accent_fg)).fill(pal(ui).accent).stroke(Stroke::NONE).min_size(Vec2::new(200.0, 44.0));
            if ui.add(b).on_hover_text(t.t("docs.allTip")).clicked() {
                let mut ids = vec![DocMemoriu, PdfReport];
                ids.extend(drawing.then_some(PdfPlan));
                ids.push(Xlsx);
                ids.extend(drawing.then_some(Png2d));
                request = Some(ids);
            }
            if w::secondary_button(ui, t.t("docs.copy")).on_hover_text(t.t("docs.copyTip")).clicked() {
                request = Some(vec![Json]);
            }
        });
        if busy {
            ui.spinner();
            ui.label(RichText::new(t.t("exp.busy")).size(14.0).color(pal(ui).muted));
        }
    });
    type Doc<'a> = (&'a str, Thumb, bool, &'a [(ExportId, &'a str)]);
    let items: [Doc; 8] = [
        ("docs.memo", Thumb::Text, true, &[(DocMemoriu, "Word")]),
        ("docs.report", Thumb::Text, true, &[(PdfReport, "PDF")]),
        ("docs.sheet", Thumb::Sheet, drawing, &[(PdfPlan, "PDF")]),
        ("docs.cost", Thumb::Table, true, &[(Xlsx, "Excel")]),
        ("docs.plan", Thumb::Plan, drawing, &[(Png2d, "PNG"), (Dxf2d, "DXF")]),
        ("docs.model", Thumb::Model, drawing, &[(Png3d, "PNG"), (Dxf3d, "DXF"), (Glb, "GLB"), (Stl, "STL")]),
        ("docs.profile", Thumb::Profile, network, &[(DxfProfile, "DXF")]),
        ("docs.epanet", Thumb::Nodes, network, &[(Inp, "INP")]),
    ];
    // Două rânduri de carduri umplu pagina, dacă e loc.
    let columns = ((ui.available_width() + 16.0) / 256.0).floor().clamp(1.0, 4.0) as usize;
    let thumb_h = ((w::rest_height(ui, 460.0) - 16.0) / 2.0 - 104.0).clamp(130.0, 260.0);
    ui.spacing_mut().item_spacing = Vec2::splat(16.0);
    for row in items.chunks(columns) {
        ui.columns(columns, |c| {
            for (ui, (key, thumb, enabled, formats)) in c.iter_mut().zip(row) {
                if let Some(id) = doc_card(ui, t, p, net, t.t(key), *thumb, *enabled && !busy, formats, thumb_h) {
                    request = Some(vec![id]);
                }
            }
        });
    }
    if request.is_some() {
        net.export_req = request;
    }
}

#[allow(clippy::too_many_arguments)]
fn doc_card(ui: &mut Ui, t: &I18n, p: &ProjectData, net: &mut NetworkUi, title: &str, thumb: Thumb, enabled: bool, formats: &[(ExportId, &str)], height: f32) -> Option<ExportId> {
    let pl = pal(ui);
    let mut picked = None;
    let r = egui::Frame::new().fill(pl.panel).corner_radius(12.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 8.0);
        let big = matches!(thumb, Thumb::Sheet | Thumb::Plan | Thumb::Model);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), if big && enabled { egui::Sense::click() } else { egui::Sense::hover() });
        paint_thumb(ui, rect, p, net, thumb);
        if !enabled && !net.export_busy {
            ui.painter().rect_filled(rect, 0.0, pl.panel2.gamma_multiply(0.75));
        }
        if big && enabled {
            w::describe(&resp, egui::Role::Button, &format!("{}: {title}", t.t("docs.preview")));
            if resp.on_hover_cursor(egui::CursorIcon::ZoomIn).on_hover_text(t.t("docs.preview")).clicked() {
                net.preview = Some(thumb);
            }
        }
        egui::Frame::new().inner_margin(egui::Margin { left: 16, right: 16, top: 4, bottom: 14 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).font(w::medium(16.0)).color(if enabled { pl.ink } else { pl.muted }));
                if thumb == Thumb::Model {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut terrain = !net.model_without_terrain;
                        ui.add_enabled(enabled, egui::Checkbox::new(&mut terrain, t.t("docs.withTerrain"))).on_hover_text(t.t("docs.withTerrainTip"));
                        net.model_without_terrain = !terrain;
                    });
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().button_padding = Vec2::new(11.0, 5.0);
                ui.spacing_mut().interact_size.y = 30.0;
                ui.add_enabled_ui(enabled, |ui| {
                    for (id, format) in formats {
                        let resp = w::secondary_button(ui, format).on_disabled_hover_text(t.t("docs.needsDrawing"));
                        w::describe(&resp, egui::Role::Button, &format!("{title} {format}"));
                        if resp.clicked() {
                            picked = Some(*id);
                        }
                    }
                });
            });
        });
    });
    let rect = r.response.rect;
    w::round_corners(ui.painter(), rect, 12.0, pl.bg);
    ui.painter().rect_stroke(rect, 12.0, Stroke::new(1.0, pl.border), egui::StrokeKind::Inside);
    picked
}

fn paint_thumb(ui: &Ui, rect: Rect, p: &ProjectData, net: &mut NetworkUi, thumb: Thumb) {
    let pl = pal(ui);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, pl.panel2);
    match thumb {
        Thumb::Text => {
            let h = rect.height() * 0.84;
            let page = Rect::from_center_size(rect.center(), Vec2::new(h * 0.72, h));
            paper(&painter, page);
            let row = |k: usize| page.top() + h * (0.1 + k as f32 * 0.066);
            let (left, full) = (page.left() + page.width() * 0.11, page.width() * 0.78);
            painter.rect_filled(Rect::from_min_size(Pos2::new(left, row(0)), Vec2::new(full * 0.68, h * 0.036)), 2.0, Color32::from_rgb(0x2F, 0x66, 0x90));
            for (k, f) in [0.95, 1.0, 0.88, 0.97, 0.7, 0.0, 0.92, 1.0, 0.85, 0.97, 0.6].into_iter().enumerate() {
                painter.rect_filled(Rect::from_min_size(Pos2::new(left, row(k + 1) + h * 0.02), Vec2::new(full * f, h * 0.016)), 1.0, Color32::from_rgb(0xC3, 0xCA, 0xD0));
            }
        }
        Thumb::Table => {
            let page = Rect::from_center_size(rect.center(), Vec2::new((rect.width() * 0.76).min(rect.height() * 1.3), rect.height() * 0.68));
            paper(&painter, page);
            let line = Stroke::new(1.0, Color32::from_rgb(0xD5, 0xDA, 0xDD));
            let row = page.height() / 8.0;
            painter.rect_filled(Rect::from_min_size(page.min, Vec2::new(page.width(), row)), 0.0, Color32::from_rgb(0x2F, 0x6B, 0x4F));
            for k in 1..8 {
                painter.hline(page.x_range(), page.top() + row * k as f32, line);
            }
            for f in [0.4, 0.6, 0.8] {
                painter.vline(page.left() + page.width() * f, page.y_range(), line);
            }
        }
        Thumb::Sheet => {
            let size = Vec2::new((rect.width() * 0.92).min(rect.height() * 0.9 * 1.414), 0.0);
            let page = Rect::from_center_size(rect.center(), Vec2::new(size.x, size.x / 1.414));
            paper(&painter, page);
            let frame = page.shrink(page.width() * 0.03);
            let ink = Stroke::new(1.2, Color32::from_rgb(0x1B, 0x1E, 0x21));
            let title = Rect::from_min_max(Pos2::new(frame.right() - frame.width() * 0.44, frame.bottom() - frame.height() * 0.2), frame.max);
            net.canvas.preview_sheet(ui, Rect::from_min_max(frame.min, Pos2::new(frame.right(), title.top())), p);
            painter.rect_stroke(frame, 0.0, ink, egui::StrokeKind::Middle);
            painter.rect_stroke(title, 0.0, ink, egui::StrokeKind::Middle);
            painter.hline(title.x_range(), title.center().y, ink);
            painter.vline(title.left() + title.width() * 0.5, title.center().y..=title.bottom(), ink);
            let font = egui::FontId::proportional((title.height() * 0.3).clamp(5.0, 16.0));
            painter.with_clip_rect(title).text(title.left_top() + Vec2::new(title.height() * 0.15, title.height() * 0.25), egui::Align2::LEFT_CENTER, &p.general.name, font, ink.color);
        }
        Thumb::Plan => net.canvas.preview(ui, rect, p, true, None),
        Thumb::Model => {
            if !p.network_schema.is_empty() {
                net.view3d.preview(&painter, rect, p, ui.visuals().dark_mode);
            }
        }
        Thumb::Profile => {
            let a = crate::theme::art(ui.ctx());
            let at = |x: f32, y: f32| rect.min + Vec2::new(x * rect.width(), y * rect.height());
            let ground = [(0.08, 0.36), (0.3, 0.6), (0.6, 0.66), (0.92, 0.72)];
            for g in ground.windows(2) {
                painter.add(egui::Shape::convex_polygon(vec![at(g[0].0, g[0].1), at(g[1].0, g[1].1), at(g[1].0, 0.9), at(g[0].0, 0.9)], a.earth, Stroke::NONE));
            }
            painter.add(egui::Shape::line(ground.iter().map(|g| at(g.0, g.1 + 0.05)).collect(), Stroke::new(3.0, a.water)));
            painter.extend(egui::Shape::dashed_line(&[at(0.08, 0.28), at(0.92, 0.38)], Stroke::new(1.6, pl.accent), 6.0, 5.0));
        }
        Thumb::Nodes => net.canvas.preview_nodes(ui, rect, p),
    }
}

fn paper(painter: &egui::Painter, page: Rect) {
    painter.rect_filled(page.translate(Vec2::new(0.0, 3.0)), 1.0, Color32::from_black_alpha(45));
    painter.rect_filled(page, 1.0, Color32::WHITE);
}

/// Previzualizarea mare a unui document.
pub fn preview_window(ctx: &egui::Context, t: &I18n, p: &ProjectData, net: &mut NetworkUi) {
    let Some(thumb) = net.preview else { return };
    let title = match thumb {
        Thumb::Sheet => "docs.sheet",
        Thumb::Plan => "docs.plan",
        _ => "docs.model",
    };
    let room = ctx.content_rect().size();
    let size = Vec2::new((room.x - 120.0).clamp(300.0, 1100.0), (room.y - 130.0).clamp(240.0, 720.0));
    let open = w::dialog(ctx, t.t(title), t.t("common.close"), size, |ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size.y - 60.0), egui::Sense::hover());
        paint_thumb(ui, rect, p, net, thumb);
    });
    if !open {
        net.preview = None;
    }
}
