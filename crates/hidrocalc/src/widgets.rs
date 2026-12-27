//! Componente de interfață reutilizabile (echivalentele FormField, ResultCard,
//! StepNavigation etc. din aplicația React).

use crate::theme::{palette, Palette};
use eframe::egui::{self, Align, Color32, CornerRadius, Layout, Margin, RichText, Stroke, TextEdit, Ui};
use hidro_core::progress::StepState;

pub fn pal(ui: &Ui) -> &'static Palette {
    palette(ui.ctx())
}

thread_local! {
    static DECIMAL_COMMA: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Separatorul zecimal al valorilor afișate: virgulă în română, punct în engleză.
pub fn set_decimal_comma(on: bool) {
    DECIMAL_COMMA.with(|c| c.set(on));
}

/// Înlocuiește punctul dintre două cifre cu separatorul zecimal al limbii curente.
pub fn local_decimals(s: &str) -> String {
    if !DECIMAL_COMMA.with(std::cell::Cell::get) {
        return s.to_string();
    }
    let c: Vec<char> = s.chars().collect();
    let digit = |i: Option<usize>| i.and_then(|i| c.get(i)).is_some_and(char::is_ascii_digit);
    c.iter().enumerate().map(|(i, &ch)| if ch == '.' && digit(i.checked_sub(1)) && digit(Some(i + 1)) { ',' } else { ch }).collect()
}

/// „Ctrl” din texte devine „⌘” pe macOS, unde aceasta e tasta folosită.
pub fn keys_text(ctx: &egui::Context, s: &str) -> String {
    if ctx.os().is_mac() {
        s.replace("Ctrl+Shift+", "⌘⇧").replace("Ctrl+", "⌘").replace("Ctrl", "⌘")
    } else {
        s.to_string()
    }
}

/// Formatare numerică cu `d` zecimale; `-` pentru NaN/infinit.
pub fn fmt(v: f64, d: usize) -> String {
    if v.is_finite() {
        let s = format!("{v:.d$}");
        // „-0.000” (zero negativ sau rotunjit la zero) se afișează fără minus.
        match s.strip_prefix('-') {
            Some(rest) if rest.chars().all(|c| c == '0' || c == '.') => local_decimals(rest),
            _ => local_decimals(&s),
        }
    } else {
        "-".into()
    }
}

/// Afișarea „naturală” a unei valori introduse (fără zerouri inutile).
pub fn display_num(v: f64) -> String {
    if v == 0.0 {
        "0".into()
    } else {
        let s = format!("{v}");
        if s.len() > 14 {
            local_decimals(format!("{v:.6}").trim_end_matches('0').trim_end_matches('.'))
        } else {
            local_decimals(&s)
        }
    }
}

/// Acceptă atât `,` cât și `.` ca separator zecimal (uzanță românească).
pub fn parse_decimal(s: &str) -> Option<f64> {
    let t = s.trim().replace(',', ".");
    if t.is_empty() {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Unitatea afișată: în engleză, cuvintele românești din unități se traduc.
pub fn unit_text(ctx: &egui::Context, unit: &str) -> String {
    if !ctx.data(|d| d.get_temp::<bool>(egui::Id::NULL.with("english_units"))).unwrap_or(false) {
        return unit.to_string();
    }
    match unit {
        "ani" => "years".into(),
        "loc." => "inh.".into(),
        "ore" => "h".into(),
        u => u.replace("/om·zi", "/person·day").replace("/zi", "/day").replace("%/an", "%/year"),
    }
}

/// Text cu simboluri („Q_n_zi_med”) în care tot ce urmează după `_` e scris ca indice, ca în formule.
pub fn sym_job(text: &str, font: egui::FontId, color: Color32) -> egui::text::LayoutJob {
    use egui::text::{LayoutJob, TextFormat};
    let base = TextFormat::simple(font.clone(), color);
    let mut low = TextFormat::simple(egui::FontId::new((font.size * 0.74).max(9.0), font.family), color);
    low.valign = Align::BOTTOM;
    let c: Vec<char> = text.chars().collect();
    let alnum = |i: usize| c.get(i).is_some_and(|x| x.is_alphanumeric());
    let mut job = LayoutJob::default();
    let mut plain = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '_' && i > 0 && (alnum(i - 1) || c[i - 1] == '\'') && alnum(i + 1) {
            job.append(&plain, 0.0, base.clone());
            plain.clear();
            let mut index = String::new();
            i += 1;
            while i < c.len() && (alnum(i) || (matches!(c[i], '_' | ',') && alnum(i + 1))) {
                index.push(if c[i] == '_' { ',' } else { c[i] });
                i += 1;
            }
            job.append(&index, 0.0, low.clone());
        } else {
            plain.push(c[i]);
            i += 1;
        }
    }
    job.append(&plain, 0.0, base);
    job
}

/// Rând dintr-o formulă: monospațiat, cu indici.
fn formula_line(ui: &mut Ui, line: &str) {
    let text = local_decimals(&unit_text(ui.ctx(), line));
    let job = sym_job(&text, egui::FontId::monospace(12.0), pal(ui).ink2);
    ui.add(egui::Label::new(job).wrap());
}

/// Etichetă pentru cititoarele de ecran la un widget desenat manual.
pub fn describe(resp: &egui::Response, kind: egui::Role, label: &str) {
    let enabled = resp.enabled();
    resp.widget_info(|| egui::WidgetInfo::labeled(kind, enabled, label));
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn soft_box<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.panel2)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Id stabil pentru starea „deschis/închis” a formulelor: ordinea în cadru + pasul curent,
/// deci nu se schimbă când se deschide un conținut (spre deosebire de `next_auto_id`).
fn formula_id(ui: &Ui) -> egui::Id {
    let base = egui::Id::NULL.with("formula_seq");
    let n = ui.ctx().data_mut(|d| {
        let n = d.get_temp::<u32>(base).unwrap_or(0);
        d.insert_temp(base, n + 1);
        n
    });
    let step = ui.ctx().data(|d| d.get_temp::<u32>(egui::Id::NULL.with("formula_step"))).unwrap_or(0);
    egui::Id::NULL.with(("formula", step, n))
}

/// Formulele, ascunse implicit sub o săgeată de expandare.
pub fn formula(ui: &mut Ui, lines: &[String]) {
    let p = pal(ui);
    let label = ui.ctx().data(|d| d.get_temp::<&'static str>(egui::Id::NULL.with("formulas_label"))).unwrap_or("Formule");
    let id = formula_id(ui);
    egui::CollapsingHeader::new(RichText::new(label).size(12.5).color(p.muted)).id_salt(id).default_open(false).show(ui, |ui| {
        soft_box(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for l in lines {
                formula_line(ui, l);
            }
        });
    });
}

pub fn alert(ui: &mut Ui, text: &str, danger: bool) {
    let p = pal(ui);
    let (bar, bg) = if danger { (p.danger, p.danger_soft) } else { (p.warning, p.warning_soft) };
    let resp = egui::Frame::new().fill(bg).corner_radius(CornerRadius::same(8)).inner_margin(Margin { left: 16, right: 14, top: 10, bottom: 10 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(sym_job(&format!("⚠  {text}"), egui::FontId::proportional(13.0), p.ink)).wrap());
    });
    let r = resp.response.rect;
    ui.painter().rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(3.0, r.height())), CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, bar);
}

/// Titlul „HidroCalc” în două tonuri (Hidro: text, Calc: accent), font Medium.
pub fn wordmark(ui: &mut Ui, size: f32) {
    let p = pal(ui);
    let font = egui::FontId::new(size, egui::FontFamily::Name("Medium".into()));
    let mut job = egui::text::LayoutJob::default();
    job.append("Hidro", 0.0, egui::text::TextFormat::simple(font.clone(), p.ink));
    job.append("Calc", 0.0, egui::text::TextFormat::simple(font, p.accent));
    ui.label(job);
}

/// Comutator segmentat (ex. RO | EN). Întoarce indexul ales dacă s-a schimbat.
pub fn segmented(ui: &mut Ui, items: &[&str], sel: usize) -> Option<usize> {
    let p = pal(ui);
    let mut out = None;
    egui::Frame::new().fill(p.panel2).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(2)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.spacing_mut().button_padding = egui::vec2(10.0, 3.0);
        ui.spacing_mut().interact_size.y = 24.0;
        ui.horizontal(|ui| {
            for (i, it) in items.iter().enumerate() {
                let on = i == sel;
                let txt = RichText::new(*it).size(12.5).color(if on { p.ink } else { p.muted });
                let b = egui::Button::new(txt).fill(if on { p.panel } else { Color32::TRANSPARENT }).stroke(Stroke::NONE).corner_radius(CornerRadius::same(6));
                if ui.add(b).clicked() && !on {
                    out = Some(i);
                }
            }
        });
    });
    out
}

pub fn step_header(ui: &mut Ui, title: &str, subtitle: &str) {
    let p = pal(ui);
    ui.label(RichText::new(title).size(21.0).strong().color(p.ink));
    ui.label(RichText::new(subtitle).size(13.0).color(p.muted));
    ui.add_space(10.0);
}

pub fn section_title(ui: &mut Ui, text: &str) {
    let p = pal(ui);
    ui.label(RichText::new(text.to_uppercase()).size(12.0).strong().color(p.muted));
    ui.add_space(4.0);
}

/// Fereastră peste aplicație, cu aspectul paginilor: titlu la stânga, conținut pe carduri, restul
/// estompat. Se închide din ✕, cu Esc sau cu un click în afara ei. Întoarce `false` la închidere.
pub fn dialog(ctx: &egui::Context, title: &str, close_tip: &str, size: egui::Vec2, add: impl FnOnce(&mut Ui)) -> bool {
    const MARGIN: i8 = 20;
    let p = crate::theme::palette(ctx);
    let room = ctx.content_rect().size() - egui::Vec2::splat(2.0 * MARGIN as f32 + 32.0);
    let size = size.min(room);
    let frame = egui::Frame::new().fill(p.bg).stroke(Stroke::new(1.0, p.border_strong)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(MARGIN));
    let modal = egui::Modal::new(egui::Id::unique(title)).frame(frame).show(ctx, |ui| {
        ui.set_width(size.x);
        ui.set_max_height(size.y);
        let closed = ui
            .horizontal(|ui| {
                ui.label(RichText::new(title).size(21.0).strong().color(p.ink));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    icon_button(ui, close_tip, |pt, r, col, _bg| {
                        let r = egui::Rect::from_center_size(r.center(), egui::Vec2::splat(10.0));
                        pt.line_segment([r.left_top(), r.right_bottom()], Stroke::new(1.5, col));
                        pt.line_segment([r.right_top(), r.left_bottom()], Stroke::new(1.5, col));
                    })
                    .clicked()
                })
                .inner
            })
            .inner;
        ui.add_space(8.0);
        add(ui);
        closed
    });
    !(modal.inner || modal.should_close())
}

/// Eticheta unui câmp; întoarce id-ul ei, pentru a lega câmpul de etichetă (accesibilitate).
fn field_label(ui: &mut Ui, label: &str, tooltip: Option<&str>, computed: bool) -> egui::Id {
    let p = pal(ui);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let id = ui.label(sym_job(label, egui::FontId::proportional(13.0), p.ink2)).id;
        if computed {
            let text = ui.ctx().data(|d| d.get_temp::<&'static str>(egui::Id::NULL.with("computed_label"))).unwrap_or("calculat");
            ui.label(RichText::new(text).size(12.0).color(p.muted).italics());
        }
        if let Some(tip) = tooltip {
            help_icon(ui, tip);
        }
        id
    })
    .inner
}

/// Bulină cu „?” (ajutor): la hover apare imediat explicația.
fn help_icon(ui: &mut Ui, tip: &str) {
    let p = pal(ui);
    // `click` o face focusabilă cu Tab; explicația apare și când are focus, nu doar la hover.
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
    let hot = resp.hovered() || resp.has_focus();
    let c = rect.center();
    let (line, fill) = if hot { (p.accent, p.accent_soft) } else { (p.muted, Color32::TRANSPARENT) };
    ui.painter().circle(c, 8.5, fill, Stroke::new(1.2, line));
    ui.painter().text(c, egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(12.0), line);
    describe(&resp, egui::Role::Button, tip);
    let resp = resp.on_hover_cursor(egui::CursorIcon::Help);
    let show = |ui: &mut Ui| {
        ui.set_max_width(320.0);
        ui.add(egui::Label::new(RichText::new(tip).size(12.5)).wrap());
    };
    if resp.has_focus() {
        egui::Tooltip::for_widget(&resp).show(show);
    } else {
        resp.on_hover_ui(show);
    }
}

fn unit_suffix(ui: &mut Ui, unit: Option<&str>) {
    if let Some(u) = unit {
        ui.label(RichText::new(unit_text(ui.ctx(), u)).monospace().size(12.0).color(pal(ui).muted));
    }
}

/// Câmp numeric etichetat, pentru valori pozitive sau zero. Textul tastat e păstrat cât timp câmpul are focus,
/// deci se pot introduce valori intermediare ca „0,” sau „-”. Întoarce `true`
/// când valoarea s-a schimbat.
pub fn num_field(ui: &mut Ui, label: &str, value: &mut f64, unit: Option<&str>, tooltip: Option<&str>) -> bool {
    labelled_number(ui, label, value, unit, tooltip, false)
}

/// Ca [`num_field`], pentru date opționale: 0 înseamnă necompletat și se arată ca „—”.
pub fn num_field_optional(ui: &mut Ui, label: &str, value: &mut f64, unit: Option<&str>) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        let label_id = field_label(ui, label, None, false);
        changed = num_input_labelled(ui, egui::Id::unique(("num", label)).with(ui.scope_id()), value, unit, Some(label_id), false, true);
    });
    changed
}

/// Ca [`num_field`], pentru mărimi care pot fi și negative (cote, rata de creștere).
pub fn num_field_signed(ui: &mut Ui, label: &str, value: &mut f64, unit: Option<&str>, tooltip: Option<&str>) -> bool {
    labelled_number(ui, label, value, unit, tooltip, true)
}

fn labelled_number(ui: &mut Ui, label: &str, value: &mut f64, unit: Option<&str>, tooltip: Option<&str>, signed: bool) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        let label_id = field_label(ui, label, tooltip, false);
        changed = num_input_labelled(ui, egui::Id::unique(("num", label)).with(ui.scope_id()), value, unit, Some(label_id), signed, false);
    });
    changed
}

/// Doar căsuța numerică (fără etichetă), pentru tabele.
pub fn num_input(ui: &mut Ui, id: egui::Id, value: &mut f64) -> bool {
    num_input_labelled(ui, id, value, None, None, false, false)
}

fn num_input_labelled(ui: &mut Ui, id: egui::Id, value: &mut f64, unit: Option<&str>, label: Option<egui::Id>, signed: bool, blank_zero: bool) -> bool {
    let unit = unit.map(|u| unit_text(ui.ctx(), u));
    let unit = unit.as_deref();
    let parse = |s: &str| parse_decimal(s).filter(|v| signed || *v >= 0.0);
    let buf_id = id.with("buf");
    let edit_id = id.with("edit");
    let focused = ui.memory(|m| m.has_focus(edit_id));
    let shown = || if blank_zero && *value == 0.0 { String::new() } else { display_num(*value) };
    let mut buf = if focused { ui.data(|d| d.get_temp::<String>(buf_id)).unwrap_or_else(shown) } else { shown() };
    let width = ui.available_width().max(50.0);
    let right = unit.map_or(8, |u| (u.chars().count() as f32 * 7.5 + 18.0) as i8);
    let mut resp = ui.add(
        TextEdit::singleline(&mut buf)
            .hint_text(if blank_zero { "—" } else { "" })
            .id(edit_id)
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(width)
            .margin(Margin { left: 8, right, top: 4, bottom: 4 })
            .font(egui::TextStyle::Monospace),
    );
    if let Some(u) = unit {
        ui.painter().text(resp.rect.right_center() - egui::vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, u, egui::FontId::monospace(12.0), pal(ui).muted);
    }
    if let Some(l) = label {
        resp = resp.labelled_by(l);
    }
    // Text care nu e (încă) un număr: contur roșu + mesaj; rămâne ultima valoare bună.
    let t_trim = buf.trim();
    let t_empty = t_trim.is_empty();
    let intermediate = matches!(t_trim, "-" | "+" | "." | "," | "-." | "-,");
    let invalid = !t_trim.is_empty() && !intermediate && parse(&buf).is_none();
    let (msg_key, fallback) = if parse_decimal(&buf).is_some() { ("negative_number_msg", "Valoarea nu poate fi negativă") } else { ("invalid_number_msg", "Introduceți un număr") };
    if invalid {
        let p = pal(ui);
        ui.painter().rect_stroke(resp.rect, CornerRadius::same(7), Stroke::new(1.5, p.danger), egui::StrokeKind::Inside);
        if label.is_some() {
            let msg = ui.ctx().data(|d| d.get_temp::<&'static str>(egui::Id::NULL.with(msg_key))).unwrap_or(fallback);
            ui.label(RichText::new(format!("⚠ {msg}")).size(12.0).color(p.danger));
        }
    }
    let mut changed = false;
    if resp.changed() {
        if let Some(v) = parse(&buf) {
            if v != *value {
                *value = v;
                changed = true;
            }
        }
    }
    if resp.lost_focus() && t_empty && *value != 0.0 {
        *value = 0.0;
        changed = true;
    }
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(buf_id, buf));
    } else {
        ui.data_mut(|d| d.remove::<String>(buf_id));
    }
    changed
}

pub fn text_field(ui: &mut Ui, label: &str, value: &mut String, hint: &str) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        let label_id = field_label(ui, label, None, false);
        changed = ui.add(TextEdit::singleline(value).align(egui::Align2::LEFT_CENTER).hint_text(hint).desired_width(ui.available_width())).labelled_by(label_id).changed();
    });
    changed
}

/// Listă derulantă: `options` = (valoare stocată, text afișat).
pub fn combo(ui: &mut Ui, label: &str, value: &mut String, options: &[(String, String)]) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        let label_id = field_label(ui, label, None, false);
        changed = combo_labelled(ui, egui::Id::unique(("combo", label)).with(ui.scope_id()), value, options, ui.available_width(), Some(label_id));
    });
    changed
}

pub fn combo_input(ui: &mut Ui, id: egui::Id, value: &mut String, options: &[(String, String)], width: f32) -> bool {
    combo_labelled(ui, id, value, options, width, None)
}

/// Listă derulantă legată de eticheta ei (`label`), pentru cititoarele de ecran.
pub fn combo_labelled(ui: &mut Ui, id: egui::Id, value: &mut String, options: &[(String, String)], width: f32, label: Option<egui::Id>) -> bool {
    let shown = options.iter().find(|(v, _)| v == value).map(|(_, d)| d.clone()).unwrap_or_else(|| value.clone());
    let mut changed = false;
    let resp = egui::ComboBox::from_id_salt(id).selected_text(shown).width(width).wrap_mode(egui::TextWrapMode::Truncate).show_ui(ui, |ui| {
        for (v, d) in options {
            if ui.selectable_label(value == v, d).clicked() && value != v {
                *value = v.clone();
                changed = true;
            }
        }
    });
    if let Some(l) = label {
        let _ = resp.response.labelled_by(l);
    }
    changed
}

/// Câmp calculat, doar pentru citire.
pub fn computed_field(ui: &mut Ui, label: &str, text: &str, unit: Option<&str>, tooltip: Option<&str>, danger: bool) {
    let p = pal(ui);
    ui.vertical(|ui| {
        field_label(ui, label, tooltip, true);
        egui::Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(7)).inner_margin(Margin::symmetric(8, 0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().interact_size.y = 26.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new(if danger { format!("⚠ {text}") } else { text.to_string() }).monospace().color(if danger { p.danger } else { p.ink2 }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| unit_suffix(ui, unit));
            });
        });
    });
}

#[derive(Clone, Copy, PartialEq)]
pub enum CardSize {
    Normal,
    Large,
}

/// Un rezultat: denumirea, simbolul din formule (opțional) și valoarea cu două zecimale;
/// precizia completă rămâne în formule.
pub fn result_card(ui: &mut Ui, label: &str, symbol: &str, value: f64, unit: &str, primary: bool, size: CardSize) {
    let p = pal(ui);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(sym_job(label, egui::FontId::proportional(13.0), p.ink2));
        ui.horizontal(|ui| {
            let base = if size == CardSize::Large { 28.0 } else { 19.0 };
            let sz = if primary { base + 3.0 } else { base };
            ui.label(RichText::new(fmt(value, 2)).monospace().size(sz).color(if primary { p.accent } else { p.ink }));
            if value.is_finite() {
                ui.label(RichText::new(unit_text(ui.ctx(), unit)).size(12.0).color(p.muted));
            }
        });
        if !symbol.is_empty() {
            ui.label(sym_job(symbol, egui::FontId::monospace(12.0), p.muted));
        }
    });
}

/// Mesaj de îndrumare cu un buton de acțiune; întoarce `true` la click.
pub fn guide_banner(ui: &mut Ui, title: &str, hint: &str, button: &str) -> bool {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.accent_soft)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).color(p.ink));
                    ui.label(RichText::new(hint).size(12.5).color(p.muted));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| primary_button(ui, button).clicked()).inner
            })
            .inner
        })
        .inner
}

/// Rând de taburi; întoarce tabul ales, dacă s-a schimbat.
pub fn tabs(ui: &mut Ui, labels: &[&str], selected: usize) -> Option<usize> {
    let p = pal(ui);
    let mut out = None;
    ui.horizontal(|ui| {
        for (i, label) in labels.iter().enumerate() {
            let on = i == selected;
            let text = RichText::new(*label).strong().color(if on { p.accent } else { p.muted });
            if ui.add(egui::Button::new(text).fill(if on { p.accent_soft } else { Color32::TRANSPARENT }).stroke(Stroke::NONE)).clicked() && !on {
                out = Some(i);
            }
        }
    });
    out
}

/// Secțiune pliabilă din bara laterală.
pub fn fold(ui: &mut Ui, id: &str, title: &str, open: bool, add: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    let text = RichText::new(title.to_uppercase()).size(12.0).strong().color(p.muted);
    egui::CollapsingHeader::new(text).id_salt(id).default_open(open).show_unindented(ui, add);
}

/// Un pas din bara de sus: cercul cu starea (număr = necompletat, ✓ = completat, ! = de
/// verificat; plin = pasul curent), numele dedesubt și linia spre pasul următor.
pub struct StepTab<'a> {
    pub n: usize,
    pub name: Option<&'a str>,
    /// Textul pentru cititoarele de ecran și pentru indiciu.
    pub label: &'a str,
    pub state: StepState,
    pub selected: bool,
    pub last: bool,
}

const STEP_R: f32 = 13.0;

pub fn step_tab(ui: &mut Ui, size: egui::Vec2, s: &StepTab) -> egui::Response {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    // Cercul e la nivelul butoanelor de lângă el; numele coboară sub rând, tot în zona de click.
    let c = rect.center();
    let hit = egui::Rect::from_min_max(egui::pos2(rect.left(), c.y - STEP_R - 6.0), egui::pos2(rect.right(), c.y + STEP_R + 24.0));
    let resp = ui.interact(hit, ui.scope_id().with(("step", s.n)), egui::Sense::click());
    let line = Stroke::new(1.0, p.border_strong);
    let gap = STEP_R + 5.0;
    if s.n > 1 {
        ui.painter().line_segment([egui::pos2(rect.left(), c.y), egui::pos2(c.x - gap, c.y)], line);
    }
    if !s.last {
        ui.painter().line_segment([egui::pos2(c.x + gap, c.y), egui::pos2(rect.right(), c.y)], line);
    }
    let (tone, soft, mark) = match s.state {
        StepState::Empty => (p.muted, p.panel, s.n.to_string()),
        StepState::Done => (p.accent, p.accent_soft, "✓".to_string()),
        StepState::Warning => (p.warning, p.warning_soft, "!".to_string()),
    };
    // Pasul curent: cerc plin, cu numărul lui sau cu semnul de avertizare.
    let (fill, ring, fg, mark) = if s.selected {
        let fill = if s.state == StepState::Warning { p.warning } else { p.accent };
        (fill, fill, p.accent_fg, if s.state == StepState::Warning { mark } else { s.n.to_string() })
    } else {
        (if resp.hovered() { p.panel2 } else { soft }, if s.state == StepState::Empty { p.field } else { tone }, tone, mark)
    };
    let medium = egui::FontFamily::Name("Medium".into());
    ui.painter().circle(c, STEP_R, fill, Stroke::new(1.5, ring));
    ui.painter().text(c, egui::Align2::CENTER_CENTER, mark, egui::FontId::new(13.0, medium.clone()), fg);
    if let Some(name) = s.name {
        let (font, color) = if s.selected { (egui::FontId::new(13.0, medium), p.ink) } else { (egui::FontId::proportional(13.0), if resp.hovered() { p.ink } else { p.muted }) };
        ui.painter().text(egui::pos2(c.x, c.y + STEP_R + 6.0), egui::Align2::CENTER_TOP, name, font, color);
    }
    describe(&resp, egui::Role::Button, s.label);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(s.label)
}

/// Lățimea celui mai lung nume de pas, cu tot cu spațiul dintre nume.
pub fn step_name_width(ui: &Ui, names: &[&str]) -> f32 {
    let font = egui::FontId::new(13.0, egui::FontFamily::Name("Medium".into()));
    names.iter().map(|t| ui.painter().layout_no_wrap((*t).into(), font.clone(), Color32::WHITE).size().x).fold(0.0, f32::max) + 8.0
}

/// Valoare centrată (etichetă deasupra, număr dedesubt), pentru tablouri de sinteză.
/// O valoare lipsă (`None`) se afișează ca „-”.
pub fn metric_centered(ui: &mut Ui, label: &str, value: impl Into<Option<f64>>, unit: &str, decimals: usize) {
    let p = pal(ui);
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.label(RichText::new(label).size(12.0).color(p.muted));
        let mut job = egui::text::LayoutJob::default();
        let value = value.into();
        job.append(&value.map_or("-".into(), |v| fmt(v, decimals)), 0.0, egui::text::TextFormat::simple(egui::FontId::monospace(22.0), p.ink));
        if value.is_some() && !unit.is_empty() {
            job.append(&unit_text(ui.ctx(), unit), 5.0, egui::text::TextFormat::simple(egui::FontId::proportional(12.0), p.muted));
        }
        ui.label(job);
    });
}

/// Buton plat pe toată lățimea disponibilă (paleta laterală); cel selectat are fundal discret.
pub fn tool_button_w(ui: &mut Ui, text: &str, selected: bool) -> egui::Response {
    let p = pal(ui);
    let txt = RichText::new(text).size(12.5).color(if selected { p.ink } else { p.ink2 });
    let b = egui::Button::new(txt).corner_radius(CornerRadius::same(6));
    let size = egui::vec2(ui.available_width(), 26.0);
    if selected {
        ui.add_sized(size, b.fill(p.accent_soft).stroke(Stroke::NONE))
    } else {
        ui.add_sized(size, b.fill(p.panel2).stroke(Stroke::NONE))
    }
}

/// Instrument din bara de lângă desen: doar pictograma; numele îl citesc cititoarele de ecran.
pub fn tool_icon(ui: &mut Ui, name: &str, selected: bool, icon: impl FnOnce(&egui::Painter, egui::Pos2, Color32)) -> egui::Response {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(32.0, 30.0), egui::Sense::click_and_drag());
    let fill = if selected {
        p.accent_soft
    } else if resp.hovered() {
        p.border
    } else {
        p.panel2
    };
    ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    icon(ui.painter(), rect.center(), if selected { p.accent } else { p.ink2 });
    describe(&resp, egui::Role::Button, name);
    resp
}

/// Celulă de tabel cu lățime fixă, aliniată la dreapta (cifrele se citesc pe coloană).
pub fn right_cell(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    let height = ui.spacing().interact_size.y;
    ui.allocate_ui_with_layout(egui::vec2(width, height), Layout::right_to_left(Align::Center), |ui| {
        ui.set_min_width(width);
        add(ui);
    });
}

/// Buton pătrat cu pictogramă desenată de `icon` (painter, dreptunghi, culoare, fundal), cu fundal discret.
pub fn icon_button(ui: &mut Ui, tip: &str, icon: impl FnOnce(&egui::Painter, egui::Rect, Color32, Color32)) -> egui::Response {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 30.0), egui::Sense::click());
    let fill = if resp.hovered() { p.accent_soft } else { p.panel2 };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    icon(ui.painter(), rect, if resp.hovered() { p.accent } else { p.ink2 }, fill);
    describe(&resp, egui::Role::Button, tip);
    resp.on_hover_text(tip)
}

/// Pictograma temei: soare (în dark, ca să treci la light) sau lună (în light), desenate cu
/// culorile temei curente.
pub fn paint_theme_icon(p: &egui::Painter, r: egui::Rect, col: Color32, bg: Color32, dark: bool) {
    let c = r.center();
    if dark {
        p.circle_filled(c, 3.6, col);
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            let (s, co) = a.sin_cos();
            p.line_segment([c + egui::vec2(co, s) * 6.2, c + egui::vec2(co, s) * 8.2], Stroke::new(1.4, col));
        }
    } else {
        p.circle_filled(c, 6.2, col);
        p.circle_filled(c + egui::vec2(3.2, -2.6), 5.4, bg);
    }
}

/// „✕” care cere confirmare: primul click îl face „Confirmă ștergerea” (3 secunde), al doilea șterge.
pub fn confirm_delete(ui: &mut Ui, id: egui::Id, tip: &str, confirm_text: &str) -> bool {
    let p = pal(ui);
    let now = ui.input(|i| i.time);
    let armed_at = ui.data(|d| d.get_temp::<f64>(id));
    let armed = armed_at.is_some_and(|t| now - t < 3.0);
    if armed_at.is_some() && !armed {
        ui.data_mut(|d| d.remove::<f64>(id));
    }
    let text = if armed { RichText::new(confirm_text).size(12.0).color(Color32::WHITE) } else { RichText::new("✕").color(p.muted) };
    let mut b = egui::Button::new(text);
    b = if armed { b.fill(p.danger).stroke(Stroke::NONE) } else { b.frame(false) };
    let r = ui.add(b);
    describe(&r, egui::Role::Button, if armed { confirm_text } else { tip });
    let r = r.on_hover_text(tip);
    if armed {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    }
    if r.clicked() {
        if armed {
            ui.data_mut(|d| d.remove::<f64>(id));
            return true;
        }
        ui.data_mut(|d| d.insert_temp(id, now));
    }
    false
}

pub fn primary_button(ui: &mut Ui, text: &str) -> egui::Response {
    let p = pal(ui);
    ui.add(egui::Button::new(RichText::new(text).color(p.accent_fg).strong()).fill(p.accent).stroke(Stroke::NONE).corner_radius(CornerRadius::same(8)))
}

pub fn secondary_button(ui: &mut Ui, text: &str) -> egui::Response {
    let p = pal(ui);
    ui.add(egui::Button::new(RichText::new(text).color(p.ink2)).fill(p.panel).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(8)))
}

pub fn danger_button(ui: &mut Ui, text: &str, armed: bool) -> egui::Response {
    let p = pal(ui);
    let (fg, bg) = if armed { (Color32::WHITE, p.danger) } else { (p.ink2, p.panel2) };
    ui.add(egui::Button::new(RichText::new(text).color(fg).size(12.5)).fill(bg).stroke(Stroke::NONE))
}

/// `n` coloane egale care trec pe mai multe rânduri când una ar fi mai îngustă de `min_w`.
/// Conținutul primește mereu `n` zone, ca la `Ui::columns`. Înălțimea rândurilor vine din
/// trecerea anterioară; când se schimbă, cadrul se reface pe loc.
pub fn cols<R>(ui: &mut Ui, n: usize, min_w: f32, add: impl FnOnce(&mut [Ui]) -> R) -> R {
    let gap = ui.spacing().item_spacing.x;
    let avail = ui.available_width();
    let mut k = (((avail + gap) / (min_w + gap)).floor() as usize).clamp(1, n);
    if n == 4 && k == 3 {
        k = 2; // 2 + 2 arată mai ordonat decât 3 + 1
    }
    if k == n {
        return ui.columns(n, add);
    }
    let rows = n.div_ceil(k);
    let col_w = (avail - gap * (k - 1) as f32) / k as f32;
    let id = ui.next_auto_id().with(("cols", n, k));
    let old: Vec<f32> = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| vec![56.0; rows]);
    let top = ui.cursor().min;
    let row_top = |heights: &[f32], row: usize| heights[..row].iter().map(|h| h + gap).sum::<f32>();
    let mut zones: Vec<Ui> = (0..n)
        .map(|i| {
            let min = top + egui::vec2((i % k) as f32 * (col_w + gap), row_top(&old, i / k));
            let rect = egui::Rect::from_min_size(min, egui::vec2(col_w, f32::INFINITY));
            let mut zone = ui.new_child(egui::UiBuilder::new().id_salt(("zone", i)).max_rect(rect).layout(Layout::top_down_justified(Align::LEFT)));
            zone.set_width(col_w);
            zone
        })
        .collect();
    let out = add(&mut zones);
    let new: Vec<f32> = zones.chunks(k).map(|row| row.iter().map(|z| z.min_rect().height()).fold(0.0, f32::max)).collect();
    let height = row_top(&new, rows) - gap;
    if new.iter().zip(&old).any(|(a, b)| (a - b).abs() > 0.5) {
        ui.data_mut(|d| d.insert_temp(id, new));
        ui.ctx().request_discard("înălțimea rândurilor");
    }
    ui.allocate_rect(egui::Rect::from_min_size(top, egui::vec2(avail, height)), egui::Sense::hover());
    out
}

/// O coloană îngustă (care editează `state`) lângă conținutul principal (care îl citește); în
/// ferestre mici, deasupra lui.
pub fn split<S>(ui: &mut Ui, side_w: f32, state: &mut S, side: impl FnOnce(&mut Ui, &mut S), main: impl FnOnce(&mut Ui, &S)) {
    if ui.available_width() < side_w + 480.0 {
        card(ui, |ui| side(ui, state));
        ui.add_space(12.0);
        main(ui, state);
        return;
    }
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(side_w);
            card(ui, |ui| side(ui, state));
        });
        ui.add_space(12.0);
        ui.vertical(|ui| main(ui, state));
    });
}

/// Conținut centrat cu lățime maximă (echivalentul `max-w-* mx-auto`). Lățimea e „fluidă”:
/// maximul primit se mărește cu 30% (până la 1320), ca să nu sară conținutul când bara laterală
/// se ascunde sau se arată, ci să umple spațiul.
pub fn centered<R>(ui: &mut Ui, max_width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let avail = ui.available_width();
    let w = avail.min((max_width * 1.3).min(1320.0));
    let pad = ((avail - w) / 2.0).max(0.0);
    ui.horizontal_top(|ui| {
        ui.add_space(pad);
        ui.vertical(|ui| {
            ui.set_width(w);
            add(ui)
        })
        .inner
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimals_follow_the_language() {
        set_decimal_comma(true);
        assert_eq!((fmt(12.5, 2), display_num(0.15)), ("12,50".into(), "0,15".into()));
        assert_eq!(local_decimals("3.6 × 1 × 5. Gata"), "3,6 × 1 × 5. Gata");
        assert_eq!(parse_decimal(&display_num(0.15)), Some(0.15));
        set_decimal_comma(false);
        assert_eq!(fmt(12.5, 2), "12.50");
    }

    #[test]
    fn symbols_get_subscripts() {
        let job = sym_job("Q_n_zi_med = Q'_IC (K_or,p), gata_", egui::FontId::proportional(12.0), Color32::BLACK);
        assert_eq!(job.text, "Qn,zi,med = Q'IC (Kor,p), gata_");
    }

    #[test]
    fn decimal_parsing_accepts_comma() {
        assert_eq!(parse_decimal("1,5"), Some(1.5));
        assert_eq!(parse_decimal(" 0.15 "), Some(0.15));
        assert_eq!(parse_decimal("0,"), Some(0.0));
        assert_eq!(parse_decimal(""), None);
        assert_eq!(parse_decimal("abc"), None);
        assert_eq!(display_num(120.0), "120");
        assert_eq!(display_num(0.00000131), "0.00000131");
    }
}

#[cfg(test)]
mod glyph_tests {
    use eframe::egui;

    /// Toate caracterele non-ASCII din sursele UI și din traduceri trebuie să
    /// existe în fonturile încărcate (altfel apar pătrățele „tofu”).
    #[test]
    fn all_ui_characters_have_glyphs() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut out = ctx.run_ui(Default::default(), |_| {});
        out.textures_delta.clear();
        let sources = [
            include_str!("app.rs"),
            include_str!("steps.rs"),
            include_str!("canvas.rs"),
            include_str!("network_ui.rs"),
            include_str!("charts.rs"),
            include_str!("map_ui.rs"),
            include_str!("view3d.rs"),
            include_str!("widgets.rs"),
            include_str!("../../../assets/locales/ro.json"),
            include_str!("../../../assets/locales/en.json"),
        ];
        let mut chars: Vec<char> = sources.iter().flat_map(|s| s.chars()).filter(|c| !c.is_ascii()).collect();
        chars.sort();
        chars.dedup();
        let missing: String = ctx.fonts_mut(|f| {
            let prop = egui::FontId::proportional(14.0);
            let mono = egui::FontId::monospace(14.0);
            chars.iter().filter(|c| !f.has_glyph(&prop, **c) || !f.has_glyph(&mono, **c)).collect()
        });
        assert!(missing.is_empty(), "lipsesc glife pentru: {missing}");
    }
}

#[cfg(test)]
mod interaction_tests {
    use egui_kittest::{kittest::Queryable, Harness};

    #[test]
    fn typing_comma_decimal_updates_value() {
        let mut h = Harness::new_ui_state(
            |ui, v: &mut f64| {
                super::num_field(ui, "Debit", v, Some("l/s"), None);
            },
            0.0_f64,
        );
        let input = h.get_by_role(egui::accesskit::Role::TextInput);
        input.focus();
        input.type_text("1,5");
        h.run();
        assert_eq!(*h.state(), 1.5, "0 + „1,5” tastat → 01,5 = 1.5");
    }
}

#[cfg(test)]
mod a11y_tests {
    use egui_kittest::{kittest::Queryable, Harness};

    #[test]
    fn invalid_number_shows_an_inline_message() {
        let mut h = Harness::new_ui_state(
            |ui, v: &mut f64| {
                super::num_field(ui, "Debit", v, Some("l/s"), None);
            },
            0.0_f64,
        );
        let input = h.get_by_role(egui::accesskit::Role::TextInput);
        input.focus();
        input.type_text("abc");
        h.run();
        assert!(h.query_by_label_contains("Introduceți un număr").is_some(), "lipsește mesajul de eroare lângă câmp");
    }

    #[test]
    fn negative_numbers_are_refused_only_where_they_make_no_sense() {
        for (signed, expected) in [(false, 7.0), (true, -5.0)] {
            let mut h = Harness::new_ui_state(
                |ui, v: &mut f64| {
                    super::labelled_number(ui, "Locuitori", v, None, None, signed);
                },
                7.0_f64,
            );
            let input = h.get_by_role(egui::accesskit::Role::TextInput);
            input.focus();
            h.run();
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            h.get_by_role(egui::accesskit::Role::TextInput).type_text("-5");
            h.run();
            assert_eq!(*h.state(), expected);
            assert_eq!(h.query_by_label_contains("negativă").is_some(), !signed);
        }
    }
}
