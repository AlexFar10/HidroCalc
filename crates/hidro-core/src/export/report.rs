//! Raportul PDF scurt (indicatori, verificare, tabele) și registrul Excel al proiectului.

use super::pdf::{Align, Font, Pdf, Rgb};
use super::xlsx::{self, Cell, Sheet};
use super::{quantities, Tr};
use crate::check::{check_network, NetworkCheck, MH2O_PER_BAR};
use crate::model::ProjectData;
use crate::pipeline::ProjectResults;
use crate::progress::display_results;

const INK: Rgb = (27, 30, 33);
const MUTED: Rgb = (83, 90, 97);
const ACCENT: Rgb = (62, 92, 118);
const RED: Rgb = (163, 67, 60);
const HEAD: Rgb = (219, 226, 232);
const LEFT: f64 = 18.0;
const RIGHT: f64 = 192.0;
const BOTTOM: f64 = 280.0;

/// Număr cu separatorul zecimal al limbii raportului; „-” pentru valori lipsă.
fn num(v: f64, d: usize, t: Tr) -> String {
    if !v.is_finite() {
        return "-".into();
    }
    format!("{v:.d$}").replace('.', &t("export.decimal", &[]))
}

/// Indicatorii principali: (cheie text, valoare, unitate, zecimale).
fn indicators(p: &ProjectData, r: &ProjectResults, c: &NetworkCheck) -> Vec<(&'static str, f64, &'static str, usize)> {
    let d = display_results(p, r);
    let nan = f64::NAN;
    vec![
        ("inhabitants", if p.consumers.perspective_inhabitants > 0.0 { p.consumers.perspective_inhabitants } else { nan }, "", 0),
        ("maxDaily", d.water_demand.q_s_zi_max, "m³/zi", 1),
        ("maxHourly", d.water_demand.q_s_or_max_ls, "l/s", 2),
        ("designFlow", d.design_flows.q_dim_network / 3.6, "l/s", 2),
        ("fireReserve", d.hydrants.v_ri, "m³", 1),
        ("reservoir", d.reservoir.v_total, "m³", 1),
        ("waterLevel", if c.reservoir_ready { r.reservoir.cota_radier } else { nan }, "m", 2),
        ("sections", p.network_sections.len() as f64, "", 0),
        ("length", p.total_network_length(), "m", 1),
        ("criticalLoss", c.critical.as_ref().map_or(nan, |x| x.head_loss), "m", 2),
        ("minPressure", c.min_pressure().unwrap_or(nan), "mH₂O", 2),
    ]
}

struct Page<'a> {
    d: Pdf,
    y: f64,
    t: Tr<'a>,
}

impl Page<'_> {
    fn need(&mut self, h: f64) {
        if self.y + h > BOTTOM {
            self.d.page(210.0, 297.0);
            self.y = 20.0;
        }
    }

    /// Titlul nu rămâne singur în josul paginii: urmează cel puțin antetul unui tabel cu un rând.
    fn heading(&mut self, text: &str) {
        self.need(9.0 + 5.0 + 18.0);
        self.y += 9.0;
        self.d.text(LEFT, self.y, text, Font::Medium, 13.0, Align::Left, ACCENT);
        self.y += 5.0;
    }

    /// Text pe mai multe rânduri, rupt la spații.
    fn paragraph(&mut self, text: &str, color: Rgb) {
        let mut line = String::new();
        for word in text.split_whitespace() {
            let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && self.d.width(&next, Font::Regular, 9.5) > RIGHT - LEFT {
                self.row(&line, color);
                line = word.to_string();
            } else {
                line = next;
            }
        }
        self.row(&line, color);
        self.y += 1.5;
    }

    fn row(&mut self, text: &str, color: Rgb) {
        self.need(5.0);
        self.d.text(LEFT, self.y + 3.4, text, Font::Regular, 9.5, Align::Left, color);
        self.y += 4.8;
    }

    /// Tabel cu antet repetat pe fiecare pagină; prima coloană la stânga, restul la dreapta.
    fn table(&mut self, heads: &[String], widths: &[f64], rows: &[Vec<String>], bad: &dyn Fn(usize) -> bool) {
        let scale = (RIGHT - LEFT) / widths.iter().sum::<f64>();
        let edges: Vec<f64> = widths
            .iter()
            .scan(LEFT, |x, w| {
                let a = *x;
                *x += w * scale;
                Some(a)
            })
            .chain([RIGHT])
            .collect();
        let head = |s: &mut Self| {
            s.d.rect(LEFT, s.y, RIGHT - LEFT, 6.0, Some(HEAD), None);
            s.cells(heads, &edges, Font::Medium, INK);
        };
        self.need(18.0);
        head(self);
        for (i, r) in rows.iter().enumerate() {
            if self.y + 6.0 > BOTTOM {
                self.need(BOTTOM);
                head(self);
            }
            self.cells(r, &edges, Font::Regular, if bad(i) { RED } else { INK });
            self.d.line(LEFT, self.y, RIGHT, self.y, 0.1, (200, 205, 210));
        }
        self.y += 3.0;
    }

    fn cells(&mut self, cells: &[String], edges: &[f64], font: Font, color: Rgb) {
        for (i, text) in cells.iter().enumerate() {
            let room = edges[i + 1] - edges[i] - 2.0;
            let size = (8.0 * room / self.d.width(text, font, 8.0).max(0.1)).clamp(4.5, 8.0);
            let (x, align) = if i == 0 { (edges[0] + 1.0, Align::Left) } else { (edges[i + 1] - 1.0, Align::Right) };
            self.d.text(x, self.y + 4.1, text, font, size, align, color);
        }
        self.y += 6.0;
    }

    fn tr(&self, key: &str) -> String {
        (self.t)(&format!("export.report.{key}"), &[])
    }
}

/// `warnings` = mesajele verificării, așa cum apar în aplicație.
pub fn pdf(p: &ProjectData, r: &ProjectResults, warnings: &[(String, bool)], today: &str, t: Tr) -> Result<Vec<u8>, String> {
    let c = check_network(p, r);
    let mut s = Page { d: Pdf::new()?, y: 20.0, t };
    s.d.page(210.0, 297.0);
    let name = if p.general.name.is_empty() { s.tr("unnamed") } else { p.general.name.clone() };
    let size = (20.0 * (RIGHT - LEFT) / s.d.width(&name, Font::Medium, 20.0).max(1.0)).clamp(9.0, 20.0);
    s.d.text(LEFT, 24.0, &name, Font::Medium, size, Align::Left, INK);
    let place = [p.general.locality.as_str(), p.general.county.as_str(), today].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
    s.d.text(LEFT, 30.5, &place, Font::Regular, 10.0, Align::Left, MUTED);
    s.d.line(LEFT, 34.0, RIGHT, 34.0, 0.4, ACCENT);
    s.y = 35.0;

    s.heading(&t("export.report.indicators", &[]));
    let list = indicators(p, r, &c);
    // Pe două coloane.
    let half = list.len().div_ceil(2);
    let top = s.y;
    for (i, (key, v, unit, dec)) in list.iter().enumerate() {
        let (x, y) = (LEFT + (i / half) as f64 * 90.0, top + (i % half) as f64 * 6.0 + 4.0);
        let label = s.tr(key);
        s.d.text(x, y, &label, Font::Regular, 9.5, Align::Left, MUTED);
        s.d.text(x + 82.0, y, format!("{} {}", num(*v, *dec, t), if v.is_finite() { unit } else { "" }).trim(), Font::Medium, 9.5, Align::Right, INK);
    }
    s.y = top + half as f64 * 6.0;

    if !p.network_sections.is_empty() {
        s.heading(&t("export.report.check", &[]));
        if warnings.is_empty() {
            let ok = s.tr("ok");
            s.paragraph(&ok, INK);
        }
        for (text, danger) in warnings {
            s.paragraph(&format!("• {text}"), if *danger { RED } else { INK });
        }
        if let Some(path) = &c.critical {
            let text = t("export.report.critical", &[("path", &path.names.join(" → ")), ("loss", &num(path.head_loss, 2, t))]);
            s.paragraph(&text, INK);
        }
        s.heading(&t("export.report.pressures", &[]));
        let heads: Vec<String> = ["section", "ground", "piezo", "pressure", "pressureBar", "required", "verdict"].iter().map(|k| s.tr(k)).collect();
        let opt = |v: Option<f64>| num(v.unwrap_or(f64::NAN), 2, t);
        let rows: Vec<Vec<String>> = c
            .nodes
            .iter()
            .map(|n| {
                let verdict = t(["export.doc.pressureLow", "export.doc.pressureOk", "export.doc.pressureUnknown"][n.ok().map_or(2, usize::from)], &[]);
                vec![n.name.clone(), opt(n.cota), opt(n.values.h_piez_down), opt(n.values.pressure_down), opt(n.values.pressure_down.map(|v| v / MH2O_PER_BAR)), num(n.required, 2, t), verdict]
            })
            .collect();
        s.table(&heads, &[3.0, 2.2, 2.4, 2.2, 1.8, 2.2, 3.0], &rows, &|i| c.nodes[i].ok() == Some(false));

        s.heading(&t("export.report.hydraulics", &[]));
        let heads: Vec<String> = ["section", "len", "flow", "de", "di", "velocity", "loss"].iter().map(|k| s.tr(k)).collect();
        let rows: Vec<Vec<String>> = p
            .network_sections
            .iter()
            .map(|x| {
                vec![
                    x.name.clone(),
                    num(x.length, 1, t),
                    num(x.q_c, 2, t),
                    num(x.d_std_ext, 0, t),
                    num(x.d_std_int, 1, t),
                    num(x.v_real, 2, t),
                    if x.is_oversized() { "-".into() } else { num(x.h_tot, 2, t) },
                ]
            })
            .collect();
        s.table(&heads, &[3.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0], &rows, &|i| p.network_sections[i].needs_attention());

        s.heading(&t("export.report.pipes", &[]));
        let q = quantities::build(p, &p.network_sections, Some(&r.reservoir), t);
        let heads: Vec<String> = ["de", "di", "len"].iter().map(|k| s.tr(k)).collect();
        let rows: Vec<Vec<String>> = q.pipes.iter().map(|g| vec![num(g.de, 0, t), num(g.di, 1, t), num(g.lungime, 1, t)]).collect();
        s.table(&heads, &[1.0, 1.0, 1.0], &rows, &|_| false);
    }
    let n = s.d.page_count();
    s.d.footers(|d, i| d.text(RIGHT, 289.0, &format!("HidroCalc · {i} / {n}"), Font::Regular, 8.0, Align::Right, MUTED));
    s.d.finish()
}

/// Registrul Excel: rezumat, deviz (cu formule), tronsoane și presiuni.
pub fn workbook(p: &ProjectData, r: &ProjectResults, price: &dyn Fn(&quantities::QuantityItem) -> f64, t: Tr) -> Result<Vec<u8>, String> {
    let c = check_network(p, r);
    let k = |key: &str| t(&format!("export.report.{key}"), &[]);
    let heads = |keys: &[&str]| -> Vec<Cell> { keys.iter().map(|x| Cell::Head(k(x))).collect() };
    let text = |s: &str| Cell::Text(s.to_string());
    let opt = |v: Option<f64>| v.map_or(Cell::Empty, |v| Cell::Num(v, 2));

    let mut summary = vec![vec![Cell::Head(k("project")), text(&p.general.name)], vec![Cell::Head(k("place")), text(&p.general.locality)], vec![]];
    summary.extend(indicators(p, r, &c).into_iter().map(|(key, v, unit, d)| vec![text(&k(key)), Cell::Num(v, d as u8), text(unit)]));

    let items = quantities::build(p, &p.network_sections, Some(&r.reservoir), t).items;
    let mut cost = vec![heads(&["no", "category", "item", "unit", "quantity", "price", "value", "notes"])];
    let mut total = 0.0;
    for (i, it) in items.iter().enumerate() {
        let (pr, row) = (price(it), i + 2);
        total += it.cantitate * pr;
        cost.push(vec![
            Cell::Num(it.nr as f64, 0),
            text(&it.categorie),
            text(&it.denumire),
            text(&it.um),
            Cell::Num(it.cantitate, 2),
            Cell::Num(pr, 2),
            Cell::Formula(format!("E{row}*F{row}"), it.cantitate * pr),
            text(&it.observatii),
        ]);
    }
    if !items.is_empty() {
        let mut row = vec![Cell::Empty; 5];
        row.extend([Cell::Head(k("total")), Cell::Formula(format!("SUM(G2:G{})", items.len() + 1), total)]);
        cost.push(row);
    }

    let mut sections = vec![heads(&["section", "upstream", "len", "flowIn", "flowOut", "flow", "de", "di", "velocity", "reynolds", "lambda", "loss"])];
    for s in &p.network_sections {
        let up = p.network_sections.iter().find(|x| Some(&x.id) == s.parent_section_id.as_ref()).map_or_else(|| t("export.doc.source", &[]), |x| x.name.clone());
        let mut row = vec![text(&s.name), Cell::Text(up)];
        row.extend([(s.length, 2), (s.q_i, 3), (s.q_f, 3), (s.q_c, 3), (s.d_std_ext, 0), (s.d_std_int, 2), (s.v_real, 3), (s.re, 0), (s.lambda, 3)].map(|(v, d)| Cell::Num(v, d)));
        row.push(if s.is_oversized() { Cell::Empty } else { Cell::Num(s.h_tot, 3) });
        sections.push(row);
    }
    let mut pressures = vec![heads(&["section", "ground", "piezo", "pressure", "required", "verdict"])];
    for n in &c.nodes {
        let verdict = t(["export.doc.pressureLow", "export.doc.pressureOk", "export.doc.pressureUnknown"][n.ok().map_or(2, usize::from)], &[]);
        pressures.push(vec![text(&n.name), opt(n.cota), opt(n.values.h_piez_down), opt(n.values.pressure_down), Cell::Num(n.required, 2), Cell::Text(verdict)]);
    }
    xlsx::write(&[
        Sheet { name: k("sheetSummary"), widths: vec![36.0, 24.0, 10.0], rows: summary },
        Sheet { name: k("sheetCost"), widths: vec![6.0, 26.0, 54.0, 8.0, 12.0, 12.0, 14.0, 40.0], rows: cost },
        Sheet { name: k("sheetSections"), widths: vec![14.0; 12], rows: sections },
        Sheet { name: k("sheetPressures"), widths: vec![14.0, 14.0, 18.0, 16.0, 16.0, 22.0], rows: pressures },
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calculations::network::NetworkSection;
    use std::io::Read;

    #[test]
    fn long_reports_paginate_and_the_workbook_adds_up() {
        let mut p = ProjectData::default();
        p.consumers.inhabitants = 1000.0;
        (p.reservoir.cota_teren, p.reservoir.hb) = (100.0, 14.0);
        for i in 0..120 {
            let mut s = NetworkSection::new(i.to_string(), format!("Tr{i}"));
            (s.length, s.q_extern, s.cota_down) = (100.0, 0.5, Some(80.0));
            p.network_sections.push(s);
        }
        crate::pipeline::compute_network(&mut p).unwrap();
        let r = crate::pipeline::compute(&p);
        let tr = |k: &str, _: &[(&str, &str)]| k.to_string();
        let b = pdf(&p, &r, &[("Avertisment".into(), true)], "azi", &tr).unwrap();
        let head = String::from_utf8_lossy(&b[..400]).to_string();
        let pages: usize = head.split("/Count ").nth(1).unwrap().split('/').next().unwrap().parse().unwrap();
        assert!((6..=10).contains(&pages), "{pages} pagini");

        let x = workbook(&p, &r, &|_| 2.0, &tr).unwrap();
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(x)).unwrap();
        let mut sheet = String::new();
        z.by_name("xl/worksheets/sheet2.xml").unwrap().read_to_string(&mut sheet).unwrap();
        let total: f64 = quantities::build(&p, &p.network_sections, Some(&r.reservoir), &tr).items.iter().map(|i| i.cantitate * 2.0).sum();
        assert!(sheet.contains(&format!("<v>{total}</v>")) && sheet.contains("<f>SUM(G2:G"));
    }
}
