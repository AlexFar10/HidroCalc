//! Export și citire EPANET (.inp).
//!
//! Debitul distribuit al unui tronson se împarte egal între capetele lui; debitul din conductă
//! devine astfel Qc = (Qi + Qf)/2, cel cu care calculează și aplicația. EPANET calculează un
//! singur scenariu, deci incendiul se pune la hidranții de pe traseul critic (câte incendii
//! simultane s-au ales); pe celelalte ramuri debitele lui sunt mai mici decât cele din aplicație.

use crate::check::check_network;
use crate::model::ProjectData;
use crate::pipeline::{simultaneous_fires, ProjectResults};
use crate::schema::{flatten_with_group, meters_per_px};
use std::collections::HashMap;
use std::fmt::Write;

/// Vâscozitatea apei la 20 °C, față de care EPANET exprimă vâscozitatea relativă [m²/s].
const EPANET_VISCOSITY: f64 = 1.022e-6;

fn comment(s: &str) -> String {
    s.chars().map(|c| if c.is_control() || c == ';' { ' ' } else { c }).collect()
}

/// Fișierul .inp al rețelei. Eroare: numele tronsoanelor fără diametru sau fără lungime.
pub fn export(p: &ProjectData, r: &ProjectResults, scale_ratio: f64) -> Result<String, Vec<String>> {
    let secs = &p.network_sections;
    let bad: Vec<String> = secs.iter().filter(|s| s.d_std_int <= 0.0 || s.length <= 0.0).map(|s| s.name.clone()).collect();
    if secs.is_empty() || !bad.is_empty() {
        return Err(bad);
    }
    let index: HashMap<&str, usize> = secs.iter().enumerate().map(|(i, s)| (s.id.as_str(), i)).collect();
    let parent: Vec<Option<usize>> = secs.iter().map(|s| s.parent_section_id.as_deref().and_then(|p| index.get(p).copied())).collect();
    let mut demand: Vec<f64> = secs.iter().map(|s| s.q_extern + s.q_own / 2.0).collect();
    for (i, s) in secs.iter().enumerate() {
        if let Some(u) = parent[i] {
            demand[u] += s.q_own / 2.0;
        }
    }
    // Hidranții activi: întâi cei de pe traseul critic, dinspre capătul lui, apoi cei mai mari.
    let critical = check_network(p, r).critical.map(|c| c.sections).unwrap_or_default();
    let mut hydrants: Vec<usize> = (0..secs.len()).filter(|&i| secs[i].q_ie > 0.0).collect();
    hydrants.sort_by(|&a, &b| {
        let rank = |i: usize| critical.iter().rev().position(|&c| c == i).unwrap_or(usize::MAX);
        rank(a).cmp(&rank(b)).then(secs[b].q_ie.total_cmp(&secs[a].q_ie))
    });
    hydrants.truncate(simultaneous_fires(p));

    let mut o = String::new();
    let _ = writeln!(o, "[TITLE]\n{}\nExport HidroCalc. Debite in l/s, lungimi in m, diametre in mm.\n", comment(&p.general.name));
    o += "[JUNCTIONS]\n;ID  Cota  Debit\n";
    for (i, s) in secs.iter().enumerate() {
        let note = if s.cota_down.is_none() { " (cota lipseste)" } else { "" };
        let _ = writeln!(o, "J{} {:.2} {:.5} ;aval {}{note}", i + 1, s.cota_down.unwrap_or(0.0), demand[i], comment(&s.name));
    }
    let _ = writeln!(o, "\n[RESERVOIRS]\n;ID  Cota apei\nR1 {:.2}\n", r.reservoir.cota_radier);
    o += "[PIPES]\n;ID  Amonte  Aval  Lungime  Diametru  Rugozitate  Pierderi locale  Stare\n";
    for (i, s) in secs.iter().enumerate() {
        let up = parent[i].map_or("R1".to_string(), |u| format!("J{}", u + 1));
        let _ = writeln!(o, "P{0} {up} J{0} {1:.2} {2:.2} {3} {4} Open ;{5}", i + 1, s.length, s.d_std_int, p.network_constants.roughness * 1000.0, s.zeta, comment(&s.name));
    }
    if !hydrants.is_empty() {
        o += "\n[DEMANDS]\n;Nod  Debit  Model  Categorie\n";
        for &i in &hydrants {
            let _ = writeln!(o, "J{0} {1:.5} ;consum\nJ{0} {2:.5} ;incendiu", i + 1, demand[i], secs[i].q_ie);
        }
    }
    let _ = writeln!(
        o,
        "\n[OPTIONS]\nUnits LPS\nHeadloss D-W\nViscosity {:.5}\nSpecific Gravity 1\nTrials 100\nAccuracy 0.0001\nUnbalanced Continue 10\n\n[TIMES]\nDuration 0\n\n[REPORT]\nStatus No\nNodes All\nLinks All\n",
        p.network_constants.viscosity / EPANET_VISCOSITY
    );
    // Poziții: doar schema principală (subsistemele au plan propriu).
    let m = meters_per_px(scale_ratio);
    let (mut coords, mut vertices, mut start) = (String::new(), String::new(), None);
    for (el, group) in flatten_with_group(&p.network_schema) {
        let Some(i) = secs.iter().position(|s| group.is_empty() && s.schema_id.as_deref() == Some(el.id.as_str())) else { continue };
        let path = el.path();
        if let Some((x, y)) = path.last() {
            let _ = writeln!(coords, "J{} {:.2} {:.2}", i + 1, x * m, -y * m);
        }
        for (x, y) in &path[1..path.len() - 1] {
            let _ = writeln!(vertices, "P{} {:.2} {:.2}", i + 1, x * m, -y * m);
        }
        if parent[i].is_none() && start.is_none() {
            start = path.first().copied();
        }
    }
    if let Some((x, y)) = start {
        let _ = writeln!(coords, "R1 {:.2} {:.2}", x * m, -y * m);
    }
    let _ = writeln!(o, "[COORDINATES]\n{coords}\n[VERTICES]\n{vertices}\n[END]");
    Ok(o)
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Node {
    pub id: String,
    pub pos: Option<(f64, f64)>,
    pub elevation: f64,
    /// Consumul [l/s].
    pub demand: f64,
    /// Cota apei, dacă nodul e un rezervor.
    pub head: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pipe {
    pub id: String,
    pub from: usize,
    pub to: usize,
    pub length: f64,
    /// Diametrul interior [mm].
    pub diameter: f64,
    pub zeta: f64,
    pub vertices: Vec<(f64, f64)>,
}

/// Rețeaua citită, în unitățile aplicației (m, mm, l/s).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Network {
    pub title: String,
    pub nodes: Vec<Node>,
    pub pipes: Vec<Pipe>,
    /// Rugozitatea [m], doar pentru modelul Darcy–Weisbach.
    pub roughness: Option<f64>,
    /// Pompe și vane, pe care aplicația nu le are.
    pub skipped: usize,
}

/// (factor debit → l/s, unități americane)
fn units(name: &str) -> Option<(f64, bool)> {
    Some(match name.to_uppercase().as_str() {
        "CFS" => (28.316_846_6, true),
        "GPM" => (0.063_090_2, true),
        "MGD" => (43.812_636_4, true),
        "IMGD" => (52.616_782_4, true),
        "AFD" => (14.276_410_2, true),
        "LPS" => (1.0, false),
        "LPM" => (1.0 / 60.0, false),
        "MLD" => (11.574_074_1, false),
        "CMH" => (1.0 / 3.6, false),
        "CMD" => (1.0 / 86.4, false),
        _ => return None,
    })
}

pub fn parse(text: &str) -> Result<Network, String> {
    let mut section = String::new();
    let mut rows: HashMap<String, Vec<Vec<&str>>> = HashMap::new();
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[') {
            section = name.trim_end_matches(']').to_uppercase();
            continue;
        }
        rows.entry(section.clone()).or_default().push(line.split_whitespace().collect());
    }
    let get = |k: &str| rows.get(k).map(Vec::as_slice).unwrap_or_default();
    let num = |s: Option<&&str>| s.and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
    let option = |k: &str| get("OPTIONS").iter().find(|r| r[0].eq_ignore_ascii_case(k)).and_then(|r| r.get(1).copied());
    let unit = option("UNITS").unwrap_or("GPM");
    let (q, us) = units(unit).ok_or_else(|| format!("unități necunoscute: {unit}"))?;
    let (len, dia, rough) = if us { (0.3048, 25.4, 0.3048e-3) } else { (1.0, 1.0, 1e-3) };
    let mult = get("OPTIONS").iter().find(|r| r.len() > 2 && r[0].eq_ignore_ascii_case("DEMAND") && r[1].eq_ignore_ascii_case("MULTIPLIER")).and_then(|r| num(r.get(2))).unwrap_or(1.0);

    let mut net = Network { title: get("TITLE").first().map(|r| r.join(" ")).unwrap_or_default(), ..Default::default() };
    let mut index: HashMap<&str, usize> = HashMap::new();
    for (kind, head) in [("JUNCTIONS", false), ("RESERVOIRS", true), ("TANKS", true)] {
        for r in get(kind) {
            let z = num(r.get(1)).unwrap_or(0.0) * len;
            // La rezervoarele cu volum, apa stă la cota radierului + nivelul inițial.
            let level = if kind == "TANKS" { num(r.get(2)).unwrap_or(0.0) * len } else { 0.0 };
            let demand = if head { 0.0 } else { num(r.get(2)).unwrap_or(0.0) * q * mult };
            index.insert(r[0], net.nodes.len());
            net.nodes.push(Node { id: r[0].to_string(), pos: None, elevation: z, demand, head: head.then_some(z + level) });
        }
    }
    // [DEMANDS] înlocuiește debitul din [JUNCTIONS]; categoriile aceluiași nod se adună.
    let mut sums: HashMap<usize, f64> = HashMap::new();
    for r in get("DEMANDS") {
        if let Some(&i) = index.get(r[0]) {
            *sums.entry(i).or_default() += num(r.get(1)).unwrap_or(0.0) * q * mult;
        }
    }
    sums.into_iter().for_each(|(i, d)| net.nodes[i].demand = d);
    for r in get("COORDINATES") {
        if let (Some(&i), Some(x), Some(y)) = (index.get(r[0]), num(r.get(1)), num(r.get(2))) {
            net.nodes[i].pos = Some((x, y));
        }
    }
    let mut vertices: HashMap<&str, Vec<(f64, f64)>> = HashMap::new();
    for r in get("VERTICES") {
        if let (Some(x), Some(y)) = (num(r.get(1)), num(r.get(2))) {
            vertices.entry(r[0]).or_default().push((x, y));
        }
    }
    let darcy = option("HEADLOSS").is_some_and(|h| h.to_uppercase().starts_with('D'));
    for r in get("PIPES") {
        let (Some(&from), Some(&to)) = (r.get(1).and_then(|n| index.get(n)), r.get(2).and_then(|n| index.get(n))) else { continue };
        let Some(length) = num(r.get(3)) else { continue };
        if darcy && net.roughness.is_none() {
            net.roughness = num(r.get(5)).filter(|k| *k > 0.0).map(|k| k * rough);
        }
        net.pipes.push(Pipe {
            id: r[0].to_string(),
            from,
            to,
            length: length * len,
            diameter: num(r.get(4)).unwrap_or(0.0) * dia,
            zeta: num(r.get(6)).unwrap_or(0.0),
            vertices: vertices.remove(r[0]).unwrap_or_default(),
        });
    }
    net.skipped = get("PUMPS").len() + get("VALVES").len();
    if net.pipes.is_empty() {
        return Err("fișierul nu conține conducte".into());
    }
    Ok(net)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calculations::network::NetworkSection;
    use crate::pipeline::{compute, compute_network};

    /// Debitul din fiecare conductă, adunând consumurile din aval ca în EPANET, e cel al aplicației.
    #[test]
    fn exported_demands_reproduce_the_pipe_flows() {
        let mut p = ProjectData::default();
        (p.reservoir.cota_teren, p.reservoir.hb) = (100.0, 14.0);
        for (id, parent, q, hydrant) in [("a", None, 0.0, true), ("b", Some("a"), 1.2, false), ("c", Some("a"), 0.0, false), ("d", Some("c"), 0.4, true)] {
            let mut s = NetworkSection::new(id.into(), format!("Tr {id}; x"));
            (s.length, s.q_linear, s.q_extern, s.has_hydrant, s.zeta) = (150.0, 0.004, q, hydrant, 1.5);
            s.cota_down = Some(if id == "d" { 90.0 } else { 70.0 });
            s.parent_section_id = parent.map(Into::into);
            p.network_sections.push(s);
        }
        compute_network(&mut p).unwrap();
        let text = export(&p, &compute(&p), 1000.0).unwrap();
        let net = parse(&text).unwrap();
        assert_eq!((net.pipes.len(), net.nodes.len(), net.skipped), (4, 5, 0));
        assert!((net.roughness.unwrap() - p.network_constants.roughness).abs() < 1e-12);
        assert_eq!(net.nodes[4].head, Some(114.0));
        fn below(net: &Network, n: usize) -> f64 {
            net.nodes[n].demand + net.pipes.iter().filter(|x| x.from == n).map(|x| below(net, x.to)).sum::<f64>()
        }
        for (i, s) in p.network_sections.iter().enumerate() {
            let q = below(&net, net.pipes[i].to);
            // „b” nu are hidrant în aval, iar restul e traseul critic: toate debitele coincid.
            assert!((q - s.q_c).abs() < 1e-4, "{}: {q} față de {}", s.name, s.q_c);
            assert!((net.pipes[i].diameter - s.d_std_int).abs() < 0.01);
        }
    }

    #[test]
    fn unsized_pipes_are_reported_and_us_units_are_converted() {
        let mut p = ProjectData::default();
        let mut s = NetworkSection::new("a".into(), "Mare".into());
        (s.length, s.q_extern) = (100.0, 900.0);
        p.network_sections = vec![s];
        compute_network(&mut p).unwrap();
        assert_eq!(export(&p, &compute(&p), 1000.0), Err(vec!["Mare".to_string()]));
        let net = parse("[JUNCTIONS]\n1 100 50\n[TANKS]\nT 200 10\n[PIPES]\np T 1 1000 12 100\n[PUMPS]\nx T 1 HEAD 1\n[COORDINATES]\n1 5 6\n").unwrap();
        assert!((net.nodes[0].elevation - 30.48).abs() < 1e-9 && (net.nodes[0].demand - 3.15451).abs() < 1e-5);
        assert_eq!((net.nodes[1].head.map(|h| (h * 100.0).round()), net.skipped, net.roughness), (Some(6401.0), 1, None));
        assert!((net.pipes[0].diameter - 304.8).abs() < 1e-9);
        assert!(parse("ceva").is_err());
    }
}
