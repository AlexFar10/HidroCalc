use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const G: f64 = 9.81;

#[derive(Debug, Clone, Copy)]
pub struct PehdDiameter {
    pub d_ext: f64,
    pub d_int: f64,
}

impl PehdDiameter {
    /// Grosimea peretelui [mm].
    pub fn thickness(&self) -> f64 {
        (self.d_ext - self.d_int) / 2.0
    }
}

/// Diametrele PEHD standard (D_ext / D_int) [mm].
pub const PEHD_DIAMETERS: &[PehdDiameter] = &[
    PehdDiameter { d_ext: 20.0, d_int: 15.2 },
    PehdDiameter { d_ext: 25.0, d_int: 20.2 },
    PehdDiameter { d_ext: 32.0, d_int: 27.2 },
    PehdDiameter { d_ext: 40.0, d_int: 35.2 },
    PehdDiameter { d_ext: 50.0, d_int: 45.2 },
    PehdDiameter { d_ext: 63.0, d_int: 57.0 },
    PehdDiameter { d_ext: 75.0, d_int: 67.8 },
    PehdDiameter { d_ext: 90.0, d_int: 81.4 },
    PehdDiameter { d_ext: 110.0, d_int: 99.4 },
    PehdDiameter { d_ext: 125.0, d_int: 113.0 },
    PehdDiameter { d_ext: 140.0, d_int: 126.6 },
    PehdDiameter { d_ext: 160.0, d_int: 144.6 },
    PehdDiameter { d_ext: 180.0, d_int: 162.8 },
    PehdDiameter { d_ext: 200.0, d_int: 180.8 },
    PehdDiameter { d_ext: 225.0, d_int: 203.4 },
    PehdDiameter { d_ext: 250.0, d_int: 226.2 },
    PehdDiameter { d_ext: 280.0, d_int: 253.2 },
    PehdDiameter { d_ext: 315.0, d_int: 285.0 },
    PehdDiameter { d_ext: 355.0, d_int: 321.2 },
    PehdDiameter { d_ext: 400.0, d_int: 361.8 },
];

fn find_standard_diameter(d_calc_mm: f64) -> Option<&'static PehdDiameter> {
    PEHD_DIAMETERS.iter().find(|d| d.d_int >= d_calc_mm)
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NetworkSection {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub parent_section_id: Option<String>,
    /// Id-ul tronsonului din desen de care e legat (None = tronson adăugat manual sau
    /// proiect vechi, în care legătura se face după nume).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_id: Option<String>,
    /// Ce a venit din desen la ultimul import (nu ales de utilizator): părintele și hidrantul.
    /// Dacă dispar din desen, dispar și de aici; ce s-a ales manual rămâne.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_parent: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drawn_hydrant: bool,
    pub length: f64,
    pub cota_up: Option<f64>,
    pub cota_down: Option<f64>,
    // Proveniența cotelor ('manual' | 'dem'); doar transportată, ca să nu se
    // piardă la round-trip-ul TS → Rust → TS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cota_up_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cota_down_source: Option<String>,
    pub q_extern: f64,
    pub q_linear: f64,
    pub zeta: f64,
    #[serde(default)]
    pub has_hydrant: bool,
    // Override-uri manuale din tabelul de rezultate (celule tip Excel). Când
    // sunt Some, se folosesc în locul valorilor calculate, iar tot ce depinde
    // de ele în aval se recalculează. None = revine la calcul.
    #[serde(default)]
    pub q_i_override: Option<f64>,
    #[serde(default)]
    pub q_f_override: Option<f64>,
    #[serde(default)]
    pub q_ie_override: Option<f64>,
    #[serde(default)]
    pub q_c_override: Option<f64>,
    #[serde(default)]
    pub d_calc_override: Option<f64>,
    #[serde(default)]
    pub d_std_int_override: Option<f64>,
    // Calculated - metoda debitului de drum: Qi (intrare) = Qf (ieșire) + q_own
    // (debitul propriu al tronsonului); Qc = (Qi+Qf)/2 e debitul de dimensionare.
    #[serde(default)]
    pub q_own: f64,
    #[serde(default)]
    pub q_ie: f64,
    #[serde(default)]
    pub q_f: f64,
    #[serde(default)]
    pub q_i: f64,
    pub q_c: f64,
    pub d_calc: f64,
    pub d_std_ext: f64,
    pub d_std_int: f64,
    pub v_real: f64,
    pub re: f64,
    /// 23·D/k — pragul folosit la clasificarea regimului de curgere (Re vs. acest prag).
    #[serde(default)]
    pub d_over_k: f64,
    pub regime: String,
    pub lambda: f64,
    pub h_lin: f64,
    pub h_loc: f64,
    pub h_tot: f64,
    pub slope: f64,
    /// Câmpuri necunoscute, păstrate la round-trip.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl NetworkSection {
    /// Tronson nou, gol (ca `addNetworkSection` din aplicația React).
    pub fn new(id: String, name: String) -> Self {
        Self { id, name, ..Self::default() }
    }

    /// Catalogul nu are un diametru destul de mare: pierderea și presiunea nu se pot calcula.
    pub fn is_oversized(&self) -> bool {
        self.regime == REGIME_OVERSIZED
    }

    /// Tronson de semnalat pe desen și în tabele: fără diametru sau cu viteza nepotrivită.
    pub fn needs_attention(&self) -> bool {
        self.is_oversized() || velocity_out_of_range(self.v_real)
    }
}

const REGIME_OVERSIZED: &str = "oversized";

/// Sub acest număr Reynolds curgerea e laminară; peste el se folosesc formulele turbulente.
const RE_LAMINAR_MAX: f64 = 2300.0;

/// Viteza minimă recomandată [m/s]; sub ea apare riscul de depuneri.
pub const VELOCITY_MIN: f64 = 0.5;
/// Viteza maximă recomandată [m/s]; peste ea apare riscul de eroziune.
pub const VELOCITY_MAX: f64 = 2.5;

/// Viteza reală e în afara intervalului recomandat (tronsoanele necalculate nu se semnalează).
pub fn velocity_out_of_range(v: f64) -> bool {
    v > 0.0 && !(VELOCITY_MIN..=VELOCITY_MAX).contains(&v)
}

#[derive(Debug, Clone)]
pub struct NetworkConstants {
    pub roughness: f64,
    pub viscosity: f64,
    pub economic_velocity: f64,
}

/// Un tronson ajunge, din părinte în părinte, înapoi la el însuși. Fără recursivitate: lanțul
/// poate fi oricât de lung (proiecte importate), iar stiva programului nu.
fn detect_cycle(sections: &[NetworkSection]) -> bool {
    let index: HashMap<&str, usize> = sections.iter().enumerate().map(|(i, s)| (s.id.as_str(), i)).collect();
    // 0 = nevizitat; altfel numărul parcurgerii în care a fost atins.
    let mut seen = vec![0usize; sections.len()];
    for start in 0..sections.len() {
        let mut cur = Some(start);
        while let Some(i) = cur {
            if seen[i] == start + 1 {
                return true;
            }
            if seen[i] != 0 {
                break; // drum deja verificat
            }
            seen[i] = start + 1;
            cur = sections[i].parent_section_id.as_deref().and_then(|p| index.get(p).copied());
        }
    }
    false
}

// Metoda debitului de drum (Qi/Qf/Qc): fiecare tronson are un debit propriu
// distribuit pe lungimea sa (q_own = q_lin·L) plus, opțional, debitul unui
// hidrant conectat la capătul aval (q_ie). Debitul care iese din tronson (Qf)
// alimentează nodul aval (Q_extern + Q_ie) și tot ce se ramifică mai jos
// (Σ Qi al copiilor); debitul care intră (Qi) mai adaugă propriul debit al
// tronsonului. Qc = (Qi+Qf)/2 e media folosită la predimensionare.
// Override-urile manuale au prioritate și se propagă: un Qi forțat pe un tronson
// intră în Qf-ul tronsonului din amonte.
//
// Hidranții nu se adună toți: pe fiecare tronson trec cel mult `fires` hidranți din aval
// (cei cu debitul cel mai mare), câte incendii simultane s-au ales. Fiecare tronson e astfel
// dimensionat pentru cel mai defavorabil loc al incendiului. Un Qi sau Qf forțat manual e
// debitul total, deci hidranții din avalul lui nu se mai adaugă în amonte.
fn calculate_route_flows(sections: &mut [NetworkSection], hydrant_flow_ls: f64, fires: usize) {
    let n = sections.len();
    let index: HashMap<&str, usize> = sections.iter().enumerate().map(|(i, s)| (s.id.as_str(), i)).collect();
    let parent: Vec<Option<usize>> = sections.iter().enumerate().map(|(i, s)| s.parent_section_id.as_deref().and_then(|p| index.get(p).copied()).filter(|p| *p != i)).collect();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, p) in parent.iter().enumerate() {
        if let Some(p) = p {
            children[*p].push(i);
        }
    }
    // Parcurgere fără recursivitate: părinții înaintea copiilor, apoi calcul în ordine inversă.
    let mut order = Vec::with_capacity(n);
    let mut stack: Vec<usize> = (0..n).filter(|i| parent[*i].is_none()).collect();
    while let Some(i) = stack.pop() {
        order.push(i);
        stack.extend(&children[i]);
    }
    // Pentru fiecare tronson: debitul fără incendiu și hidranții activi din aval.
    let mut base = vec![0.0f64; n];
    let mut active: Vec<Vec<f64>> = vec![Vec::new(); n];
    for &i in order.iter().rev() {
        let child_base: f64 = children[i].iter().map(|&c| base[c]).sum();
        let mut fire: Vec<f64> = children[i].iter().flat_map(|&c| std::mem::take(&mut active[c])).collect();
        let s = &mut sections[i];
        s.q_own = s.q_linear * s.length;
        s.q_ie = s.q_ie_override.unwrap_or(if s.has_hydrant { hydrant_flow_ls } else { 0.0 });
        fire.push(s.q_ie);
        fire.sort_by(|a, b| b.total_cmp(a));
        fire.truncate(fires);
        let mut q_out = s.q_extern + child_base;
        if let Some(q) = s.q_f_override {
            q_out = q;
            fire.clear();
        }
        s.q_f = q_out + fire.iter().sum::<f64>();
        let mut q_in = q_out + s.q_own;
        if let Some(q) = s.q_i_override {
            q_in = q;
            fire.clear();
        }
        s.q_i = q_in + fire.iter().sum::<f64>();
        s.q_c = s.q_c_override.unwrap_or((s.q_i + s.q_f) / 2.0);
        base[i] = q_in;
        active[i] = fire;
    }
}

/// Aduce la zero rezultatele hidraulice ale unui tronson care nu se poate calcula.
fn clear_hydraulics(section: &mut NetworkSection, regime: &str) {
    section.d_std_ext = 0.0;
    section.d_std_int = 0.0;
    section.v_real = 0.0;
    section.re = 0.0;
    section.d_over_k = 0.0;
    section.regime = regime.to_string();
    section.lambda = 0.0;
    section.h_lin = 0.0;
    section.h_loc = 0.0;
    section.h_tot = 0.0;
    section.slope = 0.0;
}

fn calculate_section_hydraulic(section: &mut NetworkSection, constants: &NetworkConstants) {
    let q_m3s = section.q_c / 1000.0;
    if q_m3s <= 0.0 || section.length <= 0.0 {
        section.d_calc = 0.0;
        clear_hydraulics(section, "none");
        return;
    }

    // Dp: fie forțat manual, fie predimensionat din Qc și viteza economică.
    let d_calc_mm = match section.d_calc_override {
        Some(v) => v,
        None => {
            let d_calc_m = (4.0 * q_m3s / (std::f64::consts::PI * constants.economic_velocity)).sqrt();
            d_calc_m * 1000.0
        }
    };
    section.d_calc = d_calc_mm;

    // Di STAS: fie forțat manual (De STAS urmează rândul PEHD cel mai apropiat),
    // fie ales prin snapping la primul diametru standard ≥ Dp.
    let (d_std_ext, d_std_int) = match section.d_std_int_override {
        Some(di) if di > 0.0 => {
            let ext = PEHD_DIAMETERS.iter().min_by(|a, b| (a.d_int - di).abs().partial_cmp(&(b.d_int - di).abs()).unwrap_or(std::cmp::Ordering::Equal)).map(|d| d.d_ext).unwrap_or(di);
            (ext, di)
        }
        _ => match find_standard_diameter(d_calc_mm) {
            None => {
                clear_hydraulics(section, REGIME_OVERSIZED);
                return;
            }
            Some(d) => (d.d_ext, d.d_int),
        },
    };

    let d_std_m = d_std_int / 1000.0;
    section.d_std_ext = d_std_ext;
    section.d_std_int = d_std_int;

    let v_real = (4.0 * q_m3s) / (std::f64::consts::PI * d_std_m * d_std_m);
    let re = (v_real * d_std_m) / constants.viscosity;
    let k = constants.roughness;
    let d_over_k = d_std_m / k;

    let (lambda, regime) = if re < RE_LAMINAR_MAX {
        (64.0 / re, "laminar".to_string())
    } else if re < 23.0 * d_over_k {
        (0.3164 / re.powf(0.25), "turbulent_smooth".to_string())
    } else if re < 560.0 * d_over_k {
        (0.11 * (k / d_std_m + 68.0 / re).powf(0.25), "turbulent_transition".to_string())
    } else {
        let log_arg = 3.7 * d_std_m / k;
        (1.0 / (2.0 * log_arg.log10()).powi(2), "turbulent_quadratic".to_string())
    };

    let h_lin = lambda * (section.length / d_std_m) * (v_real * v_real) / (2.0 * G);
    let h_loc = section.zeta * (v_real * v_real) / (2.0 * G);
    let h_tot = h_lin + h_loc;
    let slope = if section.length > 0.0 { h_lin / section.length } else { 0.0 };

    section.v_real = v_real;
    section.re = re;
    section.d_over_k = 23.0 * d_over_k;
    section.regime = regime;
    section.lambda = lambda;
    section.h_lin = h_lin;
    section.h_loc = h_loc;
    section.h_tot = h_tot;
    section.slope = slope;
}

#[derive(Debug, Clone, PartialEq)]
pub enum HydraulicError {
    /// Topologie circulară: un tronson ajunge, prin părinți, înapoi la el însuși.
    CycleDetected,
}

/// Golește rezultatele, fără să atingă datele introduse.
pub fn clear_results(sections: &mut [NetworkSection]) {
    let empty = NetworkSection::default();
    for s in sections {
        for (v, e) in [
            (&mut s.q_own, empty.q_own),
            (&mut s.q_ie, empty.q_ie),
            (&mut s.q_f, empty.q_f),
            (&mut s.q_i, empty.q_i),
            (&mut s.q_c, empty.q_c),
            (&mut s.d_calc, empty.d_calc),
            (&mut s.d_std_ext, empty.d_std_ext),
            (&mut s.d_std_int, empty.d_std_int),
            (&mut s.v_real, empty.v_real),
            (&mut s.re, empty.re),
            (&mut s.d_over_k, empty.d_over_k),
            (&mut s.lambda, empty.lambda),
            (&mut s.h_lin, empty.h_lin),
            (&mut s.h_loc, empty.h_loc),
            (&mut s.h_tot, empty.h_tot),
            (&mut s.slope, empty.slope),
        ] {
            *v = e;
        }
        s.regime.clone_from(&empty.regime);
    }
}

/// Calculul hidraulic al tuturor tronsoanelor, scris direct în ele (debite, diametre, pierderi).
/// La eroare tronsoanele rămân neschimbate.
pub fn calculate_sections_in_place(sections: &mut [NetworkSection], constants: &NetworkConstants, hydrant_flow_ls: f64, fires: usize) -> Result<(), HydraulicError> {
    if detect_cycle(sections) {
        return Err(HydraulicError::CycleDetected);
    }
    calculate_route_flows(sections, hydrant_flow_ls, fires);
    for s in sections.iter_mut() {
        calculate_section_hydraulic(s, constants);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(id: &str, parent: Option<&str>, length: f64, q_extern: f64, q_linear: f64, has_hydrant: bool) -> NetworkSection {
        NetworkSection { parent_section_id: parent.map(|p| p.to_string()), length, q_extern, q_linear, has_hydrant, ..NetworkSection::new(id.to_string(), id.to_string()) }
    }

    // A (root) → B (child), B are debit propriu + un hidrant; A doar debit
    // propriu, fără consum extern.
    //   B: q_own = 0.01·100 = 1.0 l/s, q_ie = 5.0 l/s (hidrant) → Qf_B = 5.0,
    //      Qi_B = 6.0, Qc_B = 5.5
    //   A: q_own = 0.02·50 = 1.0 l/s → Qf_A = Qi_B = 6.0, Qi_A = 7.0, Qc_A = 6.5
    #[test]
    fn route_flow_cascades_from_leaf_to_root() {
        let sections = vec![section("A", None, 50.0, 0.0, 0.02, false), section("B", Some("A"), 100.0, 0.0, 0.01, true)];
        let mut result = sections;
        calculate_route_flows(&mut result, 5.0, 1);
        let a = result.iter().find(|s| s.id == "A").unwrap();
        let b = result.iter().find(|s| s.id == "B").unwrap();

        assert!((b.q_own - 1.0).abs() < 1e-9);
        assert!((b.q_ie - 5.0).abs() < 1e-9);
        assert!((b.q_f - 5.0).abs() < 1e-9);
        assert!((b.q_i - 6.0).abs() < 1e-9);
        assert!((b.q_c - 5.5).abs() < 1e-9);

        assert!((a.q_own - 1.0).abs() < 1e-9);
        assert!((a.q_ie - 0.0).abs() < 1e-9);
        assert!((a.q_f - 6.0).abs() < 1e-9);
        assert!((a.q_i - 7.0).abs() < 1e-9);
        assert!((a.q_c - 6.5).abs() < 1e-9);
    }

    #[test]
    fn leaf_without_hydrant_or_extern_has_symmetric_qc() {
        let sections = vec![section("A", None, 100.0, 0.0, 0.005, false)];
        let mut result = sections;
        calculate_route_flows(&mut result, 5.0, 1);
        let a = &result[0];
        // Qf = 0, Qi = q_own = 0.5, Qc = 0.25
        assert!((a.q_f - 0.0).abs() < 1e-9);
        assert!((a.q_i - 0.5).abs() < 1e-9);
        assert!((a.q_c - 0.25).abs() < 1e-9);
    }

    fn constants() -> NetworkConstants {
        NetworkConstants { roughness: 0.0001, viscosity: 1.31e-6, economic_velocity: 1.0 }
    }

    // Override manual pe Qi/Qf: Qc urmează media lor forțată, iar restul
    // (Dp, Di STAS, Vef…) se recalculează din acest Qc.
    #[test]
    fn qi_qf_overrides_drive_qc_and_downstream() {
        let mut s = section("A", None, 100.0, 0.0, 0.0, false);
        s.q_i_override = Some(12.0);
        s.q_f_override = Some(8.0);
        let mut result = vec![s];
        calculate_sections_in_place(&mut result, &constants(), 5.0, 1).unwrap();
        let a = &result[0];
        assert!((a.q_i - 12.0).abs() < 1e-9);
        assert!((a.q_f - 8.0).abs() < 1e-9);
        assert!((a.q_c - 10.0).abs() < 1e-9);
        assert!(a.d_calc > 0.0, "Dp trebuie recalculat din Qc forțat");
        assert!(a.d_std_int > 0.0 && a.v_real > 0.0 && a.re > 0.0);
    }

    // Override direct pe Qc are prioritate față de Qi/Qf.
    #[test]
    fn qc_override_wins_over_qi_qf() {
        let mut s = section("A", None, 100.0, 0.0, 0.02, false);
        s.q_c_override = Some(5.0);
        let mut result = vec![s];
        calculate_sections_in_place(&mut result, &constants(), 5.0, 1).unwrap();
        assert!((result[0].q_c - 5.0).abs() < 1e-9);
    }

    // Di STAS forțat manual: se folosește ca atare, De STAS ia rândul PEHD cel
    // mai apropiat, iar Vef/Re se calculează cu diametrul forțat.
    #[test]
    fn d_std_int_override_forces_diameter_and_recomputes() {
        let mut s = section("A", None, 100.0, 0.0, 0.0, false);
        s.q_c_override = Some(10.0);
        s.d_std_int_override = Some(99.4); // rândul PEHD 110/99.4
        let mut result = vec![s];
        calculate_sections_in_place(&mut result, &constants(), 5.0, 1).unwrap();
        let a = &result[0];
        assert!((a.d_std_int - 99.4).abs() < 1e-9);
        assert!((a.d_std_ext - 110.0).abs() < 1e-9);
        let q_m3s = 10.0 / 1000.0;
        let expected_v = 4.0 * q_m3s / (std::f64::consts::PI * 0.0994 * 0.0994);
        assert!((a.v_real - expected_v).abs() < 1e-6);
    }

    // Un Qi forțat pe un tronson din aval intră în Qf-ul (și deci în Qi/Qc) tronsonului din amonte.
    #[test]
    fn child_override_propagates_upstream() {
        let mut b = section("B", Some("A"), 100.0, 0.0, 0.01, false);
        b.q_i_override = Some(4.0);
        let mut result = vec![section("A", None, 50.0, 0.0, 0.02, false), b];
        calculate_route_flows(&mut result, 5.0, 1);
        assert!((result[0].q_f - 4.0).abs() < 1e-9);
        assert!((result[0].q_i - 5.0).abs() < 1e-9);
    }

    #[test]
    fn only_simultaneous_fires_are_added_up() {
        // Șase hidranți în serie, fiecare tronson cu 0.5 l/s consum.
        let mut chain: Vec<NetworkSection> = (0..6).map(|i| section(&i.to_string(), (i > 0).then(|| (i - 1).to_string()).as_deref(), 200.0, 0.5, 0.0, true)).collect();
        for (fires, expected) in [(0, 3.0), (1, 8.0), (2, 13.0), (9, 33.0)] {
            calculate_route_flows(&mut chain, 5.0, fires);
            assert!((chain[0].q_i - expected).abs() < 1e-9, "{fires} incendii: {}", chain[0].q_i);
        }
        // Pe ramuri diferite, trunchiul primește tot un singur hidrant (cel mai mare).
        let mut c = section("C", Some("A"), 100.0, 0.0, 0.0, true);
        c.q_ie_override = Some(10.0);
        let mut tree = vec![section("A", None, 100.0, 0.0, 0.0, false), section("B", Some("A"), 100.0, 0.0, 0.0, true), c];
        calculate_route_flows(&mut tree, 5.0, 1);
        assert_eq!(tree.iter().map(|s| s.q_i).collect::<Vec<_>>(), [10.0, 5.0, 10.0]);
    }

    #[test]
    fn cycles_are_found_and_very_long_chains_do_not_overflow_the_stack() {
        let chain = |n: usize| -> Vec<NetworkSection> { (0..n).map(|i| section(&i.to_string(), (i > 0).then(|| (i - 1).to_string()).as_deref(), 1.0, 0.0, 0.0, false)).collect() };
        // Copiii înaintea părinților: cel mai lung drum pornește de la primul tronson.
        let mut long = chain(200_000);
        long.reverse();
        assert!(calculate_sections_in_place(&mut long, &constants(), 5.0, 1).is_ok());
        long.last_mut().unwrap().parent_section_id = Some("199999".into());
        assert!(detect_cycle(&long));
        let mut own = chain(1);
        own[0].parent_section_id = Some("0".into());
        assert!(detect_cycle(&own));
        // Două ramuri care se unesc în același părinte nu sunt un ciclu.
        assert!(!detect_cycle(&[section("A", None, 1.0, 0.0, 0.0, false), section("B", Some("A"), 1.0, 0.0, 0.0, false), section("C", Some("A"), 1.0, 0.0, 0.0, false)]));
    }

    #[test]
    fn laminar_formula_stops_at_re_2300() {
        for (q, regime) in [(0.08, "laminar"), (0.09, "turbulent_smooth"), (0.14, "turbulent_smooth")] {
            let mut s = section("A", None, 100.0, 0.0, 0.0, false);
            (s.q_c_override, s.d_std_int_override) = (Some(q), Some(35.2));
            let mut r = vec![s];
            calculate_sections_in_place(&mut r, &constants(), 5.0, 1).unwrap();
            assert_eq!(r[0].regime, regime, "Re = {}", r[0].re);
        }
    }

    // Dp forțat manual, fără override pe Di STAS: snapping-ul folosește Dp-ul dat.
    #[test]
    fn d_calc_override_feeds_snapping() {
        let mut s = section("A", None, 100.0, 0.0, 0.0, false);
        s.q_c_override = Some(10.0);
        s.d_calc_override = Some(100.0);
        let mut result = vec![s];
        calculate_sections_in_place(&mut result, &constants(), 5.0, 1).unwrap();
        let a = &result[0];
        assert!((a.d_calc - 100.0).abs() < 1e-9);
        // primul standard cu d_int ≥ 100 este 125/113.0
        assert!((a.d_std_int - 113.0).abs() < 1e-9);
    }
}
