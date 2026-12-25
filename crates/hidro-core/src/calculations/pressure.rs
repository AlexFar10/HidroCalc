//! Presiunile disponibile la capătul aval al fiecărui tronson.

use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct SectionInput {
    pub id: String,
    pub parent_section_id: Option<String>,
    pub cota_down: Option<f64>,
    /// Pierderea de sarcină; `None` = tronson fără diametru, deci pierdere necunoscută.
    pub h_tot: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NodePressure {
    /// Pierderea cumulată de la rezervor; `None` dacă pe traseu e un tronson fără diametru.
    pub head_loss: Option<f64>,
    /// Cota piezometrică [m].
    pub h_piez_down: Option<f64>,
    /// Presiunea disponibilă [mH₂O]; `None` și când lipsește cota terenului.
    pub pressure_down: Option<f64>,
}

/// Rezultatele sunt în ordinea tronsoanelor primite. Tronsoanele prinse într-un ciclu rămân
/// fără valori.
pub fn calculate_nodal_pressures(sections: &[SectionInput], cota_radier: f64) -> Vec<NodePressure> {
    let index: HashMap<&str, usize> = sections.iter().enumerate().map(|(i, s)| (s.id.as_str(), i)).collect();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); sections.len()];
    let mut stack: Vec<(usize, Option<f64>)> = Vec::new();
    for (i, s) in sections.iter().enumerate() {
        match s.parent_section_id.as_deref().and_then(|p| index.get(p)) {
            Some(&p) => children[p].push(i),
            None => stack.push((i, Some(0.0))),
        }
    }
    let mut out = vec![NodePressure::default(); sections.len()];
    while let Some((i, loss_up)) = stack.pop() {
        let s = &sections[i];
        let head_loss = loss_up.zip(s.h_tot).map(|(a, b)| a + b);
        let h_piez_down = head_loss.map(|h| cota_radier - h);
        out[i] = NodePressure { head_loss, h_piez_down, pressure_down: h_piez_down.zip(s.cota_down).map(|(h, c)| h - c) };
        stack.extend(children[i].iter().map(|&c| (c, head_loss)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(id: &str, parent: Option<&str>, h_tot: Option<f64>, cota_down: Option<f64>) -> SectionInput {
        SectionInput { id: id.into(), parent_section_id: parent.map(Into::into), cota_down, h_tot }
    }

    #[test]
    fn matches_cascading_head_loss() {
        // Copilul înaintea părintelui: ordinea din tabel nu contează.
        let r = calculate_nodal_pressures(&[section("B", Some("A"), Some(5.0), Some(40.0)), section("A", None, Some(10.0), Some(50.0))], 100.0);
        assert_eq!((r[1].h_piez_down, r[1].pressure_down), (Some(90.0), Some(40.0)));
        assert_eq!((r[0].h_piez_down, r[0].pressure_down, r[0].head_loss), (Some(85.0), Some(45.0), Some(15.0)));
    }

    #[test]
    fn unknown_loss_makes_everything_downstream_unknown() {
        let r = calculate_nodal_pressures(&[section("A", None, None, Some(50.0)), section("B", Some("A"), Some(5.0), Some(40.0)), section("C", None, Some(1.0), None)], 100.0);
        assert_eq!((r[0], r[1]), (NodePressure::default(), NodePressure::default()));
        assert_eq!((r[2].h_piez_down, r[2].pressure_down), (Some(99.0), None), "fără cotă nu există presiune");
    }
}
