//! Proiecte de probă, câte unul pe caz: pagini ca imagini și toate exporturile, în `HIDRO_DEMO`.
//! `HIDRO_DEMO=dosar cargo test -p hidrocalc demo_base -- --ignored`, apoi `demo_case` și
//! `demo_home`. Au nevoie de internet (harta și terenul).

use super::*;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use hidro_core::check::check_network;
use hidro_core::model::{PublicConsumer, SchemaElement, SchemaKind};
use hidro_core::progress::{DOCUMENTS, SIZING};
use network_ui::{ResultsTab, RoutePanel, SideTab};
use std::path::{Path, PathBuf};

type H = Harness<'static, HidroApp>;

fn root() -> Option<PathBuf> {
    std::env::var("HIDRO_DEMO").ok().map(PathBuf::from)
}

fn window(dark: bool, dir: &Path) -> H {
    std::fs::create_dir_all(dir).unwrap();
    let db = std::env::temp_dir().join(format!("hidrocalc-demo-{}.db", uuid::Uuid::new_v4()));
    let theme = if dark { egui::Theme::Dark } else { egui::Theme::Light };
    Harness::builder().with_size(egui::vec2(1360.0, 880.0)).with_theme(theme).wgpu().build_eframe(move |cc| HidroApp::with_db(cc, Settings { dark, ..Default::default() }, Db::open(&db)))
}

/// Străzile din imaginea hărții (pixeli de ecran) în coordonatele desenului.
fn at(x: f64, y: f64) -> (f64, f64) {
    ((x - 398.0) * 2.4248 - 13.74, (y - 207.0) * 2.4249 - 728.64)
}

fn pipe(id: &str, pts: &[(f64, f64)]) -> SchemaElement {
    let (a, b) = (pts[0], *pts.last().unwrap());
    let mut e = SchemaElement { id: id.to_lowercase(), kind: SchemaKind::Tronson, x: a.0, y: a.1, x2: Some(b.0), y2: Some(b.1), label: Some(id.into()), ..Default::default() };
    e.set_bends(&pts[1..pts.len() - 1]);
    e
}

fn node(id: &str, kind: SchemaKind, (x, y): (f64, f64)) -> SchemaElement {
    SchemaElement { id: id.into(), kind, x, y, ..Default::default() }
}

fn village(name: &str) -> ProjectData {
    let mut p = ProjectData::new(uuid::Uuid::new_v4().to_string(), now_iso(), "2026-12-28".into());
    p.general.name = name.into();
    p.general.locality = "Honțișor".into();
    p.general.county = "Arad".into();
    p.general.beneficiary = "Beneficiar de probă".into();
    p.general.designer = "Proiectant de probă".into();
    p.general.water_source = "captare subterană".into();
    p.consumers.inhabitants = 500.0;
    let c = |kind: &str, n: f64, unit: &str, q: f64| PublicConsumer {
        id: uuid::Uuid::new_v4().to_string(),
        kind: kind.into(),
        quantity: 1.0,
        num_consumers: n,
        unit_type: unit.into(),
        q_specific: q,
        ..Default::default()
    };
    p.consumers.public_consumers = vec![c("Școală gimnazială", 80.0, "elevi", 50.0), c("Primărie", 12.0, "angajat", 30.0), c("Magazin alimentar", 60.0, "clienți", 10.0)];
    p.reservoir.coef_debit_min = 0.3;
    p.reservoir.t_av = 8.0;
    p.reservoir.ti = 2.0;
    p.network_constants.economic_velocity = 0.55;
    p
}

fn commit(p: &mut ProjectData) {
    network_ui::sections_from_drawing(p);
}

fn solve(p: &mut ProjectData) -> hidro_core::pipeline::ProjectResults {
    p.consumers.perspective_inhabitants = pipeline::perspective_inhabitants(p);
    let _ = pipeline::compute_network(p);
    pipeline::compute(p)
}

/// Debitul distribuit care aduce rețeaua la Q_dim.
fn balance(p: &mut ProjectData) {
    let r = solve(p);
    let c = check_network(p, &r);
    for s in &mut p.network_sections {
        s.q_linear += (c.q_needed - c.q_in) / c.total_length;
    }
    solve(p);
}

fn wait(h: &mut H, ms: u64) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(ms) {
        h.run_steps(2);
        std::thread::sleep(Duration::from_millis(60));
    }
    h.run_steps(4);
}

fn go(h: &mut H, step: u32) {
    h.state_mut().project.as_mut().unwrap().current_step = step;
    let map = h.state().project.as_ref().unwrap().network_canvas_settings.map_anchor.is_some();
    wait(h, if map && [1, ROUTE, SIZING, DOCUMENTS].contains(&step) { 1500 } else { 60 });
}

fn save(h: &mut H, dir: &Path, name: &str) {
    h.state_mut().toasts.clear();
    h.run_steps(2);
    h.render().unwrap().save(dir.join(format!("{name}.png"))).unwrap();
}

const PAGES: [&str; STEPS] = ["date generale", "consumatori", "necesar", "cerinta", "hidranti", "debite de dimensionare", "rezervor", "traseu", "dimensionare", "rezultate", "documente"];

fn pages(h: &mut H, dir: &Path) {
    for (i, name) in PAGES.iter().enumerate() {
        go(h, i as u32 + 1);
        save(h, dir, &format!("pasul {:02} - {name}", i + 1));
    }
}

/// Toate exporturile; ce nu se poate face rămâne scris, cu motivul arătat în aplicație.
fn exports(h: &mut H, dir: &Path) {
    use ExportId::*;
    std::fs::create_dir_all(dir).unwrap();
    h.run_steps(3);
    let queue = [Json, Png2d, Dxf2d, Png3d, Dxf3d, Glb, Stl, DocMemoriu, PdfReport, PdfPlan, Xlsx, Inp, DxfProfile];
    let all = queue.len();
    let mut job = ExportJob { folder: Some(dir.into()), queue: Default::default(), ok: Vec::new(), errs: Vec::new(), work: None };
    let ctx = h.ctx.clone();
    for id in queue {
        let app = h.state_mut();
        let bytes = if id.is_slow() { app.export_in_background(&ctx, id).recv_timeout(Duration::from_secs(50)).unwrap_or_else(|e| Err(e.to_string())) } else { app.export_bytes(id) };
        app.write_export(&mut job, id, bytes);
    }
    let text = format!("{} din {all} fișiere exportate\n{}", job.ok.len(), job.errs.iter().map(|e| format!("Nu s-a putut: {e}\n")).collect::<String>());
    std::fs::write(dir.join("_ce s-a exportat.txt"), text).unwrap();
}

fn states(h: &H, dir: &Path) {
    let app = h.state();
    let (Some(p), Some(r)) = (&app.project, &app.results) else { return };
    let mut out = String::new();
    let err = app.net_ui.error.as_ref().map(|e| network_ui::error_text(&app.t, e));
    for (step, text, danger) in crate::check_ui::open_issues(&app.t, p, r, err.clone()) {
        out += &format!("pas {step}{}: {text}\n", if danger { " (grav)" } else { "" });
    }
    if let Some(e) = err {
        out += &format!("eroare: {e}\n");
    } else if !p.network_sections.is_empty() {
        let c = check_network(p, r);
        for (m, danger) in crate::check_ui::messages(&app.t, &c) {
            out += &format!("rețea{}: {m}\n", if danger { " (grav)" } else { "" });
        }
        out += &format!("[{} tronsoane, {:.0} m, presiune minimă {:?}, Q {:.2}/{:.2}]\n", p.network_sections.len(), c.total_length, c.min_pressure(), c.q_in, c.q_needed);
    }
    std::fs::write(dir.join("_avertismente.txt"), if out.is_empty() { "fără".into() } else { out }).unwrap();
}

/// Rețeaua bună, cu cotele luate din terenul real; celelalte cazuri pornesc de la ea.
#[test]
#[ignore]
fn demo_base() {
    let Some(root) = root() else { return };
    let mut p = village("Caz 01 - Rețea completă");
    use SchemaKind::*;
    let main1 = [at(962.0, 809.0), at(905.0, 770.0), at(800.0, 725.0), at(750.0, 680.0), at(728.0, 632.0)];
    let main2 = [at(728.0, 632.0), at(660.0, 545.0), at(610.0, 480.0), at(565.0, 425.0), at(545.0, 375.0)];
    let main3 = [at(545.0, 375.0), at(515.0, 340.0), at(465.0, 310.0), at(430.0, 280.0), at(405.0, 235.0), at(378.0, 200.0)];
    let rez = at(962.0, 809.0);
    let text = |id: &str, s: &str, q| SchemaElement { text: Some(s.into()), font_size: Some(26.0), ..node(id, Text, q) };
    p.network_schema = vec![
        SchemaElement { label: Some("R 100".into()), ..node("rez", Rezervor, (rez.0 - 44.0, rez.1)) },
        SchemaElement { label: Some("Foraj".into()), ..node("foraj", Sursa, (rez.0 + 170.0, rez.1 + 60.0)) },
        pipe("Tr1", &main1),
        pipe("Tr2", &main2),
        pipe("Tr3", &main3),
        pipe("Tr4", &[at(378.0, 200.0), at(355.0, 235.0), at(330.0, 330.0), at(290.0, 440.0)]),
        pipe("Tr5", &[at(290.0, 440.0), at(180.0, 395.0), at(60.0, 352.0)]),
        pipe("Tr6", &[at(290.0, 440.0), at(270.0, 540.0)]),
        pipe("Tr7", &[at(270.0, 540.0), at(480.0, 660.0)]),
        pipe("Tr8", &[at(270.0, 540.0), at(230.0, 640.0), at(180.0, 770.0)]),
        node("h1", Hidrant, at(728.0, 632.0)),
        node("h2", Hidrant, at(290.0, 440.0)),
        node("ca", CaminAer, at(545.0, 375.0)),
        node("cg", CaminGrav, at(180.0, 770.0)),
        text("t1", "Strada Bisericii", at(355.0, 575.0)),
    ];
    let cs = &mut p.network_canvas_settings;
    cs.map_anchor = Some(hidro_core::geo::MapAnchor { lat: 46.253195, lng: 22.340325, world_x: 120.916015625, world_y: -13.20506763458252, tile_zoom: 18.64216822155969 });
    commit(&mut p);
    p.reservoir.hb = 12.0;
    p.reservoir.cota_teren = 1.0;
    let mut h = window(false, &root);
    h.state_mut().open(p);
    h.state_mut().project.as_mut().unwrap().current_step = ROUTE;
    let start = Instant::now();
    while h.state().project.as_ref().unwrap().network_sections.iter().any(|s| s.cota_down.is_none() || s.cota_up.is_none()) && start.elapsed() < Duration::from_secs(45) {
        wait(&mut h, 200);
    }
    let mut p = h.state().project.clone().unwrap();
    for s in &p.network_sections {
        println!("{} {:?} -> {:?} L{} parinte {:?} hidrant {}", s.name, s.cota_up, s.cota_down, s.length, s.parent_section_id.is_some(), s.has_hydrant);
    }
    // Branșamentul cel mai sus; rezervorul acoperă pierderile de până acolo.
    p.reservoir.cota_teren = p.network_sections.iter().filter_map(|s| s.cota_down).fold(f64::MIN, f64::max);
    p.reservoir.l = p.total_network_length().round();
    p.reservoir.i_med = (7.5 / p.reservoir.l * 1e5).round() / 1e5;
    for s in &mut p.network_sections {
        s.zeta = 2.0;
    }
    balance(&mut p);
    let r = solve(&mut p);
    // Prețuri inventate, doar ca să se vadă devizul completat.
    let t = I18n::new(Lang::Ro);
    let tr = |k: &str, a: &[(&str, &str)]| t.tf(k, a);
    let mut prices = serde_json::Map::new();
    for it in hidro_core::export::quantities::build(&p, &p.network_sections, Some(&r.reservoir), &tr).items {
        let price = match it.um.as_str() {
            "m³" => 60.0,
            "buc" if it.denumire.contains("ezervor") => 185_000.0,
            "buc" => 4200.0,
            _ if it.denumire.contains("De ") => it.denumire.split("De ").nth(1).and_then(|x| x.split(' ').next()).and_then(|x| x.parse::<f64>().ok()).unwrap_or(50.0) * 0.8,
            _ => 6.0,
        };
        prices.insert(it.key, price.into());
    }
    p.network_canvas_settings.set("unitPrices", serde_json::Value::Object(prices));
    let c = check_network(&p, &r);
    println!("Q {:.2}/{:.2} hidranți {} min {:?} critic {:?}", c.q_in, c.q_needed, c.hydrants, c.min_pressure(), c.critical);
    println!("{:?}", crate::check_ui::messages(&t, &c));
    assert!(c.all_ok(), "cazul de bază nu e curat");
    std::fs::write(root.join("baza.json"), serde_json::to_vec_pretty(&p.to_export_json("demo", &now_iso())).unwrap()).unwrap();
}

fn base(name: &str) -> ProjectData {
    let v = serde_json::from_slice(&std::fs::read(root().unwrap().join("baza.json")).unwrap()).unwrap();
    let mut p = ProjectData::from_export_value(v).unwrap();
    p.id = uuid::Uuid::new_v4().to_string();
    p.general.name = name.into();
    p
}

fn run(name: &str, p: ProjectData, extra: impl FnOnce(&mut H, &Path)) {
    let dir = root().unwrap().join(name);
    let mut h = window(false, &dir);
    h.state_mut().open(p);
    pages(&mut h, &dir);
    states(&h, &dir);
    extra(&mut h, &dir);
    exports(&mut h, &dir.join("exporturi"));
}

#[test]
#[ignore]
fn demo_case_01() {
    if root().is_none() {
        return;
    }
    run("01 Rețea completă", base("Caz 01 - Rețea completă"), |h, dir| {
        let button = egui::accesskit::Role::Button;
        go(h, 7);
        for tab in ["Construcție", "Volum"] {
            h.get_by_role_and_label(button, tab).click();
            wait(h, 60);
            save(h, dir, &format!("pasul 07 - rezervor, {}", tab.to_lowercase()));
        }
        h.get_by_role_and_label(button, "Arată calculul").click();
        wait(h, 60);
        save(h, dir, "pasul 07 - rezervor, cu formule");
        go(h, 3);
        if h.query_by_role_and_label(button, "Arată calculul").is_some() {
            h.get_by_role_and_label(button, "Arată calculul").click();
        }
        wait(h, 60);
        save(h, dir, "pasul 03 - necesar, cu formule");
        go(h, ROUTE);
        for (panel, name) in [(RoutePanel::Map, "harta"), (RoutePanel::View, "afisare")] {
            h.state_mut().net_ui.route_panel = Some(panel);
            wait(h, 60);
            save(h, dir, &format!("pasul 08 - traseu, panou {name}"));
        }
        h.state_mut().net_ui.route_panel = None;
        h.state_mut().net_ui.canvas.selected = Some("tr3".into());
        wait(h, 60);
        save(h, dir, "pasul 08 - traseu, tronson ales");
        h.state_mut().net_ui.canvas.selected = None;
        h.state_mut().net_ui.show_3d = true;
        wait(h, 5000);
        save(h, dir, "pasul 08 - traseu, vedere 3D");
        h.state_mut().net_ui.show_3d = false;
        go(h, SIZING);
        for (tab, name) in [(SideTab::Section, "tronson ales"), (SideTab::Constants, "constante")] {
            h.state_mut().net_ui.selected = h.state().project.as_ref().unwrap().network_sections.get(2).map(|s| s.id.clone());
            h.state_mut().net_ui.side_tab = tab;
            wait(h, 60);
            save(h, dir, &format!("pasul 09 - dimensionare, {name}"));
        }
        h.state_mut().net_ui.selected = None;
        h.state_mut().net_ui.all_columns = true;
        wait(h, 60);
        save(h, dir, "pasul 09 - dimensionare, toate coloanele");
        h.state_mut().net_ui.all_columns = false;
        go(h, RESULTS);
        for (tab, name) in [(ResultsTab::Charts, "grafice"), (ResultsTab::Cost, "deviz")] {
            h.state_mut().net_ui.results_tab = tab;
            wait(h, 60);
            save(h, dir, &format!("pasul 10 - rezultate, {name}"));
        }
        // Două variante: diametrele calculate și unele mai mari pe conducta principală.
        h.state_mut().net_ui.results_tab = ResultsTab::Variants;
        for (name, d) in [("Diametre calculate", None), ("Conductă principală mai mare", Some(162.8))] {
            for s in h.state_mut().project.as_mut().unwrap().network_sections.iter_mut().take(3) {
                s.d_std_int_override = d;
            }
            h.state_mut().net_ui.variant_name = name.into();
            wait(h, 60);
            h.get_by_role_and_label(button, "Salvează varianta curentă").click();
            wait(h, 60);
        }
        for s in h.state_mut().project.as_mut().unwrap().network_sections.iter_mut() {
            s.d_std_int_override = None;
        }
        wait(h, 60);
        save(h, dir, "pasul 10 - rezultate, variante");
        h.state_mut().net_ui.results_tab = ResultsTab::Summary;
        go(h, DOCUMENTS);
        h.state_mut().net_ui.preview = Some(crate::results_ui::Thumb::Sheet);
        wait(h, 300);
        save(h, dir, "pasul 11 - documente, previzualizare plansa");
        h.state_mut().net_ui.preview = None;
        wait(h, 60);
        h.get_by_label_contains("Meniul proiectului").click();
        wait(h, 60);
        save(h, dir, "meniul proiectului");
        h.key_press(egui::Key::Escape);
        wait(h, 60);
        h.state_mut().open_history();
        wait(h, 60);
        h.get_by_role_and_label(button, "Păstrează versiunea").click();
        wait(h, 60);
        save(h, dir, "istoric");
        h.state_mut().history = None;
        h.state_mut().show_help = true;
        wait(h, 60);
        save(h, dir, "ajutor");
        h.state_mut().show_help = false;
        wait(h, 60);
    });
}

/// Același proiect pe întunecat, în engleză și într-o fereastră mică.
#[test]
#[ignore]
fn demo_case_01_looks() {
    let Some(root) = root() else { return };
    let dir = root.join("01 Rețea completă").join("aspect");
    let mut h = window(true, &dir);
    h.state_mut().open(base("Caz 01 - Rețea completă"));
    for (step, name) in [(2, "consumatori"), (7, "rezervor"), (ROUTE, "traseu"), (SIZING, "dimensionare"), (RESULTS, "rezultate"), (DOCUMENTS, "documente")] {
        go(&mut h, step);
        save(&mut h, &dir, &format!("intunecat - {name}"));
    }
    h.set_size(egui::vec2(960.0, 640.0));
    for (step, name) in [(5, "hidranti"), (SIZING, "dimensionare")] {
        go(&mut h, step);
        save(&mut h, &dir, &format!("fereastra mica - {name}"));
    }
    h.set_size(egui::vec2(1360.0, 880.0));
    let ctx = h.ctx.clone();
    h.state_mut().switch_language(&ctx);
    for (step, name) in [(4, "cerinta"), (SIZING, "dimensionare"), (RESULTS, "rezultate")] {
        go(&mut h, step);
        save(&mut h, &dir, &format!("engleza - {name}"));
    }
}

#[test]
#[ignore]
fn demo_case_02() {
    if root().is_none() {
        return;
    }
    let mut p = base("Caz 02 - Presiune prea mică");
    // Conducte subțiri impuse pe drumul principal: pierderile mănâncă presiunea.
    for s in p.network_sections.iter_mut().filter(|s| ["Tr2", "Tr3", "Tr4"].contains(&s.name.as_str())) {
        s.d_std_int_override = Some(67.8);
    }
    run("02 Presiune prea mică", p, |_, _| {});
}

#[test]
#[ignore]
fn demo_case_03() {
    if root().is_none() {
        return;
    }
    let mut p = base("Caz 03 - Debit prea mare");
    p.network_sections.last_mut().unwrap().q_extern = 150.0;
    run("03 Debit prea mare", p, |_, _| {});
}

#[test]
#[ignore]
fn demo_case_04() {
    if root().is_none() {
        return;
    }
    let mut p = base("Caz 04 - Debit lipsă și fără hidranți");
    p.network_schema.retain(|e| e.kind != SchemaKind::Hidrant);
    commit(&mut p);
    for s in &mut p.network_sections {
        s.has_hydrant = false;
        s.q_linear = 0.0002;
    }
    run("04 Debit lipsă și fără hidranți", p, |_, _| {});
}

#[test]
#[ignore]
fn demo_case_05() {
    if root().is_none() {
        return;
    }
    let mut p = base("Caz 05 - Tronson nelegat și cote lipsă");
    p.network_schema.push(pipe("Tr9", &[at(560.0, 705.0), at(740.0, 860.0)]));
    p.network_canvas_settings.set("autoTerrainCota", false.into());
    commit(&mut p);
    for s in p.network_sections.iter_mut().filter(|s| ["Tr5", "Tr8", "Tr9"].contains(&s.name.as_str())) {
        (s.cota_up, s.cota_down) = (None, None);
    }
    run("05 Tronson nelegat și cote lipsă", p, |_, _| {});
}

#[test]
#[ignore]
fn demo_case_06() {
    if root().is_none() {
        return;
    }
    let mut p = base("Caz 06 - Desen schimbat, rezervor prea sus, coeficienți greșiți");
    p.water_demand_coefficients.kss = 0.5;
    p.water_demand_coefficients.ksr = 0.4;
    p.reservoir.hb = 25.0;
    // Un tronson șters și unul mutat în desen, după ce tabelul fusese făcut.
    p.network_schema.retain(|e| e.id != "tr7");
    if let Some(e) = p.network_schema.iter_mut().find(|e| e.id == "tr5") {
        e.x2 = e.x2.map(|x| x + 200.0);
    }
    run("06 Desen schimbat, rezervor și coeficienți", p, |_, _| {});
}

#[test]
#[ignore]
fn demo_case_07() {
    if root().is_none() {
        return;
    }
    let mut p = base("Caz 07 - Tronsoane în cerc");
    p.network_sections[0].parent_section_id = Some(p.network_sections[2].id.clone());
    run("07 Tronsoane în cerc", p, |_, _| {});
}

#[test]
#[ignore]
fn demo_case_08() {
    if root().is_none() {
        return;
    }
    let mut p = base("Caz 08 - Constante greșite");
    p.network_constants.economic_velocity = 0.0;
    p.network_constants.viscosity = 0.0;
    run("08 Constante greșite", p, |h, dir| {
        go(h, SIZING);
        h.state_mut().net_ui.side_tab = SideTab::Constants;
        wait(h, 60);
        save(h, dir, "pasul 09 - dimensionare, constante");
    });
}

#[test]
#[ignore]
fn demo_case_09() {
    if root().is_none() {
        return;
    }
    let mut p = village("Caz 09 - Proiect la început");
    p.consumers.public_consumers.clear();
    run("09 Proiect la început", p, |_, _| {});
}

#[test]
#[ignore]
fn demo_case_10() {
    if root().is_none() {
        return;
    }
    let p = ProjectData::new(uuid::Uuid::new_v4().to_string(), now_iso(), "2026-12-28".into());
    run("10 Proiect gol", p, |_, _| {});
}

/// Fără hartă: rețea cu un cartier desenat separat (subsistem) și rezervor paralelipipedic.
#[test]
#[ignore]
fn demo_case_11() {
    if root().is_none() {
        return;
    }
    let mut p = village("Caz 11 - Cartier desenat separat");
    p.general.water_source = "conductă magistrală existentă".into();
    let sub = SchemaElement {
        label: Some("Cartier Nord".into()),
        children: Some(vec![pipe("N1", &[(0.0, 0.0), (500.0, 0.0)]), pipe("N2", &[(500.0, 0.0), (500.0, 400.0)]), pipe("N3", &[(500.0, 0.0), (1000.0, 0.0)])]),
        ..node("sub", SchemaKind::Subsistem, (1290.0, 0.0))
    };
    p.network_schema = vec![
        node("rez", SchemaKind::Rezervor, (-44.0, 0.0)),
        pipe("Tr1", &[(0.0, 0.0), (800.0, 0.0)]),
        pipe("Tr2", &[(800.0, 0.0), (1200.0, 0.0)]),
        pipe("Tr3", &[(800.0, 0.0), (800.0, 700.0), (1300.0, 700.0)]),
        node("h", SchemaKind::Hidrant, (800.0, 0.0)),
        sub,
    ];
    commit(&mut p);
    let n = p.network_sections.len();
    for (i, s) in p.network_sections.iter_mut().enumerate() {
        (s.cota_up, s.cota_down) = (Some(120.0 - i as f64 * 0.5), Some(119.5 - i as f64 * 0.5));
        (s.cota_up_source, s.cota_down_source) = (Some("manual".into()), Some("manual".into()));
        s.zeta = 1.5;
    }
    println!("cazul 11: {n} tronsoane");
    p.reservoir.cota_teren = 119.5;
    p.reservoir.hb = 12.0;
    p.reservoir.l = p.total_network_length().round();
    p.reservoir.i_med = (7.5 / p.reservoir.l * 1e5).round() / 1e5;
    p.reservoir.forma = "paralelipipedic".into();
    p.reservoir.material = "beton armat".into();
    p.reservoir.amplasare = "semiîngropat".into();
    p.reservoir.num_cuves = 2.0;
    (p.reservoir.dim_inaltime_totala, p.reservoir.dim_inaltime_rezervot) = (3500.0, 3000.0);
    (p.reservoir.dim_latime_rezervot, p.reservoir.dim_lungime_rezervot) = (5000.0, 8000.0);
    (p.reservoir.dim_capacitate_utila, p.reservoir.dim_capacitate_totala) = (110.0, 120.0);
    balance(&mut p);
    run("11 Cartier desenat separat", p, |h, dir| {
        go(h, 7);
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Construcție").click();
        wait(h, 60);
        save(h, dir, "pasul 07 - rezervor, constructie");
    });
}

/// Rețea mare: câteva sute de tronsoane.
#[test]
#[ignore]
fn demo_case_12() {
    if root().is_none() {
        return;
    }
    let mut p = village("Caz 12 - Rețea mare");
    p.consumers.inhabitants = 6000.0;
    p.network_schema = vec![node("rez", SchemaKind::Rezervor, (-44.0, 0.0))];
    let mut n = 0;
    let mut add = |a: (f64, f64), b: (f64, f64)| {
        n += 1;
        p.network_schema.push(pipe(&format!("Tr{n}"), &[a, b]));
    };
    for i in 0..15 {
        let x = i as f64 * 400.0;
        add((x, 0.0), (x + 400.0, 0.0));
        for side in [-1.0, 1.0] {
            for k in 0..7 {
                let y = k as f64 * 260.0;
                add((x + 400.0, side * y), (x + 400.0, side * (y + 260.0)));
            }
        }
    }
    for (i, x) in [2000.0, 4000.0].into_iter().enumerate() {
        p.network_schema.push(node(&format!("h{i}"), SchemaKind::Hidrant, (x, 0.0)));
    }
    commit(&mut p);
    let ends: Vec<_> = p.network_schema.iter().filter(|e| e.kind == SchemaKind::Tronson).map(|e| (e.x, e.y, e.x2.unwrap(), e.y2.unwrap())).collect();
    let ground = |x: f64, y: f64| ((200.0 - x * 0.001 - y.abs() * 0.0008) * 100.0).round() / 100.0;
    for (s, e) in p.network_sections.iter_mut().zip(ends) {
        (s.cota_up, s.cota_down) = (Some(ground(e.0, e.1)), Some(ground(e.2, e.3)));
        (s.cota_up_source, s.cota_down_source) = (Some("manual".into()), Some("manual".into()));
    }
    p.reservoir.cota_teren = 199.0;
    p.reservoir.hb = 12.0;
    p.reservoir.l = p.total_network_length().round();
    p.reservoir.i_med = (7.0 / p.reservoir.l * 1e6).round() / 1e6;
    balance(&mut p);
    run("12 Rețea mare", p, |_, _| {});
}

/// Rețeaua cazului 1, exportată în EPANET și adusă înapoi ca proiect nou.
#[test]
#[ignore]
fn demo_case_13() {
    let Some(root) = root() else { return };
    let dir = root.join("13 Import din EPANET");
    let mut h = window(false, &dir);
    let mut p = base("Caz 13 - Import din EPANET");
    let r = solve(&mut p);
    let file = dir.join("Import din EPANET.inp");
    std::fs::write(&file, hidro_core::export::epanet::export(&p, &r, crate::canvas::scale_ratio(&p)).unwrap()).unwrap();
    h.state_mut().import_epanet(&file);
    h.run_steps(3);
    let q = h.state().project.as_ref().unwrap();
    println!("cazul 13: {} din {} tronsoane, {:.0} din {:.0} m", q.network_sections.len(), p.network_sections.len(), q.total_network_length(), p.total_network_length());
    pages(&mut h, &dir);
    states(&h, &dir);
    exports(&mut h, &dir.join("exporturi"));
}

/// Străzi dintr-un fișier GIS, transformate în rețea.
#[test]
#[ignore]
fn demo_case_14() {
    let Some(root) = root() else { return };
    let dir = root.join("14 Import trasee GIS");
    let mut h = window(false, &dir);
    let mut p = village("Caz 14 - Import trasee GIS");
    p.current_step = ROUTE;
    h.state_mut().open(p);
    go(&mut h, ROUTE);
    let json = r#"{"type":"FeatureCollection","features":[{"type":"Feature","properties":{},"geometry":{"type":"LineString","coordinates":[[0,0],[300,20],[620,0]]}},{"type":"Feature","properties":{},"geometry":{"type":"LineString","coordinates":[[300,20],[320,260]]}},{"type":"Feature","properties":{},"geometry":{"type":"LineString","coordinates":[[620,0],[640,-220]]}},{"type":"Feature","properties":{},"geometry":{"type":"LineString","coordinates":[[620,0],[900,40]]}}]}"#;
    std::fs::write(dir.join("strazi.geojson"), json).unwrap();
    h.state_mut().load_lines_for_test("strazi.geojson", json.as_bytes());
    wait(&mut h, 60);
    save(&mut h, &dir, "fereastra de import");
    h.get_by_label_contains("Adaugă 4").click();
    wait(&mut h, 60);
    pages(&mut h, &dir);
    states(&h, &dir);
    exports(&mut h, &dir.join("exporturi"));
}

/// Ecranul de start cu toate cazurile.
#[test]
#[ignore]
fn demo_home() {
    let Some(root) = root() else { return };
    let mut h = window(false, &root);
    let mut list: Vec<PathBuf> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()).collect();
    list.sort();
    list.reverse();
    for dir in list {
        let Ok(files) = std::fs::read_dir(dir.join("exporturi")) else { continue };
        let Some(json) = files.map(|e| e.unwrap().path()).find(|p| p.extension().is_some_and(|e| e == "json")) else { continue };
        let mut p = ProjectData::from_export_value(serde_json::from_slice(&std::fs::read(json).unwrap()).unwrap()).unwrap();
        p.updated_at = now_iso();
        h.state().db.as_ref().unwrap().save(&p).unwrap();
        std::thread::sleep(Duration::from_millis(3));
    }
    h.state_mut().reload_list();
    h.set_size(egui::vec2(1360.0, 1700.0));
    wait(&mut h, 1200);
    save(&mut h, &root, "ecranul de start");
}
