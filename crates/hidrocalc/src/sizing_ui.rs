//! Pasul Dimensionare: tabelul tronsoanelor cu diametrele alese, verificarea rețelei și, alături,
//! catalogul de conducte, tronsonul ales sau constantele de calcul.

use crate::i18n::I18n;
use crate::network_ui::{error_text, sections_from_drawing, NetworkUi, SideTab};
use crate::widgets::{self as w, fmt, pal};
use eframe::egui::{self, RichText, Stroke, Ui};
use hidro_core::calculations::network::{velocity_out_of_range, NetworkSection, PEHD_DIAMETERS, VELOCITY_MAX, VELOCITY_MIN};
use hidro_core::check::{check_network, NetworkCheck};
use hidro_core::model::ProjectData;
use hidro_core::pipeline::ProjectResults;
use hidro_core::progress::ROUTE;
use hidro_core::schema;

const SIDE_W: f32 = 320.0;
const ROW_H: f32 = 48.0;

/// Întoarce pasul la care s-a cerut să se meargă.
pub fn sizing(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults, st: &mut NetworkUi) -> Option<u32> {
    let mut go = None;
    // Prima dată, tabelul se completează singur din desen.
    if p.network_sections.is_empty() && schema::count_tronsoane(&p.network_schema) > 0 {
        sections_from_drawing(p);
        ui.ctx().request_repaint();
    }
    if st.selected.as_ref().is_some_and(|id| !p.network_sections.iter().any(|s| &s.id == id)) {
        st.selected = None;
    }
    st.refresh_drawing(ui, t, p, r);
    let c = check_network(p, r);
    let ok = st.error.is_none() && c.all_ok();
    w::page_title(ui, t.t("sizing.title"), |ui| {
        if p.network_sections.is_empty() {
            return;
        }
        let pl = pal(ui);
        let (text, color) = match crate::check_ui::velocity_note(t, p) {
            _ if !ok => (t.t("sizing.notOk").to_string(), pl.warning),
            Some(note) => (note, pl.warning),
            None => (t.t("sizing.ok").to_string(), pl.ok),
        };
        ui.label(RichText::new(text).font(w::medium(16.0)).color(color));
    });
    if p.network_sections.is_empty() {
        if w::guide_banner(ui, t.t("native.noSections"), t.t("sizing.emptyHint"), t.t("native.goToRoute")) {
            go = Some(ROUTE);
        }
        ui.add_space(8.0);
        if w::secondary_button(ui, t.t("step8.addSection")).clicked() {
            add_section(p, st);
        }
        return go;
    }
    let beside = ui.available_width() >= 1000.0;
    if !beside {
        table_side(ui, t, p, r, &c, st);
        ui.add_space(16.0);
        side_panel(ui, t, p, st);
        return go;
    }
    let main_w = ui.available_width() - SIDE_W - 24.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.vertical(|ui| {
            ui.set_width(main_w);
            ui.spacing_mut().item_spacing.x = 8.0;
            table_side(ui, t, p, r, &c, st);
        });
        ui.add_space(24.0);
        ui.vertical(|ui| {
            ui.set_width(SIDE_W);
            ui.spacing_mut().item_spacing.x = 8.0;
            side_panel(ui, t, p, st);
        });
    });
    go
}

fn add_section(p: &mut ProjectData, st: &mut NetworkUi) {
    let name = format!("Tr{}", p.network_sections.len() + 1);
    let s = NetworkSection::new(uuid::Uuid::new_v4().to_string(), name);
    st.selected = Some(s.id.clone());
    st.side_tab = SideTab::Section;
    p.network_sections.push(s);
}

fn table_side(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults, c: &NetworkCheck, st: &mut NetworkUi) {
    let speeds: Vec<f64> = p.network_sections.iter().map(|s| s.v_real).filter(|v| *v > 0.0).collect();
    let range = if speeds.is_empty() { "-".into() } else { format!("{}–{}", fmt(speeds.iter().copied().fold(f64::MAX, f64::min), 2), fmt(speeds.iter().copied().fold(0.0, f64::max), 2)) };
    let number = |v: Option<f64>, d: usize| v.filter(|v| v.is_finite()).map_or("-".to_string(), |v| fmt(v, d));
    let shown = hidro_core::progress::display_results(p, r);
    w::metrics(
        ui,
        &[
            (t.t("step9.minPressure"), number(c.min_pressure(), 1), "mH₂O", c.below_minimum() > 0),
            (t.t("step9.designFlow"), number(Some(shown.design_flows.q_dim_network / 3.6), 2), "l/s", c.balance() != hidro_core::check::FlowBalance::Ok),
            (t.t("sizing.velocities"), range, "m/s", p.network_sections.iter().any(|s| velocity_out_of_range(s.v_real))),
            (t.t("sizing.length"), number(Some(p.total_network_length()), 0), "m", false),
        ],
    );
    ui.add_space(4.0);
    if let Some(e) = &st.error {
        w::alert(ui, &error_text(t, e), true);
    }
    if schema::table_is_stale(&p.network_schema, &p.network_sections, crate::canvas::scale_ratio(p)) && w::alert_action(ui, t.t("check.tableStale"), t.t("check.updateTable")) {
        sections_from_drawing(p);
    }
    if st.error.is_none() {
        st.fill_flow = crate::check_ui::alerts(ui, t, c).or(st.fill_flow);
    }
    w::card(ui, |ui| {
        ui.horizontal(|ui| {
            w::heading(ui, t.t("step8.tabSections"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if w::secondary_button(ui, t.t("step8.addSection")).clicked() {
                    add_section(p, st);
                }
                if schema::count_tronsoane(&p.network_schema) > 0 && w::secondary_button(ui, t.t("check.updateTable")).on_hover_text(t.t("step8.importFromCanvasTip")).clicked() {
                    sections_from_drawing(p);
                }
                ui.checkbox(&mut st.all_columns, t.t("sizing.allColumns"));
            });
        });
        ui.add_space(4.0);
        if st.all_columns {
            ui.add(egui::Label::new(RichText::new(t.t("step8.overrideHint")).size(13.0).color(pal(ui).muted)).wrap());
            results_table(ui, t, p, Some(st));
        } else {
            simple_table(ui, t, p, c, st);
        }
    });
    if st.all_columns && st.error.is_none() {
        ui.add_space(8.0);
        crate::check_ui::pressures(ui, t, c);
    } else if !p.network_schema.is_empty() {
        ui.add_space(8.0);
        let h = w::rest_height(ui, 190.0).min(420.0);
        let focus = st.selected.clone();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
        st.canvas.preview(ui, rect, p, true, focus.as_deref());
        w::round_corners(ui.painter(), rect, 12.0, pal(ui).bg);
        ui.painter().rect_stroke(rect, 12.0, Stroke::new(1.0, pal(ui).border), egui::StrokeKind::Inside);
        w::describe(&resp, egui::Role::Image, t.t("sizing.preview"));
    }
}

/// Tabelul pe scurt: ce contează la alegerea diametrelor.
fn simple_table(ui: &mut Ui, t: &I18n, p: &mut ProjectData, c: &NetworkCheck, st: &mut NetworkUi) {
    const FIXED: [f32; 6] = [92.0, 92.0, 96.0, 168.0, 92.0, 86.0];
    const LAST: f32 = 30.0;
    let pl = pal(ui);
    let min_w = FIXED.iter().sum::<f32>() + 190.0 + LAST;
    egui::ScrollArea::horizontal().id_salt("sizing_x").auto_shrink([false, true]).show(ui, |ui| {
        let width = ui.available_width().max(min_w);
        ui.set_width(width);
        // Spațiul rămas se împarte între coloane.
        let extra = (width - min_w) / 7.0;
        let mut xs = vec![10.0];
        for f in FIXED {
            xs.push(xs[xs.len() - 1] + f + extra);
        }
        xs.push(width - LAST);
        ui.spacing_mut().item_spacing.y = 0.0;
        let heads = [t.t("step8.colSection"), t.t("sizing.length"), t.t("sizing.flow"), t.t("sizing.diameter"), t.t("sizing.velocity"), t.t("sizing.loss"), t.t("sizing.pressure")];
        let (head, _) = ui.allocate_exact_size(egui::vec2(width, 26.0), egui::Sense::hover());
        for (x, h) in xs.iter().zip(heads) {
            ui.painter().text(head.left_center() + egui::vec2(*x, 0.0), egui::Align2::LEFT_CENTER, h, egui::FontId::proportional(13.0), pl.muted);
        }
        let n = p.network_sections.len();
        let room = ROW_H * n.min(12) as f32;
        egui::ScrollArea::vertical().id_salt("sizing_y").max_height(room).auto_shrink([false, true]).show_rows(ui, ROW_H, n, |ui, rows| {
            for i in rows {
                section_row(ui, t, &mut p.network_sections[i], &c.nodes[i], &xs, st);
            }
        });
    });
}

fn section_row(ui: &mut Ui, t: &I18n, s: &mut NetworkSection, node: &hidro_core::check::NodeCheck, xs: &[f32], st: &mut NetworkUi) {
    let pl = pal(ui);
    let width = xs[xs.len() - 1] + 30.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, ROW_H), egui::Sense::click());
    w::describe(&resp, egui::Role::Row, &s.name);
    let on = st.selected.as_deref() == Some(s.id.as_str());
    if on {
        ui.painter().rect_filled(rect, 8.0, pl.accent_soft);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, pl.panel2);
    }
    ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, pl.border));
    let at = |k: usize| rect.left_center() + egui::vec2(xs[k], 0.0);
    let text = |k: usize, s: String, font: egui::FontId, color| {
        ui.painter().text(at(k), egui::Align2::LEFT_CENTER, s, font, color);
    };
    let plain = egui::FontId::proportional(15.0);
    let sized = s.d_std_ext > 0.0;
    let v_bad = sized && velocity_out_of_range(s.v_real);
    let mut name = egui::text::LayoutJob::single_section(s.name.clone(), egui::text::TextFormat::simple(w::medium(15.0), pl.ink));
    name.wrap = egui::text::TextWrapping::truncate_at_width(xs[1] - xs[0] - 8.0);
    let name = ui.painter().layout_job(name);
    ui.painter().galley(at(0) - egui::vec2(0.0, name.size().y / 2.0), name, pl.ink);
    text(1, format!("{} m", fmt(s.length, 1)), plain.clone(), pl.ink);
    text(2, format!("{} l/s", fmt(s.q_c, 2)), plain.clone(), pl.ink);
    text(4, if sized { format!("{} m/s", fmt(s.v_real, 2)) } else { "-".into() }, plain.clone(), if v_bad { pl.warning } else { pl.ink });
    text(5, if sized { format!("{} m", fmt(s.h_tot, 2)) } else { "-".into() }, plain.clone(), pl.ink);

    // Presiunea: bara e plină la dublul celei necesare.
    let low = node.ok() == Some(false);
    let bar = egui::Rect::from_min_size(at(6) - egui::vec2(0.0, 3.5), egui::vec2(76.0, 7.0));
    ui.painter().rect_filled(bar, 4.0, pl.panel2);
    match node.values.pressure_down {
        Some(h) => {
            let f = (h / (2.0 * node.required).max(1.0)).clamp(0.0, 1.0) as f32;
            ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * f, 7.0)), 4.0, if low { pl.warning } else { pl.accent });
            ui.painter().text(bar.right_center() + egui::vec2(9.0, 0.0), egui::Align2::LEFT_CENTER, format!("{} mH₂O", fmt(h, 1)), plain.clone(), if low { pl.warning } else { pl.ink });
        }
        None => {
            ui.painter().text(
                bar.right_center() + egui::vec2(9.0, 0.0),
                egui::Align2::LEFT_CENTER,
                t.t(if node.cota.is_none() { "step8.noCota" } else { "check.unknown" }),
                egui::FontId::proportional(13.0),
                pl.muted,
            );
        }
    }
    let (mark, color) = if low || v_bad || !sized { ("!", pl.warning) } else { ("✓", pl.ok) };
    ui.painter().text(rect.left_center() + egui::vec2(xs[7] + 10.0, 0.0), egui::Align2::CENTER_CENTER, mark, w::medium(16.0), color);

    let combo = egui::Rect::from_min_size(at(3) - egui::vec2(0.0, 17.0), egui::vec2((xs[4] - xs[3] - 12.0).min(172.0), 34.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(combo).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| diameter_combo(ui, t, s, combo.width()));
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        st.selected = (!on).then(|| s.id.clone());
        if !on {
            st.side_tab = SideTab::Section;
        }
    }
}

/// Alegerea diametrului: cel propus de calcul sau unul impus din catalog.
fn diameter_combo(ui: &mut Ui, t: &I18n, s: &mut NetworkSection, width: f32) {
    let imposed = s.d_std_int_override;
    let now = if s.d_std_ext > 0.0 { format!("{} mm", fmt(s.d_std_ext, 0)) } else { "-".into() };
    let shown = if imposed.is_none() && s.d_std_ext > 0.0 { format!("{now} · {}", t.t("sizing.proposed")) } else { now };
    let resp = egui::ComboBox::from_id_salt(("diameter", &s.id)).selected_text(shown).width(width).height(320.0).show_ui(ui, |ui| {
        if ui.selectable_label(imposed.is_none(), t.t("sizing.automatic")).clicked() {
            s.d_std_int_override = None;
        }
        for d in PEHD_DIAMETERS {
            let on = imposed.is_some_and(|x| (x - d.d_int).abs() < 0.05);
            if ui.selectable_label(on, format!("{} mm", fmt(d.d_ext, 0))).clicked() {
                s.d_std_int_override = Some(d.d_int);
            }
        }
    });
    w::describe(&resp.response, egui::Role::ComboBox, &format!("{} {}", t.t("sizing.diameter"), s.name));
}

fn side_panel(ui: &mut Ui, t: &I18n, p: &mut ProjectData, st: &mut NetworkUi) {
    w::card(ui, |ui| {
        let tabs = [SideTab::Pipes, SideTab::Section, SideTab::Constants];
        let current = tabs.iter().position(|x| *x == st.side_tab).unwrap_or(0);
        if let Some(i) = w::segmented(ui, &[t.t("sizing.pipes"), t.t("step8.colSection"), t.t("sizing.constants")], current) {
            st.side_tab = tabs[i];
        }
        ui.add_space(6.0);
        match st.side_tab {
            SideTab::Pipes => pipes(ui, t, p),
            SideTab::Section => inspector(ui, t, p, st),
            SideTab::Constants => constants(ui, t, p),
        }
    });
}

fn constants(ui: &mut Ui, t: &I18n, p: &mut ProjectData) {
    let c = &mut p.network_constants;
    w::num_field(ui, t.t("step8.roughness"), &mut c.roughness, Some("m"), Some(t.tip("Rugozitatea absolută a peretelui conductei (k), folosită în Darcy-Weisbach. Pentru PEHD: ~0,0001 m.")));
    w::num_field(ui, t.t("step8.viscosity"), &mut c.viscosity, Some("m²/s"), Some(t.tip("Vâscozitatea cinematică a apei, folosită la numărul Reynolds. La 10°C: 1,31×10⁻⁶ m²/s.")));
    w::num_field(
        ui,
        t.t("step8.economicVelocity"),
        &mut c.economic_velocity,
        Some("m/s"),
        Some(t.tip("Viteza economică folosită pentru predimensionarea diametrului D_calc. Sursă: NP 133 (uzual 0,7–1,5 m/s).")),
    );
}

/// Catalogul de conducte: secțiunea la scară, dimensiunile și tronsoanele care o folosesc.
fn pipes(ui: &mut Ui, t: &I18n, p: &mut ProjectData) {
    let pl = pal(ui);
    ui.horizontal(|ui| {
        w::heading(ui, t.t("step8.pehdTitle"));
        if p.network_sections.iter().any(|s| s.d_std_int_override.is_some()) {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if w::link(ui, t.t("sizing.resetAll")).on_hover_text(t.t("sizing.resetAllTip")).clicked() {
                    p.network_sections.iter_mut().for_each(|s| s.d_std_int_override = None);
                }
            });
        }
    });
    let largest = PEHD_DIAMETERS.last().map_or(400.0, |d| d.d_ext);
    let room = (w::rest_height(ui, 420.0) - 24.0).max(360.0);
    egui::ScrollArea::vertical().id_salt("pipes").max_height(room).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for d in PEHD_DIAMETERS {
            let users: Vec<&str> = p.network_sections.iter().filter(|s| s.d_std_ext == d.d_ext).map(|s| s.name.as_str()).collect();
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 54.0), egui::Sense::hover());
            if users.is_empty() {
                ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, pl.border));
            } else {
                ui.painter().rect_filled(rect, 8.0, pl.accent_soft);
            }
            let outer = 7.0 + 15.0 * (d.d_ext / largest).sqrt() as f32;
            let wall = (outer * (d.thickness() * 2.0 / d.d_ext) as f32 * 1.6).max(2.0);
            ui.painter().circle_stroke(rect.left_center() + egui::vec2(30.0, 0.0), outer - wall / 2.0, Stroke::new(wall, pl.accent));
            ui.painter().text(rect.left_top() + egui::vec2(60.0, 9.0), egui::Align2::LEFT_TOP, format!("{} mm", fmt(d.d_ext, 0)), w::medium(16.0), pl.ink);
            let detail = t.tf("sizing.pipeDetail", &[("inner", &fmt(d.d_int, 1)), ("wall", &fmt(d.thickness(), 1))]);
            ui.painter().text(rect.left_top() + egui::vec2(60.0, 30.0), egui::Align2::LEFT_TOP, detail, egui::FontId::proportional(12.5), pl.muted);
            let text = if users.len() > 3 { t.tf("sizing.pipeUsers", &[("n", &users.len().to_string())]) } else { users.join(", ") };
            ui.painter().text(rect.right_center() - egui::vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, text, w::medium(13.0), pl.accent);
        }
    });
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
            .font(egui::FontId::proportional(14.5))
            .text_color(color)
            .hint_text(fmt(computed, dec))
            .margin(egui::Margin::symmetric(8, 6)),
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
    let resp =
        ui.add(egui::TextEdit::singleline(&mut buf).id(edit_id).desired_width(ui.available_width()).margin(egui::Margin::symmetric(12, 10)).font(egui::FontId::proportional(16.0)).hint_text("—"));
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
    let r = ui.label(RichText::new(text).size(13.0).color(p.muted));
    if let Some(tip) = tip {
        r.on_hover_text(tip);
    }
}

/// Tabelul complet de rezultate hidraulice; fără `st`, doar citire.
pub fn results_table(ui: &mut Ui, t: &I18n, p: &mut ProjectData, st: Option<&mut NetworkUi>) {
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
                let nr = ui.selectable_label(is_sel, RichText::new(format!("{}", i + 1)).size(14.5));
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
                            ui.label(RichText::new(fmt(v, d)).size(14.5).color(pl.muted));
                        }
                        ui.label(RichText::new(if s.q_ie > 0.0 { fmt(s.q_ie, 3) } else { "-".into() }).size(14.5).color(pl.muted));
                        ui.label(RichText::new(fmt(s.q_c, 3)).size(14.5).color(pl.ink));
                        for (v, d) in [(s.length, 1), (s.d_calc, 2), (s.d_std_int, 1)] {
                            ui.label(RichText::new(fmt(v, d)).size(14.5).color(pl.muted));
                        }
                    }
                    let v_warn = velocity_out_of_range(s.v_real);
                    ui.label(RichText::new(fmt(s.d_std_ext, 1)).size(14.5).color(pl.muted));
                    ui.label(RichText::new(fmt(s.v_real, 3)).size(14.5).color(if v_warn { pl.warning } else { pl.muted }));
                    ui.label(RichText::new(fmt(s.re, 0)).size(14.5).color(pl.muted));
                    ui.label(RichText::new(if s.d_over_k > 0.0 { fmt(s.d_over_k, 0) } else { "-".into() }).size(14.5).color(pl.muted));
                    ui.label(RichText::new(fmt(s.lambda, 4)).size(14.5).color(pl.muted));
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
        let id = p.network_sections[i].id.clone();
        remove_section(p, i);
        if selected == Some(id) {
            selected = None;
        }
    }
    if let Some(st) = st {
        st.selected = selected;
    }
}

/// Tronsonul ales: rezultatele și datele lui de intrare.
fn inspector(ui: &mut Ui, t: &I18n, p: &mut ProjectData, st: &mut NetworkUi) {
    let pl = pal(ui);
    let Some((sel, idx)) = st.selected.clone().and_then(|id| Some((id.clone(), p.network_sections.iter().position(|s| s.id == id)?))) else {
        ui.add(egui::Label::new(RichText::new(t.t("sizing.pickSection")).size(14.0).color(pl.muted)).wrap());
        return;
    };
    let others: Vec<(String, String)> =
        std::iter::once((String::new(), t.t("step8.sourceReservoir").to_string())).chain(p.network_sections.iter().filter(|s| s.id != sel).map(|s| (s.id.clone(), s.name.clone()))).collect();
    let mut remove = false;
    let room = (w::rest_height(ui, 420.0) - 24.0).max(360.0);
    egui::ScrollArea::vertical().id_salt("inspector").max_height(room).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        let s = &mut p.network_sections[idx];
        ui.label(RichText::new(&s.name).font(w::medium(19.0)));
        let v_warn = velocity_out_of_range(s.v_real);
        if s.is_oversized() {
            w::alert(ui, &t.tf("check.oversized", &[("names", &s.name)]), true);
        }
        for (key, value, warn) in [
            ("sizing.flow", format!("{} l/s", fmt(s.q_c, 3)), false),
            ("sizing.diameter", format!("{} mm", fmt(s.d_std_ext, 0)), false),
            ("sizing.velocity", format!("{} m/s", fmt(s.v_real, 3)), v_warn),
            ("sizing.loss", format!("{} m", fmt(s.h_tot, 3)), false),
            ("step8.colRe", fmt(s.re, 0), false),
        ] {
            w::kv(ui, t.t(key), &value, warn);
        }
        if v_warn {
            let low = s.v_real < VELOCITY_MIN;
            let limit = if low { VELOCITY_MIN } else { VELOCITY_MAX };
            let msg = t.tf(if low { "native.velocityLow" } else { "native.velocityHigh" }, &[("v", &fmt(s.v_real, 3)), ("limit", &w::display_num(limit))]);
            w::alert(ui, msg.trim_start_matches("⚠ "), false);
        }
        ui.add_space(6.0);
        if w::text_field(ui, t.t("sizing.name"), &mut s.name, "") {
            // Numele se vede și pe desen (legătura e prin id).
            if let Some(el) = s.schema_id.as_ref().and_then(|id| schema::find_element_mut(&mut p.network_schema, id)) {
                el.label = Some(s.name.clone());
            }
        }
        if w::num_field(ui, t.t("sizing.length"), &mut s.length, Some("m"), None) {
            schema::set_tronson_override_length(&mut p.network_schema, s.schema_id.as_deref(), &s.name, (s.length > 0.0).then_some(s.length));
        }
        let id = egui::Id::unique(("insp", &sel));
        let mut parent = s.parent_section_id.clone().unwrap_or_default();
        if w::combo(ui, t.t("native.parent"), &mut parent, &others) {
            s.parent_section_id = (!parent.is_empty()).then_some(parent);
        }
        w::num_field(ui, t.t("native.qExtern"), &mut s.q_extern, Some("l/s"), None);
        w::num_field(ui, t.t("native.qLinear"), &mut s.q_linear, Some("l/s·m"), None);
        w::num_field(ui, t.t("native.zeta"), &mut s.zeta, None, None);
        ui.checkbox(&mut s.has_hydrant, t.t("native.hasHydrant"));
        for (label, val, src) in [(t.t("terrain.cotaUp"), &mut s.cota_up, &mut s.cota_up_source), (t.t("terrain.cotaDown"), &mut s.cota_down, &mut s.cota_down_source)] {
            let from = val.map(|_| match src.as_deref() {
                Some("dem") => "terrain.demBadge",
                Some("topo") => "terrain.topoBadge",
                _ => "terrain.manualBadge",
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).size(14.0).color(pl.ink2));
                if let Some(k) = from {
                    ui.label(RichText::new(t.t(k)).size(12.5).color(pl.muted));
                }
            });
            if opt_num(ui, id.with(label), val) {
                *src = val.map(|_| "manual".to_string());
            }
        }
        ui.add_space(4.0);
        remove = w::confirm_delete(ui, id.with("del"), t.t("common.delete"), t.t("home.deleteConfirm"));
    });
    if remove {
        remove_section(p, idx);
        st.selected = None;
    }
}

/// Scoate un tronson; cei legați de el rămân fără amonte.
fn remove_section(p: &mut ProjectData, i: usize) {
    let id = p.network_sections.remove(i).id;
    for s in &mut p.network_sections {
        if s.parent_section_id.as_deref() == Some(id.as_str()) {
            s.parent_section_id = None;
        }
    }
}
