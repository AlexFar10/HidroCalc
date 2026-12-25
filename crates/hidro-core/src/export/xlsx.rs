//! Registru Excel (.xlsx) minimal: foi cu texte, numere și formule. Fără dependențe în plus:
//! un .xlsx e o arhivă ZIP cu fișiere XML.

use std::io::{Cursor, Write};

#[derive(Debug, Clone)]
pub enum Cell {
    Empty,
    Text(String),
    Head(String),
    /// Număr cu un anumit număr de zecimale afișate (0, 2 sau 3).
    Num(f64, u8),
    /// Formulă și valoarea ei calculată (văzută de programele care nu recalculează).
    Formula(String, f64),
}

pub struct Sheet {
    pub name: String,
    /// Lățimile coloanelor, în caractere.
    pub widths: Vec<f64>,
    pub rows: Vec<Vec<Cell>>,
}

/// Text XML; caracterele de control (nepermise în XML) dispar.
fn esc(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Numele coloanei: 0 → A, 26 → AA.
pub fn column(mut i: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (i % 26) as u8) as char);
        if i < 26 {
            return s;
        }
        i = i / 26 - 1;
    }
}

/// Numele unei foi: cel mult 31 de caractere, fără cele interzise de Excel.
fn sheet_name(s: &str) -> String {
    s.chars().map(|c| if r"[]:*?/\".contains(c) { ' ' } else { c }).take(31).collect()
}

fn sheet_xml(s: &Sheet) -> String {
    let mut x = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cols>"#);
    for (i, w) in s.widths.iter().enumerate() {
        x += &format!(r#"<col min="{0}" max="{0}" width="{w}" customWidth="1"/>"#, i + 1);
    }
    x += "</cols><sheetData>";
    for (r, row) in s.rows.iter().enumerate() {
        x += &format!(r#"<row r="{}">"#, r + 1);
        for (c, cell) in row.iter().enumerate() {
            let at = format!("{}{}", column(c), r + 1);
            match cell {
                Cell::Empty => {}
                Cell::Num(v, _) if !v.is_finite() => {}
                Cell::Text(t) => x += &format!(r#"<c r="{at}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#, esc(t)),
                Cell::Head(t) => x += &format!(r#"<c r="{at}" s="1" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#, esc(t)),
                Cell::Num(v, d) => {
                    x += &format!(
                        r#"<c r="{at}" s="{}"><v>{v}</v></c>"#,
                        if *d == 0 {
                            2
                        } else if *d <= 2 {
                            3
                        } else {
                            4
                        }
                    )
                }
                Cell::Formula(f, v) => x += &format!(r#"<c r="{at}" s="3"><f>{}</f><v>{v}</v></c>"#, esc(f)),
            }
        }
        x += "</row>";
    }
    x + "</sheetData></worksheet>"
}

const STYLES: &str = r##"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="1"><numFmt numFmtId="164" formatCode="#,##0.000"/></numFmts><fonts count="2"><font><sz val="11"/><name val="Calibri"/><family val="2"/></font><font><b/><sz val="11"/><name val="Calibri"/><family val="2"/></font></fonts><fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFDBE2E8"/></patternFill></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf/></cellStyleXfs><cellXfs count="5"><xf/><xf fontId="1" fillId="2" applyFont="1" applyFill="1"/><xf numFmtId="1" applyNumberFormat="1"/><xf numFmtId="4" applyNumberFormat="1"/><xf numFmtId="164" applyNumberFormat="1"/></cellXfs></styleSheet>"##;

pub fn write(sheets: &[Sheet]) -> Result<Vec<u8>, String> {
    let head = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
    let ids = 1..=sheets.len();
    let types: String =
        ids.clone().map(|i| format!(r#"<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#)).collect();
    let list: String = sheets.iter().zip(ids.clone()).map(|(s, i)| format!(r#"<sheet name="{}" sheetId="{i}" r:id="rId{i}"/>"#, esc(&sheet_name(&s.name)))).collect();
    let rels: String =
        ids.map(|i| format!(r#"<Relationship Id="rId{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{i}.xml"/>"#)).collect();
    let mut parts = vec![
        (
            "[Content_Types].xml".to_string(),
            format!(
                r#"{head}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>{types}</Types>"#
            ),
        ),
        (
            "_rels/.rels".to_string(),
            format!(
                r#"{head}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
            ),
        ),
        (
            "xl/workbook.xml".to_string(),
            format!(
                r#"{head}<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>{list}</sheets></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels".to_string(),
            format!(
                r#"{head}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
                sheets.len() + 1
            ),
        ),
        ("xl/styles.xml".to_string(), STYLES.to_string()),
    ];
    parts.extend(sheets.iter().enumerate().map(|(i, s)| (format!("xl/worksheets/sheet{}.xml", i + 1), sheet_xml(s))));
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, xml) in parts {
        z.start_file(name, opts).map_err(|e| e.to_string())?;
        z.write_all(xml.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(z.finish().map_err(|e| e.to_string())?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn workbook_parts_are_valid_xml() {
        assert_eq!((column(0), column(25), column(26), column(701)), ("A".into(), "Z".into(), "AA".into(), "ZZ".into()));
        let s = Sheet {
            name: "Deviz: a/b".into(),
            widths: vec![10.0, 20.0],
            rows: vec![vec![Cell::Head("Țeavă <&>".into())], vec![Cell::Num(1.5, 2), Cell::Num(f64::NAN, 2), Cell::Formula("A2*2".into(), 3.0)]],
        };
        let bytes = write(&[s]).unwrap();
        let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        for i in 0..z.len() {
            let mut x = String::new();
            z.by_index(i).unwrap().read_to_string(&mut x).unwrap();
            roxmltree::Document::parse(&x).unwrap();
        }
        let mut x = String::new();
        z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut x).unwrap();
        assert!(x.contains("Țeavă &lt;&amp;&gt;") && x.contains(r#"<c r="C2" s="3"><f>A2*2</f><v>3</v></c>"#) && !x.contains("NaN"));
    }
}
