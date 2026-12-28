//! Verificarea rețelei calculate: presiuni la noduri, traseul critic, tronsoane fără diametru
//! și bilanțul dintre debitul care intră în rețea și debitul de dimensionare (Q_dim).

use crate::calculations::network::NetworkSection;
use crate::calculations::pressure::{calculate_nodal_pressures, NodePressure, SectionInput};
use crate::model::ProjectData;
use crate::pipeline::{invalid_network_constants, simultaneous_fires, ProjectResults};
use crate::schema::unconnected_sections;
use std::collections::HashMap;

/// Metri coloană de apă într-un bar.
pub const MH2O_PER_BAR: f64 = 10.2;
/// Abaterea acceptată între debitul rețelei și Q_dim.
pub const FLOW_TOLERANCE: f64 = 0.05;

#[derive(Debug, Clone, PartialEq)]
pub struct NodeCheck {
    pub name: String,
    pub cota: Option<f64>,
    pub values: NodePressure,
    /// Presiunea minimă necesară [mH₂O].
    pub required: f64,
}

impl NodeCheck {
    /// `None` = nu se poate verifica (lipsește cota sau un diametru din amonte).
    pub fn ok(&self) -> Option<bool> {
        self.values.pressure_down.map(|p| p >= self.required)
    }
}

/// Traseul de la rezervor până la nodul cu cea mai mică rezervă de presiune (sau, fără cote,
/// cu cea mai mare pierdere de sarcină).
#[derive(Debug, Clone, PartialEq)]
pub struct CriticalPath {
    pub names: Vec<String>,
    /// Indicii tronsoanelor, din amonte în aval.
    pub sections: Vec<usize>,
    pub head_loss: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowBalance {
    Ok,
    TooLow,
    TooHigh,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NetworkCheck {
    /// Un nod pentru capătul aval al fiecărui tronson, în ordinea tronsoanelor.
    pub nodes: Vec<NodeCheck>,
    pub critical: Option<CriticalPath>,
    /// Tronsoanele pentru care catalogul nu are un diametru destul de mare.
    pub oversized: Vec<String>,
    /// Tronsoanele din desen care nu sunt legate de rezervor.
    pub unconnected: Vec<String>,
    /// Pasul Rezervor e completat; altfel presiunile nu se pot calcula.
    pub reservoir_ready: bool,
    /// Debitul care intră în rețea și cel necesar (Q_dim) [l/s].
    pub q_in: f64,
    pub q_needed: f64,
    pub hydrants: usize,
    pub fires: usize,
    pub total_length: f64,
}

impl NetworkCheck {
    pub fn balance(&self) -> FlowBalance {
        if self.q_in < self.q_needed * (1.0 - FLOW_TOLERANCE) {
            FlowBalance::TooLow
        } else if self.q_in > self.q_needed * (1.0 + FLOW_TOLERANCE) {
            FlowBalance::TooHigh
        } else {
            FlowBalance::Ok
        }
    }

    /// Cea mai mică presiune disponibilă [mH₂O].
    pub fn min_pressure(&self) -> Option<f64> {
        self.nodes.iter().filter_map(|n| n.values.pressure_down).min_by(f64::total_cmp)
    }

    pub fn below_minimum(&self) -> usize {
        self.nodes.iter().filter(|n| n.ok() == Some(false)).count()
    }

    pub fn missing_elevations(&self) -> usize {
        self.nodes.iter().filter(|n| n.cota.is_none()).count()
    }

    /// Nicio problemă și nimic neverificat.
    pub fn all_ok(&self) -> bool {
        self.nodes.iter().all(|n| n.ok() == Some(true)) && self.oversized.is_empty() && self.unconnected.is_empty() && self.balance() == FlowBalance::Ok && self.hydrants >= self.fires
    }
}

/// Tronsoanele de la rezervor până la `end`, din amonte în aval.
pub fn path_to(secs: &[NetworkSection], end: usize) -> Vec<usize> {
    let index: HashMap<&str, usize> = secs.iter().enumerate().map(|(i, s)| (s.id.as_str(), i)).collect();
    let mut path = Vec::new();
    let mut cur = (end < secs.len()).then_some(end);
    // Un traseu nu poate avea mai multe tronsoane decât rețeaua (altfel e un ciclu).
    while let Some(i) = cur.filter(|_| path.len() < secs.len()) {
        path.push(i);
        cur = secs[i].parent_section_id.as_deref().and_then(|p| index.get(p).copied());
    }
    path.reverse();
    path
}

fn critical_path(secs: &[NetworkSection], nodes: &[NodeCheck]) -> Option<CriticalPath> {
    let margin = |i: usize| nodes[i].values.pressure_down.map(|p| p - nodes[i].required);
    let by_margin = (0..nodes.len()).filter_map(|i| Some((i, margin(i)?))).min_by(|a, b| a.1.total_cmp(&b.1));
    let by_loss = || (0..nodes.len()).filter_map(|i| Some((i, nodes[i].values.head_loss?))).max_by(|a, b| a.1.total_cmp(&b.1));
    let (end, _) = by_margin.or_else(by_loss)?;
    let head_loss = nodes[end].values.head_loss?;

    let sections = path_to(secs, end);
    Some(CriticalPath { names: sections.iter().map(|&i| secs[i].name.clone()).collect(), sections, head_loss })
}

/// Se apelează după `pipeline::compute_network` (folosește pierderile din tronsoane).
pub fn check_network(p: &ProjectData, res: &ProjectResults) -> NetworkCheck {
    let secs = &p.network_sections;
    // Cu constante greșite pierderile nu există, deci nici presiunile.
    let solvable = invalid_network_constants(p).is_empty();
    let inputs: Vec<SectionInput> = secs
        .iter()
        .map(|s| SectionInput { id: s.id.clone(), parent_section_id: s.parent_section_id.clone(), cota_down: s.cota_down, h_tot: (solvable && !s.is_oversized()).then_some(s.h_tot) })
        .collect();
    let reservoir_ready = p.reservoir.hb > 0.0 && p.reservoir.cota_teren != 0.0;
    let nodes: Vec<NodeCheck> = calculate_nodal_pressures(&inputs, res.reservoir.cota_radier)
        .into_iter()
        .zip(secs)
        .map(|(mut values, s)| {
            if !reservoir_ready {
                values.h_piez_down = None;
                values.pressure_down = None;
            }
            let hydrant_min = if s.q_ie > 0.0 { p.hydrants.min_pressure * MH2O_PER_BAR } else { 0.0 };
            NodeCheck { name: s.name.clone(), cota: s.cota_down, values, required: p.reservoir.hb.max(hydrant_min) }
        })
        .collect();
    let ids: std::collections::HashSet<&str> = secs.iter().map(|s| s.id.as_str()).collect();
    let is_root = |s: &&NetworkSection| s.parent_section_id.as_deref().is_none_or(|p| !ids.contains(p));
    NetworkCheck {
        critical: critical_path(secs, &nodes),
        nodes,
        oversized: secs.iter().filter(|s| s.is_oversized()).map(|s| s.name.clone()).collect(),
        unconnected: unconnected_sections(&p.network_schema, secs),
        reservoir_ready,
        q_in: secs.iter().filter(is_root).map(|s| s.q_i).sum(),
        q_needed: res.design_flows.q_dim_network / 3.6,
        hydrants: secs.iter().filter(|s| s.q_ie > 0.0).count(),
        fires: simultaneous_fires(p),
        total_length: p.total_network_length(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::{compute, compute_network};

    fn sec(id: &str, parent: Option<&str>, q: f64, cota: Option<f64>) -> NetworkSection {
        let mut s = NetworkSection::new(id.into(), id.into());
        (s.length, s.q_extern, s.cota_down) = (200.0, q, cota);
        s.parent_section_id = parent.map(Into::into);
        s
    }

    fn check(sections: Vec<NetworkSection>) -> (ProjectData, NetworkCheck) {
        let mut p = ProjectData::default();
        (p.reservoir.cota_teren, p.reservoir.hb) = (100.0, 14.0); // radier la 114
        p.network_sections = sections;
        compute_network(&mut p).unwrap();
        let c = check_network(&p, &compute(&p));
        (p, c)
    }

    #[test]
    fn low_node_is_flagged_and_gives_the_critical_path() {
        // B e pe un deal: acolo presiunea nu ajunge, deși C are pierderi mai mari.
        let (p, c) = check(vec![sec("A", None, 0.0, Some(80.0)), sec("B", Some("A"), 1.0, Some(105.0)), sec("C", Some("A"), 1.0, Some(60.0)), sec("D", Some("C"), 0.5, Some(60.0))]);
        assert_eq!(c.nodes.iter().map(|n| n.ok()).collect::<Vec<_>>(), [Some(true), Some(false), Some(true), Some(true)]);
        assert_eq!(c.below_minimum(), 1);
        let path = c.critical.unwrap();
        assert_eq!(path.names, ["A", "B"]);
        let expected = p.network_sections[0].h_tot + p.network_sections[1].h_tot;
        assert!((path.head_loss - expected).abs() < 1e-9, "doar traseul, nu suma tuturor ramurilor");
    }

    #[test]
    fn oversized_section_is_never_reported_as_fine() {
        let (_, c) = check(vec![sec("A", None, 150.0, Some(50.0)), sec("B", Some("A"), 1.0, Some(50.0))]);
        assert_eq!(c.oversized, ["A"]);
        assert!(c.nodes.iter().all(|n| n.ok().is_none()));
        assert!(c.critical.is_none() && !c.all_ok());
    }

    #[test]
    fn without_elevations_or_reservoir_nothing_is_verified() {
        let (mut p, c) = check(vec![sec("A", None, 1.0, None), sec("B", Some("A"), 1.0, None)]);
        assert_eq!((c.missing_elevations(), c.below_minimum()), (2, 0));
        assert_eq!(c.critical.unwrap().names, ["A", "B"], "fără cote decide pierderea de sarcină");
        p.reservoir.hb = 0.0;
        p.network_sections[0].cota_down = Some(50.0);
        let c = check_network(&p, &compute(&p));
        assert!(!c.reservoir_ready && c.nodes[0].ok().is_none());
    }

    #[test]
    fn network_flow_is_compared_with_q_dim() {
        // Fără consumatori, Q_dim e doar incendiul: 1 × 5 l/s.
        let mut a = sec("A", None, 0.0, Some(50.0));
        let (_, c) = check(vec![a.clone()]);
        assert!((c.q_needed - 5.0).abs() < 1e-9);
        assert_eq!((c.balance(), c.hydrants, c.fires), (FlowBalance::TooLow, 0, 1));
        a.has_hydrant = true;
        let (_, c) = check(vec![a.clone()]);
        assert!(c.balance() == FlowBalance::Ok && c.all_ok());
        a.q_extern = 3.0;
        assert_eq!(check(vec![a]).1.balance(), FlowBalance::TooHigh);
    }
}
