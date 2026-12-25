//! Ferestrele de date: istoricul proiectului și copiile de siguranță.

use super::*;
use crate::db::{backup_dir, list_backups, Version};
use std::path::PathBuf;

/// Câte proiecte recente apar în meniul „Proiecte”.
pub(super) const RECENT: usize = 8;

/// Fereastra cu istoricul proiectului deschis.
pub(super) struct HistoryUi {
    versions: Vec<Version>,
    name: String,
}

/// Fereastra cu copiile de siguranță: fișierele și conținutul celui ales.
pub(super) struct BackupsUi {
    files: Vec<PathBuf>,
    open: Option<(PathBuf, Vec<IndexEntry>)>,
}

fn local_time(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso).map_or_else(|_| iso.to_string(), |d| d.with_timezone(&chrono::Local).format("%d.%m.%Y, %H:%M").to_string())
}

const DIALOG_SIZE: egui::Vec2 = egui::vec2(520.0, 520.0);

/// Rând cu un titlu, o descriere și un buton; întoarce `true` la click.
fn row(ui: &mut egui::Ui, title: &str, detail: &str, button: &str) -> bool {
    let p = pal(ui);
    let mut hit = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 130.0).max(120.0));
            if detail.is_empty() {
                // La mijlocul butonului.
                ui.add_space(6.0);
            }
            ui.label(RichText::new(title).color(p.ink));
            if !detail.is_empty() {
                ui.label(RichText::new(detail).size(12.0).color(p.muted));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| hit = widgets::secondary_button(ui, button).clicked());
    });
    hit
}

impl HidroApp {
    // ─── Proiecte ───

    /// Deschide o copie independentă a proiectului (sau a celui dat dintr-o copie de siguranță).
    pub(super) fn add_copy(&mut self, mut p: ProjectData, suffix: &str) {
        p.id = uuid::Uuid::new_v4().to_string();
        p.created_at = now_iso();
        p.updated_at = p.created_at.clone();
        let base = if p.general.name.is_empty() { self.t.t("common.newProject").to_string() } else { p.general.name.clone() };
        p.general.name = format!("{base} ({suffix})");
        let saved = self.db.as_ref().map(|db| db.save(&p));
        match saved {
            Some(Err(e)) => self.toast(e, true),
            _ => self.toast(self.t.tf("data.copied", &[("name", &p.general.name)]), false),
        }
        self.reload_list();
    }

    pub(super) fn duplicate(&mut self, id: &str) {
        match self.db.as_ref().map(|db| db.load(id)) {
            Some(Ok(Some(p))) => self.add_copy(p, self.t.t("data.copySuffix")),
            Some(Err(e)) => self.toast(e, true),
            _ => self.reload_list(),
        }
    }

    pub(super) fn restore_deleted(&mut self, id: &str) {
        if let Some(Err(e)) = self.db.as_ref().map(|db| db.restore(id)) {
            self.toast(e, true);
        }
        self.reload_list();
    }

    // ─── Istoric ───

    pub(super) fn open_history(&mut self) {
        self.flush();
        let versions = match (&self.db, &self.project) {
            (Some(db), Some(p)) => db.versions(&p.id),
            _ => Err(self.t.t("app.notSaved").to_string()),
        };
        match versions {
            Ok(versions) => self.history = Some(HistoryUi { versions, name: String::new() }),
            Err(e) => self.toast(e, true),
        }
    }

    pub(super) fn history_window(&mut self, ctx: &egui::Context) {
        let Some(mut h) = self.history.take() else { return };
        if self.project.is_none() {
            return;
        }
        let p = theme::palette(ctx);
        let (mut keep, mut restore) = (false, None);
        let open = widgets::dialog(ctx, self.t.t("history.title"), self.t.t("common.close"), DIALOG_SIZE, |ui| {
            ui.add(egui::Label::new(RichText::new(self.t.t("history.hint")).size(12.5).color(p.muted)).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    keep = widgets::primary_button(ui, self.t.t("history.keep")).clicked();
                    ui.add(egui::TextEdit::singleline(&mut h.name).hint_text(self.t.t("history.nameHint")).desired_width(f32::INFINITY));
                });
            });
            ui.add_space(12.0);
            egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                widgets::card(ui, |ui| {
                    if h.versions.is_empty() {
                        ui.label(RichText::new(self.t.t("history.empty")).color(p.muted));
                    }
                    for v in &h.versions {
                        let title = v.label.as_deref().unwrap_or(self.t.t("history.auto"));
                        if row(ui, title, &local_time(&v.saved_at), self.t.t("history.restore")) {
                            restore = Some(v.vid);
                        }
                    }
                })
            });
        });
        if keep {
            let label = if h.name.trim().is_empty() { self.t.t("history.manual").to_string() } else { h.name.trim().to_string() };
            self.keep_named_version(&label);
            self.open_history();
        } else if let Some(vid) = restore {
            self.restore_version(vid);
        } else if open {
            self.history = Some(h);
        }
    }

    fn keep_named_version(&mut self, label: &str) -> bool {
        let done = match (&self.db, &self.project) {
            (Some(db), Some(p)) => db.add_version(p, label),
            _ => Err(self.t.t("app.notSaved").to_string()),
        };
        done.map_err(|e| self.toast(e, true)).is_ok()
    }

    /// Readuce o versiune; starea curentă intră întâi în istoric, deci nu se pierde nimic.
    fn restore_version(&mut self, vid: i64) {
        let Some(Ok(mut p)) = self.db.as_ref().map(|db| db.load_version(vid)) else {
            return self.toast(self.t.t("home.unreadable"), true);
        };
        if !self.keep_named_version(self.t.t("history.beforeRestore")) {
            return;
        }
        let step = self.project.as_ref().map_or(1, |p| p.current_step);
        p.updated_at = now_iso();
        if let Some(Err(e)) = self.db.as_ref().map(|db| db.save(&p)) {
            return self.toast(e, true);
        }
        self.open(p);
        if let Some(p) = &mut self.project {
            p.current_step = step;
        }
        self.reload_list();
        self.toast(self.t.t("history.restored"), false);
    }

    // ─── Copii de siguranță ───

    pub(super) fn open_backups(&mut self) {
        self.backups = Some(BackupsUi { files: backup_dir().map(|d| list_backups(&d)).unwrap_or_default(), open: None });
    }

    pub(super) fn backups_window(&mut self, ctx: &egui::Context) {
        let Some(mut b) = self.backups.take() else { return };
        let p = theme::palette(ctx);
        let (mut save, mut pick, mut recover) = (false, None, None);
        let open = widgets::dialog(ctx, self.t.t("backup.title"), self.t.t("common.close"), DIALOG_SIZE, |ui| {
            ui.add(egui::Label::new(RichText::new(self.t.t("backup.hint")).size(12.5).color(p.muted)).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                save = widgets::primary_button(ui, self.t.t("backup.saveAs")).clicked();
                if widgets::secondary_button(ui, self.t.t("backup.openFile")).clicked() {
                    pick = rfd::FileDialog::new().add_filter("HidroCalc", &["db"]).pick_file();
                }
            });
            ui.add_space(12.0);
            egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                widgets::card(ui, |ui| match &b.open {
                    Some((file, entries)) => {
                        if ui.link(self.t.t("backup.back")).clicked() {
                            pick = Some(PathBuf::new());
                        }
                        ui.label(RichText::new(file.file_stem().unwrap_or_default().to_string_lossy()).strong());
                        ui.add_space(6.0);
                        for e in entries {
                            if row(ui, &e.name, &local_time(&e.updated_at), self.t.t("backup.recover")) {
                                recover = Some((file.clone(), e.id.clone()));
                            }
                        }
                    }
                    None if b.files.is_empty() => {
                        ui.label(RichText::new(self.t.t("backup.empty")).color(p.muted));
                    }
                    None => {
                        for f in &b.files {
                            if row(ui, &f.file_stem().unwrap_or_default().to_string_lossy().replace("hidro-", ""), "", self.t.t("backup.show")) {
                                pick = Some(f.clone());
                            }
                        }
                    }
                })
            });
        });
        if save {
            self.save_backup_as();
        }
        match pick {
            Some(f) if f.as_os_str().is_empty() => b.open = None,
            Some(f) => match Db::open_backup(&f).and_then(|db| db.list()) {
                Ok(entries) => b.open = Some((f, entries)),
                Err(_) => self.toast(self.t.t("backup.invalid"), true),
            },
            None => {}
        }
        if let Some((file, id)) = recover {
            match Db::open_backup(&file).and_then(|db| db.load(&id)) {
                Ok(Some(p)) => self.add_copy(p, self.t.t("backup.recoveredSuffix")),
                Ok(None) => {}
                Err(e) => self.toast(e, true),
            }
        }
        if open {
            self.backups = Some(b);
        }
    }

    fn save_backup_as(&mut self) {
        let name = format!("HidroCalc {}.db", chrono::Local::now().format("%Y-%m-%d"));
        let Some(path) = rfd::FileDialog::new().add_filter("HidroCalc", &["db"]).set_file_name(name).save_file() else { return };
        match self.db.as_ref().map(|db| db.backup_to(&path)) {
            Some(Ok(())) => self.toast(self.t.tf("backup.saved", &[("path", &path.display().to_string())]), false),
            Some(Err(e)) => self.toast(e, true),
            None => self.toast(self.t.t("app.notSaved"), true),
        }
    }
}
