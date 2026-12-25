//! Scriere PDF: pagini vectoriale cu text (fonturi încorporate, deci cu diacritice) și linii.
//! Coordonatele sunt în milimetri, cu originea în colțul stânga-sus.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;

const MM: f64 = 72.0 / 25.4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Regular,
    Medium,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub type Rgb = (u8, u8, u8);

/// Roboto, Roboto Medium și DejaVu (rezervă pentru simbolurile lipsă din Roboto).
const FILES: [&[u8]; 3] =
    [include_bytes!("../../../../assets/fonts/Roboto-Regular.ttf"), include_bytes!("../../../../assets/fonts/Roboto-Medium.ttf"), include_bytes!("../../../../assets/fonts/DejaVuSans.ttf")];

struct Face {
    face: ttf_parser::Face<'static>,
    data: &'static [u8],
    /// Glifele folosite: id → (lățime în miimi de em, caracter).
    used: BTreeMap<u16, (f64, char)>,
}

impl Face {
    fn glyph(&self, c: char) -> Option<(u16, f64)> {
        let g = self.face.glyph_index(c)?;
        Some((g.0, self.face.glyph_hor_advance(g).unwrap_or(0) as f64 * 1000.0 / self.face.units_per_em() as f64))
    }
}

pub struct Pdf {
    faces: Vec<Face>,
    pages: Vec<(f64, f64, String)>,
}

impl Pdf {
    pub fn new() -> Result<Self, String> {
        let load = |data: &'static [u8]| ttf_parser::Face::parse(data, 0).map(|face| Face { face, data, used: BTreeMap::new() }).map_err(|e| e.to_string());
        Ok(Self { faces: FILES.into_iter().map(load).collect::<Result<_, _>>()?, pages: Vec::new() })
    }

    /// Pagină nouă, cu dimensiunile în milimetri.
    pub fn page(&mut self, w: f64, h: f64) {
        self.pages.push((w, h, String::new()));
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Bucăți de text cu același font: (font, glife, lățime).
    fn runs(&mut self, text: &str, font: Font) -> Vec<(usize, Vec<u16>, f64)> {
        let main = if font == Font::Medium { 1 } else { 0 };
        let mut out: Vec<(usize, Vec<u16>, f64)> = Vec::new();
        for c in text.chars().filter(|c| !c.is_control()) {
            let Some((f, (g, w))) = [main, 2].into_iter().find_map(|f| self.faces[f].glyph(c).map(|x| (f, x))) else { continue };
            self.faces[f].used.insert(g, (w, c));
            match out.last_mut() {
                Some(r) if r.0 == f => {
                    r.1.push(g);
                    r.2 += w;
                }
                _ => out.push((f, vec![g], w)),
            }
        }
        out
    }

    /// Lățimea textului [mm]; `size` = mărimea fontului în puncte.
    pub fn width(&mut self, text: &str, font: Font, size: f64) -> f64 {
        self.runs(text, font).iter().map(|r| r.2).sum::<f64>() * size / 1000.0 / MM
    }

    fn op(&mut self, f: impl FnOnce(&mut String, f64)) {
        if let Some((_, h, ops)) = self.pages.last_mut() {
            let h = *h;
            f(ops, h);
        }
    }

    /// Text cu linia de bază la `y`.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, x: f64, y: f64, text: &str, font: Font, size: f64, align: Align, color: Rgb) {
        let runs = self.runs(text, font);
        let total: f64 = runs.iter().map(|r| r.2).sum::<f64>() * size / 1000.0;
        let mut at = x * MM
            - match align {
                Align::Left => 0.0,
                Align::Center => total / 2.0,
                Align::Right => total,
            };
        self.op(|s, h| {
            let _ = write!(s, "BT {} rg ", rgb(color));
            for (f, glyphs, w) in runs {
                let hex: String = glyphs.iter().map(|g| format!("{g:04X}")).collect();
                let _ = write!(s, "/F{f} {size:.2} Tf 1 0 0 1 {at:.2} {:.2} Tm <{hex}> Tj ", (h - y) * MM);
                at += w * size / 1000.0;
            }
            s.push_str("ET\n");
        });
    }

    /// Linie frântă; `width` în milimetri, `dash` = lungimea liniuțelor (0 = continuă).
    pub fn polyline(&mut self, pts: &[(f64, f64)], width: f64, dash: f64, color: Rgb) {
        self.op(|s, h| {
            let _ = write!(s, "{} RG {:.2} w [{}] 0 d 1 J 1 j ", rgb(color), width * MM, if dash > 0.0 { format!("{0:.2} {0:.2}", dash * MM) } else { String::new() });
            path(s, pts, h);
            s.push_str("S\n");
        });
    }

    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, width: f64, color: Rgb) {
        self.polyline(&[(x1, y1), (x2, y2)], width, 0.0, color);
    }

    pub fn polygon(&mut self, pts: &[(f64, f64)], fill: Option<Rgb>, stroke: Option<(f64, Rgb)>) {
        self.op(|s, h| {
            if let Some(c) = fill {
                let _ = write!(s, "{} rg ", rgb(c));
            }
            if let Some((w, c)) = stroke {
                let _ = write!(s, "{} RG {:.2} w [] 0 d ", rgb(c), w * MM);
            }
            path(s, pts, h);
            s.push_str(match (fill, stroke) {
                (Some(_), Some(_)) => "b\n",
                (Some(_), None) => "f\n",
                _ => "s\n",
            });
        });
    }

    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: Option<Rgb>, stroke: Option<(f64, Rgb)>) {
        self.polygon(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], fill, stroke);
    }

    pub fn circle(&mut self, x: f64, y: f64, r: f64, fill: Option<Rgb>, stroke: Option<(f64, Rgb)>) {
        let pts: Vec<(f64, f64)> = (0..24).map(|i| (i as f64 / 24.0 * std::f64::consts::TAU).sin_cos()).map(|(s, c)| (x + r * c, y + r * s)).collect();
        self.polygon(&pts, fill, stroke);
    }

    /// Desenează ceva pe fiecare pagină, după ce toate există (ex. „pagina 2 / 5”).
    pub fn footers(&mut self, draw: impl Fn(&mut Self, usize)) {
        for i in 0..self.pages.len() {
            // Pagina lucrată e mereu ultima din listă: o aducem acolo și apoi la loc.
            let last = self.pages.len() - 1;
            self.pages.swap(i, last);
            draw(self, i + 1);
            self.pages.swap(i, last);
        }
    }

    pub fn finish(self) -> Result<Vec<u8>, String> {
        let mut out = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets: Vec<usize> = Vec::new();
        let mut add = |out: &mut Vec<u8>, dict: &str, stream: Option<&[u8]>| -> Result<usize, String> {
            offsets.push(out.len());
            let id = offsets.len();
            let _ = writeln!(out, "{id} 0 obj");
            match stream {
                Some(data) => {
                    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
                    let z = z.write_all(data).and_then(|()| z.finish()).map_err(|e| e.to_string())?;
                    let _ = writeln!(out, "<<{dict}/Filter/FlateDecode/Length {}>>stream", z.len());
                    out.extend(z);
                    out.extend(b"\nendstream");
                }
                None => out.extend(dict.as_bytes()),
            }
            out.extend(b"\nendobj\n");
            Ok(id)
        };
        // Obiectele 1 (catalog) și 2 (lista paginilor) au numere fixe: fonturile vin după ele.
        let first_font = 3;
        let n_fonts = self.faces.len();
        let first_page = first_font + n_fonts * 5;
        let kids: String = (0..self.pages.len()).map(|i| format!("{} 0 R ", first_page + i * 2)).collect();
        add(&mut out, "<</Type/Catalog/Pages 2 0 R>>", None)?;
        add(&mut out, &format!("<</Type/Pages/Count {}/Kids[{kids}]>>", self.pages.len()), None)?;
        for (i, f) in self.faces.iter().enumerate() {
            let id = first_font + i * 5;
            let em = |v: i16| v as f64 * 1000.0 / f.face.units_per_em() as f64;
            let name = ["Roboto", "RobotoMedium", "DejaVuSans"][i];
            let widths: String = f.used.iter().map(|(g, (w, _))| format!("{g}[{w:.0}]")).collect();
            let map: String = f.used.iter().map(|(g, (_, c))| format!("<{g:04X}><{}>\n", c.encode_utf16(&mut [0; 2]).iter().map(|u| format!("{u:04X}")).collect::<String>())).collect();
            let blocks: String = map.lines().collect::<Vec<_>>().chunks(100).map(|b| format!("{} beginbfchar\n{}\nendbfchar\n", b.len(), b.join("\n"))).collect();
            let cmap = format!("/CIDInit/ProcSet findresource begin 12 dict begin begincmap/CMapName/U def/CMapType 2 def 1 begincodespacerange<0000><FFFF>endcodespacerange\n{blocks}endcmap end end");
            let b = f.face.global_bounding_box();
            add(&mut out, &format!("<</Type/Font/Subtype/Type0/BaseFont/{name}/Encoding/Identity-H/DescendantFonts[{} 0 R]/ToUnicode {} 0 R>>", id + 1, id + 4), None)?;
            add(&mut out, &format!("<</Type/Font/Subtype/CIDFontType2/BaseFont/{name}/CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>/FontDescriptor {} 0 R/CIDToGIDMap/Identity/DW 500/W[{widths}]>>", id + 2), None)?;
            add(
                &mut out,
                &format!(
                    "<</Type/FontDescriptor/FontName/{name}/Flags 4/FontBBox[{:.0} {:.0} {:.0} {:.0}]/ItalicAngle 0/Ascent {:.0}/Descent {:.0}/CapHeight 700/StemV 80/FontFile2 {} 0 R>>",
                    em(b.x_min),
                    em(b.y_min),
                    em(b.x_max),
                    em(b.y_max),
                    em(f.face.ascender()),
                    em(f.face.descender()),
                    id + 3
                ),
                None,
            )?;
            // Un font nefolosit nu se încorporează.
            let data = if f.used.is_empty() { &[][..] } else { f.data };
            add(&mut out, &format!("/Length1 {}", data.len()), Some(data))?;
            add(&mut out, "", Some(cmap.as_bytes()))?;
        }
        let fonts: String = self.faces.iter().enumerate().filter(|(_, f)| !f.used.is_empty()).map(|(i, _)| format!("/F{i} {} 0 R", first_font + i * 5)).collect();
        for (i, (w, h, ops)) in self.pages.iter().enumerate() {
            // Conținutul paginii e obiectul imediat următor.
            let content = first_page + i * 2 + 1;
            add(&mut out, &format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 {:.2} {:.2}]/Resources<</Font<<{fonts}>>>>/Contents {content} 0 R>>", w * MM, h * MM), None)?;
            add(&mut out, "", Some(ops.as_bytes()))?;
        }
        let xref = out.len();
        let _ = write!(out, "xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1);
        for o in &offsets {
            let _ = writeln!(out, "{o:010} 00000 n ");
        }
        let _ = write!(out, "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n", offsets.len() + 1);
        Ok(out)
    }
}

fn rgb(c: Rgb) -> String {
    format!("{:.3} {:.3} {:.3}", c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0)
}

fn path(s: &mut String, pts: &[(f64, f64)], h: f64) {
    for (i, (x, y)) in pts.iter().enumerate() {
        let _ = write!(s, "{:.2} {:.2} {} ", x * MM, (h - y) * MM, if i == 0 { "m" } else { "l" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objects_match_the_cross_reference_table() {
        let mut p = Pdf::new().unwrap();
        for _ in 0..2 {
            p.page(210.0, 297.0);
            p.text(20.0, 20.0, "Ștefănești → mH₂O ✓", Font::Regular, 11.0, Align::Left, (0, 0, 0));
            p.rect(20.0, 30.0, 40.0, 10.0, Some((200, 210, 220)), Some((0.2, (0, 0, 0))));
        }
        assert!(p.width("mm", Font::Medium, 10.0) > p.width("ii", Font::Medium, 10.0));
        let b = p.finish().unwrap();
        let text = String::from_utf8_lossy(&b);
        assert!(text.contains("/Count 2") && text.contains("/F2 "), "simbolurile vin din fontul de rezervă");
        let find = |from: usize, pat: &[u8]| b[from..].windows(pat.len()).position(|w| w == pat).map(|i| i + from);
        let xref = b.windows(5).rposition(|w| w == b"xref\n").unwrap();
        let start = b[..xref].windows(5).rposition(|w| w == b"xref\n").unwrap_or(xref);
        let table = String::from_utf8_lossy(&b[start..]);
        for (i, line) in table.lines().skip(3).take_while(|l| l.ends_with("n ")).enumerate() {
            let at: usize = line[..10].parse().unwrap();
            assert_eq!(find(at, format!("{} 0 obj", i + 1).as_bytes()), Some(at), "obiectul {}", i + 1);
        }
    }
}
