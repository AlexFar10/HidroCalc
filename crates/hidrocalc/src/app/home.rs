//! Ecranul de start: proiectul la care s-a lucrat ultima dată și celelalte, cu rețeaua și stadiul lor.

use super::*;
use hidro_core::model::SchemaElement;

/// Stadiul unui proiect din listă, calculat o dată pentru fiecare variantă salvată.
pub(super) struct Progress {
    updated_at: String,
    /// `None` = proiectul nu s-a putut citi.
    states: Option<States>,
    /// Desenul rețelei, pentru previzualizare.
    schema: Vec<SchemaElement>,
}

type States = [StepState; STEPS];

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
/// Pașii completați de utilizator: doar ei se raportează ca lipsă.
const INPUT_STEPS: [usize; 4] = [0, 1, 6, 7];
/// Din desenele foarte mari se arată doar primele elemente.
const SKETCH_MAX: usize = 1500;

fn read_states(db: &Db, id: &str) -> Option<(States, Vec<SchemaElement>)> {
    let mut p = db.load(id).ok()??;
    p.consumers.perspective_inhabitants = pipeline::perspective_inhabitants(&p);
    let network_ok = pipeline::compute_network(&mut p).is_ok();
    let states = step_states(&p, &pipeline::compute(&p), network_ok, crate::canvas::scale_ratio(&p));
    p.network_schema.truncate(SKETCH_MAX);
    Some((states, p.network_schema))
}

/// Ce mai e de făcut într-un proiect: (text, avertisment, gata).
fn next_task(t: &I18n, states: &States) -> (String, bool, bool) {
    let names = t.list("steps.names");
    let name = |i: usize| names.get(i).copied().unwrap_or_default();
    if let Some(i) = INPUT_STEPS.into_iter().find(|&i| states[i] == StepState::Empty) {
        return (t.tf("home.next", &[("step", name(i))]), false, false);
    }
    // Rezultatele doar repetă avertismentele pașilor dinainte.
    let warnings: Vec<&str> = (0..RESULTS as usize - 1).filter(|&i| states[i] == StepState::Warning).map(name).collect();
    if !warnings.is_empty() {
        return (t.tf("home.toCheck", &[("steps", &warnings.join(", "))]), true, false);
    }
    (format!("✓ {}", t.t("home.complete")), false, true)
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

/// Stadiul, câte un segment pe pas.
fn progress_bar(ui: &mut egui::Ui, states: &States) {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), egui::Sense::hover());
    let step = (rect.width() + 3.0) / STEPS as f32;
    for (i, s) in states.iter().enumerate() {
        let color = match s {
            StepState::Empty => p.border,
            StepState::Done => p.accent,
            StepState::Warning => p.warning,
        };
        let min = rect.min + egui::vec2(i as f32 * step, 0.0);
        ui.painter().rect_filled(egui::Rect::from_min_size(min, egui::vec2(step - 3.0, 6.0)), 3.0, color);
    }
}

impl HidroApp {
    pub(super) fn home(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        self.read_progress(ui.ctx());
        let logo = self.logo_id(ui.ctx());
        let bar = egui::Panel::top("home_bar").exact_size(64.0).frame(egui::Frame::new().fill(p.panel).inner_margin(Margin::symmetric(20, 0))).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.add(egui::Image::new((logo, egui::vec2(30.0, 30.0))));
                widgets::wordmark(ui, 20.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.app_buttons(ui);
                    let (code, tip) = if self.settings.lang == Lang::Ro { ("EN", "Switch to English") } else { ("RO", "Treci la română") };
                    let paint = |p: &egui::Painter, r: egui::Rect, col, _| {
                        p.text(r.center(), egui::Align2::CENTER_CENTER, code, widgets::medium(13.0), col);
                    };
                    if widgets::icon_button(ui, tip, paint).clicked() {
                        self.switch_language(ui.ctx());
                    }
                });
            });
        });
        let r = bar.response.rect;
        ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, p.border));

        let mut todo = HomeAction::default();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.bg).inner_margin(Margin { left: 28, right: 28 - SCROLL_W as i8, top: 0, bottom: 0 })).show(ui, |ui| {
            ui.spacing_mut().scroll = egui::style::ScrollStyle::thin();
            let width = ui.available_width() - SCROLL_W;
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.set_max_width(width);
                widgets::centered(ui, 1240.0, |ui| {
                    ui.add_space(24.0);
                    if let Some(e) = &self.db_error {
                        widgets::alert(ui, &format!("{}: {e}", self.t.t("app.dbError")), true);
                        ui.add_space(12.0);
                    }
                    self.home_page(ui, &mut todo);
                    ui.add_space(24.0);
                });
            });
        });

        match todo.card {
            Some((id, CardAction::Open)) => return self.open_by_id(&id),
            Some((id, CardAction::Delete)) => self.delete(&id),
            Some((id, CardAction::Duplicate)) => self.duplicate(&id),
            None => {}
        }
        if let Some(id) = todo.restore {
            self.restore_deleted(&id);
        }
        if todo.new {
            self.create_project();
        } else if todo.import {
            self.import_json();
        } else if todo.backups {
            self.open_backups();
        }
    }

    fn home_page(&mut self, ui: &mut egui::Ui, todo: &mut HomeAction) {
        let p = pal(ui);
        let today = chrono::Local::now().date_naive();
        let n = self.projects.len();
        let filtered = !self.home_query.trim().is_empty() || self.home_sort != Sort::Recent;
        // Ultimul proiect stă separat, sus; la căutare sau sortare toate sunt la fel.
        let hero = self.projects.first().filter(|_| !filtered);
        if let Some(e) = hero {
            if let Some(a) = self.hero_card(ui, e, today) {
                todo.card = Some((e.id.clone(), a));
            }
            ui.add_space(20.0);
        }
        let hero_id = hero.map(|e| e.id.clone());

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 40.0;
            ui.label(RichText::new(self.t.t("home.myProjects")).font(widgets::medium(23.0)));
            if n > 1 {
                ui.add_space(12.0);
                ui.add(widgets::text_edit(&mut self.home_query, self.t.t("home.search")).desired_width(210.0));
                let all = [(Sort::Recent, "home.sortRecent"), (Sort::Name, "home.sortName"), (Sort::Stage, "home.sortStage")];
                let options: Vec<(String, String)> = all.iter().enumerate().map(|(i, (_, k))| (i.to_string(), self.t.t(k).to_string())).collect();
                let mut cur = all.iter().position(|(s, _)| *s == self.home_sort).unwrap_or(0).to_string();
                if widgets::combo_named(ui, egui::Id::unique("home_sort"), &mut cur, &options, 170.0, self.t.t("home.sort")) {
                    self.home_sort = cur.parse().ok().and_then(|i: usize| all.get(i)).map_or(Sort::Recent, |x| x.0);
                }
            }
            // Butoanele stau la dreapta cât timp încap pe același rând.
            let texts = [self.t.t("backup.title"), self.t.t("home.importProject"), self.t.t("home.newProject")];
            let w: f32 = texts.iter().map(|s| ui.painter().layout_no_wrap(s.to_string(), widgets::medium(14.5), p.ink).size().x + 2.0 * ui.spacing().button_padding.x).sum::<f32>()
                + 2.0 * ui.spacing().item_spacing.x;
            ui.add_space((ui.max_rect().right() - ui.cursor().left() - w - 1.0).max(0.0));
            todo.backups = widgets::secondary_button(ui, self.t.t("backup.title")).clicked();
            todo.import = widgets::secondary_button(ui, self.t.t("home.importProject")).clicked();
            todo.new = widgets::primary_button(ui, self.t.t("home.newProject")).clicked();
        });
        ui.add_space(12.0);

        if n == 0 {
            let height = (ui.ctx().content_rect().height() - 330.0).clamp(200.0, 460.0);
            widgets::picture(ui, height, "HidroCalc", crate::art::landscape);
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(self.t.t("home.firstProject")).font(widgets::medium(21.0)));
                ui.label(RichText::new(self.t.t("home.noProjectsHint")).size(15.0).color(p.muted));
                ui.add_space(6.0);
                todo.new |= widgets::primary_button(ui, self.t.t("home.start")).clicked();
            });
        }
        let shown: Vec<&IndexEntry> = self.shown_projects().into_iter().filter(|e| Some(&e.id) != hero_id.as_ref()).collect();
        if n > 0 && filtered && shown.is_empty() {
            ui.label(RichText::new(self.t.t("home.noMatch")).size(15.0).color(p.muted));
        }
        const GAP: f32 = 18.0;
        let columns = ((ui.available_width() + GAP) / (300.0 + GAP)).floor().clamp(1.0, 4.0) as usize;
        ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
        // Ultima celulă invită la un proiect nou.
        let cells: Vec<Option<&IndexEntry>> = shown.into_iter().map(Some).chain((n > 0 && !filtered).then_some(None)).collect();
        for row in cells.chunks(columns) {
            ui.columns(columns, |c| {
                for (ui, cell) in c.iter_mut().zip(row) {
                    match cell {
                        Some(e) => {
                            if let Some(a) = self.project_card(ui, e, today) {
                                todo.card = Some((e.id.clone(), a));
                            }
                        }
                        None => todo.new |= new_card(ui, self.t.t("home.newCard")),
                    }
                }
            });
        }
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        if !self.trash.is_empty() {
            ui.add_space(12.0);
            let title = format!("{} ({})", self.t.t("trash.title"), self.trash.len());
            widgets::fold(ui, "trash", &title, false, |ui| {
                ui.label(RichText::new(self.t.tf("trash.hint", &[("days", &crate::db::TRASH_DAYS.to_string())])).size(13.0).color(p.muted));
                for e in &self.trash {
                    ui.horizontal(|ui| {
                        if widgets::secondary_button(ui, self.t.t("trash.restore")).clicked() {
                            todo.restore = Some(e.id.clone());
                        }
                        ui.label(RichText::new(format!("{} · {}", e.name, when(&self.t, &e.updated_at, today))).color(p.ink2));
                    });
                }
            });
        }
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
            let (states, schema) = read_states(db, &e.id).map_or((None, Vec::new()), |(s, d)| (Some(s), d));
            self.progress.insert(e.id.clone(), Progress { updated_at: e.updated_at.clone(), states, schema });
        }
    }

    fn name_and_place(&self, e: &IndexEntry, today: chrono::NaiveDate) -> (String, String) {
        let name = if e.name == crate::db::UNNAMED { self.t.t("home.newCard") } else { e.name.as_str() };
        let place = if e.locality.is_empty() || e.locality == "-" { self.t.t("home.noLocality") } else { e.locality.as_str() };
        (name.to_string(), format!("{place} · {}", when(&self.t, &e.updated_at, today)))
    }

    /// Stadiul și ce urmează de făcut.
    fn status(&self, ui: &mut egui::Ui, e: &IndexEntry) {
        let p = pal(ui);
        match self.progress.get(&e.id).map(|s| &s.states) {
            Some(Some(states)) => {
                let (text, warn, done) = next_task(&self.t, states);
                progress_bar(ui, states);
                let color = if warn {
                    p.warning
                } else if done {
                    p.ok
                } else {
                    p.muted
                };
                ui.add(egui::Label::new(RichText::new(text).size(13.5).color(color)).selectable(false).truncate());
            }
            Some(None) => {
                ui.add(egui::Label::new(RichText::new(self.t.t("home.unreadable")).size(13.5).color(p.danger)).selectable(false).truncate());
            }
            None => {
                ui.add_space(27.0);
            }
        }
    }

    fn sketch(&self, ui: &egui::Ui, rect: egui::Rect, e: &IndexEntry) {
        let schema = self.progress.get(&e.id).map_or(&[][..], |s| &s.schema);
        crate::canvas::sketch(&ui.painter_at(rect), rect, schema, ui.visuals().dark_mode);
    }

    /// „Duplică” și „Șterge”.
    fn card_links(&self, ui: &mut egui::Ui) -> Option<CardAction> {
        let mut action = None;
        ui.spacing_mut().item_spacing.x = 14.0;
        for (key, a) in [("home.duplicate", CardAction::Duplicate), ("home.delete", CardAction::Delete)] {
            if widgets::link(ui, self.t.t(key)).clicked() {
                action = Some(a);
            }
        }
        action
    }

    /// Proiectul la care s-a lucrat ultima dată.
    fn hero_card(&self, ui: &mut egui::Ui, e: &IndexEntry, today: chrono::NaiveDate) -> Option<CardAction> {
        const H: f32 = 280.0;
        let p = pal(ui);
        let (name, place) = self.name_and_place(e, today);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), H), egui::Sense::hover());
        ui.painter().rect_filled(rect, 12.0, p.panel);
        let wide = rect.width() >= 760.0;
        let split = if wide { rect.left() + rect.width() * 0.48 } else { rect.right() };
        let mut action = None;
        if wide {
            self.sketch(ui, egui::Rect::from_min_max(egui::pos2(split, rect.top()), rect.max), e);
            widgets::round_corners(ui.painter(), rect, 12.0, p.bg);
        }
        ui.painter().rect_stroke(rect, 12.0, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
        let text = egui::Rect::from_min_max(rect.min, egui::pos2(split, rect.bottom())).shrink2(egui::vec2(30.0, 26.0));
        inside(ui, text, Layout::top_down(Align::LEFT), |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new(self.t.t("home.continue")).size(14.0).color(p.muted));
            ui.add(egui::Label::new(RichText::new(&name).font(widgets::medium(29.0)).color(p.ink)).truncate());
            ui.label(RichText::new(&place).size(14.0).color(p.muted));
            ui.add_space(24.0);
            self.status(ui, e);
        });
        let foot = egui::Rect::from_min_max(egui::pos2(text.left(), text.bottom() - 46.0), text.max);
        inside(ui, foot, Layout::left_to_right(Align::Center), |ui| {
            let b = egui::Button::new(RichText::new(self.t.t("home.openProject")).font(widgets::medium(16.0)).color(p.accent_fg)).fill(p.accent).stroke(Stroke::NONE).min_size(egui::vec2(176.0, 46.0));
            let r = ui.add(b);
            widgets::describe(&r, egui::Role::Button, &format!("{} {name}", self.t.t("home.open")));
            if r.clicked() {
                action = Some(CardAction::Open);
            }
            ui.add_space(8.0);
            action = self.card_links(ui).or(action.take());
        });
        action
    }

    fn project_card(&self, ui: &mut egui::Ui, e: &IndexEntry, today: chrono::NaiveDate) -> Option<CardAction> {
        let p = pal(ui);
        let (name, place) = self.name_and_place(e, today);
        // Cardul întreg e un buton, iar legăturile din el rămân deasupra lui.
        let id = egui::Id::unique(("project_card", &e.id));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), CARD_H), egui::Sense::hover());
        let resp = ui.interact(rect, id, egui::Sense::click());
        widgets::describe(&resp, egui::Role::Button, &format!("{} {name}", self.t.t("home.open")));
        ui.painter().rect_filled(rect, 12.0, p.panel);
        let (art, text) = rect.split_top_bottom_at_y(rect.top() + 156.0);
        self.sketch(ui, art, e);
        widgets::round_corners(ui.painter(), rect, 12.0, p.bg);
        let hot = resp.hovered() || resp.has_focus();
        ui.painter().rect_stroke(rect, 12.0, Stroke::new(1.0, if hot { p.accent } else { p.border }), egui::StrokeKind::Inside);
        let mut action = None;
        inside(ui, text.shrink2(egui::vec2(17.0, 13.0)), Layout::top_down(Align::LEFT), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add(egui::Label::new(RichText::new(&name).font(widgets::medium(17.0)).color(p.ink)).selectable(false).truncate());
            ui.add(egui::Label::new(RichText::new(&place).size(13.5).color(p.muted)).selectable(false).truncate());
            ui.add_space(6.0);
            self.status(ui, e);
            ui.add_space(4.0);
            ui.horizontal(|ui| action = self.card_links(ui));
        });
        let clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
        action.or_else(|| clicked.then_some(CardAction::Open))
    }
}

/// Conținut așezat într-un dreptunghi deja alocat, fără să mute cursorul paginii.
fn inside(ui: &mut egui::Ui, rect: egui::Rect, layout: Layout, add: impl FnOnce(&mut egui::Ui)) {
    add(&mut ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout)));
}

/// Înălțimea cardurilor de proiect.
const CARD_H: f32 = 310.0;

/// Cardul gol care creează un proiect; `true` la click.
fn new_card(ui: &mut egui::Ui, text: &str) -> bool {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), CARD_H), egui::Sense::click());
    let color = if resp.hovered() { p.accent } else { p.border_strong };
    let r = rect.shrink(1.0);
    ui.painter().rect_filled(r, 12.0, if resp.hovered() { p.accent_soft } else { p.panel });
    let outline = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    ui.painter().extend(egui::Shape::dashed_line(&outline, Stroke::new(1.2, color), 6.0, 5.0));
    let c = rect.center() - egui::vec2(0.0, 18.0);
    ui.painter().line_segment([c - egui::vec2(13.0, 0.0), c + egui::vec2(13.0, 0.0)], Stroke::new(3.0, p.accent));
    ui.painter().line_segment([c - egui::vec2(0.0, 13.0), c + egui::vec2(0.0, 13.0)], Stroke::new(3.0, p.accent));
    ui.painter().text(rect.center() + egui::vec2(0.0, 22.0), egui::Align2::CENTER_CENTER, text, widgets::medium(17.0), p.ink);
    widgets::describe(&resp, egui::Role::Button, text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Ce s-a cerut pe ecranul de start; se execută după desenare.
#[derive(Default)]
struct HomeAction {
    card: Option<(String, CardAction)>,
    restore: Option<String>,
    new: bool,
    import: bool,
    backups: bool,
}

enum CardAction {
    Open,
    Duplicate,
    Delete,
}
