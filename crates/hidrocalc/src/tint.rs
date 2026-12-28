//! Colorarea tronsoanelor de pe desen după viteză, presiune sau diametru, cu legendă.

use crate::i18n::I18n;
use crate::widgets::fmt;
use eframe::egui::Color32;
use hidro_core::calculations::network::{VELOCITY_MAX, VELOCITY_MIN};
use hidro_core::check::check_network;
use hidro_core::model::ProjectData;
use hidro_core::pipeline::ProjectResults;
use serde_json::{json, Value};
use std::collections::HashMap;

const SETTING: &str = "colorBy";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorBy {
    None,
    Velocity,
    Pressure,
    Diameter,
}

impl ColorBy {
    pub const ALL: [(ColorBy, &'static str); 4] = [(ColorBy::None, "none"), (ColorBy::Velocity, "velocity"), (ColorBy::Pressure, "pressure"), (ColorBy::Diameter, "diameter")];

    pub fn of(p: &ProjectData) -> Self {
        let key = p.network_canvas_settings.get(SETTING).and_then(Value::as_str).unwrap_or("pressure");
        Self::ALL.iter().find(|(_, k)| *k == key).map_or(ColorBy::None, |x| x.0)
    }

    pub fn store(self, p: &mut ProjectData) {
        let key = Self::ALL.iter().find(|(c, _)| *c == self).map_or("none", |x| x.1);
        p.network_canvas_settings.set(SETTING, json!(key));
    }
}

#[derive(Default)]
pub struct Tints {
    /// Culoarea fiecărui tronson de calcul, după id.
    pub colors: HashMap<String, Color32>,
    pub legend: Vec<(Color32, String)>,
    pub title: String,
}

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// Treapta `i` din `n` a unei scări cu o singură nuanță; valorile mari ies mai tare în evidență.
fn ramp(i: usize, n: usize, dark: bool) -> Color32 {
    let (from, to) = if dark { (rgb(0x3A7DB5), rgb(0xB9E1FA)) } else { (rgb(0x6DBCEB), rgb(0x17497A)) };
    from.lerp_to_gamma(to, if n < 2 { 1.0 } else { i as f32 / (n - 1) as f32 })
}

pub fn compute(p: &ProjectData, r: &ProjectResults, t: &I18n, dark: bool) -> Tints {
    let mode = ColorBy::of(p);
    let secs = &p.network_sections;
    let (bad, low, unknown) = if dark { (rgb(0xDB8A82), rgb(0xD0A557), rgb(0x6B7177)) } else { (rgb(0xB93A32), rgb(0xB7791F), rgb(0xA3A9AF)) };
    let mut classes: Vec<(Color32, String)> = Vec::new();
    // Clasa fiecărui tronson: indicele în legendă.
    let class: Vec<usize> = match mode {
        ColorBy::None => return Tints::default(),
        ColorBy::Velocity => {
            let limits = [VELOCITY_MIN, 1.0, 1.5, VELOCITY_MAX];
            classes.push((low, format!("< {} m/s", fmt(limits[0], 1))));
            for i in 0..3 {
                classes.push((ramp(i, 3, dark), format!("{}–{} m/s", fmt(limits[i], 1), fmt(limits[i + 1], 1))));
            }
            classes.push((bad, format!("> {} m/s", fmt(limits[3], 1))));
            classes.push((unknown, t.t("tint.unknown").into()));
            secs.iter()
                .map(|s| {
                    if s.v_real <= 0.0 {
                        5
                    } else if s.v_real > VELOCITY_MAX {
                        4
                    } else {
                        limits[..3].iter().filter(|l| s.v_real >= **l).count()
                    }
                })
                .collect()
        }
        ColorBy::Pressure => {
            let limits = [25.0, 40.0];
            classes.push((bad, t.t("tint.belowRequired").into()));
            classes.push((ramp(0, 3, dark), format!("< {} mH₂O", fmt(limits[0], 0))));
            classes.push((ramp(1, 3, dark), format!("{}–{} mH₂O", fmt(limits[0], 0), fmt(limits[1], 0))));
            classes.push((ramp(2, 3, dark), format!("> {} mH₂O", fmt(limits[1], 0))));
            classes.push((unknown, t.t("tint.unknown").into()));
            let one = |n: &hidro_core::check::NodeCheck| match (n.ok(), n.values.pressure_down) {
                (Some(false), _) => 0,
                (Some(true), Some(h)) => 1 + limits.iter().filter(|l| h >= **l).count(),
                _ => 4,
            };
            check_network(p, r).nodes.iter().map(one).collect()
        }
        ColorBy::Diameter => {
            let mut sizes: Vec<f64> = secs.iter().map(|s| s.d_std_ext).filter(|d| *d > 0.0).collect();
            sizes.sort_by(f64::total_cmp);
            sizes.dedup();
            classes.extend(sizes.iter().enumerate().map(|(i, d)| (ramp(i, sizes.len(), dark), format!("De {} mm", fmt(*d, 0)))));
            classes.push((unknown, t.t("tint.unknown").into()));
            secs.iter().map(|s| sizes.iter().position(|d| *d == s.d_std_ext).unwrap_or(sizes.len())).collect()
        }
    };
    // Tronsoanele fără valoare rămân în culoarea lor.
    let known = |c: usize| c + 1 < classes.len();
    let colors = secs.iter().zip(&class).filter(|(_, c)| known(**c)).map(|(s, c)| (s.id.clone(), classes[*c].0)).collect();
    // Legenda arată doar clasele prezente în rețea (ultima clasă = fără valoare).
    let n = classes.len();
    let legend = classes.into_iter().enumerate().filter(|(i, _)| *i + 1 < n && class.contains(i)).map(|(_, x)| x).collect();
    let title = ColorBy::ALL.iter().find(|x| x.0 == mode).map_or("", |x| t.t(&format!("tint.{}", x.1))).to_string();
    Tints { colors, legend, title }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;
    use hidro_core::calculations::network::NetworkSection;
    use hidro_core::pipeline::{compute as results, compute_network};

    #[test]
    fn classes_follow_the_values_and_the_legend_lists_only_used_ones() {
        let t = I18n::new(Lang::Ro);
        let mut p = ProjectData::default();
        (p.reservoir.cota_teren, p.reservoir.hb) = (100.0, 14.0);
        for (id, q, di, cota) in [("a", 2.0, 99.4, 80.0), ("b", 8.0, 99.4, 110.0), ("c", 8.0, 57.0, 40.0)] {
            let mut s = NetworkSection::new(id.into(), id.into());
            (s.length, s.q_c_override, s.d_std_int_override, s.cota_down) = (10.0, Some(q), Some(di), Some(cota));
            p.network_sections.push(s);
        }
        compute_network(&mut p).unwrap();
        let r = results(&p);
        assert_eq!(ColorBy::of(&p), ColorBy::Pressure, "implicit");
        ColorBy::None.store(&mut p);
        assert!(compute(&p, &r, &t, false).colors.is_empty());
        for (mode, legend) in [(ColorBy::Velocity, 3), (ColorBy::Pressure, 3), (ColorBy::Diameter, 2)] {
            mode.store(&mut p);
            assert_eq!(ColorBy::of(&p), mode);
            let x = compute(&p, &r, &t, false);
            assert_eq!((x.colors.len(), x.legend.len()), (3, legend), "{mode:?}: {:?}", x.legend);
        }
    }
}
