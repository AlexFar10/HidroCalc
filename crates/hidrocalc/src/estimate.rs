//! Pasul 9, secțiunile suplimentare: deviz estimativ (prețuri unitare introduse de utilizator),
//! variante salvate pentru comparare și profilul longitudinal al conductelor.

use crate::i18n::I18n;
use crate::widgets::{self as w, fmt, pal};
use eframe::egui::{self, RichText, Ui};
use hidro_core::calculations::network::NetworkSection;
use hidro_core::export::quantities;
use hidro_core::model::ProjectData;
use hidro_core::pipeline::ProjectResults;
use serde_json::{json, Value};

const PRICES: &str = "unitPrices";
const VARIANTS: &str = "variants";

fn prices(p: &ProjectData) -> serde_json::Map<String, Value> {
    p.network_canvas_settings.get(PRICES).and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Prețul unui articol, după cheia lui stabilă; proiectele vechi îl au după denumire.
fn price_of(prices: &serde_json::Map<String, Value>, it: &quantities::QuantityItem) -> f64 {
    prices.get(&it.key).or_else(|| prices.get(&it.denumire)).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Valoarea totală a devizului (fără TVA), din prețurile salvate.
pub fn total_cost(p: &ProjectData, r: &ProjectResults, t: &I18n) -> f64 {
    let tr = |k: &str, a: &[(&str, &str)]| t.tf(k, a);
    let q = quantities::build(p, &p.network_sections, Some(&r.reservoir), &tr);
    let pr = prices(p);
    q.items.iter().map(|i| i.cantitate * price_of(&pr, i)).sum()
}

/// Deviz estimativ: cantitățile din antemăsurătoare × prețul unitar editabil.
pub fn cost_card(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults) {
    let pl = pal(ui);
    let tr = |k: &str, a: &[(&str, &str)]| t.tf(k, a);
    let q = quantities::build(p, &p.network_sections, Some(&r.reservoir), &tr);
    let mut pr = prices(p);
    let mut changed = false;
    w::card(ui, |ui| {
        ui.label(RichText::new(t.t("estimate.title")).strong());
        ui.label(RichText::new(t.t("estimate.hint")).size(12.0).color(pl.muted));
        ui.add_space(4.0);
        if q.items.is_empty() {
            ui.label(RichText::new(t.t("estimate.empty")).color(pl.muted));
            return;
        }
        let mut total = 0.0;
        egui::ScrollArea::horizontal().id_salt("estimate_grid_scroll").auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("estimate_grid").striped(true).spacing([18.0, 4.0]).show(ui, |ui| {
                for h in ["estimate.item", "estimate.um", "estimate.qty", "estimate.unitPrice", "estimate.value"] {
                    ui.label(RichText::new(t.t(h)).size(12.0).strong().color(pl.muted));
                }
                ui.end_row();
                for it in &q.items {
                    let mut price = price_of(&pr, it);
                    ui.label(RichText::new(&it.denumire).size(12.5));
                    ui.label(RichText::new(&it.um).size(12.0).color(pl.muted));
                    ui.label(RichText::new(fmt(it.cantitate, 2)).monospace());
                    if ui
                        .add(egui::DragValue::new(&mut price).speed(1.0).range(0.0..=1.0e9).min_decimals(0).max_decimals(2).custom_parser(w::parse_decimal))
                        .on_hover_text(t.t("estimate.priceTip"))
                        .changed()
                    {
                        pr.remove(&it.denumire);
                        pr.insert(it.key.clone(), json!(price));
                        changed = true;
                    }
                    let v = it.cantitate * price;
                    total += v;
                    ui.label(RichText::new(fmt(v, 2)).monospace());
                    ui.end_row();
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(t.t("estimate.total")).strong());
            ui.label(RichText::new(format!("{} {}", fmt(total, 2), t.t("estimate.currency"))).monospace().strong().color(pl.accent));
        });
    });
    if changed {
        p.network_canvas_settings.set(PRICES, Value::Object(pr));
    }
}

/// Indicatorii unei variante: lungime, pierdere de sarcină, viteze, tronsoane în afara intervalului, cost.
fn metrics(p: &ProjectData, r: &ProjectResults, t: &I18n) -> Value {
    let secs: &[NetworkSection] = &p.network_sections;
    let v: Vec<f64> = secs.iter().map(|s| s.v_real).filter(|v| *v > 0.0).collect();
    json!({
        "length": secs.iter().map(|s| s.length).sum::<f64>(),
        "criticalLoss": hidro_core::check::check_network(p, r).critical.map(|c| c.head_loss),
        "vMin": v.iter().cloned().fold(f64::MAX, f64::min),
        "vMax": v.iter().cloned().fold(0.0, f64::max),
        "outOfRange": secs.iter().filter(|s| s.needs_attention()).count(),
        "cost": total_cost(p, r, t),
    })
}

/// Variante: se salvează un instantaneu al indicatorilor, apoi se compară în tabel.
pub fn variants_card(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults, name: &mut String) {
    let pl = pal(ui);
    let mut list: Vec<Value> = p.network_canvas_settings.get(VARIANTS).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut changed = false;
    w::card(ui, |ui| {
        ui.label(RichText::new(t.t("variants.title")).strong());
        ui.label(RichText::new(t.t("variants.hint")).size(12.0).color(pl.muted));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(name).hint_text(t.t("variants.nameHint")).desired_width(200.0));
            if w::secondary_button(ui, t.t("variants.save")).clicked() && !p.network_sections.is_empty() {
                let label = if name.trim().is_empty() { format!("{} {}", t.t("variants.default"), list.len() + 1) } else { name.trim().to_string() };
                let mut m = metrics(p, r, t);
                m["name"] = json!(label);
                list.push(m);
                name.clear();
                changed = true;
            }
        });
        if list.is_empty() {
            return;
        }
        ui.add_space(6.0);
        let mut remove = None;
        egui::ScrollArea::horizontal().id_salt("variants_grid_scroll").auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("variants_grid").striped(true).spacing([18.0, 4.0]).show(ui, |ui| {
                for h in ["variants.name", "variants.length", "variants.headloss", "variants.vRange", "variants.outOfRange", "variants.cost", ""] {
                    ui.label(RichText::new(if h.is_empty() { "" } else { t.t(h) }).size(12.0).strong().color(pl.muted));
                }
                ui.end_row();
                let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                for (i, v) in list.iter().enumerate() {
                    ui.label(RichText::new(v.get("name").and_then(Value::as_str).unwrap_or("")).size(12.5));
                    ui.label(RichText::new(format!("{} m", fmt(num(v, "length"), 1))).monospace());
                    // Variantele salvate înainte aveau suma tuturor ramurilor, care nu se poate compara.
                    let loss = v.get("criticalLoss").and_then(Value::as_f64);
                    ui.label(RichText::new(loss.map_or("-".into(), |x| format!("{} m", fmt(x, 3)))).monospace());
                    let vmin = num(v, "vMin");
                    ui.label(RichText::new(format!("{} – {} m/s", fmt(if vmin == f64::MAX { 0.0 } else { vmin }, 2), fmt(num(v, "vMax"), 2))).monospace());
                    let bad = num(v, "outOfRange") as usize;
                    ui.label(RichText::new(bad.to_string()).monospace().color(if bad > 0 { pl.danger } else { pl.ink }));
                    ui.label(RichText::new(fmt(num(v, "cost"), 0)).monospace());
                    if ui.small_button("✕").on_hover_text(t.t("variants.remove")).clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(i) = remove {
            list.remove(i);
            changed = true;
        }
    });
    if changed {
        p.network_canvas_settings.set(VARIANTS, Value::Array(list));
    }
}

/// Profilul longitudinal al traseului critic: terenul și axul conductei, de la rezervor la
/// nodul cel mai dezavantajat (ramurile paralele nu se pot înșira pe aceeași axă).
pub fn profile_card(ui: &mut Ui, t: &I18n, p: &ProjectData, r: &ProjectResults) {
    let pl = pal(ui);
    let depth = hidro_core::export::pipe_depth(p);
    let Some(path) = hidro_core::check::check_network(p, r).critical else { return };
    let mut ground: Vec<(f64, f64)> = Vec::new();
    let mut x = 0.0;
    for s in path.sections.iter().map(|&i| &p.network_sections[i]) {
        if let (Some(a), Some(b)) = (s.cota_up, s.cota_down) {
            ground.push((x, a));
            ground.push((x + s.length, b));
        }
        x += s.length;
    }
    if ground.len() < 2 {
        return;
    }
    w::card(ui, |ui| {
        ui.label(RichText::new(t.t("profile.title")).strong());
        ui.label(RichText::new(t.tf("profile.hint", &[("path", &path.names.join(" → ")), ("d", &fmt(depth, 2))])).size(12.0).color(pl.muted));
        crate::charts::profile(ui, &ground, depth, t.t("profile.ground"), t.t("profile.pipe"), 230.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;

    #[test]
    fn prices_survive_language_and_volume_changes() {
        let (ro, en) = (I18n::new(Lang::Ro), I18n::new(Lang::En));
        let mut p = ProjectData::default();
        let mut s = NetworkSection::new("a".into(), "Tr1".into());
        (s.length, s.q_extern) = (100.0, 2.0);
        p.network_sections = vec![s];
        p.consumers.inhabitants = 500.0;
        hidro_core::pipeline::compute_network(&mut p).unwrap();
        let r = hidro_core::pipeline::compute(&p);
        let tr = |k: &str, a: &[(&str, &str)]| ro.tf(k, a);
        let items = quantities::build(&p, &p.network_sections, Some(&r.reservoir), &tr).items;
        // Un preț salvat de o versiune veche (după denumire) se folosește în continuare.
        p.network_canvas_settings.set(PRICES, json!({ items[0].denumire.clone(): 10.0 }));
        assert!((total_cost(&p, &r, &ro) - items[0].cantitate * 10.0).abs() < 1e-6);

        let by_key: serde_json::Map<String, Value> = items.iter().map(|i| (i.key.clone(), json!(10.0))).collect();
        p.network_canvas_settings.set(PRICES, Value::Object(by_key));
        let total = total_cost(&p, &r, &ro);
        assert!(total > 0.0);
        assert_eq!(total, total_cost(&p, &r, &en));
        p.consumers.inhabitants = 5000.0; // alt volum de rezervor
        assert_eq!(total, total_cost(&p, &hidro_core::pipeline::compute(&p), &ro));
    }
}
