//! Ce e completat în proiect: starea celor 9 pași și rezultatele de afișat când lipsesc date.

use crate::check::check_network;
use crate::model::ProjectData;
use crate::pipeline::ProjectResults;
use crate::schema::table_is_stale;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    /// Lipsesc datele pasului.
    Empty,
    Done,
    /// Completat, dar ceva trebuie verificat.
    Warning,
}

/// Diferența admisă dintre cota radierului și cota branșamentului [m].
pub const RESERVOIR_HEAD_RANGE: std::ops::RangeInclusive<f64> = 8.0..=20.0;

/// Există consumatori, deci debitele calculate au sens.
pub fn has_consumers(p: &ProjectData) -> bool {
    p.consumers.inhabitants > 0.0 || p.consumers.public_consumers.iter().any(|c| c.quantity * c.num_consumers * c.q_specific > 0.0)
}

/// Starea pașilor 1–9. `network_ok` = calculul rețelei a reușit.
pub fn step_states(p: &ProjectData, r: &ProjectResults, network_ok: bool, scale_ratio: f64) -> [StepState; 9] {
    use StepState::*;
    let done = |ok: bool| if ok { Done } else { Empty };
    let consumers = has_consumers(p);
    let demand = if consumers && r.water_demand.ks_warning { Warning } else { done(consumers) };
    let reservoir = if !(consumers && p.reservoir.hb > 0.0 && p.reservoir.cota_teren != 0.0) {
        Empty
    } else if RESERVOIR_HEAD_RANGE.contains(&(r.reservoir.cota_radier - p.reservoir.cota_teren)) {
        Done
    } else {
        Warning
    };
    let network = if p.network_sections.is_empty() {
        Empty
    } else if network_ok && check_network(p, r).all_ok() && !table_is_stale(&p.network_schema, &p.network_sections, scale_ratio) {
        Done
    } else {
        Warning
    };
    let mut s = [done(!p.general.name.trim().is_empty()), done(consumers), done(consumers), demand, done(consumers), done(consumers), reservoir, network, Empty];
    s[8] = if s[..8].contains(&Empty) {
        Empty
    } else if s[..8].contains(&Warning) {
        Warning
    } else {
        Done
    };
    s
}

/// Rezultatele pentru afișare: fără consumatori, valorile care depind de ei sunt NaN („-”),
/// ca un proiect gol să nu arate cifre care par reale.
pub fn display_results(p: &ProjectData, r: &ProjectResults) -> ProjectResults {
    let mut d = r.clone();
    if has_consumers(p) {
        return d;
    }
    let (n, w, h, v, f) = (&mut d.water_need, &mut d.water_demand, &mut d.hydrants, &mut d.reservoir, &mut d.design_flows);
    for x in [
        &mut n.q_n_zi_med_gosp,
        &mut n.q_n_zi_med_pub,
        &mut n.q_n_zi_med,
        &mut n.q_n_zi_max_gosp,
        &mut n.q_n_zi_max_pub,
        &mut n.q_n_zi_max,
        &mut n.q_n_or_max_gosp,
        &mut n.q_n_or_max_pub,
        &mut n.q_n_or_max,
        &mut w.q_s_zi_med,
        &mut w.q_s_zi_max,
        &mut w.q_s_or_max,
        &mut w.q_s_or_max_ls,
        &mut h.v_ri,
        &mut h.q_ri,
        &mut v.v_compensation,
        &mut v.v_fire_reserve,
        &mut v.v_emergency,
        &mut v.q_min,
        &mut v.v_total,
        &mut f.q_ic,
        &mut f.q_ic_prime,
        &mut f.q_iic,
        &mut f.q_iiv,
        &mut f.q_iiv_ls,
        &mut f.q_dim_network,
    ] {
        *x = f64::NAN;
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calculations::network::NetworkSection;
    use crate::pipeline::{compute, compute_network};

    #[test]
    fn steps_go_from_empty_to_done() {
        use StepState::*;
        let mut p = ProjectData::default();
        assert_eq!(step_states(&p, &compute(&p), true, 1000.0), [Empty; 9]);
        assert!(display_results(&p, &compute(&p)).reservoir.v_total.is_nan(), "proiect gol: fără volum de rezervor");

        p.general.name = "Sat".into();
        p.consumers.inhabitants = 1000.0;
        (p.reservoir.cota_teren, p.reservoir.hb) = (100.0, 14.0);
        let r = compute(&p);
        assert_eq!(display_results(&p, &r).reservoir.v_total, r.reservoir.v_total);
        assert_eq!(step_states(&p, &r, true, 1000.0), [Done, Done, Done, Done, Done, Done, Done, Empty, Empty]);

        let mut s = NetworkSection::new("a".into(), "Tr1".into());
        (s.length, s.has_hydrant, s.cota_down, s.q_extern) = (100.0, true, Some(80.0), r.water_demand.q_s_or_max_ls);
        p.network_sections = vec![s];
        compute_network(&mut p).unwrap();
        assert_eq!(step_states(&p, &r, true, 1000.0), [Done; 9]);
        p.network_sections[0].cota_down = Some(113.0); // presiune prea mică
        assert_eq!(step_states(&p, &r, true, 1000.0)[7..], [Warning, Warning]);
        assert_eq!(step_states(&p, &r, false, 1000.0)[7], Warning);
    }
}
