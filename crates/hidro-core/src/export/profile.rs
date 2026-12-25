//! Profilul longitudinal al unui traseu, exportat în DXF (R12) la scări diferite pe cele două axe.

use super::dxf::Drawing;
use super::Tr;
use crate::model::ProjectData;

/// De câte ori sunt mărite înălțimile față de lungimi.
pub const VERTICAL_SCALE: f64 = 10.0;

/// `path` = indicii tronsoanelor, din amonte în aval; `None` dacă lipsesc cotele.
pub fn export(p: &ProjectData, path: &[usize], t: Tr) -> Option<String> {
    let depth = super::pipe_depth(p);
    // (distanță, cotă teren, numele tronsonului care se termină aici, De, lungime)
    let mut pts: Vec<(f64, f64, String)> = Vec::new();
    let mut x = 0.0;
    let mut spans = Vec::new();
    for s in path.iter().filter_map(|&i| p.network_sections.get(i)) {
        let (a, b) = (s.cota_up?, s.cota_down?);
        if pts.is_empty() {
            pts.push((0.0, a, String::new()));
        }
        spans.push((x, x + s.length, format!("{} De {} L={:.1}", s.name, s.d_std_ext, s.length)));
        x += s.length;
        pts.push((x, b, s.name.clone()));
    }
    if pts.len() < 2 {
        return None;
    }
    let low = pts.iter().map(|q| q.1 - depth).fold(f64::INFINITY, f64::min).floor() - 2.0;
    let y = |z: f64| (z - low) * VERTICAL_SCALE;
    let h = (x / 120.0).clamp(1.0, 6.0);
    let mut d = Drawing::new(&[("TEREN", 3), ("CONDUCTA", 5), ("COTE", 8), ("TEXTE", 7)]);
    for w in pts.windows(2) {
        d.line(w[0].0, y(w[0].1), w[1].0, y(w[1].1), "TEREN");
        d.line(w[0].0, y(w[0].1 - depth), w[1].0, y(w[1].1 - depth), "CONDUCTA");
    }
    // Rubricile de sub profil: distanțe, cota terenului, cota axului.
    let row = h * 6.0;
    let titles = [t("export.profile.distance", &[]), t("export.profile.ground", &[]), t("export.profile.axis", &[])];
    let left = -h * 22.0;
    for (i, title) in titles.iter().enumerate() {
        let top = -h * 3.0 - row * i as f64;
        d.line(left, top, x, top, "COTE");
        d.text(left + h * 10.0, top - row / 2.0, title, h, "TEXTE");
    }
    d.line(left, -h * 3.0 - row * 3.0, x, -h * 3.0 - row * 3.0, "COTE");
    let mut last = f64::NEG_INFINITY;
    for (q, z, _) in &pts {
        d.line(*q, y(*z), *q, -h * 3.0 - row * 3.0, "COTE");
        // Punctele foarte apropiate nu își suprapun valorile.
        if q - last < h * 7.0 {
            continue;
        }
        last = *q;
        for (i, v) in [*q, *z, z - depth].into_iter().enumerate() {
            d.text(*q + h * 3.2, -h * 3.0 - row * (i as f64 + 0.5), &format!("{v:.2}"), h * 0.8, "TEXTE");
        }
    }
    for (a, b, label) in &spans {
        d.text((a + b) / 2.0, y(low) + h, label, h * 0.8, "TEXTE");
    }
    d.text(x / 2.0, y(pts.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max)) + h * 5.0, &format!("{} - {}", t("export.profile.title", &[]), p.general.name), h * 1.4, "TEXTE");
    d.text(x / 2.0, y(low) - h * 1.8, &t("export.profile.scale", &[("n", &format!("{VERTICAL_SCALE:.0}"))]), h * 0.8, "TEXTE");
    Some(d.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calculations::network::NetworkSection;

    #[test]
    fn ground_and_pipe_follow_the_path() {
        let mut p = ProjectData::default();
        for (i, (a, b)) in [(100.0, 98.0), (98.0, 95.0)].into_iter().enumerate() {
            let mut s = NetworkSection::new(i.to_string(), format!("Tr{i}"));
            (s.length, s.cota_up, s.cota_down) = (200.0, Some(a), Some(b));
            p.network_sections.push(s);
        }
        let tr = |k: &str, _: &[(&str, &str)]| k.to_string();
        let d = export(&p, &[0, 1], &tr).unwrap();
        assert!(d.is_ascii() && d.trim_end().ends_with("EOF"));
        // low = floor(95 − 1.1) − 2 = 91 → terenul începe la (100 − 91)·10
        assert!(d.contains(" 20\n90.000000\n") && d.contains(" 11\n400.000000\n"));
        p.network_sections[1].cota_down = None;
        assert!(export(&p, &[0, 1], &tr).is_none());
    }
}
