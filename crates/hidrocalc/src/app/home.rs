//! Ecranul de start: aceeași bară laterală ca într-un proiect și lista proiectelor, cu stadiul lor.

use super::*;

/// Stadiul unui proiect din listă, calculat o dată pentru fiecare variantă salvată.
pub(super) struct Progress {
    updated_at: String,
    /// `None` = proiectul nu s-a putut citi.
    states: Option<[StepState; 9]>,
}

/// Ordinea proiectelor pe ecranul de start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Sort {
    #[default]
    Recent,
    Name,
    /// Cele mai puțin avansate primele.
    Stage,
}

/// Text pentru căutare: litere mici, fără diacritice.
fn fold(s: &str) -> String {
    let plain = |c: char| match c {
        'ă' | 'â' => 'a',
        'î' => 'i',
        'ș' | 'ş' => 's',
        'ț' | 'ţ' => 't',
        c => c,
    };
    s.to_lowercase().chars().map(plain).collect()
}

/// Câte proiecte se citesc într-un cadru, ca listele lungi să nu blocheze fereastra.
const READ_PER_FRAME: usize = 8;
/// Lățimea zonei cu stadiul proiectului.
const PROGRESS_W: f32 = 230.0;
/// Pașii completați de utilizator (3–6 și 9 decurg din ei): doar ei se raportează ca lipsă.
const INPUT_STEPS: [usize; 4] = [0, 1, 6, 7];

fn read_states(db: &Db, id: &str) -> Option<[StepState; 9]> {
    let mut p = db.load(id).ok()??;
    p.consumers.perspective_inhabitants = pipeline::perspective_inhabitants(&p);
    let network_ok = pipeline::compute_network(&mut p).is_ok();
    Some(step_states(&p, &pipeline::compute(&p), network_ok, crate::canvas::scale_ratio(&p)))
}

/// Ce mai e de făcut într-un proiect: (text, avertisment).
fn next_task(t: &I18n, states: &[StepState; 9]) -> (String, bool) {
    let names = t.list("steps.names");
    let list = |steps: &mut dyn Iterator<Item = usize>| steps.filter_map(|i| names.get(i).copied()).collect::<Vec<_>>().join(", ");
    let missing = list(&mut INPUT_STEPS.into_iter().filter(|&i| states[i] == StepState::Empty));
    if !missing.is_empty() {
        return (t.tf("home.missing", &[("steps", &missing)]), false);
    }
    let warnings = list(&mut (0..8).filter(|&i| states[i] == StepState::Warning));
    if !warnings.is_empty() {
        return (t.tf("home.toCheck", &[("steps", &warnings)]), true);
    }
    (t.t("home.complete").to_string(), false)
}

/// Data modificării: „azi, 17:08”, „ieri, 9:30” sau data întreagă.
fn when(t: &I18n, iso: &str, today: chrono::NaiveDate) -> String {
    let Ok(d) = chrono::DateTime::parse_from_rfc3339(iso) else { return iso.to_string() };
    let d = d.with_timezone(&chrono::Local);
    let key = match (today - d.date_naive()).num_days() {
        0 => "home.today",
        1 => "home.yesterday",
        _ => return d.format("%d.%m.%Y").to_string(),
    };
    format!("{}, {}", t.t(key), d.format("%H:%M"))
}

/// Cele nouă segmente ale stadiului, câte unul pe pas.
fn progress_bar(ui: &mut egui::Ui, states: &[StepState; 9]) {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(9.0 * 18.0 + 8.0 * 3.0, 6.0), egui::Sense::hover());
    for (i, s) in states.iter().enumerate() {
        let color = match s {
            StepState::Empty => p.border_strong,
            StepState::Done => p.accent,
            StepState::Warning => p.warning,
        };
        let min = rect.min + egui::vec2(i as f32 * 21.0, 0.0);
        ui.painter().rect_filled(egui::Rect::from_min_size(min, egui::vec2(18.0, 6.0)), 2.0, color);
    }
}

impl HidroApp {
    pub(super) fn home(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        self.read_progress(ui.ctx());
        let (mut new, mut import, mut backups) = (false, false, false);
        let logo = self.logo_id(ui.ctx());
        let side = egui::Panel::left("home_sidebar").exact_size(SIDEBAR_W).resizable(false).frame(egui::Frame::new().fill(p.panel).inner_margin(Margin::symmetric(12, 0))).show(ui, |ui| {
            self.sidebar_settings(ui);
            // Logo-ul stă exact unde e și într-un proiect deschis.
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), BAR_ROW_H), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_height(BAR_ROW_H);
                ui.add_space(4.0);
                ui.add(egui::Image::new((logo, egui::vec2(24.0, 24.0))));
                widgets::wordmark(ui, 18.0);
            });
            ui.add_space(BAR_H - BAR_ROW_H);
            let full = egui::vec2(ui.available_width(), 34.0);
            let button = |text: &str, color| egui::Button::new(RichText::new(text).color(color)).corner_radius(CornerRadius::same(8));
            // Pe ecranul gol butonul principal e cel din îndrumare; aici rămâne unul obișnuit.
            let (fg, fill, stroke) = if self.projects.is_empty() { (p.ink, p.panel2, Stroke::new(1.0, p.border_strong)) } else { (p.accent_fg, p.accent, Stroke::NONE) };
            new = ui.add_sized(full, button(self.t.t("home.newProject"), fg).fill(fill).stroke(stroke)).clicked();
            ui.add_space(2.0);
            import = ui.add_sized(full, button(self.t.t("home.importProject"), p.ink).fill(p.panel2).stroke(Stroke::new(1.0, p.border_strong))).clicked();
            ui.add_space(2.0);
            backups = ui.add_sized(full, button(self.t.t("backup.title"), p.ink).fill(p.panel2).stroke(Stroke::new(1.0, p.border_strong))).clicked();
            ui.add_space(16.0);
            ui.add(egui::Label::new(RichText::new(self.t.t("home.subtitle")).size(12.5).color(p.muted)).wrap());
        });
        let r = side.response.rect;
        ui.painter().vline(r.right(), r.y_range(), Stroke::new(1.0, p.border));

        let mut action: Option<(String, CardAction)> = None;
        let mut restore = None;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.bg).inner_margin(Margin::symmetric(20, 0))).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                widgets::centered(ui, 860.0, |ui| {
                    ui.add_space(24.0);
                    let n = self.projects.len();
                    let count = if n == 1 { self.t.t("home.countOne").to_string() } else { self.t.tf("home.countMany", &[("n", &n.to_string())]) };
                    widgets::step_header(ui, self.t.t("home.myProjects"), if n == 0 { self.t.t("home.noProjects") } else { &count });
                    if let Some(e) = &self.db_error {
                        widgets::alert(ui, &format!("{}: {e}", self.t.t("app.dbError")), true);
                        ui.add_space(8.0);
                    }
                    if n == 0 {
                        new |= widgets::guide_banner(ui, self.t.t("home.firstProject"), self.t.t("home.noProjectsHint"), self.t.t("home.newProject"));
                    }
                    if n > 1 {
                        self.home_filters(ui);
                    }
                    let today = chrono::Local::now().date_naive();
                    let shown = self.shown_projects();
                    if n > 0 && shown.is_empty() {
                        ui.label(RichText::new(self.t.t("home.noMatch")).color(p.muted));
                    }
                    for e in shown {
                        if let Some(a) = self.project_card(ui, e, today) {
                            action = Some((e.id.clone(), a));
                        }
                        ui.add_space(8.0);
                    }
                    if !self.trash.is_empty() {
                        ui.add_space(8.0);
                        let title = format!("{} ({})", self.t.t("trash.title"), self.trash.len());
                        widgets::fold(ui, "trash", &title, false, |ui| {
                            ui.label(RichText::new(self.t.tf("trash.hint", &[("days", &crate::db::TRASH_DAYS.to_string())])).size(12.0).color(p.muted));
                            for e in &self.trash {
                                ui.horizontal(|ui| {
                                    if widgets::secondary_button(ui, self.t.t("trash.restore")).clicked() {
                                        restore = Some(e.id.clone());
                                    }
                                    ui.label(RichText::new(format!("{} · {}", e.name, when(&self.t, &e.updated_at, today))).color(p.ink2));
                                });
                            }
                        });
                    }
                    ui.add_space(16.0);
                });
            });
        });

        match action {
            Some((id, CardAction::Open)) => return self.open_by_id(&id),
            Some((id, CardAction::Delete)) => self.delete(&id),
            Some((id, CardAction::Duplicate)) => self.duplicate(&id),
            None => {}
        }
        if let Some(id) = restore {
            self.restore_deleted(&id);
        }
        if new {
            self.create_project();
        } else if import {
            self.import_json();
        } else if backups {
            self.open_backups();
        }
    }

    fn home_filters(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 190.0).clamp(140.0, 420.0);
            ui.add(egui::TextEdit::singleline(&mut self.home_query).hint_text(self.t.t("home.search")).desired_width(w));
            let all = [(Sort::Recent, "home.sortRecent"), (Sort::Name, "home.sortName"), (Sort::Stage, "home.sortStage")];
            let options: Vec<(String, String)> = all.iter().enumerate().map(|(i, (_, k))| (i.to_string(), self.t.t(k).to_string())).collect();
            let mut cur = all.iter().position(|(s, _)| *s == self.home_sort).unwrap_or(0).to_string();
            if widgets::combo_input(ui, egui::Id::unique("home_sort"), &mut cur, &options, 170.0) {
                self.home_sort = cur.parse().ok().and_then(|i: usize| all.get(i)).map_or(Sort::Recent, |x| x.0);
            }
        });
        ui.add_space(8.0);
    }

    /// Proiectele care se potrivesc căutării, în ordinea aleasă.
    fn shown_projects(&self) -> Vec<&IndexEntry> {
        let words: Vec<String> = fold(&self.home_query).split_whitespace().map(str::to_string).collect();
        let mut v: Vec<&IndexEntry> = self
            .projects
            .iter()
            .filter(|e| {
                let text = fold(&format!("{} {}", e.name, e.locality));
                words.iter().all(|w| text.contains(w))
            })
            .collect();
        match self.home_sort {
            Sort::Recent => {}
            Sort::Name => v.sort_by_cached_key(|e| fold(&e.name)),
            Sort::Stage => v.sort_by_key(|e| self.progress.get(&e.id).and_then(|p| p.states).map_or(0, |s| s.iter().filter(|x| **x != StepState::Empty).count())),
        }
        v
    }

    /// Citește stadiul proiectelor noi sau modificate, câteva pe cadru.
    fn read_progress(&mut self, ctx: &egui::Context) {
        let Some(db) = &self.db else { return };
        let mut left = READ_PER_FRAME;
        for e in &self.projects {
            if self.progress.get(&e.id).is_some_and(|s| s.updated_at == e.updated_at) {
                continue;
            }
            if left == 0 {
                ctx.request_repaint();
                return;
            }
            left -= 1;
            self.progress.insert(e.id.clone(), Progress { updated_at: e.updated_at.clone(), states: read_states(db, &e.id) });
        }
    }

    fn project_card(&self, ui: &mut egui::Ui, e: &IndexEntry, today: chrono::NaiveDate) -> Option<CardAction> {
        let p = pal(ui);
        let name = if e.name == crate::db::UNNAMED { self.t.t("common.newProject") } else { e.name.as_str() };
        let place = if e.locality.is_empty() || e.locality == "-" { self.t.t("home.noLocality") } else { e.locality.as_str() };
        // Cardul întreg e un buton, iar butoanele din el rămân deasupra lui.
        let id = egui::Id::unique(("project_card", &e.id));
        let hot = ui.ctx().read_response(id).is_some_and(|r| r.hovered() || r.has_focus());
        let mut action = None;
        let frame = egui::Frame::new().fill(p.panel).stroke(Stroke::new(1.0, if hot { p.accent } else { p.border })).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(16, 12));
        let card = |ui: &mut egui::Ui| {
            ui.set_width(ui.available_width());
            let narrow = ui.available_width() < 640.0;
            let head = |ui: &mut egui::Ui| {
                ui.add(egui::Label::new(RichText::new(name).size(15.0).color(p.ink)).selectable(false).truncate());
                ui.add(egui::Label::new(RichText::new(format!("{place} · {}", when(&self.t, &e.updated_at, today))).size(12.5).color(p.muted)).selectable(false).truncate());
            };
            let status = |ui: &mut egui::Ui| match self.progress.get(&e.id).map(|s| &s.states) {
                Some(Some(states)) => {
                    let (text, warn) = next_task(&self.t, states);
                    ui.add_space(6.0);
                    progress_bar(ui, states);
                    ui.add(egui::Label::new(RichText::new(text).size(12.5).color(if warn { p.warning } else { p.muted })).selectable(false).wrap());
                }
                Some(None) => {
                    ui.add(egui::Label::new(RichText::new(self.t.t("home.unreadable")).size(12.5).color(p.danger)).selectable(false).wrap());
                }
                None => {}
            };
            let row = egui::vec2(ui.available_width(), if narrow { 80.0 } else { 46.0 });
            ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                ui.set_min_height(row.y);
                if widgets::danger_button(ui, self.t.t("home.delete"), false).clicked() {
                    action = Some(CardAction::Delete);
                }
                if widgets::danger_button(ui, self.t.t("home.duplicate"), false).clicked() {
                    action = Some(CardAction::Duplicate);
                }
                if !narrow {
                    ui.add_space(12.0);
                    ui.allocate_ui_with_layout(egui::vec2(PROGRESS_W, 42.0), Layout::top_down(Align::LEFT), |ui| {
                        ui.set_width(PROGRESS_W);
                        status(ui);
                    });
                }
                ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                    head(ui);
                    if narrow {
                        status(ui);
                    }
                });
            });
        };
        let resp = ui.scope_builder(egui::UiBuilder::new().scope_id(id).sense(egui::Sense::click()), |ui| frame.show(ui, card)).response;
        widgets::describe(&resp, egui::Role::Button, &format!("{} {name}", self.t.t("home.open")));
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        action.or_else(|| resp.clicked().then_some(CardAction::Open))
    }
}

enum CardAction {
    Open,
    Duplicate,
    Delete,
}
