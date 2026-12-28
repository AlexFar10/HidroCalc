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

pub fn prices(p: &ProjectData) -> serde_json::Map<String, Value> {
    p.network_canvas_settings.get(PRICES).and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Prețul unui articol, după cheia lui stabilă; proiectele vechi îl au după denumire.
pub fn price_of(prices: &serde_json::Map<String, Value>, it: &quantities::QuantityItem) -> f64 {
    prices.get(&it.key).or_else(|| prices.get(&it.denumire)).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Valoarea totală a devizului (fără TVA), din prețurile salvate, și câte articole nu au preț.
fn total_cost(p: &ProjectData, r: &ProjectResults, t: &I18n) -> (f64, usize) {
    let tr = |k: &str, a: &[(&str, &str)]| t.tf(k, a);
    let q = quantities::build(p, &p.network_sections, Some(&r.reservoir), &tr);
    let pr = prices(p);
    let unpriced = q.items.iter().filter(|i| price_of(&pr, i) == 0.0).count();
    (q.items.iter().map(|i| i.cantitate * price_of(&pr, i)).sum(), unpriced)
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
        let mut unpriced = 0;
        const NUM_W: f32 = 100.0;
        const GAP: f32 = 18.0;
        // Coloana articolului ia tot ce rămâne, ca tabelul să umple cardul.
        let item_w = (ui.available_width() - 40.0 - 3.0 * NUM_W - 4.0 * GAP).max(200.0);
        egui::ScrollArea::horizontal().id_salt("estimate_grid_scroll").auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("estimate_grid").striped(true).spacing([GAP, 4.0]).show(ui, |ui| {
                for (i, h) in ["estimate.item", "estimate.um", "estimate.qty", "estimate.unitPrice", "estimate.value"].into_iter().enumerate() {
                    let text = RichText::new(t.t(h)).size(12.0).strong().color(pl.muted);
                    match i {
                        0 => {
                            ui.scope(|ui| {
                                ui.set_min_width(item_w);
                                ui.label(text);
                            });
                        }
                        1 => {
                            ui.label(text);
                        }
                        _ => w::right_cell(ui, NUM_W, |ui| {
                            ui.label(text);
                        }),
                    }
                }
                ui.end_row();
                for it in &q.items {
                    let mut price = price_of(&pr, it);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&it.denumire).size(12.5));
                        if it.key == "reservoir" {
                            ui.label(RichText::new(format!("({})", t.t("estimate.roundedUp"))).size(12.0).color(pl.muted));
                        }
                    });
                    ui.label(RichText::new(&it.um).size(12.0).color(pl.muted));
                    w::right_cell(ui, NUM_W, |ui| {
                        ui.label(RichText::new(fmt(it.cantitate, 2)).monospace());
                    });
                    w::right_cell(ui, NUM_W, |ui| {
                        let field = egui::DragValue::new(&mut price)
                            .speed(1.0)
                            .range(0.0..=1.0e9)
                            .custom_formatter(|v, _| if v == 0.0 { "—".into() } else { w::display_num((v * 100.0).round() / 100.0) })
                            .custom_parser(w::parse_decimal);
                        if ui.add_sized([96.0, 32.0], field).on_hover_text(t.t("estimate.priceTip")).changed() {
                            pr.remove(&it.denumire);
                            pr.insert(it.key.clone(), json!(price));
                            changed = true;
                        }
                    });
                    let v = it.cantitate * price;
                    total += v;
                    if price == 0.0 {
                        unpriced += 1;
                    }
                    w::right_cell(ui, NUM_W, |ui| {
                        ui.label(RichText::new(if price == 0.0 { "—".into() } else { fmt(v, 2) }).monospace());
                    });
                    ui.end_row();
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(t.t("estimate.total")).strong());
            if unpriced == q.items.len() {
                ui.label(RichText::new(format!("— ({})", t.t("estimate.totalMissing"))).color(pl.muted));
                return;
            }
            ui.label(RichText::new(format!("{} {}", fmt(total, 2), t.t("estimate.currency"))).monospace().strong().color(pl.accent));
            if unpriced > 0 {
                ui.label(RichText::new(t.tf("estimate.unpriced", &[("n", &unpriced.to_string())])).size(12.0).color(pl.warning));
            }
        });
    });
    if changed {
        p.network_canvas_settings.set(PRICES, Value::Object(pr));
    }
}

/// Ce ține o variantă: tot ce influențează rețeaua și presiunile din ea.
fn snapshot(p: &ProjectData) -> Value {
    let cs = &p.network_canvas_settings;
    json!({
        "networkSections": p.network_sections, "networkSchema": p.network_schema, "networkConstants": p.network_constants,
        "reservoir": p.reservoir, "scaleRatio": cs.get("scaleRatio"), "mapAnchor": cs.map_anchor,
    })
}

/// Readuce rețeaua dintr-o variantă; `false` (și nicio schimbare) dacă datele ei sunt stricate.
fn reopen(p: &mut ProjectData, s: &Value) -> bool {
    fn read<T: serde::de::DeserializeOwned>(s: &Value, k: &str) -> Option<T> {
        serde_json::from_value(s.get(k)?.clone()).ok()
    }
    let (Some(sections), Some(schema), Some(constants), Some(reservoir)) = (read(s, "networkSections"), read(s, "networkSchema"), read(s, "networkConstants"), read(s, "reservoir")) else {
        return false;
    };
    (p.network_sections, p.network_schema, p.network_constants, p.reservoir) = (sections, schema, constants, reservoir);
    for k in ["scaleRatio", "mapAnchor"] {
        p.network_canvas_settings.set(k, s.get(k).cloned().unwrap_or(Value::Null));
    }
    true
}

/// Indicatorii unei variante: lungime, pierdere de sarcină, viteze, tronsoane în afara intervalului, cost.
fn metrics(p: &ProjectData, r: &ProjectResults, t: &I18n) -> Value {
    let secs: &[NetworkSection] = &p.network_sections;
    let v: Vec<f64> = secs.iter().map(|s| s.v_real).filter(|v| *v > 0.0).collect();
    let (cost, unpriced) = total_cost(p, r, t);
    json!({
        "length": secs.iter().map(|s| s.length).sum::<f64>(),
        "criticalLoss": hidro_core::check::check_network(p, r).critical.map(|c| c.head_loss),
        "vMin": v.iter().cloned().fold(f64::MAX, f64::min),
        "vMax": v.iter().cloned().fold(0.0, f64::max),
        "outOfRange": secs.iter().filter(|s| s.needs_attention()).count(),
        "cost": cost,
        "unpriced": unpriced,
    })
}

/// Variante: se salvează rețeaua cu indicatorii ei; se compară în tabel și se pot redeschide.
/// Întoarce `true` dacă s-a deschis alta.
pub fn variants_card(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults, name: &mut String) -> bool {
    let pl = pal(ui);
    let mut list: Vec<Value> = p.network_canvas_settings.get(VARIANTS).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut changed = false;
    let mut open = None;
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
                m["snapshot"] = snapshot(p);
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
            egui::Grid::new("variants_grid").striped(true).spacing([18.0, 10.0]).show(ui, |ui| {
                for h in ["variants.name", "variants.length", "variants.headloss", "variants.vRange", "variants.outOfRange", "variants.cost", "", " "] {
                    ui.label(RichText::new(if h.trim().is_empty() { "" } else { t.t(h) }).size(12.0).strong().color(pl.muted));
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
                    // Un cost cu prețuri lipsă ar părea mai mic decât este.
                    match num(v, "unpriced") as usize {
                        0 => ui.label(RichText::new(fmt(num(v, "cost"), 0)).monospace()),
                        n => {
                            let known = if num(v, "cost") > 0.0 { format!("{} + ", fmt(num(v, "cost"), 0)) } else { String::new() };
                            ui.label(RichText::new(format!("{known}{}", t.tf("variants.unpriced", &[("n", &n.to_string())]))).color(pl.warning)).on_hover_text(t.t("variants.unpricedTip"))
                        }
                    };
                    if v.get("snapshot").is_some() {
                        if w::secondary_button(ui, t.t("variants.open")).on_hover_text(t.t("variants.openTip")).clicked() {
                            open = Some(i);
                        }
                    } else {
                        ui.label(RichText::new("-").color(pl.muted)).on_hover_text(t.t("variants.notOpenable"));
                    }
                    if w::secondary_button(ui, "✕").on_hover_text(t.t("variants.remove")).clicked() {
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
    let mut opened = false;
    if let Some((snap, name)) = open.and_then(|i: usize| list.get(i)).and_then(|v| Some((v.get("snapshot")?.clone(), v.get("name")?.as_str()?.to_string()))) {
        // Rețeaua curentă rămâne ca variantă, dacă nu e deja salvată.
        let current = snapshot(p);
        if !list.iter().any(|v| v.get("snapshot") == Some(&current)) {
            let mut m = metrics(p, r, t);
            m["name"] = json!(t.tf("variants.before", &[("name", &name)]));
            m["snapshot"] = current;
            list.push(m);
            changed = true;
        }
        opened = reopen(p, &snap);
    }
    if changed {
        p.network_canvas_settings.set(VARIANTS, Value::Array(list));
    }
    opened
}

/// Traseul profilului: până la tronsonul ales sau, implicit, cel critic.
pub fn profile_path(p: &ProjectData, r: &ProjectResults, end: Option<&str>) -> Option<Vec<usize>> {
    match end.and_then(|id| p.network_sections.iter().position(|s| s.id == id)) {
        Some(i) => Some(hidro_core::check::path_to(&p.network_sections, i)),
        None => hidro_core::check::check_network(p, r).critical.map(|c| c.sections),
    }
}

/// Profilul longitudinal, de la rezervor până la un capăt ales (ramurile paralele nu se pot
/// înșira pe aceeași axă). Întoarce `true` dacă s-a cerut exportul DXF.
pub fn profile_card(ui: &mut Ui, t: &I18n, p: &ProjectData, r: &ProjectResults, end: &mut Option<String>) -> bool {
    let pl = pal(ui);
    let depth = hidro_core::export::pipe_depth(p);
    let Some(path) = profile_path(p, r, end.as_deref()) else { return false };
    let names: Vec<&str> = path.iter().map(|&i| p.network_sections[i].name.as_str()).collect();
    let mut export = false;
    let mut ground: Vec<(f64, f64)> = Vec::new();
    let mut x = 0.0;
    for s in path.iter().map(|&i| &p.network_sections[i]) {
        if let (Some(a), Some(b)) = (s.cota_up, s.cota_down) {
            ground.push((x, a));
            ground.push((x + s.length, b));
        }
        x += s.length;
    }
    w::card(ui, |ui| {
        ui.label(RichText::new(t.t("profile.title")).strong());
        ui.label(RichText::new(t.tf("profile.hint", &[("path", &names.join(" → ")), ("d", &fmt(depth, 2))])).size(12.0).color(pl.muted));
        ui.horizontal_wrapped(|ui| {
            let mut options = vec![(String::new(), t.t("profile.critical").to_string())];
            options.extend(p.network_sections.iter().map(|s| (s.id.clone(), t.tf("profile.upTo", &[("name", &s.name)]))));
            let mut cur = end.clone().unwrap_or_default();
            if w::combo_named(ui, egui::Id::unique("profile_end"), &mut cur, &options, 240.0, t.t("profile.title")) {
                *end = (!cur.is_empty()).then_some(cur);
            }
            ui.add_enabled_ui(ground.len() == path.len() * 2, |ui| {
                export = w::secondary_button(ui, t.t("profile.export")).on_disabled_hover_text(t.t("profile.noElevations")).clicked();
            });
        });
        ui.add_space(4.0);
        if ground.len() < 2 {
            ui.label(RichText::new(t.t("profile.noElevations")).color(pl.muted));
        } else {
            crate::charts::profile(ui, &ground, depth, t.t("profile.ground"), t.t("profile.pipe"), 230.0);
        }
    });
    export
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;

    #[test]
    fn variants_bring_the_network_back() {
        let mut p = ProjectData::default();
        let mut s = NetworkSection::new("a".into(), "Tr1".into());
        (s.length, s.q_extern) = (100.0, 2.0);
        p.network_sections = vec![s];
        p.reservoir.hb = 14.0;
        let first = p.clone();
        let saved = snapshot(&p);
        p.network_sections.clear();
        p.reservoir.hb = 20.0;
        p.network_canvas_settings.set("scaleRatio", json!(500));
        assert!(!reopen(&mut p, &json!({"networkSections": "stricat"})) && p.reservoir.hb == 20.0);
        assert!(reopen(&mut p, &saved));
        assert_eq!(p, first);
    }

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
        assert!((total_cost(&p, &r, &ro).0 - items[0].cantitate * 10.0).abs() < 1e-6);
        assert_eq!(total_cost(&p, &r, &ro).1, items.len() - 1, "articolele fără preț se numără");

        let by_key: serde_json::Map<String, Value> = items.iter().map(|i| (i.key.clone(), json!(10.0))).collect();
        p.network_canvas_settings.set(PRICES, Value::Object(by_key));
        let total = total_cost(&p, &r, &ro);
        assert!(total.0 > 0.0 && total.1 == 0, "{total:?}");
        assert_eq!(total, total_cost(&p, &r, &en));
        p.consumers.inhabitants = 5000.0; // alt volum de rezervor
        assert_eq!(total, total_cost(&p, &hidro_core::pipeline::compute(&p), &ro));
    }
}
