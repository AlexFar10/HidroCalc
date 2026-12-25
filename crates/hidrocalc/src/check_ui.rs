//! Cardul „Verificarea rețelei” (pașii 8 și 9): avertismente, presiuni la noduri, traseul critic.

use crate::i18n::I18n;
use crate::widgets::{self as w, fmt, pal};
use eframe::egui::{self, RichText, Ui};
use hidro_core::check::{check_network, FlowBalance, NetworkCheck, MH2O_PER_BAR};
use hidro_core::model::ProjectData;
use hidro_core::pipeline::ProjectResults;

/// Avertismentele, cele grave primele: (text, grav).
pub fn messages(t: &I18n, c: &NetworkCheck) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    if !c.oversized.is_empty() {
        out.push((t.tf("check.oversized", &[("names", &c.oversized.join(", "))]), true));
    }
    if !c.unconnected.is_empty() {
        out.push((t.tf("check.unconnected", &[("names", &c.unconnected.join(", "))]), true));
    }
    let below = c.below_minimum();
    if below > 0 {
        let names: Vec<&str> = c.nodes.iter().filter(|n| n.ok() == Some(false)).map(|n| n.name.as_str()).collect();
        out.push((t.tf("check.lowPressure", &[("count", &below.to_string()), ("total", &c.nodes.len().to_string()), ("names", &names.join(", "))]), true));
    }
    let short_of_hydrants = c.hydrants < c.fires;
    if short_of_hydrants {
        out.push((t.tf("check.hydrants", &[("have", &c.hydrants.to_string()), ("need", &c.fires.to_string())]), false));
    }
    let flows = [("in", fmt(c.q_in, 2)), ("need", fmt(c.q_needed, 2))];
    let flows: Vec<(&str, &str)> = flows.iter().map(|(k, v)| (*k, v.as_str())).collect();
    match c.balance() {
        FlowBalance::Ok => {}
        FlowBalance::TooHigh => out.push((t.tf("check.flowHigh", &flows), false)),
        FlowBalance::TooLow => {
            let mut msg = t.tf("check.flowLow", &flows);
            // Cât ar trebui adăugat la debitul distribuit, dacă doar consumul lipsește.
            if let Some(extra) = missing_linear_flow(c) {
                msg = format!("{msg} {}", t.tf("check.flowLowHint", &[("extra", &fmt(extra, 5))]));
            }
            out.push((msg, false));
        }
    }
    if !c.reservoir_ready {
        out.push((t.t("check.reservoirMissing").to_string(), false));
    }
    let missing = c.missing_elevations();
    if missing > 0 {
        out.push((t.tf("check.elevationsMissing", &[("count", &missing.to_string()), ("total", &c.nodes.len().to_string())]), false));
    }
    out
}

/// Cât lipsește din debitul distribuit al fiecărui tronson [l/s·m] ca rețeaua să primească
/// Q_dim; `None` dacă debitul e destul sau dacă lipsesc hidranți.
fn missing_linear_flow(c: &NetworkCheck) -> Option<f64> {
    (c.balance() == FlowBalance::TooLow && c.hydrants >= c.fires && c.total_length > 0.0).then_some((c.q_needed - c.q_in) / c.total_length)
}

/// Nu desenează nimic dacă rețeaua nu are tronsoane. Întoarce debitul distribuit de adăugat,
/// dacă utilizatorul a cerut completarea lui.
pub fn card(ui: &mut Ui, t: &I18n, p: &ProjectData, r: &ProjectResults) -> Option<f64> {
    let mut fill = None;
    if p.network_sections.is_empty() {
        return fill;
    }
    let pl = pal(ui);
    let c = check_network(p, r);
    w::card(ui, |ui| {
        ui.label(RichText::new(t.t("check.title")).strong());
        ui.label(RichText::new(t.t("check.hint")).size(12.0).color(pl.muted));
        ui.add_space(6.0);
        for (text, danger) in messages(t, &c) {
            w::alert(ui, &text, danger);
            ui.add_space(6.0);
        }
        if let Some(extra) = missing_linear_flow(&c) {
            if w::secondary_button(ui, t.t("check.fillFlow")).on_hover_text(t.t("check.fillFlowTip")).clicked() {
                fill = Some(extra);
            }
            ui.add_space(6.0);
        }
        if c.all_ok() {
            ui.label(RichText::new(t.t("check.allOk")).strong().color(pl.accent));
            ui.add_space(4.0);
        }
        if let Some(path) = &c.critical {
            let text = t.tf("check.critical", &[("path", &path.names.join(" → ")), ("loss", &fmt(path.head_loss, 2))]);
            ui.add(egui::Label::new(RichText::new(text).size(12.5)).wrap());
            ui.add_space(6.0);
        }
        table(ui, t, &c);
    });
    fill
}

/// Rezumatul verificării, lângă desen; întoarce `true` la click (cererea de detalii).
/// `error` = calculul rețelei nu a reușit.
pub fn summary(ui: &mut Ui, t: &I18n, p: &ProjectData, r: &ProjectResults, error: Option<String>) -> bool {
    let pl = pal(ui);
    let mut list: Vec<(String, bool)> = match error {
        Some(e) => vec![(e, true)],
        None => messages(t, &check_network(p, r)),
    };
    if hidro_core::schema::table_is_stale(&p.network_schema, &p.network_sections, crate::canvas::scale_ratio(p)) {
        list.insert(0, (t.t("check.tableStale").to_string(), false));
    }
    let (text, fg, bg) = match list.len() {
        0 => (t.t("check.summaryOk").to_string(), pl.accent, pl.accent_soft),
        n => {
            let text = if n == 1 { t.t("check.summaryOne").to_string() } else { t.tf("check.summaryMany", &[("n", &n.to_string())]) };
            let (fg, bg) = if list.iter().any(|(_, danger)| *danger) { (pl.danger, pl.danger_soft) } else { (pl.warning, pl.warning_soft) };
            (text, fg, bg)
        }
    };
    let button = egui::Button::new(RichText::new(text).size(13.0).color(fg)).fill(bg).stroke(egui::Stroke::new(1.0, fg));
    let resp = ui.add(button).on_hover_ui(|ui| {
        ui.set_max_width(420.0);
        for (m, _) in &list {
            ui.add(egui::Label::new(RichText::new(format!("• {m}")).size(12.5)).wrap());
        }
        ui.label(RichText::new(t.t("check.summaryTip")).size(12.0).color(pl.muted));
    });
    resp.clicked()
}

/// Id-urile tronsoanelor de arătat cu roșu pe desen: presiune prea mică, viteză sau diametru
/// nepotrivit, nelegate la rezervor.
pub fn problem_sections(p: &ProjectData, r: &ProjectResults) -> std::collections::HashSet<String> {
    let c = check_network(p, r);
    let bad = p.network_sections.iter().zip(&c.nodes).filter(|(s, n)| s.needs_attention() || n.ok() == Some(false) || c.unconnected.contains(&s.name));
    bad.map(|(s, _)| s.id.clone()).collect()
}

fn table(ui: &mut Ui, t: &I18n, c: &NetworkCheck) {
    let pl = pal(ui);
    let id = ui.scope_id().with("pressures");
    egui::ScrollArea::horizontal().id_salt(id).auto_shrink([false, true]).show(ui, |ui| {
        egui::Grid::new(id).striped(true).spacing([18.0, 4.0]).show(ui, |ui| {
            for k in ["colSection", "colCotaDownVal", "colHPiezDown", "colPressureDown", "colPressureDownBar", "colHnec", "colVerification"] {
                let label = ui.label(RichText::new(t.t(&format!("step8.{k}"))).size(12.0).strong().color(pl.muted));
                if k != "colSection" {
                    label.on_hover_text(t.t(&format!("step8.{k}Tip")));
                }
            }
            ui.end_row();
            for n in &c.nodes {
                let num = |ui: &mut Ui, v: Option<f64>| ui.label(RichText::new(v.map_or("-".into(), |v| fmt(v, 2))).monospace().color(pl.ink2));
                ui.label(RichText::new(&n.name).strong());
                num(ui, n.cota);
                num(ui, n.values.h_piez_down);
                num(ui, n.values.pressure_down);
                num(ui, n.values.pressure_down.map(|v| v / MH2O_PER_BAR));
                num(ui, Some(n.required));
                let (key, color) = match n.ok() {
                    Some(true) => ("step8.ok", pl.accent),
                    Some(false) => ("step8.belowMin", pl.danger),
                    None if n.cota.is_none() => ("step8.noCota", pl.muted),
                    None => ("check.unknown", pl.warning),
                };
                ui.label(RichText::new(t.t(key)).color(color));
                ui.end_row();
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;
    use hidro_core::calculations::network::NetworkSection;
    use hidro_core::pipeline::{compute, compute_network};

    #[test]
    fn filled_flow_balances_the_network() {
        let mut p = ProjectData::default();
        p.consumers.inhabitants = 1500.0;
        for (id, parent) in [("a", None), ("b", Some("a"))] {
            let mut s = NetworkSection::new(id.into(), id.into());
            (s.length, s.has_hydrant, s.q_linear) = (400.0, true, 0.001);
            s.parent_section_id = parent.map(str::to_string);
            p.network_sections.push(s);
        }
        compute_network(&mut p).unwrap();
        let r = compute(&p);
        let extra = missing_linear_flow(&check_network(&p, &r)).expect("debitul e prea mic");
        p.network_sections.iter_mut().for_each(|s| s.q_linear += extra);
        compute_network(&mut p).unwrap();
        let c = check_network(&p, &r);
        assert!((c.q_in - c.q_needed).abs() < 1e-9 && missing_linear_flow(&c).is_none());
    }

    #[test]
    fn oversized_and_low_flow_are_reported_in_both_languages() {
        let mut p = ProjectData::default();
        let mut s = NetworkSection::new("a".into(), "Tr1".into());
        (s.length, s.q_extern) = (100.0, 150.0);
        p.network_sections = vec![s];
        for lang in [Lang::Ro, Lang::En] {
            let t = I18n::new(lang);
            p.network_sections[0].q_extern = 150.0;
            compute_network(&mut p).unwrap();
            let m = messages(&t, &check_network(&p, &compute(&p)));
            assert!(m[0].1 && m[0].0.contains("Tr1"));
            p.network_sections[0].q_extern = 1.0;
            compute_network(&mut p).unwrap();
            let m = messages(&t, &check_network(&p, &compute(&p)));
            assert!(m.iter().any(|(x, _)| x.contains("1.00") && x.contains("5.00")), "bilanțul lipsește: {m:?}");
            assert!(m.iter().all(|(x, _)| !x.contains("{{") && !x.contains("check.")), "{m:?}");
        }
    }
}
