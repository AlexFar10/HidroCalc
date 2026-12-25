//! Importul traseelor din fișiere CAD/GIS în desen și al rețelelor EPANET ca proiecte noi.

use super::*;
use hidro_core::gis::{self, Coords, Line};
use hidro_core::import_net::{self, Oriented};
use hidro_core::model::{MAX_IMPORT_BYTES, MAX_SECTIONS};

/// Distanța implicită sub care două capete sunt considerate legate [m].
const DEFAULT_TOLERANCE: f64 = 0.5;

/// Fișierul ales, înainte de a ajunge pe desen.
pub(super) struct ImportUi {
    file: String,
    lines: Vec<Line>,
    /// (strat, număr de linii, ales)
    layers: Vec<(String, usize, bool)>,
    coords: Coords,
    tolerance: f64,
}

impl HidroApp {
    /// Citește un fișier ales de utilizator, dacă nu e exagerat de mare.
    fn read_import(&mut self, path: &std::path::Path) -> Option<Vec<u8>> {
        if std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_IMPORT_BYTES) {
            self.toast(self.t.t("home.tooLarge"), true);
            return None;
        }
        std::fs::read(path).map_err(|e| self.toast(e.to_string(), true)).ok()
    }

    pub(super) fn pick_lines(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("DXF, GeoJSON, Shapefile", &["dxf", "geojson", "json", "shp"]).pick_file() else { return };
        let Some(bytes) = self.read_import(&path) else { return };
        let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.load_lines(file, &bytes);
    }

    fn load_lines(&mut self, file: String, bytes: &[u8]) {
        match gis::parse(&file, bytes) {
            Ok(lines) if !lines.is_empty() => {
                let layers = gis::layers(&lines);
                // Desenele exportate de aplicație au conductele pe un strat al lor.
                let own = layers.contains_key("TRONSOANE");
                let layers = layers.into_iter().map(|(name, n)| (name.clone(), n, !own || name == "TRONSOANE")).collect();
                self.import = Some(ImportUi { file, coords: gis::detect(&lines), lines, layers, tolerance: DEFAULT_TOLERANCE });
            }
            Ok(_) => self.toast(self.t.t("import.noLines"), true),
            Err(e) => self.toast(format!("{}: {e}", self.t.t("import.failed")), true),
        }
    }

    pub(super) fn import_window(&mut self, ctx: &egui::Context) {
        let Some(mut im) = self.import.take() else { return };
        if self.project.is_none() {
            return;
        }
        let p = theme::palette(ctx);
        let mut go = false;
        let count: usize = im.layers.iter().filter(|l| l.2).map(|l| l.1).sum();
        let open = widgets::dialog(ctx, self.t.t("import.title"), self.t.t("common.close"), egui::vec2(480.0, 480.0), |ui| {
            ui.label(RichText::new(&im.file).strong());
            let place = match im.coords {
                Coords::Wgs84 => "import.wgs84",
                Coords::Stereo70 => "import.stereo70",
                Coords::Local => "import.local",
            };
            ui.add(egui::Label::new(RichText::new(self.t.t(place)).size(12.5).color(p.muted)).wrap());
            ui.add_space(8.0);
            widgets::num_field(ui, self.t.t("import.tolerance"), &mut im.tolerance, Some("m"), None);
            ui.add_space(8.0);
            widgets::section_title(ui, self.t.t("import.layers"));
            let room = (ui.available_height() - if count > MAX_SECTIONS { 110.0 } else { 50.0 }).max(60.0);
            egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(room).show(ui, |ui| {
                widgets::card(ui, |ui| {
                    for (name, n, on) in &mut im.layers {
                        let name = if name.is_empty() { self.t.t("import.noLayer") } else { name.as_str() };
                        ui.checkbox(on, format!("{name} ({n})"));
                    }
                })
            });
            ui.add_space(12.0);
            if count > MAX_SECTIONS {
                widgets::alert(ui, &self.t.tf("import.tooMany", &[("n", &count.to_string()), ("max", &MAX_SECTIONS.to_string())]), true);
            }
            ui.add_enabled_ui(count > 0 && count <= MAX_SECTIONS, |ui| {
                go = widgets::primary_button(ui, &self.t.tf("import.add", &[("n", &count.to_string())])).clicked();
            });
        });
        if go {
            self.add_lines(im);
        } else if open {
            self.import = Some(im);
        }
    }

    fn add_lines(&mut self, im: ImportUi) {
        let Some(p) = &mut self.project else { return };
        let keep = |l: &Line| im.layers.iter().any(|(name, _, on)| *on && *name == l.layer);
        let lines: Vec<Line> = im.lines.into_iter().filter(|l| keep(l)).collect();
        let center = self.net_ui.canvas.map.view.map_or((0.0, 0.0), |v| v.0);
        // Pe o copie: un import refuzat nu lasă urme nici în desen, nici în „Anulează”.
        let mut next = p.clone();
        let Some(stats) = import_net::add_lines(&mut next, lines, im.coords, center, im.tolerance, new_id) else {
            return self.toast(self.t.tf("import.tooManyPieces", &[("max", &MAX_SECTIONS.to_string())]), true);
        };
        self.net_ui.canvas.before_external_change(p);
        *p = next;
        p.network_sections = hidro_core::schema::build_sections_from_schema(&p.network_schema, &p.network_sections, crate::canvas::scale_ratio(p), new_id);
        self.report_import(stats);
    }

    /// Întoarce tronsoanele desenate invers față de curgerea apei.
    pub(super) fn reorient(&mut self) {
        let Some(p) = &mut self.project else { return };
        self.net_ui.canvas.before_external_change(p);
        match import_net::reorient(p, hidro_core::schema::CONNECT_TOLERANCE) {
            Some(stats) => {
                p.network_sections = hidro_core::schema::build_sections_from_schema(&p.network_schema, &p.network_sections, crate::canvas::scale_ratio(p), new_id);
                self.report_import(stats);
            }
            None => self.toast(self.t.t("import.needsReservoir"), true),
        }
    }

    fn report_import(&mut self, s: Oriented) {
        let from_source = self.project.as_ref().is_some_and(|p| p.network_schema.iter().any(|e| matches!(e.kind, hidro_core::model::SchemaKind::Rezervor | hidro_core::model::SchemaKind::Sursa)));
        let mut text = self.t.tf(if from_source { "import.done" } else { "import.doneNoReservoir" }, &[("n", &s.pipes.to_string())]);
        if s.loops > 0 {
            text += &format!(" {}", self.t.tf("import.loops", &[("n", &s.loops.to_string())]));
        }
        if s.islands > 0 {
            text += &format!(" {}", self.t.tf("import.islands", &[("n", &s.islands.to_string())]));
        }
        // Inelele și grupurile rupte cer atenție, deci mesajul lor nu dispare singur.
        self.toast(text, s.loops + s.islands > 0);
    }

    /// Proiect nou dintr-un fișier EPANET.
    pub(super) fn import_epanet(&mut self, path: &std::path::Path) {
        let Some(bytes) = self.read_import(path) else { return };
        let net = match hidro_core::export::epanet::parse(&String::from_utf8_lossy(&bytes)) {
            Ok(net) if net.pipes.len() > MAX_SECTIONS => return self.toast(self.t.t("home.tooLarge"), true),
            Ok(net) => net,
            Err(e) => return self.toast(format!("{}: {e}", self.t.t("import.failed")), true),
        };
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let (mut p, stats) = import_net::project_from_epanet(&net, ProjectData::new(new_id(), now_iso(), today), new_id);
        if p.general.name.is_empty() {
            p.general.name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        }
        if let Some(Err(e)) = self.db.as_ref().map(|db| db.save(&p)) {
            return self.toast(e, true);
        }
        self.open(p);
        self.reload_list();
        self.report_import(stats);
        if net.skipped > 0 {
            self.toast(self.t.tf("import.skipped", &[("n", &net.skipped.to_string())]), true);
        }
        if let Some(head) = net.nodes.iter().find_map(|n| n.head) {
            self.toast(self.t.tf("import.reservoirHead", &[("h", &widgets::fmt(head, 2))]), false);
        }
    }

    #[cfg(test)]
    pub fn load_lines_for_test(&mut self, file: &str, bytes: &[u8]) {
        self.load_lines(file.into(), bytes);
    }
}

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
