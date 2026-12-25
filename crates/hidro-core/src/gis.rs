//! Citirea traseelor din fișiere CAD și GIS: DXF, GeoJSON, Shapefile.

use serde_json::Value;
use std::collections::BTreeMap;

/// O linie frântă din fișier, în coordonatele lui (x spre est, y spre nord).
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub layer: String,
    pub name: Option<String>,
    pub pts: Vec<(f64, f64)>,
}

/// Sistemul de coordonate dedus din valori.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coords {
    /// Longitudine, latitudine.
    Wgs84,
    /// Est, nord.
    Stereo70,
    /// Metri, fără poziție pe hartă.
    Local,
}

pub fn detect(lines: &[Line]) -> Coords {
    let all = |f: &dyn Fn(f64, f64) -> bool| lines.iter().flat_map(|l| &l.pts).all(|&(x, y)| f(x, y));
    if all(&|x, y| (-180.0..=180.0).contains(&x) && (-90.0..=90.0).contains(&y)) && all(&|x, y| (20.0..=30.5).contains(&x) && (43.0..=49.0).contains(&y)) {
        Coords::Wgs84
    } else if all(&|x, y| (100_000.0..=900_000.0).contains(&x) && (200_000.0..=800_000.0).contains(&y)) {
        Coords::Stereo70
    } else {
        Coords::Local
    }
}

/// Straturile și câte linii are fiecare.
pub fn layers(lines: &[Line]) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for l in lines {
        *m.entry(l.layer.clone()).or_default() += 1;
    }
    m
}

pub fn parse(file_name: &str, bytes: &[u8]) -> Result<Vec<Line>, String> {
    let ext = file_name.rsplit('.').next().unwrap_or("").to_lowercase();
    let mut lines = match ext.as_str() {
        "shp" => shapefile(bytes)?,
        "dxf" => dxf(&String::from_utf8_lossy(bytes))?,
        _ => geojson(&serde_json::from_slice(bytes).map_err(|e| e.to_string())?),
    };
    for l in &mut lines {
        l.pts.retain(|p| p.0.is_finite() && p.1.is_finite());
        l.pts.dedup();
    }
    lines.retain(|l| l.pts.len() >= 2);
    Ok(lines)
}

fn geojson(v: &Value) -> Vec<Line> {
    fn point(v: &Value) -> Option<(f64, f64)> {
        Some((v.get(0)?.as_f64()?, v.get(1)?.as_f64()?))
    }
    fn geometry(g: &Value, name: &Option<String>, out: &mut Vec<Line>) {
        let mut push = |c: &Value| {
            let pts = c.as_array().map(|a| a.iter().filter_map(point).collect()).unwrap_or_default();
            out.push(Line { layer: String::new(), name: name.clone(), pts });
        };
        match g.get("type").and_then(Value::as_str) {
            Some("LineString") => push(&g["coordinates"]),
            Some("MultiLineString") => g["coordinates"].as_array().into_iter().flatten().for_each(push),
            Some("GeometryCollection") => g["geometries"].as_array().into_iter().flatten().for_each(|x| geometry(x, name, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    match v.get("features").and_then(Value::as_array) {
        Some(features) => {
            for f in features {
                let props = f.get("properties");
                let name = ["name", "Name", "NAME", "nume", "denumire"].iter().find_map(|k| props?.get(*k)?.as_str().map(str::to_string));
                geometry(f.get("geometry").unwrap_or(&Value::Null), &name, &mut out);
            }
        }
        None => geometry(v.get("geometry").unwrap_or(v), &None, &mut out),
    }
    out
}

/// Entitățile LINE, LWPOLYLINE și POLYLINE dintr-un DXF text, convertite în metri.
fn dxf(text: &str) -> Result<Vec<Line>, String> {
    if text.starts_with("AutoCAD Binary DXF") {
        return Err("DXF binar: salvați-l ca DXF text (ASCII)".into());
    }
    let mut it = text.lines();
    let mut pairs: Vec<(i32, &str)> = Vec::new();
    while let (Some(code), Some(value)) = (it.next(), it.next()) {
        let Ok(code) = code.trim().parse() else { return Err("fișierul nu este un DXF text".into()) };
        pairs.push((code, value.trim()));
    }
    let unit = pairs.iter().position(|p| *p == (9, "$INSUNITS")).and_then(|i| pairs.get(i + 1)).and_then(|p| p.1.parse::<i32>().ok());
    let k = match unit {
        Some(1) => 0.0254,
        Some(2) => 0.3048,
        Some(4) => 0.001,
        Some(5) => 0.01,
        Some(7) => 1000.0,
        _ => 1.0,
    };
    let start = pairs.iter().position(|p| *p == (2, "ENTITIES")).ok_or("DXF fără entități")?;
    let end = pairs[start..].iter().position(|p| *p == (0, "ENDSEC")).map_or(pairs.len(), |i| i + start);
    let mut out: Vec<Line> = Vec::new();
    // POLYLINE își are vârfurile în entități separate, până la SEQEND.
    let mut open: Option<(Line, bool)> = None;
    let mut i = start + 1;
    while i < end {
        let kind = pairs[i].1;
        let next = pairs[i + 1..end].iter().position(|p| p.0 == 0).map_or(end, |n| n + i + 1);
        let body = &pairs[i + 1..next];
        let all = |c: i32| body.iter().filter(move |p| p.0 == c).filter_map(|p| p.1.parse::<f64>().ok());
        let one = |c: i32| all(c).next();
        let layer = body.iter().find(|p| p.0 == 8).map(|p| p.1.to_string()).unwrap_or_default();
        let closed = one(70).is_some_and(|f| f as i64 & 1 == 1);
        match kind {
            "LINE" => {
                if let (Some(x1), Some(y1), Some(x2), Some(y2)) = (one(10), one(20), one(11), one(21)) {
                    out.push(Line { layer, name: None, pts: vec![(x1 * k, y1 * k), (x2 * k, y2 * k)] });
                }
            }
            "LWPOLYLINE" => {
                let mut pts: Vec<(f64, f64)> = all(10).zip(all(20)).map(|(x, y)| (x * k, y * k)).collect();
                if closed {
                    pts.extend(pts.first().copied());
                }
                out.push(Line { layer, name: None, pts });
            }
            "POLYLINE" => open = Some((Line { layer, name: None, pts: Vec::new() }, closed)),
            "VERTEX" => {
                if let (Some((l, _)), Some(x), Some(y)) = (&mut open, one(10), one(20)) {
                    l.pts.push((x * k, y * k));
                }
            }
            "SEQEND" => {
                if let Some((mut l, closed)) = open.take() {
                    if closed {
                        l.pts.extend(l.pts.first().copied());
                    }
                    out.push(l);
                }
            }
            _ => {}
        }
        i = next;
    }
    Ok(out)
}

/// Poliliniile dintr-un fișier .shp (tipurile 3, 13 și 23).
fn shapefile(b: &[u8]) -> Result<Vec<Line>, String> {
    let bad = || "fișier Shapefile invalid".to_string();
    let int_le = |at: usize| b.get(at..at + 4).map(|x| i32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    let int_be = |at: usize| b.get(at..at + 4).map(|x| i32::from_be_bytes([x[0], x[1], x[2], x[3]]));
    let double = |at: usize| b.get(at..at + 8).map(|x| f64::from_le_bytes([x[0], x[1], x[2], x[3], x[4], x[5], x[6], x[7]]));
    if int_be(0) != Some(9994) {
        return Err(bad());
    }
    let mut out = Vec::new();
    let mut at = 100;
    while at + 8 <= b.len() {
        let len = usize::try_from(int_be(at + 4).ok_or_else(bad)?).map_err(|_| bad())? * 2;
        let rec = at + 8;
        let end = rec.checked_add(len).filter(|e| *e <= b.len()).ok_or_else(bad)?;
        if matches!(int_le(rec), Some(3 | 13 | 23)) {
            let count = |o: usize| int_le(rec + o).and_then(|n| usize::try_from(n).ok()).ok_or_else(bad);
            let (parts, points) = (count(36)?, count(40)?);
            // Tabelele trebuie să încapă în înregistrare (numerele vin din fișier).
            if parts.saturating_mul(4).saturating_add(points.saturating_mul(16)).saturating_add(44) > end - rec {
                return Err(bad());
            }
            let base = rec + 44 + parts * 4;
            let first = |i: usize| if i == parts { Some(points) } else { int_le(rec + 44 + i * 4).and_then(|n| usize::try_from(n).ok()) };
            for i in 0..parts {
                let (Some(a), Some(z)) = (first(i), first(i + 1)) else { return Err(bad()) };
                if a > z || z > points {
                    return Err(bad());
                }
                let pts = (a..z).filter_map(|k| Some((double(base + k * 16)?, double(base + k * 16 + 8)?))).collect();
                out.push(Line { layer: String::new(), name: None, pts });
            }
        }
        at = end;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dxf_lines_polylines_and_units() {
        let text = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nAPA\n10\n0\n20\n0\n11\n1000\n21\n2000\n0\nLWPOLYLINE\n8\nAPA\n70\n1\n10\n0\n20\n0\n10\n1000\n20\n0\n10\n1000\n20\n1000\n0\nPOLYLINE\n8\nALTUL\n0\nVERTEX\n8\nALTUL\n10\n5\n20\n5\n0\nVERTEX\n8\nALTUL\n10\n9\n20\n5\n0\nSEQEND\n0\nENDSEC\n0\nEOF\n";
        let l = parse("a.dxf", text.as_bytes()).unwrap();
        assert_eq!(l.len(), 3);
        assert_eq!(l[0].pts, [(0.0, 0.0), (1.0, 2.0)]);
        assert_eq!((l[1].pts.len(), l[1].pts[0] == l[1].pts[3]), (4, true));
        assert_eq!(layers(&l), BTreeMap::from([("ALTUL".into(), 1), ("APA".into(), 2)]));
        assert!(parse("a.dxf", b"AutoCAD Binary DXF\r\n").is_err() && parse("a.dxf", b"text\noarecare\n").is_err());
        // Desenul exportat de aplicație se citește înapoi.
        let own = crate::export::dxf::export(&[crate::model::SchemaElement { x: 0.0, y: 0.0, x2: Some(1000.0), y2: Some(0.0), ..Default::default() }], 1000.0).unwrap();
        assert_eq!(parse("a.dxf", own.as_bytes()).unwrap()[0].layer, "TRONSOANE");
    }

    #[test]
    fn geojson_features_and_coordinate_detection() {
        let j = br#"{"type":"FeatureCollection","features":[{"type":"Feature","properties":{"name":"Str. Morii"},"geometry":{"type":"MultiLineString","coordinates":[[[21.2,45.7],[21.21,45.71]],[[21.3,45.7],[21.31,45.7]]]}},{"type":"Feature","geometry":{"type":"Point","coordinates":[1,2]}},{"type":"Feature","geometry":null}]}"#;
        let l = parse("a.geojson", j).unwrap();
        assert_eq!((l.len(), l[0].name.as_deref(), detect(&l)), (2, Some("Str. Morii"), Coords::Wgs84));
        let at = |pts: Vec<(f64, f64)>| detect(&[Line { layer: String::new(), name: None, pts }]);
        assert_eq!(at(vec![(208_000.0, 476_000.0), (208_100.0, 476_000.0)]), Coords::Stereo70);
        assert_eq!(at(vec![(0.0, 0.0), (150.0, 20.0)]), Coords::Local);
    }

    #[test]
    fn shapefile_parts_and_damaged_files() {
        let mut rec: Vec<u8> = Vec::new();
        rec.extend(3i32.to_le_bytes());
        rec.extend([0u8; 32]);
        rec.extend(2i32.to_le_bytes());
        rec.extend(4i32.to_le_bytes());
        rec.extend(0i32.to_le_bytes());
        rec.extend(2i32.to_le_bytes());
        for v in [0.0f64, 0.0, 10.0, 0.0, 5.0, 5.0, 5.0, 9.0] {
            rec.extend(v.to_le_bytes());
        }
        let mut f = vec![0u8; 100];
        f[..4].copy_from_slice(&9994i32.to_be_bytes());
        f.extend(1i32.to_be_bytes());
        f.extend((rec.len() as i32 / 2).to_be_bytes());
        f.extend(&rec);
        let l = parse("a.shp", &f).unwrap();
        assert_eq!(l.iter().map(|x| x.pts.clone()).collect::<Vec<_>>(), [vec![(0.0, 0.0), (10.0, 0.0)], vec![(5.0, 5.0), (5.0, 9.0)]]);
        // Orice trunchiere sau număr stricat e o eroare, nu o oprire a programului.
        for n in 0..f.len() {
            let _ = parse("a.shp", &f[..n]);
        }
        f[148..152].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(parse("a.shp", &f).is_err());
    }
}
