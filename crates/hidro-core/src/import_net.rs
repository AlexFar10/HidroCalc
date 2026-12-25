//! Transformă trasee oarecare (GIS, CAD, EPANET) într-o rețea ramificată orientată dinspre
//! rezervor, așa cum o cere calculul.

use crate::calculations::network::PEHD_DIAMETERS;
use crate::export::epanet::Network;
use crate::geo::{compute_tile_zoom, latlng_to_world, stereo70_to_wgs84, LatLng, MapAnchor};
use crate::gis::{Coords, Line};
use crate::model::{ProjectData, SchemaElement, SchemaKind, MAX_SECTIONS};
use crate::schema::{build_sections_from_schema, meters_per_px, tronson_end, BOX_W};
use std::collections::{HashMap, VecDeque};

type Pt = (f64, f64);

fn dist(a: Pt, b: Pt) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Punctele apropiate (sub `tol`) devin același nod.
struct Nodes {
    tol: f64,
    at: Vec<Pt>,
    grid: HashMap<(i64, i64), Vec<usize>>,
}

impl Nodes {
    fn new(tol: f64) -> Self {
        Self { tol: tol.max(1e-9), at: Vec::new(), grid: HashMap::new() }
    }

    fn cell(&self, p: Pt) -> (i64, i64) {
        ((p.0 / self.tol).floor() as i64, (p.1 / self.tol).floor() as i64)
    }

    fn find(&self, p: Pt) -> Option<usize> {
        let (cx, cy) = self.cell(p);
        let near = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (cx + dx, cy + dy)));
        near.filter_map(|c| self.grid.get(&c)).flatten().copied().filter(|&i| dist(self.at[i], p) <= self.tol).min_by(|&a, &b| dist(self.at[a], p).total_cmp(&dist(self.at[b], p)))
    }

    fn insert(&mut self, p: Pt) -> usize {
        self.find(p).unwrap_or_else(|| {
            self.at.push(p);
            let c = self.cell(p);
            self.grid.entry(c).or_default().push(self.at.len() - 1);
            self.at.len() - 1
        })
    }
}

/// Ce a rezultat din orientare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Oriented {
    pub pipes: usize,
    /// Conducte care închid inele; aplicația calculează doar rețele ramificate.
    pub loops: usize,
    /// Grupuri de conducte nelegate de restul rețelei.
    pub islands: usize,
}

/// Ordinea și sensul muchiilor, parcurse în lățime dinspre `roots`: (muchie, inversată, inel).
/// Muchiile care închid inele vin la sfârșit.
fn orient(ends: &[(usize, usize)], n_nodes: usize, roots: &[usize]) -> (Vec<(usize, bool, bool)>, Oriented) {
    let mut at: Vec<Vec<usize>> = vec![Vec::new(); n_nodes];
    for (e, (a, b)) in ends.iter().enumerate() {
        at[*a].push(e);
        at[*b].push(e);
    }
    let (mut seen, mut used) = (vec![false; n_nodes], vec![false; ends.len()]);
    let (mut order, mut rings) = (Vec::new(), Vec::new());
    let mut stats = Oriented { pipes: ends.len(), ..Default::default() };
    let mut queue: VecDeque<usize> = VecDeque::new();
    // Întâi rădăcinile date, apoi câte un capăt liber din fiecare grup rămas.
    let leaves = (0..n_nodes).filter(|&n| at[n].len() == 1).chain(0..n_nodes);
    let mut first = true;
    for start in roots.iter().copied().chain(leaves) {
        if seen[start] || at[start].is_empty() {
            continue;
        }
        let expected = roots.contains(&start) || (first && roots.is_empty());
        if !expected {
            stats.islands += 1;
        }
        first = false;
        seen[start] = true;
        queue.push_back(start);
        while let Some(n) = queue.pop_front() {
            for &e in &at[n] {
                if std::mem::replace(&mut used[e], true) {
                    continue;
                }
                let reversed = ends[e].0 != n;
                let other = if reversed { ends[e].0 } else { ends[e].1 };
                if std::mem::replace(&mut seen[other], true) {
                    rings.push((e, reversed, true));
                } else {
                    order.push((e, reversed, false));
                    queue.push_back(other);
                }
            }
        }
    }
    stats.loops = rings.len();
    order.extend(rings);
    (order, stats)
}

/// Rupe liniile acolo unde capătul alteia le atinge pe parcurs (ramificații în T).
/// `None` = ar ieși mai mult de `max` linii.
fn split_at_ends(lines: Vec<Line>, tol: f64, max: usize) -> Option<Vec<Line>> {
    // Capetele, pe o grilă rară, ca fiecare segment să verifice doar vecinii lui.
    let size = tol.max(lines.iter().map(|l| l.pts.windows(2).map(|w| dist(w[0], w[1])).sum::<f64>()).sum::<f64>() / lines.len().max(1) as f64);
    let cell = |v: f64| (v / size).floor() as i64;
    let mut grid: HashMap<(i64, i64), Vec<Pt>> = HashMap::new();
    for p in lines.iter().flat_map(|l| [l.pts[0], l.pts[l.pts.len() - 1]]) {
        grid.entry((cell(p.0), cell(p.1))).or_default().push(p);
    }
    let mut out = Vec::new();
    for l in lines {
        let (start, end) = (l.pts[0], l.pts[l.pts.len() - 1]);
        let mut cur = vec![start];
        for w in l.pts.windows(2) {
            let (a, b) = (w[0], w[1]);
            let len2 = (b.0 - a.0).powi(2) + (b.1 - a.1).powi(2);
            let mut cuts: Vec<(f64, Pt)> = Vec::new();
            let range = |p: f64, q: f64| (cell(p.min(q) - tol), cell(p.max(q) + tol));
            let ((x0, x1), (y0, y1)) = (range(a.0, b.0), range(a.1, b.1));
            // Un segment uriaș față de restul ar acoperi prea multe celule: le luăm pe cele ocupate.
            let huge = (x1 - x0 + 1).saturating_mul(y1 - y0 + 1) > grid.len() as i64;
            let hits: Vec<Pt> = if huge {
                grid.iter().filter(|(c, _)| (x0..=x1).contains(&c.0) && (y0..=y1).contains(&c.1)).flat_map(|(_, v)| v.iter().copied()).collect()
            } else {
                (x0..=x1).flat_map(|x| (y0..=y1).map(move |y| (x, y))).filter_map(|c| grid.get(&c)).flatten().copied().collect()
            };
            for p in hits {
                if len2 == 0.0 || dist(p, start) <= tol || dist(p, end) <= tol {
                    continue;
                }
                let t = (((p.0 - a.0) * (b.0 - a.0) + (p.1 - a.1) * (b.1 - a.1)) / len2).clamp(0.0, 1.0);
                if dist(p, (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)) <= tol {
                    cuts.push((t, p));
                }
            }
            cuts.sort_by(|p, q| p.0.total_cmp(&q.0));
            for (_, p) in cuts {
                if dist(p, cur[0]) > tol {
                    if out.len() >= max {
                        return None;
                    }
                    cur.push(p);
                    out.push(Line { pts: std::mem::replace(&mut cur, vec![p]), ..l.clone() });
                }
            }
            if cur.last() != Some(&b) {
                cur.push(b);
            }
        }
        if cur.len() >= 2 {
            out.push(Line { pts: cur, ..l });
        }
    }
    (out.len() <= max).then_some(out)
}

fn tronson(id: String, label: String, pts: &[Pt]) -> SchemaElement {
    let (a, b) = (pts[0], pts[pts.len() - 1]);
    let mut e = SchemaElement { id, kind: SchemaKind::Tronson, x: a.0, y: a.1, x2: Some(b.0), y2: Some(b.1), label: Some(label), ..Default::default() };
    e.set_bends(&pts[1..pts.len() - 1]);
    e
}

/// Punctele din care pornește apa: rezervoarele și sursele din desen.
fn sources(schema: &[SchemaElement]) -> Vec<Pt> {
    schema.iter().filter(|e| matches!(e.kind, SchemaKind::Rezervor | SchemaKind::Sursa)).map(|e| (e.x + e.w.unwrap_or(BOX_W) / 2.0, e.y)).collect()
}

/// Adaugă traseele în desenul proiectului. Coordonatele geografice se așază pe hartă (care se
/// ancorează acum, dacă nu era); cele locale, în centrul `center`. `tol` = distanța [m] sub care
/// două capete sunt considerate legate. `None` = desenul ar trece de [`MAX_SECTIONS`]; proiectul
/// rămâne neschimbat.
pub fn add_lines(p: &mut ProjectData, lines: Vec<Line>, coords: Coords, center: Pt, tol: f64, mut new_id: impl FnMut() -> String) -> Option<Oriented> {
    let ratio = p.network_canvas_settings.get("scaleRatio").and_then(serde_json::Value::as_f64).unwrap_or(1000.0);
    let m = meters_per_px(ratio);
    let all = || lines.iter().flat_map(|l| l.pts.iter().copied());
    let (x0, x1) = all().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.0), b.max(q.0)));
    let (y0, y1) = all().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.1), b.max(q.1)));
    let mid = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let geo = |q: Pt| if coords == Coords::Stereo70 { stereo70_to_wgs84(q.0, q.1) } else { LatLng { lat: q.1, lng: q.0 } };
    let mut anchor = None;
    let to_world: Box<dyn Fn(Pt) -> Pt> = if coords == Coords::Local {
        Box::new(move |q| (center.0 + (q.0 - mid.0) / m, center.1 - (q.1 - mid.1) / m))
    } else {
        let mut a = p.network_canvas_settings.map_anchor.unwrap_or_else(|| {
            let c = geo(mid);
            MapAnchor { lat: c.lat, lng: c.lng, world_x: center.0, world_y: center.1, tile_zoom: 0.0 }
        });
        a.tile_zoom = compute_tile_zoom(a.lat, ratio);
        anchor = Some(a);
        let rot = p.network_canvas_settings.get("mapRotation").and_then(serde_json::Value::as_f64).unwrap_or(0.0);
        Box::new(move |q| {
            let g = geo(q);
            latlng_to_world(g.lat, g.lng, &a, rot)
        })
    };
    let world: Vec<Line> = lines.iter().map(|l| Line { pts: l.pts.iter().map(|q| to_world(*q)).collect(), ..l.clone() }).collect();
    let tol = (tol / m).max(1e-6);
    let mut n = p.network_schema.iter().filter(|e| e.kind == SchemaKind::Tronson).count();
    // Limita se aplică după rupere: câteva mii de linii care se ating pot da milioane de bucăți.
    let world = split_at_ends(world, tol, MAX_SECTIONS.saturating_sub(n))?;
    if anchor.is_some() {
        p.network_canvas_settings.map_anchor = anchor;
    }
    let mut nodes = Nodes::new(tol);
    let ends: Vec<(usize, usize)> = world.iter().map(|l| (nodes.insert(l.pts[0]), nodes.insert(l.pts[l.pts.len() - 1]))).collect();
    // Rădăcina: capătul cel mai apropiat de fiecare rezervor desenat.
    let nearest = |s: Pt| (0..nodes.at.len()).min_by(|&a, &b| dist(nodes.at[a], s).total_cmp(&dist(nodes.at[b], s)));
    let roots: Vec<usize> = sources(&p.network_schema).into_iter().filter_map(nearest).collect();
    let (order, stats) = orient(&ends, nodes.at.len(), &roots);
    for (e, reversed, _) in order {
        let mut pts = world[e].pts.clone();
        let last = pts.len() - 1;
        (pts[0], pts[last]) = (nodes.at[ends[e].0], nodes.at[ends[e].1]);
        if reversed {
            pts.reverse();
        }
        n += 1;
        p.network_schema.push(tronson(new_id(), format!("Tr {n}"), &pts));
    }
    Some(stats)
}

/// Întoarce tronsoanele desenate greșit, astfel încât apa să curgă dinspre rezervor.
/// `None` dacă desenul nu are rezervor sau sursă.
pub fn reorient(p: &mut ProjectData, tol_px: f64) -> Option<Oriented> {
    let from = sources(&p.network_schema);
    let pipes: Vec<usize> = (0..p.network_schema.len()).filter(|&i| p.network_schema[i].kind == SchemaKind::Tronson).collect();
    if from.is_empty() || pipes.is_empty() {
        return None;
    }
    let mut nodes = Nodes::new(tol_px);
    let ends: Vec<(usize, usize)> = pipes
        .iter()
        .map(|&i| {
            let e = &p.network_schema[i];
            (nodes.insert((e.x, e.y)), nodes.insert(tronson_end(e)))
        })
        .collect();
    let roots: Vec<usize> = from.into_iter().filter_map(|s| (0..nodes.at.len()).min_by(|&a, &b| dist(nodes.at[a], s).total_cmp(&dist(nodes.at[b], s)))).collect();
    let (order, stats) = orient(&ends, nodes.at.len(), &roots);
    for (e, reversed, _) in order {
        if reversed {
            let el = &mut p.network_schema[pipes[e]];
            let mut path = el.path();
            path.reverse();
            (el.x, el.y) = path[0];
            let last = path[path.len() - 1];
            (el.x2, el.y2) = (Some(last.0), Some(last.1));
            el.set_bends(&path[1..path.len() - 1]);
        }
    }
    Some(stats)
}

/// Proiect nou dintr-o rețea EPANET: desen, lungimi, diametre, cote și consumuri.
pub fn project_from_epanet(net: &Network, mut p: ProjectData, mut new_id: impl FnMut() -> String) -> (ProjectData, Oriented) {
    p.general.name = net.title.clone();
    let ends: Vec<(usize, usize)> = net.pipes.iter().map(|x| (x.from, x.to)).collect();
    let roots: Vec<usize> = (0..net.nodes.len()).filter(|&i| net.nodes[i].head.is_some()).collect();
    let (order, stats) = orient(&ends, net.nodes.len(), &roots);
    let pos = layout(net, &order);
    let total: f64 = net.pipes.iter().map(|x| x.length).sum();
    let drawn: f64 = ends.iter().map(|&(a, b)| dist(pos[a], pos[b])).sum();
    // Coordonatele EPANET pot fi în orice unitate: desenul se potrivește după lungimea totală.
    let m = meters_per_px(1000.0);
    let k = if drawn > 0.0 { total / drawn / m } else { 1.0 };
    let (cx, cy) = pos.first().copied().unwrap_or_default();
    let world = |q: Pt| ((q.0 - cx) * k, -(q.1 - cy) * k);
    let mut info: HashMap<String, usize> = HashMap::new();
    for &(e, reversed, _) in &order {
        let x = &net.pipes[e];
        let mut pts = vec![world(pos[x.from])];
        pts.extend(x.vertices.iter().map(|v| world(*v)));
        pts.push(world(pos[x.to]));
        if reversed {
            pts.reverse();
        }
        let mut el = tronson(new_id(), x.id.clone(), &pts);
        el.override_length = Some(x.length);
        info.insert(el.id.clone(), e);
        p.network_schema.push(el);
    }
    for &r in &roots {
        let q = world(pos[r]);
        p.network_schema.push(SchemaElement { id: new_id(), kind: SchemaKind::Rezervor, x: q.0 - BOX_W / 2.0, y: q.1, label: Some(net.nodes[r].id.clone()), ..Default::default() });
    }
    if let Some(r) = net.roughness {
        p.network_constants.roughness = r;
    }
    p.network_sections = build_sections_from_schema(&p.network_schema, &[], 1000.0, &mut new_id);
    // Legăturile și consumurile vin din fișier, nu din distanțele de pe desen.
    let section_of: HashMap<usize, String> = p.network_sections.iter().filter_map(|s| Some((*info.get(s.schema_id.as_deref()?)?, s.id.clone()))).collect();
    let down = |e: usize, reversed: bool| if reversed { ends[e].0 } else { ends[e].1 };
    let feeder: HashMap<usize, usize> = order.iter().filter(|o| !o.2).map(|&(e, r, _)| (down(e, r), e)).collect();
    let how: HashMap<usize, (bool, bool)> = order.iter().map(|&(e, r, ring)| (e, (r, ring))).collect();
    for s in &mut p.network_sections {
        let Some(&e) = s.schema_id.as_deref().and_then(|id| info.get(id)) else { continue };
        let x = &net.pipes[e];
        let (reversed, ring) = how[&e];
        let (up, dn) = if reversed { (x.to, x.from) } else { (x.from, x.to) };
        s.parent_section_id = feeder.get(&up).and_then(|f| section_of.get(f)).cloned();
        s.drawn_parent = s.parent_section_id.clone();
        s.zeta = x.zeta;
        // Consumul unui nod aparține conductei care îl alimentează, nu și celei care închide inelul.
        s.q_extern = if ring { 0.0 } else { net.nodes[dn].demand.max(0.0) };
        let known = PEHD_DIAMETERS.iter().any(|d| (d.d_int - x.diameter).abs() < 0.05);
        s.d_std_int_override = (x.diameter > 0.0).then_some(if known { x.diameter } else { (x.diameter * 10.0).round() / 10.0 });
        for (node, cota, source) in [(up, &mut s.cota_up, &mut s.cota_up_source), (dn, &mut s.cota_down, &mut s.cota_down_source)] {
            if net.nodes[node].head.is_none() {
                *cota = Some(net.nodes[node].elevation);
                *source = Some("manual".into());
            }
        }
    }
    (p, stats)
}

/// Pozițiile nodurilor; cele fără coordonate se așază ca un arbore, de la stânga la dreapta.
fn layout(net: &Network, order: &[(usize, bool, bool)]) -> Vec<Pt> {
    if net.nodes.iter().all(|n| n.pos.is_some()) {
        return net.nodes.iter().filter_map(|n| n.pos).collect();
    }
    let mut depth = vec![0usize; net.nodes.len()];
    let mut row = vec![0usize; net.nodes.len()];
    let mut taken: HashMap<usize, usize> = HashMap::new();
    for &(e, reversed, ring) in order {
        let (a, b) = if reversed { (net.pipes[e].to, net.pipes[e].from) } else { (net.pipes[e].from, net.pipes[e].to) };
        if !ring {
            depth[b] = depth[a] + 1;
            let next = taken.entry(depth[b]).or_default();
            row[b] = (*next).max(row[a]);
            *next = row[b] + 1;
        }
    }
    (0..net.nodes.len()).map(|i| (depth[i] as f64 * 100.0, -(row[i] as f64) * 100.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::{compute, compute_network};
    use crate::schema::unconnected_sections;

    fn line(pts: &[Pt]) -> Line {
        Line { layer: String::new(), name: None, pts: pts.to_vec() }
    }

    fn ids() -> impl FnMut() -> String {
        let mut n = 0;
        move || {
            n += 1;
            format!("id{n}")
        }
    }

    #[test]
    fn scattered_lines_become_a_connected_oriented_network() {
        let mut p = ProjectData::default();
        // Rezervorul e la capătul din dreapta; toate liniile sunt desenate invers sau amestecat.
        p.network_schema.push(SchemaElement { id: "r".into(), kind: SchemaKind::Rezervor, x: 1000.0, y: 0.0, ..Default::default() });
        // Trunchi de 400 m cu o ramură în T la 100 m (la 0,3 m de el) și un inel.
        let lines = vec![line(&[(0.0, 0.0), (400.0, 0.0)]), line(&[(100.0, 0.3), (100.0, 80.0)]), line(&[(100.0, 80.0), (0.0, 0.0)])];
        let mut id = ids();
        let stats = add_lines(&mut p, lines, Coords::Local, (0.0, 0.0), 0.5, &mut id).unwrap();
        assert_eq!(stats, Oriented { pipes: 4, loops: 1, islands: 0 });
        p.network_sections = build_sections_from_schema(&p.network_schema, &[], 1000.0, &mut id);
        assert_eq!(p.network_sections.iter().filter(|s| s.parent_section_id.is_none()).count(), 1, "un singur tronson pornește din rezervor");
        assert!((p.network_sections[0].length - 300.0).abs() < 1.0, "primul tronson e cel de lângă rezervor, până la ramificație");
        compute_network(&mut p).unwrap();

        // Un tronson întors de utilizator se repară cu „Orientează dinspre rezervor”.
        p.network_schema.retain(|e| e.id != "r");
        let first = p.network_schema[0].path()[0];
        p.network_schema.push(SchemaElement { id: "r".into(), kind: SchemaKind::Rezervor, x: first.0 - BOX_W / 2.0, y: first.1, ..Default::default() });
        let before = p.network_schema.clone();
        let e = &mut p.network_schema[1];
        let (a, b) = ((e.x, e.y), tronson_end(e));
        (e.x, e.y, e.x2, e.y2) = (b.0, b.1, Some(a.0), Some(a.1));
        assert!(!unconnected_sections(&p.network_schema, &build_sections_from_schema(&p.network_schema, &[], 1000.0, &mut id)).is_empty());
        reorient(&mut p, 2.0).unwrap();
        assert_eq!(p.network_schema, before);
    }

    #[test]
    fn geographic_lines_anchor_the_map() {
        let mut p = ProjectData::default();
        let stats = add_lines(&mut p, vec![line(&[(21.20, 45.75), (21.21, 45.75)])], Coords::Wgs84, (10.0, 20.0), 0.5, ids()).unwrap();
        assert_eq!((stats.pipes, p.network_canvas_settings.map_anchor.is_some()), (1, true));
        let real = 0.01f64.to_radians() * 6_378_137.0 * 45.75f64.to_radians().cos();
        let drawn = p.network_schema[0].path_length() * meters_per_px(1000.0);
        assert!((drawn - real).abs() < 1.0, "{drawn} față de {real}");
    }

    #[test]
    fn epanet_round_trip_keeps_the_hydraulics() {
        let mut p = ProjectData::default();
        (p.reservoir.cota_teren, p.reservoir.hb) = (100.0, 14.0);
        let tr = |id: &str, a: Pt, b: Pt| tronson(id.into(), id.into(), &[a, b]);
        p.network_schema = vec![tr("a", (0.0, 0.0), (900.0, 0.0)), tr("b", (900.0, 0.0), (900.0, 700.0)), tr("c", (900.0, 0.0), (1500.0, 0.0))];
        let mut id = ids();
        p.network_sections = build_sections_from_schema(&p.network_schema, &[], 1000.0, &mut id);
        for s in &mut p.network_sections {
            (s.q_extern, s.cota_up, s.cota_down, s.zeta) = (1.5, Some(90.0), Some(80.0), 2.0);
        }
        compute_network(&mut p).unwrap();
        let text = crate::export::epanet::export(&p, &compute(&p), 1000.0).unwrap();
        let (mut q, stats) = project_from_epanet(&crate::export::epanet::parse(&text).unwrap(), ProjectData::default(), &mut id);
        assert_eq!(stats, Oriented { pipes: 3, loops: 0, islands: 0 });
        compute_network(&mut q).unwrap();
        for (a, b) in p.network_sections.iter().zip(&q.network_sections) {
            assert!((a.q_c - b.q_c).abs() < 1e-4 && (a.h_tot - b.h_tot).abs() < 0.01 && (a.length - b.length).abs() < 0.01, "{} {} / {} {}", a.q_c, a.h_tot, b.q_c, b.h_tot);
            assert_eq!((a.parent_section_id.is_some(), b.cota_down), (b.parent_section_id.is_some(), Some(80.0)));
        }
        assert!(unconnected_sections(&q.network_schema, &q.network_sections).is_empty());
    }

    #[test]
    fn the_limit_counts_the_pieces_after_splitting() {
        // 100 de linii lungi, fiecare atinsă de aceleași 100 de capete: 10.000 de bucăți.
        let mut lines: Vec<Line> = (0..100).map(|i| line(&[(0.0, i as f64 * 1e-4), (1000.0, i as f64 * 1e-4)])).collect();
        lines.extend((1..=100).map(|i| line(&[(i as f64 * 9.0, 0.005), (i as f64 * 9.0, 50.0)])));
        let mut p = ProjectData::default();
        assert_eq!(add_lines(&mut p, lines, Coords::Local, (0.0, 0.0), 0.5, ids()), None);
        assert!(p.network_schema.is_empty() && p.network_canvas_settings.map_anchor.is_none());
        // Ce e deja desenat intră în limită.
        p.network_schema = (0..MAX_SECTIONS).map(|i| tronson(i.to_string(), i.to_string(), &[(0.0, 0.0), (1.0, 0.0)])).collect();
        assert_eq!(add_lines(&mut p, vec![line(&[(0.0, 0.0), (9.0, 0.0)])], Coords::Local, (0.0, 0.0), 0.5, ids()), None);
    }
}
