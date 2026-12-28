//! Bara de sus a unui proiect: meniul proiectului, pașii pe etape și butoanele aplicației.

use super::*;
use hidro_core::progress::{PHASES, STEPS};

/// Acțiuni din meniul proiectului, executate după desenare.
enum Act {
    Home,
    New,
    Import,
    Open(String),
    History,
    Backups,
    Duplicate,
    Save,
    Language,
}

/// Înălțimea barei de sus.
const BAR_H: f32 = 86.0;
/// Locul meniului proiectului, cu tot cu picătură.
const LEFT_W: f32 = 196.0;
/// Locul butoanelor din dreapta.
const RIGHT_W: f32 = 4.0 * 36.0 + 3.0 * 6.0;

/// O săgeată („<” sau „>”), pentru butoanele Înapoi / Înainte.
fn chevron(p: &egui::Painter, r: egui::Rect, color: egui::Color32, right: bool) {
    let (c, d) = (r.center(), if right { 3.0 } else { -3.0 });
    p.line(vec![c + egui::vec2(-d, -6.0), c + egui::vec2(d, 0.0), c + egui::vec2(-d, 6.0)], Stroke::new(1.8, color));
}

impl HidroApp {
    /// Butonul de temă și cel de ajutor, comune cu ecranul de start (de la dreapta la stânga).
    pub(super) fn app_buttons(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.x = 6.0;
        let tip = format!("{} ({})", self.t.t("help.title"), shortcut_text(ui.ctx(), &SC_HELP));
        let mark = |p: &egui::Painter, r: egui::Rect, col, _| {
            p.text(r.center(), egui::Align2::CENTER_CENTER, "?", widgets::medium(16.0), col);
        };
        if widgets::icon_button(ui, &tip, mark).clicked() {
            self.show_help = !self.show_help;
        }
        let dark = self.settings.dark;
        let tip = self.t.t(if dark { "nav.switchToLight" } else { "nav.switchToDark" });
        if widgets::icon_button(ui, tip, |pt, r, col, bg| widgets::paint_theme_icon(pt, r, col, bg, dark)).clicked() {
            let s = Settings { dark: !dark, ..self.settings.clone() };
            self.set_settings(ui.ctx(), s);
        }
    }

    pub(super) fn switch_language(&mut self, ctx: &egui::Context) {
        let lang = if self.settings.lang == Lang::Ro { Lang::En } else { Lang::Ro };
        self.set_settings(ctx, Settings { lang, ..self.settings.clone() });
    }

    pub(super) fn app_bar(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        let logo = self.logo_id(ui.ctx());
        let mut go: Option<u32> = None;
        let mut act: Option<Act> = None;
        let mut skip = false;
        let step = self.project.as_ref().map_or(1, |p| p.current_step);
        let bar = egui::Panel::top("appbar").exact_size(BAR_H).frame(egui::Frame::new().fill(p.panel).inner_margin(Margin::symmetric(14, 0))).show(ui, |ui| {
            let area = ui.max_rect();
            skip = self.skip_link(ui, area);

            let left = egui::Rect::from_min_size(area.min, egui::vec2(LEFT_W, area.height()));
            ui.scope_builder(egui::UiBuilder::new().max_rect(left).layout(Layout::left_to_right(Align::Center)), |ui| act = self.project_button(ui, logo));

            let right = egui::Rect::from_min_max(egui::pos2(area.right() - RIGHT_W, area.top()), area.max);
            ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)), |ui| {
                self.app_buttons(ui);
                for (forward, key, sc, to) in [(true, "nav.stepNext", &SC_NEXT, step + 1), (false, "common.back", &SC_PREV, step - 1)] {
                    let tip = format!("{} ({})", self.t.t(key).trim_matches(['←', '→', ' ']), shortcut_text(ui.ctx(), sc));
                    ui.add_enabled_ui((1..=STEPS as u32).contains(&to), |ui| {
                        if widgets::icon_button(ui, &tip, |p, r, col, _| chevron(p, r, col, forward)).clicked() {
                            go = Some(to);
                        }
                    });
                }
            });

            let middle = egui::Rect::from_min_max(egui::pos2(left.right() + 10.0, area.top()), egui::pos2(right.left() - 10.0, area.bottom()));
            go = go.or(self.step_bar(ui, middle, step));
        });
        let r = bar.response.rect;
        ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, p.border));
        if let (Some(g), Some(project)) = (go, &mut self.project) {
            project.current_step = g;
        }
        if skip {
            self.focus_content = true;
        }
        match act {
            Some(Act::Home) => self.close_project(),
            Some(Act::History) => self.open_history(),
            Some(Act::Save) => self.save_now(),
            Some(Act::Language) => self.switch_language(ui.ctx()),
            Some(act) if self.can_leave() => match act {
                Act::New => self.create_project(),
                Act::Import => self.import_json(),
                Act::Open(id) => self.open_by_id(&id),
                Act::Backups => self.open_backups(),
                Act::Duplicate => {
                    if let Some(id) = self.project.as_ref().map(|p| p.id.clone()) {
                        self.duplicate(&id);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// „Sari la conținut”: primul element la Tab; devine vizibil doar când are focus.
    fn skip_link(&self, ui: &mut egui::Ui, area: egui::Rect) -> bool {
        let p = pal(ui);
        let r = ui.interact(egui::Rect::from_min_size(area.min, egui::vec2(1.0, 1.0)), egui::Id::NULL.with("skip_link"), egui::Sense::click());
        widgets::describe(&r, egui::Role::Button, self.t.t("a11y.skip"));
        if r.has_focus() {
            egui::Area::new(egui::Id::NULL.with("skip_link_area")).order(egui::Order::Foreground).fixed_pos(egui::pos2(12.0, 14.0)).show(ui.ctx(), |ui| {
                egui::Frame::new().fill(p.accent).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
                    ui.label(RichText::new(self.t.t("a11y.skip")).color(p.accent_fg));
                });
            });
        }
        r.clicked()
    }

    /// Pașii, grupați pe etape. Când numele nu încap, se vede doar cel al pasului curent.
    fn step_bar(&self, ui: &mut egui::Ui, area: egui::Rect, step: u32) -> Option<u32> {
        const PAD: f32 = 3.0;
        const GAP: f32 = 6.0;
        let p = pal(ui);
        let names = self.t.list("steps.names");
        let phases = self.t.list("steps.phases");
        let states = match (&self.project, &self.results) {
            (Some(p), Some(r)) => step_states(p, r, self.net_ui.error.is_none(), crate::canvas::scale_ratio(p)),
            _ => [StepState::Empty; STEPS],
        };
        let issues = match (&self.project, &self.results) {
            (Some(p), Some(r)) if states.contains(&StepState::Warning) => {
                let error = self.net_ui.error.as_ref().map(|e| network_ui::error_text(&self.t, e));
                crate::check_ui::open_issues(&self.t, p, r, error)
            }
            _ => Vec::new(),
        };
        let n_gaps = PHASES.len() as f32;
        let frames = n_gaps * 2.0 * PAD + (n_gaps - 1.0) * GAP;
        let col = ((area.width() - frames) / STEPS as f32).clamp(24.0, 90.0);
        let all_names = widgets::step_name_width(ui, names) <= col;
        let mut x = area.center().x - (col * STEPS as f32 + frames) / 2.0;
        let mut go = None;
        for ((first, last), phase) in PHASES.into_iter().zip(phases) {
            let n = (last - first + 1) as f32;
            let r = egui::Rect::from_min_size(egui::pos2(x, area.top() + 6.0), egui::vec2(n * col + 2.0 * PAD, area.height() - 12.0));
            let on = (first..=last).contains(&step);
            ui.painter().rect_filled(r, CornerRadius::same(10), if on { p.accent_soft } else { p.bg });
            ui.painter().text(egui::pos2(r.center().x, r.top() + 5.0), egui::Align2::CENTER_TOP, phase, egui::FontId::proportional(12.0), p.muted);
            for (k, i) in (first..=last).enumerate() {
                let (name, state) = (names.get(i as usize - 1).copied().unwrap_or_default(), states[i as usize - 1]);
                let key = match state {
                    StepState::Empty => "steps.empty",
                    StepState::Done => "steps.done",
                    StepState::Warning => "steps.warning",
                };
                let mut label = format!("{i}. {name} · {}", self.t.t(key));
                if let Some((_, why, _)) = issues.iter().find(|x| x.0 == i) {
                    label = format!("{label} — {why}");
                }
                let cell = egui::Rect::from_min_max(egui::pos2(r.left() + PAD + k as f32 * col, r.top() + 23.0), egui::pos2(r.left() + PAD + (k + 1) as f32 * col, r.bottom() - 3.0));
                let tab = widgets::StepTab { n: i as usize, name: (all_names || i == step).then_some(name), label: &label, state, selected: i == step, group: r.x_range() };
                if widgets::step_tab(ui, cell, &tab).clicked() {
                    go = Some(i);
                }
            }
            x = r.right() + GAP;
        }
        go
    }

    /// Picătura (înapoi la proiecte) și numele proiectului, care deschide meniul lui.
    fn project_button(&self, ui: &mut egui::Ui, logo: egui::TextureId) -> Option<Act> {
        let p = pal(ui);
        let project = self.project.as_ref()?;
        let mut act = None;
        ui.spacing_mut().item_spacing.x = 4.0;
        let (rect, home) = ui.allocate_exact_size(egui::vec2(36.0, 44.0), egui::Sense::click());
        if home.hovered() {
            ui.painter().rect_filled(rect, CornerRadius::same(8), p.panel2);
        }
        egui::Image::new((logo, egui::vec2(28.0, 28.0))).paint_at(ui, egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(28.0)));
        widgets::describe(&home, egui::Role::Button, self.t.t("nav.home"));
        if home.on_hover_text(self.t.t("nav.home")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            act = Some(Act::Home);
        }

        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 50.0), egui::Sense::click());
        if resp.hovered() || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp)) {
            ui.painter().rect_filled(rect, CornerRadius::same(8), p.panel2);
        }
        let name = if project.general.name.is_empty() { self.t.t("common.newProject").trim_start_matches("+ ") } else { project.general.name.as_str() };
        let (state, bad) = self.save_state();
        let line = |text: &str, font: egui::FontId, color, w: f32| {
            let mut job = egui::text::LayoutJob::single_section(text.into(), egui::text::TextFormat::simple(font, color));
            job.wrap = egui::text::TextWrapping::truncate_at_width(w);
            ui.painter().layout_job(job)
        };
        let title = line(name, widgets::medium(14.5), p.ink, rect.width() - 34.0);
        let end = rect.left() + 8.0 + title.size().x;
        ui.painter().galley(egui::pos2(rect.left() + 8.0, rect.top() + 7.0), title, p.ink);
        ui.painter().text(egui::pos2(end + 5.0, rect.top() + 8.0), egui::Align2::LEFT_TOP, "▾", egui::FontId::proportional(13.0), p.muted);
        let below = line(state, egui::FontId::proportional(12.5), if bad { p.danger } else { p.muted }, rect.width() - 16.0);
        ui.painter().galley(egui::pos2(rect.left() + 8.0, rect.top() + 27.0), below, p.muted);
        widgets::describe(&resp, egui::Role::Button, &format!("{}: {name} · {state}", self.t.t("nav.projectMenu")));
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        egui::Popup::menu(&resp).width(300.0).show(|ui| {
            if let Some(a) = self.project_menu(ui, name) {
                act = Some(a);
            }
        });
        act
    }

    fn project_menu(&self, ui: &mut egui::Ui, name: &str) -> Option<Act> {
        let project = self.project.as_ref()?;
        let p = pal(ui);
        ui.set_width(300.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        egui::Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(name).font(widgets::medium(16.0)).color(p.ink)).wrap());
            if !project.general.locality.is_empty() {
                ui.label(RichText::new(&project.general.locality).size(13.0).color(p.muted));
            }
            if let Some(r) = self.results.as_ref().map(|r| display_results(project, r)) {
                let n = project.consumers.perspective_inhabitants;
                for (key, v, unit, dec) in [
                    ("sidebar.perspectiveInhabitants", if n > 0.0 { n } else { f64::NAN }, "", 0),
                    ("sidebar.maxHourly", r.water_demand.q_s_or_max_ls, "l/s", 2),
                    ("sidebar.designFlow", r.design_flows.q_dim_network / 3.6, "l/s", 2),
                    ("sidebar.fireReserveV", r.hydrants.v_ri, "m³", 1),
                    ("sidebar.vTotal", r.reservoir.v_total, "m³", 1),
                ] {
                    let value = if v.is_finite() { format!("{} {unit}", widgets::fmt(v, dec)) } else { "-".into() };
                    widgets::kv(ui, self.t.t(key), value.trim_end(), false);
                }
            }
        });
        let mut act = None;
        let item = |ui: &mut egui::Ui, text: &str| {
            let b = egui::Button::new(RichText::new(text).size(14.5).color(p.ink)).fill(egui::Color32::TRANSPARENT).stroke(Stroke::NONE).min_size(egui::vec2(ui.available_width(), 32.0));
            let r = ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| ui.add(b)).inner;
            if r.clicked() {
                ui.close();
            }
            r.clicked()
        };
        for (key, a) in [("home.allProjects", Act::Home), ("history.title", Act::History), ("nav.duplicate", Act::Duplicate), ("exp.save", Act::Save)] {
            if item(ui, self.t.t(key)) {
                act = Some(a);
            }
        }
        ui.separator();
        for (key, a) in [("home.newProject", Act::New), ("home.importProject", Act::Import), ("backup.title", Act::Backups)] {
            if item(ui, self.t.t(key)) {
                act = Some(a);
            }
        }
        let recent: Vec<&IndexEntry> = self.projects.iter().filter(|e| e.id != project.id).take(data_ui::RECENT).collect();
        if !recent.is_empty() {
            ui.separator();
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(self.t.t("nav.recent")).size(12.5).color(p.muted));
            });
        }
        for e in recent {
            if item(ui, if e.name == crate::db::UNNAMED { self.t.t("common.newProject").trim_start_matches("+ ") } else { &e.name }) {
                act = Some(Act::Open(e.id.clone()));
            }
        }
        ui.separator();
        if item(ui, self.t.t("nav.language")) {
            act = Some(Act::Language);
        }
        act
    }

    /// Starea salvării și dacă e o problemă.
    fn save_state(&self) -> (&'static str, bool) {
        if self.db.is_none() || self.save_error.is_some() {
            (self.t.t("app.saveStateFailed"), true)
        } else if self.dirty_since.is_some() {
            (self.t.t("app.saveStateSaving"), false)
        } else {
            (self.t.t("app.saveStateSaved"), false)
        }
    }

    fn save_now(&mut self) {
        if self.flush() {
            self.toast(self.t.t("app.saveStateSaved"), false);
        } else {
            self.toast(self.t.t("app.saveStateFailed"), true);
        }
    }
}
