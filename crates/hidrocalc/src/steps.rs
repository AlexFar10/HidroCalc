//! Conținutul pașilor 1–7 (restul: `network_ui`, `sizing_ui`, `results_ui`).

use crate::art;
use crate::i18n::I18n;
use crate::network_ui::NetworkUi;
use crate::widgets::{self as w, pal};
use eframe::egui::{self, RichText, Stroke, Ui, Vec2};
use hidro_core::defaults::{institution_default, INSTITUTION_DEFAULTS, UNIT_TYPE_PRESETS};
use hidro_core::model::{ProjectData, PublicConsumer};
use hidro_core::pipeline::ProjectResults;
use hidro_core::progress::{display_results, has_consumers, CONSUMERS, DOCUMENTS, RESERVOIR_HEAD_RANGE, RESULTS, SIZING};

/// Afișează pasul curent; întoarce pasul cerut din conținut (ex. „Mergi la Rețea”).
pub fn show(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults, net: &mut NetworkUi) -> Option<u32> {
    let mut go = None;
    if (3..=6).contains(&p.current_step) && !has_consumers(p) {
        if w::guide_banner(ui, t.t("steps.needConsumers"), t.t("steps.needConsumersHint"), t.t("steps.goToConsumers")) {
            go = Some(CONSUMERS);
        }
        ui.add_space(8.0);
    }
    let shown = &display_results(p, r);
    match p.current_step {
        1 => step1(ui, t, p, net),
        2 => step2(ui, t, p),
        3 => step3(ui, t, p, shown),
        4 => step4(ui, t, p, shown),
        5 => step5(ui, t, p, shown),
        6 => step6(ui, t, p, shown),
        SIZING => go = crate::sizing_ui::sizing(ui, t, p, r, net),
        RESULTS => go = crate::results_ui::results(ui, t, p, r, net),
        DOCUMENTS => crate::results_ui::documents(ui, t, p, r, net),
        _ => step7(ui, t, p, shown),
    }
    go
}

fn opts(t: &I18n, prefix: &str, items: &[(&str, &str)]) -> Vec<(String, String)> {
    items.iter().map(|(value, key)| (value.to_string(), t.t(&format!("{prefix}.{key}")).to_string())).collect()
}

// ─── Pasul 1 ────────────────────────────────────────────────────────────────

const SOURCES: [(&str, &str); 3] = [("conductă magistrală existentă", "conductaMagistralExistenta"), ("captare subterană", "captareSubterana"), ("captare de suprafață", "captareDeSuprafata")];

fn step1(ui: &mut Ui, t: &I18n, p: &mut ProjectData, net: &mut NetworkUi) {
    let left_w = (ui.available_width() * 0.52).clamp(420.0, 720.0);
    let mut state = (p, net);
    w::panes(
        ui,
        left_w,
        &mut state,
        |ui, (p, _)| {
            w::page_title(ui, t.t("step1.title"), |_| {});
            let g = &mut p.general;
            w::card(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(16.0, 10.0);
                w::text_field(ui, t.t("step1.projectName"), &mut g.name, t.t("step1.phName"));
                w::cols(ui, 2, 190.0, |c| {
                    w::text_field(&mut c[0], t.t("step1.locality"), &mut g.locality, t.t("step1.phLocality"));
                    w::text_field(&mut c[1], t.t("step1.county"), &mut g.county, t.t("step1.phCounty"));
                });
                w::cols(ui, 2, 190.0, |c| {
                    w::text_field(&mut c[0], t.t("step1.beneficiary"), &mut g.beneficiary, t.t("step1.phBeneficiary"));
                    w::text_field(&mut c[1], t.t("step1.designer"), &mut g.designer, t.t("step1.phDesigner"));
                });
                w::cols(ui, 2, 190.0, |c| {
                    w::text_field(&mut c[0], t.t("step1.date"), &mut g.date, t.t("step1.phDate"));
                });
            });
            ui.add_space(8.0);
            w::card(ui, |ui| {
                w::heading(ui, t.t("step1.sourceQuestion"));
                ui.add_space(4.0);
                ui.spacing_mut().item_spacing.x = 12.0;
                w::cols(ui, 3, 120.0, |c| {
                    for (i, (ui, (value, key))) in c.iter_mut().zip(SOURCES).enumerate() {
                        if source_card(ui, t.t(&format!("step1.waterSources.{key}")), i, g.water_source == value) {
                            g.water_source = value.into();
                        }
                    }
                });
            });
        },
        |ui, (p, net)| {
            let h = w::rest_height(ui, 360.0);
            net.canvas.locality_map(ui, t, p, h);
        },
    );
}

/// Un tip de sursă de apă, cu pictogramă; `true` la click.
fn source_card(ui: &mut Ui, text: &str, icon: usize, on: bool) -> bool {
    let pl = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 128.0), egui::Sense::click());
    let hot = resp.hovered() || on;
    ui.painter().rect(rect, 10.0, if on { pl.accent_soft } else { pl.panel }, Stroke::new(2.0, if hot { pl.accent } else { pl.border }), egui::StrokeKind::Inside);
    art::source_icon(ui.painter(), rect.center_top() + Vec2::new(0.0, 42.0), icon, pl.accent);
    let mut job = egui::text::LayoutJob::single_section(text.into(), egui::text::TextFormat::simple(w::medium(14.0), pl.ink));
    job.wrap.max_width = rect.width() - 16.0;
    job.halign = egui::Align::Center;
    let g = ui.painter().layout_job(job);
    ui.painter().galley(egui::pos2(rect.center().x, rect.top() + 92.0 - g.size().y / 2.0), g, pl.ink);
    let enabled = resp.enabled();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, on, text));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

// ─── Pasul 2 ────────────────────────────────────────────────────────────────

fn step2(ui: &mut Ui, t: &I18n, p: &mut ProjectData) {
    let pl = pal(ui);
    w::page_title(ui, t.t("step2.title"), |_| {});
    let c = &mut p.consumers;
    {
        ui.spacing_mut().item_spacing.x = 18.0;
        w::cols(ui, 2, 380.0, |col| {
            w::card(&mut col[0], |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(16.0, 10.0);
                w::heading(ui, t.t("step2.sectionA"));
                w::cols(ui, 2, 150.0, |col| {
                    w::num_field(&mut col[0], t.t("step2.inhabitants"), &mut c.inhabitants, None, None);
                    w::num_field(
                        &mut col[1],
                        t.t("step2.qGospPerCapita"),
                        &mut c.q_gosp_per_capita,
                        Some("l/om·zi"),
                        Some(t.tip("Debitul specific de apă per locuitor pe zi (q_s). Sursă: NP 133 (uzual 80–150 l/om·zi).")),
                    );
                });
                w::cols(ui, 2, 150.0, |col| {
                    w::num_field_signed(
                        &mut col[0],
                        t.t("step2.growthRate"),
                        &mut c.growth_rate,
                        Some("%/an"),
                        Some(t.tip("Rata anuală de creștere a populației, folosită la calculul pe perspectivă de {} ani. Sursă: NP 133.").replace("{}", &c.perspective_years.to_string()).as_str()),
                    );
                    w::num_field(
                        &mut col[1],
                        t.t("step2.perspectiveYears"),
                        &mut c.perspective_years,
                        Some("ani"),
                        Some(t.tip("Orizontul de timp (ani) pentru prognoza populației de perspectivă. Sursă: NP 133.")),
                    );
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(RichText::new(t.tf("step2.inYears", &[("n", &w::display_num(c.perspective_years))])).size(16.0));
                    ui.label(RichText::new(t.tf("step2.people", &[("n", &w::fmt(c.perspective_inhabitants, 0))])).font(w::medium(24.0)))
                        .on_hover_text(t.tip("Populația de perspectivă, calculată automat: N₀ × (1 + p/100)^t."));
                });
            });
            w::card(&mut col[1], |ui| {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 238.0), egui::Sense::hover());
                let n = c.inhabitants;
                let values: Vec<(String, f64)> = (0..5)
                    .map(|i| {
                        let years = c.perspective_years * i as f64 / 4.0;
                        let label = if i == 0 { t.t("step2.now").to_string() } else { t.tf("step2.plusYears", &[("n", &w::fmt(years, 0))]) };
                        (label, if i == 4 { c.perspective_inhabitants } else { n * (1.0 + c.growth_rate / 100.0).powf(years) })
                    })
                    .collect();
                if n > 0.0 && c.perspective_years > 0.0 {
                    art::growth(ui.painter(), rect, &values);
                }
                w::describe(&resp, egui::Role::Image, t.t("step2.growthChart"));
            });
        });
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.x = 8.0;

        w::card(ui, |ui| {
            ui.horizontal(|ui| {
                w::heading(ui, t.t("step2.sectionB"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if w::primary_button(ui, t.t("step2.addInstitution")).clicked() {
                        c.public_consumers.push(PublicConsumer { id: uuid::Uuid::new_v4().to_string(), ..Default::default() });
                    }
                });
            });
            if c.public_consumers.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| ui.add(egui::Label::new(RichText::new(t.t("step2.noInstitutions")).size(15.0).color(pl.muted)).wrap()));
                ui.add_space(24.0);
                return;
            }
            let kinds: Vec<(String, String)> = INSTITUTION_DEFAULTS.iter().map(|i| (i.kind.to_string(), t.tip(i.kind).to_string())).collect();
            let mut remove = None;
            // Tabelul lat se derulează orizontal în propriul card (nu iese din fereastră).
            let table = egui::ScrollArea::horizontal().id_salt("public_consumers_scroll").auto_shrink([false, true]);
            table.show(ui, |ui| {
                egui::Grid::new("public_consumers").spacing([14.0, 10.0]).min_col_width(60.0).show(ui, |ui| {
                    for h in [
                        t.t("step2.colInstitutionType").to_string(),
                        t.t("step2.colUnits").to_string(),
                        format!("{} (N_pi)", t.t("step2.colConsumers")),
                        t.t("step2.colConsumerType").to_string(),
                        format!("{} (q_pi)", t.t("step2.colQSpecific")),
                        t.t("step2.colHoursPerDay").to_string(),
                        t.t("step2.colKor").to_string(),
                        t.t("step2.colTotal").to_string(),
                        String::new(),
                    ] {
                        ui.label(w::sym_job(&h, egui::FontId::proportional(13.0), pl.muted));
                    }
                    ui.end_row();
                    for (i, pc) in c.public_consumers.iter_mut().enumerate() {
                        let id = egui::Id::unique(("pc", &pc.id));
                        ui.vertical(|ui| {
                            ui.set_width(190.0);
                            let mut kind = pc.kind.clone();
                            if w::combo_named(ui, id.with("type"), &mut kind, &kinds, 185.0, t.t("step2.colInstitutionType")) {
                                pc.kind = kind;
                                if let Some(d) = institution_default(&pc.kind) {
                                    pc.unit_type = t.tip(d.unit_type).into();
                                    pc.q_specific = d.q_specific;
                                    pc.hours_per_day = d.hours_per_day;
                                    pc.kor = d.kor;
                                }
                            }
                            if pc.kind == "Altele" {
                                ui.add(egui::TextEdit::singleline(&mut pc.custom_type).hint_text(t.t("step2.specifyType")).desired_width(185.0));
                            }
                        });
                        num_cell(ui, id.with("q"), &mut pc.quantity, 70.0);
                        num_cell(ui, id.with("n"), &mut pc.num_consumers, 80.0);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut pc.unit_type)
                                    .hint_text(t.t("step2.consumerTypePlaceholder"))
                                    .font(egui::FontId::proportional(15.0))
                                    .margin(egui::Margin::symmetric(9, 7))
                                    .desired_width(110.0),
                            );
                            ui.menu_button("▾", |ui| {
                                for u in UNIT_TYPE_PRESETS {
                                    if ui.button(t.tip(u)).clicked() {
                                        pc.unit_type = t.tip(u).into();
                                        ui.close();
                                    }
                                }
                            });
                        });
                        num_cell(ui, id.with("qs"), &mut pc.q_specific, 70.0);
                        num_cell(ui, id.with("h"), &mut pc.hours_per_day, 60.0);
                        ui.scope(|ui| {
                            num_cell(ui, id.with("kor"), &mut pc.kor, 60.0);
                        })
                        .response
                        .on_hover_text(t.t("step2.korTooltip"));
                        let total = pc.quantity * pc.num_consumers * pc.q_specific / 1000.0;
                        ui.label(RichText::new(format!("{} {}", w::fmt(total, 2), w::unit_text(ui.ctx(), "m³/zi"))).font(w::medium(15.0)));
                        if w::confirm_delete(ui, id.with(("del", i)), t.t("common.delete"), t.t("home.deleteConfirm")) {
                            remove = Some(i);
                        }
                        ui.end_row();
                    }
                });
            });
            if let Some(i) = remove {
                c.public_consumers.remove(i);
            }
        });
    }
}

fn num_cell(ui: &mut Ui, id: egui::Id, v: &mut f64, width: f32) {
    ui.scope(|ui| {
        ui.set_width(width);
        w::num_input(ui, id, v);
    });
}

// ─── Pasul 3 ────────────────────────────────────────────────────────────────

/// Lățimea coloanei cu coeficienți, la pașii 3 și 4.
const COEFF_W: f32 = 380.0;

fn step3(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults) {
    let n = if p.consumers.perspective_inhabitants > 0.0 { p.consumers.perspective_inhabitants } else { p.consumers.inhabitants };
    let qg = p.consumers.q_gosp_per_capita;
    let wn = &r.water_need;
    w::panes(
        ui,
        COEFF_W,
        &mut p.water_need_constants,
        |ui, k| {
            w::page_title(ui, t.t("step3.title"), |_| {});
            w::card(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                w::heading(ui, t.t("step3.variation"));
                w::num_field(ui, t.t("step3.kziGosp"), &mut k.kzi_gosp, None, Some(t.tip("Coeficient de variație zilnică (K_zi) pentru consumul gospodăresc. Sursă: NP 133.")));
                w::num_field(ui, t.t("step3.kziPublic"), &mut k.kzi_public, None, Some(t.tip("Coeficient de variație zilnică (K_zi) pentru consumul public. Sursă: NP 133.")));
                w::num_field(ui, t.t("step3.korGosp"), &mut k.kor_gosp, None, Some(t.tip("Coeficient de variație orară (K_o) pentru consumul gospodăresc. Sursă: NP 133.")));
                w::num_field(ui, t.t("step3.korPublicMed"), &mut k.kor_public_med, None, Some(t.tip("Coeficient de variație orară mediu (K_o) pentru consumul public. Sursă: NP 133.")));
            });
        },
        |ui, k| {
            ui.horizontal(|ui| {
                ui.set_min_height(34.0);
                for (color, key) in [(art::DOMESTIC, "step3.domestic"), (art::PUBLIC, "step3.public")] {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 3.0, color);
                    ui.label(RichText::new(t.t(key)).size(14.0).color(pal(ui).muted));
                    ui.add_space(8.0);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), w::formula_toggle);
            });
            ui.add_space(8.0);
            let blocks = [
                (
                    "step3.dailyMeanFlow",
                    (wn.q_n_zi_med_gosp, wn.q_n_zi_med_pub, wn.q_n_zi_med),
                    "m³/zi",
                    vec![
                        format!("Q_n_zi_med_gosp = (Ng × qg) / 1000 = ({n} × {qg}) / 1000 = {} m³/zi", w::fmt(wn.q_n_zi_med_gosp, 3)),
                        format!("Q_n_zi_med_pub = Σ(Nr_unitati × Npi × qpi) / 1000 = {} m³/zi", w::fmt(wn.q_n_zi_med_pub, 3)),
                        format!("Q_n_zi_med = {} + {} = {} m³/zi", w::fmt(wn.q_n_zi_med_gosp, 3), w::fmt(wn.q_n_zi_med_pub, 3), w::fmt(wn.q_n_zi_med, 3)),
                    ],
                ),
                (
                    "step3.dailyMaxFlow",
                    (wn.q_n_zi_max_gosp, wn.q_n_zi_max_pub, wn.q_n_zi_max),
                    "m³/zi",
                    vec![
                        format!("Q_n_zi_max_g = Q_n_zi_med_gosp × k_zi_g = {} × {} = {} m³/zi", w::fmt(wn.q_n_zi_med_gosp, 3), k.kzi_gosp, w::fmt(wn.q_n_zi_max_gosp, 3)),
                        format!("Q_n_zi_max_pub = Q_n_zi_med_pub × k_zi_p = {} × {} = {} m³/zi", w::fmt(wn.q_n_zi_med_pub, 3), k.kzi_public, w::fmt(wn.q_n_zi_max_pub, 3)),
                        format!("Q_n_zi_max = {} + {} = {} m³/zi", w::fmt(wn.q_n_zi_max_gosp, 3), w::fmt(wn.q_n_zi_max_pub, 3), w::fmt(wn.q_n_zi_max, 3)),
                    ],
                ),
                (
                    "step3.hourlyMaxFlow",
                    (wn.q_n_or_max_gosp, wn.q_n_or_max_pub, wn.q_n_or_max),
                    "m³/h",
                    vec![
                        format!("Q_n_or_max_gosp = Q_n_zi_max_g × k_or / 24 = {} × {} / 24 = {} m³/h", w::fmt(wn.q_n_zi_max_gosp, 3), k.kor_gosp, w::fmt(wn.q_n_or_max_gosp, 3)),
                        format!("Q_n_or_max_pub = Q_n_zi_max_pub × k_or_p_med / 24 = {} m³/h", w::fmt(wn.q_n_or_max_pub, 3)),
                        format!("Q_n_or_max = {} + {} = {} m³/h", w::fmt(wn.q_n_or_max_gosp, 3), w::fmt(wn.q_n_or_max_pub, 3), w::fmt(wn.q_n_or_max, 3)),
                    ],
                ),
            ];
            // Cele trei carduri împart înălțimea paginii.
            let room = ((w::rest_height(ui, 420.0) - 32.0) / 3.0 - 40.0 - 100.0).max(0.0);
            let pad = if w::formulas_open(ui) { 0.0 } else { (room / 2.0).min(50.0) };
            for (i, (title, (gosp, public, total), unit, lines)) in blocks.into_iter().enumerate() {
                if i > 0 {
                    ui.add_space(8.0);
                }
                w::card(ui, |ui| {
                    ui.add_space(pad);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t.t(title)).font(w::medium(17.0)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(w::value_job(ui, &w::fmt(total, 2), unit, 30.0, pal(ui).ink));
                        });
                    });
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), egui::Sense::hover());
                    art::split_bar(ui.painter(), rect, gosp, public);
                    w::formula(ui, &lines);
                    ui.add_space(pad);
                });
            }
        },
    );
}

// ─── Pasul 4 ────────────────────────────────────────────────────────────────

fn step4(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults) {
    let (wd, wn) = (&r.water_demand, &r.water_need);
    if wd.ks_warning {
        w::alert(ui, t.t("step4.ksWarning").trim_start_matches("⚠ "), false);
        ui.add_space(8.0);
    }
    w::panes(
        ui,
        COEFF_W,
        &mut p.water_demand_coefficients,
        |ui, k| {
            w::page_title(ui, t.t("step4.title"), |_| {});
            w::card(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                w::heading(ui, t.t("step4.coefficients"));
                w::num_field(ui, t.t("step4.kp"), &mut k.kp, None, Some(t.tip("Coeficient de pierderi tehnice în rețeaua de distribuție (K_p). Sursă: NP 133.")));
                w::num_field(ui, t.t("step4.kss"), &mut k.kss, None, Some(t.tip("Coeficient de siguranță privind acoperirea necesarului la sursă (K_ss). Sursă: NP 133.")));
                w::num_field(ui, t.t("step4.ksr"), &mut k.ksr, None, Some(t.tip("Coeficient de siguranță privind rezerva/funcționarea rezervorului (K_sr). Sursă: NP 133.")));
                w::computed_field(ui, t.t("step4.ks"), &w::fmt(wd.ks, 2), None, Some(t.tip("Coeficient de siguranță global, calculat: Ks = (Kss + Ksr) − 1. Sursă: NP 133.")), wd.ks_warning);
            });
        },
        |ui, k| {
            w::page_title(ui, "", w::formula_toggle);
            w::metrics(
                ui,
                &[
                    (t.t("step4.meanDaily"), w::fmt(wd.q_s_zi_med, 2), "m³/zi", false),
                    (t.t("step4.maxDaily"), w::fmt(wd.q_s_zi_max, 2), "m³/zi", false),
                    (t.t("step4.maxHourly"), w::fmt(wd.q_s_or_max, 2), "m³/h", false),
                    (t.t("step4.maxHourly"), w::fmt(wd.q_s_or_max_ls, 2), "l/s", false),
                ],
            );
            ui.add_space(6.0);
            w::card(ui, |ui| {
                w::heading(ui, &format!("{}, {}", t.t("step4.chart"), w::unit_text(ui.ctx(), "m³/zi")));
                let mut lines = vec![
                    format!("Q_s = k_p × k_s × Q_n    |    k_p = {}   k_s = (k_ss + k_sr) − 1 = ({} + {}) − 1 = {}", k.kp, k.kss, k.ksr, w::fmt(wd.ks, 4)),
                    format!("Q_s_or_max = {} × 1000 / 3600 = {} l/s", w::fmt(wd.q_s_or_max, 3), w::fmt(wd.q_s_or_max_ls, 3)),
                ];
                for (name, qn, v) in [("Q_s_zi_med", wn.q_n_zi_med, wd.q_s_zi_med), ("Q_s_zi_max", wn.q_n_zi_max, wd.q_s_zi_max), ("Q_s_or_max", wn.q_n_or_max, wd.q_s_or_max)] {
                    lines.push(format!("{name} = {} × {} × {} = {}", k.kp, w::fmt(wd.ks_safe, 4), w::fmt(qn, 3), w::fmt(v, 3)));
                }
                w::formula(ui, &lines);
                let h = (w::rest_height(ui, 280.0) - 28.0).clamp(240.0, 560.0);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), egui::Sense::hover());
                let need = wn.q_n_zi_max;
                art::build_up(ui.painter(), rect, need, need * (k.kp - 1.0), need * k.kp * (wd.ks_safe - 1.0), [t.t("step4.need"), t.t("step4.losses"), t.t("step4.safety"), t.t("step4.demand")]);
                w::describe(&resp, egui::Role::Image, t.t("step4.chart"));
            });
        },
    );
}

// ─── Pasul 5 ────────────────────────────────────────────────────────────────

fn step5(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults) {
    let hr = &r.hydrants;
    let left_w = (ui.available_width() * 0.6).clamp(520.0, 860.0);
    w::panes(
        ui,
        left_w,
        &mut p.hydrants,
        |ui, h| {
            w::page_title(ui, t.t("step5.title"), |_| {});
            w::card(ui, |ui| {
                ui.push_id("ext", |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(16.0, 10.0);
                    w::heading(ui, t.t("step5.exterior"));
                    w::cols(ui, 3, 150.0, |c| {
                        w::num_field(
                            &mut c[0],
                            t.t("step5.numHydrants"),
                            &mut h.num_hydrants,
                            None,
                            Some(t.tip("Numărul de hidranți exteriori (informativ, pentru documentație). Sursă: P 118/2-2013.")),
                        );
                        w::num_field(
                            &mut c[1],
                            t.t("step5.simultaneousFires"),
                            &mut h.simultaneous_fires,
                            None,
                            Some(t.tip("Numărul de incendii simultane considerate la dimensionare. Sursă: P 118/2-2013, art. 6.23.")),
                        );
                        w::num_field(
                            &mut c[2],
                            t.t("step5.debitHydrant"),
                            &mut h.debit_hydrant,
                            Some("l/s"),
                            Some(t.tip("Debitul unui hidrant exterior pentru stingerea incendiului. Sursă: P 118/2-2013, art. 6.28.")),
                        );
                    });
                    w::cols(ui, 3, 150.0, |c| {
                        w::num_field(
                            &mut c[0],
                            t.t("step5.operatingTime"),
                            &mut h.operating_time,
                            Some("ore"),
                            Some(t.tip("Durata teoretică de funcționare a hidranților la incendiu. Sursă: P 118/2-2013, art. 6.19.")),
                        );
                        w::num_field(
                            &mut c[1],
                            t.t("step5.minPressure"),
                            &mut h.min_pressure,
                            Some("bar"),
                            Some(t.tip("Presiunea minimă necesară la hidranții exteriori, folosită la verificarea presiunilor din rețea. Sursă: P 118/2-2013, art. 6.30.")),
                        );
                        w::num_field(&mut c[2], t.t("step5.coeffA"), &mut h.coeff_a, None, Some(t.tip("Coeficient funcție de regimul de presiune al rețelei de distribuție. Sursă: NP 133.")));
                    });
                })
            });
            ui.add_space(8.0);
            w::card(ui, |ui| {
                ui.push_id("int", |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(16.0, 10.0);
                    w::heading(ui, t.t("step5.interior"));
                    w::cols(ui, 3, 150.0, |c| {
                        w::num_field(
                            &mut c[0],
                            t.t("step5.numHydrantsInt"),
                            &mut h.num_hydrants_int,
                            None,
                            Some(t.tip("Numărul de hidranți interiori (informativ, pentru documentație). Sursă: P 118/2-2013.")),
                        );
                        w::num_field(&mut c[1], t.t("step5.simultaneousFiresInt"), &mut h.simultaneous_fires_int, None, None);
                        w::num_field(&mut c[2], t.t("step5.debitHydrantInt"), &mut h.debit_hydrant_int, Some("l/s"), None);
                    });
                    w::cols(ui, 3, 150.0, |c| {
                        w::num_field(&mut c[0], t.t("step5.operatingTimeInt"), &mut h.operating_time_int, Some("ore"), None);
                        w::num_field(
                            &mut c[1],
                            t.t("step5.minPressureInt"),
                            &mut h.min_pressure_int,
                            Some("bar"),
                            Some(t.tip("Presiunea minimă la hidranții interiori (informativ, pentru documentație). Sursă: P 118/2-2013.")),
                        );
                    });
                })
            });
            ui.add_space(8.0);
            w::card(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(16.0, 10.0);
                w::cols(ui, 3, 150.0, |c| {
                    w::num_field(&mut c[0], t.t("step5.timpRefacere"), &mut h.timp_refacere, Some("ore"), Some(t.tip("Timpul de refacere a rezervei intangibile de incendiu. Sursă: NP 133.")));
                    w::computed_field(&mut c[1], t.t("step5.vRI"), &w::fmt(hr.v_ri, 2), Some("m³"), None, false);
                    w::computed_field(&mut c[2], t.t("step5.qRI"), &w::fmt(hr.q_ri, 2), Some("m³/zi"), None, false);
                });
            });
        },
        |ui, h| {
            w::page_title(ui, "", w::formula_toggle);
            w::formula(
                ui,
                &[
                    "V_RI = a × Q_s_or_max × T_ie + 3.6 × n_inc_ext × Q_ie × T_ie + 3.6 × T_ii × n_inc_int × Q_ii".into(),
                    format!(
                        "     = {} × {} × {} + 3.6 × {} × {} × {} + 3.6 × {} × {} × {}",
                        h.coeff_a,
                        w::fmt(r.water_demand.q_s_or_max, 3),
                        h.operating_time,
                        h.simultaneous_fires,
                        h.debit_hydrant,
                        h.operating_time,
                        h.operating_time_int,
                        h.simultaneous_fires_int,
                        h.debit_hydrant_int
                    ),
                    format!("     = {} m³", w::fmt(hr.v_ri, 3)),
                    format!("Q_RI = V_RI / T_Ri × 24 = {} / {} × 24 = {} m³/zi", w::fmt(hr.v_ri, 3), hr.t_ri, w::fmt(hr.q_ri, 3)),
                ],
            );
            let height = w::rest_height(ui, 380.0).min(760.0);
            let known = hr.v_ri.is_finite();
            let volume = if known { format!("{} m³", w::fmt(hr.v_ri, 1)) } else { "-".into() };
            let refill = if known { t.tf("step5.refill", &[("v", &w::fmt(hr.q_ri, 1))]) } else { String::new() };
            w::picture(ui, height, t.t("step5.vRI"), |p, r| art::hydrant(p, r, t.t("step5.vRI"), &volume, &refill));
        },
    );
}

// ─── Pasul 6 ────────────────────────────────────────────────────────────────

fn step6(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults) {
    w::page_title(ui, t.t("step6.title"), w::formula_toggle);
    let k = &p.water_demand_coefficients;
    let h = &p.hydrants;
    let (wd, hy, df) = (&r.water_demand, &r.hydrants, &r.design_flows);
    w::formula(
        ui,
        &[
            format!("Q_IC = Q_s_zi_max + kp × ks × Q_RI = {} + {} × {} × {} = {} m³/zi", w::fmt(wd.q_s_zi_max, 3), k.kp, w::fmt(wd.ks_safe, 4), w::fmt(hy.q_ri, 3), w::fmt(df.q_ic, 3)),
            format!("Q'_IC = Q_IC × k_sr / k_s = {} × {} / {} = {} m³/zi", w::fmt(df.q_ic, 3), k.ksr, w::fmt(wd.ks_safe, 4), w::fmt(df.q_ic_prime, 3)),
            format!("Q_IIC = Q_s_or_max + 3.6 × n_inc_int × Q_ii = {} + 3.6 × {} × {} = {} m³/h", w::fmt(wd.q_s_or_max, 3), h.simultaneous_fires_int, h.debit_hydrant_int, w::fmt(df.q_iic, 3)),
            format!(
                "Q_IIV = Q_s_or_max + 3.6 × n_inc_ext × Q_ie = {} + 3.6 × {} × {} = {} m³/h = {} l/s",
                w::fmt(wd.q_s_or_max, 3),
                h.simultaneous_fires,
                h.debit_hydrant,
                w::fmt(df.q_iiv, 3),
                w::fmt(df.q_iiv_ls, 3)
            ),
            format!("Q_dim = max(Q_IIC, Q_IIV) = max({}, {}) = {} m³/h", w::fmt(df.q_iic, 3), w::fmt(df.q_iiv, 3), w::fmt(df.q_dim_network, 3)),
            t.t("step6.qDimExplanation").to_string(),
        ],
    );
    let stop = |key: &str, value: f64, unit: &'static str| art::Stop { name: t.t(key), value, unit, ls: if unit == "m³/h" { value / 3.6 } else { value / 86.4 } };
    let stops = [stop("step6.captare", df.q_ic, "m³/zi"), stop("step6.stTratare", df.q_ic_prime, "m³/zi"), stop("step6.rezervor", df.q_iic, "m³/h"), stop("step6.retea", df.q_iiv, "m³/h")];
    // Pe lățimi mici desenul ar fi prea mărunt pentru cifre: ele stau deasupra lui.
    if ui.available_width() < 860.0 {
        let items: Vec<w::Metric> = stops.iter().map(|s| (s.name, w::fmt(s.value, 2), s.unit, false)).collect();
        w::metrics(ui, &items);
    }
    let height = w::rest_height(ui, 320.0).min(ui.available_width() * 0.62);
    w::picture(ui, height, t.t("step6.title"), |p, r| art::water_path(p, r, &stops));
}

// ─── Pasul 7 ────────────────────────────────────────────────────────────────

fn step7(ui: &mut Ui, t: &I18n, p: &mut ProjectData, r: &ProjectResults) {
    let total_len = p.total_network_length();
    let rr = &r.reservoir;
    let left_w = (ui.available_width() * 0.5).clamp(460.0, 760.0);
    let tab_id = egui::Id::NULL.with("reservoir_tab");
    w::panes(
        ui,
        left_w,
        &mut p.reservoir,
        |ui, rz| {
            w::page_title(ui, t.t("step7.title"), w::formula_toggle);
            let cr_diff = rr.cota_radier - rz.cota_teren;
            let mut tab = ui.data(|d| d.get_temp::<usize>(tab_id)).unwrap_or(0);
            let ready = rz.hb > 0.0;
            let bad = ready && !RESERVOIR_HEAD_RANGE.contains(&cr_diff);
            w::card(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(16.0, 10.0);
                if let Some(i) = w::tabs(ui, &[t.t("step7.tabLevels"), t.t("step7.tabBuild"), t.t("step7.tabVolume")], tab, bad.then_some(0)) {
                    tab = i;
                    ui.data_mut(|d| d.insert_temp(tab_id, i));
                }
                ui.add_space(4.0);
                match tab {
                    0 => levels(ui, t, rz, rr, total_len, bad),
                    1 => construction(ui, t, rz),
                    _ => volumes(ui, t, rz, r),
                }
            });
            ui.add_space(8.0);
            let pl = pal(ui);
            if bad {
                let hint = if cr_diff > *RESERVOIR_HEAD_RANGE.end() { "step7.crHigh" } else { "step7.crLow" };
                w::alert(ui, &format!("{}. {}", t.tf("step7.crWarning", &[("diff", &w::fmt(cr_diff, 2))]).trim_start_matches("⚠ "), t.t(hint)), false);
            } else if ready {
                w::card(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(t.tf("step7.crOk", &[("diff", &w::fmt(cr_diff, 2))])).font(w::medium(15.5)).color(pl.ok)).wrap());
                });
            }
        },
        |ui, rz| {
            let d = art::Reservoir { volume: rr.v_total, fire: rr.v_fire_reserve, floor: rr.cota_radier, ground: rz.cota_teren, pressure: rz.hb };
            let height = w::rest_height(ui, 380.0).min(820.0);
            w::picture(ui, height, t.t("step7.title"), |p, r| art::reservoir(p, r, &d, [t.t("step7.use"), t.t("step7.fire"), t.t("step7.floor"), t.t("step7.ground")]));
        },
    );
}

type ReservoirData = hidro_core::model::ReservoirData;
type ReservoirResults = hidro_core::calculations::reservoir::ReservoirResults;

fn levels(ui: &mut Ui, t: &I18n, rz: &mut ReservoirData, rr: &ReservoirResults, total_len: f64, bad: bool) {
    let pl = pal(ui);
    w::cols(ui, 2, 190.0, |c| {
        w::num_field_signed(
            &mut c[0],
            t.t("step7.cotaTopo"),
            &mut rz.cota_teren,
            Some("mdMN"),
            Some(t.tip("Cota topografică minimă din localitate (mdMN), reper pentru calculul presiunilor. Date de teren.")),
        );
        w::num_field(
            &mut c[1],
            t.t("step7.hb"),
            &mut rz.hb,
            Some("mH₂O"),
            Some(t.tip("Presiunea de serviciu necesară la branșament, funcție de regimul maxim al clădirilor de locuit. Sursă: NP 133.")),
        );
    });
    w::cols(ui, 2, 190.0, |c| {
        w::num_field(&mut c[0], t.t("step7.iMed"), &mut rz.i_med, None, Some(t.tip("Panta hidraulică medie a rețelei de distribuție. Sursă: NP 133.")));
        w::num_field(&mut c[1], t.t("step7.lTotala"), &mut rz.l, Some("m"), Some(t.tip("Lungimea totală a rețelei de distribuție (poate fi importată din schemă). Date de proiect.")));
        if total_len > 0.0 && (rz.l - total_len).abs() > 0.05 {
            c[1].horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
                ui.spacing_mut().interact_size.y = 20.0;
                ui.label(RichText::new(format!("{} {} m", t.t("step7.fromSections"), w::fmt(total_len, 1))).size(13.0).color(pl.muted));
                if w::link(ui, t.t("step7.importBtn")).clicked() {
                    rz.l = (total_len * 10.0).round() / 10.0;
                }
            });
        }
    });
    w::cols(ui, 2, 190.0, |c| {
        w::computed_field(
            &mut c[0],
            t.t("step7.hr"),
            &w::fmt(rr.hr, 2),
            Some("mH₂O"),
            Some(t.tip("Pierderea de sarcină pe circuitul rezervor–branșament, calculată: i_med × L_totală. Sursă: NP 133.")),
            false,
        );
        w::computed_field(&mut c[1], t.t("step7.cotaRadier"), &w::fmt(rr.cota_radier, 2), Some("mdMN"), None, bad);
    });
    w::formula(
        ui,
        &[
            format!("h_r = I_med × l = {} × {} = {} m", rz.i_med, rz.l, w::fmt(rr.hr, 4)),
            format!("C_R = C_T + H_B + h_r = {} + {} + {} = {} m", rz.cota_teren, rz.hb, w::fmt(rr.hr, 4), w::fmt(rr.cota_radier, 2)),
        ],
    );
}

fn construction(ui: &mut Ui, t: &I18n, rz: &mut ReservoirData) {
    let amplasare = opts(t, "step7.amplasareOptions", &[("suprateran", "suprateran"), ("semiîngropat", "semiingropat"), ("îngropat", "ingropat"), ("castel de apă", "castelDeApa")]);
    let material = opts(t, "step7.materialOptions", &[("oțel", "otel"), ("beton armat", "betonArmat"), ("polietilenă", "polietilena")]);
    let forma = opts(t, "step7.formaOptions", &[("cilindric", "cilindric"), ("paralelipipedic", "paralelipipedic")]);
    let pozitie = opts(t, "step7.pozitieOptions", &[("de capăt", "deCapat"), ("de trecere", "deTrecere"), ("contra-rezervor", "contraRezervot")]);
    w::cols(ui, 3, 140.0, |c| {
        w::combo(&mut c[0], t.t("step7.amplasare"), &mut rz.amplasare, &amplasare);
        w::combo(&mut c[1], t.t("step7.material"), &mut rz.material, &material);
        w::combo(&mut c[2], t.t("step7.forma"), &mut rz.forma, &forma);
    });
    w::cols(ui, 3, 140.0, |c| {
        w::combo(&mut c[0], t.t("step7.pozitie"), &mut rz.pozitie, &pozitie);
        if w::num_field(&mut c[1], t.t("step7.numCuves"), &mut rz.num_cuves, None, None) && rz.num_cuves < 1.0 {
            rz.num_cuves = 1.0;
        }
    });
    let cil = rz.forma == "cilindric";
    if !cil && rz.forma != "paralelipipedic" {
        return;
    }
    ui.add_space(4.0);
    w::heading(ui, t.t("step7.dimensions"));
    let mut fields: Vec<(&str, &mut f64, &str)> = vec![("step7.dimInaltimeTotala", &mut rz.dim_inaltime_totala, "mm"), ("step7.dimInaltimeRezervot", &mut rz.dim_inaltime_rezervot, "mm")];
    if cil {
        fields.push(("step7.dimDiametruRezervot", &mut rz.dim_diametru_rezervot, "mm"));
    } else {
        fields.push(("step7.dimLatimeRezervot", &mut rz.dim_latime_rezervot, "mm"));
        fields.push(("step7.dimLungimeRezervot", &mut rz.dim_lungime_rezervot, "mm"));
    }
    fields.push(("step7.dimCapacitateUtila", &mut rz.dim_capacitate_utila, "m³"));
    fields.push(("step7.dimCapacitateTotala", &mut rz.dim_capacitate_totala, "m³"));
    if cil {
        fields.push(("step7.dimPlatformaBetonata", &mut rz.dim_platforma_betonata, "mm"));
    } else {
        fields.push(("step7.dimPlatformaBetonataL", &mut rz.dim_platforma_betonata_lungime, "mm"));
        fields.push(("step7.dimPlatformaBetonatal", &mut rz.dim_platforma_betonata_latime, "mm"));
    }
    for chunk in fields.chunks_mut(3) {
        w::cols(ui, 3, 140.0, |c| {
            for (ui, (key, v, unit)) in c.iter_mut().zip(chunk) {
                w::num_field_optional(ui, t.t(key), v, Some(unit));
            }
        });
    }
}

fn volumes(ui: &mut Ui, t: &I18n, rz: &mut ReservoirData, r: &ProjectResults) {
    let rr = &r.reservoir;
    let m3 = Some("m³");
    w::cols(ui, 2, 190.0, |c| {
        w::num_field(
            &mut c[0],
            t.t("step7.cCoef"),
            &mut rz.c,
            None,
            Some(t.tip("Valoare subunitară (< 1). Implicit 0,15 conform NP 133. Reprezintă fracțiunea din debitul zilnic maxim necesară pentru compensarea variațiilor orare.")),
        );
        w::computed_field(&mut c[1], t.t("step7.vCompField"), &w::fmt(rr.v_compensation, 2), m3, Some(t.tip("Volumul de compensare orară, calculat: V_comp = c × Q_s_zi_max. Sursă: NP 133.")), false);
    });
    w::cols(ui, 2, 190.0, |c| {
        w::num_field(&mut c[0], t.t("step7.coefDebitMin"), &mut rz.coef_debit_min, None, None);
        w::num_field(&mut c[1], t.t("step7.qa"), &mut rz.qa, Some("m³/h"), None);
    });
    w::cols(ui, 2, 190.0, |c| {
        w::num_field(&mut c[0], t.t("step7.tAv"), &mut rz.t_av, Some("h"), None);
        w::num_field(&mut c[1], t.t("step7.ti"), &mut rz.ti, Some("h"), None);
    });
    w::cols(ui, 2, 190.0, |c| {
        w::computed_field(&mut c[0], t.t("step7.qMinField"), &w::fmt(rr.q_min, 2), Some("m³/h"), Some(t.tip("Debitul minim orar, calculat: Q_min = coef × Q_s_zi_max / 24. Sursă: NP 133.")), false);
        // Un volum negativ înseamnă că sursa acoperă integral avaria: se consideră zero.
        w::computed_field(
            &mut c[1],
            t.t("step7.vAvField"),
            &w::fmt(rr.v_emergency.max(0.0), 2),
            m3,
            Some(t.tip("Volumul de avarie, calculat: V_av = Q_min × (T_av − T_i) − Q_a × T_av. Sursă: NP 133.")),
            false,
        );
    });
    w::cols(ui, 2, 190.0, |c| {
        w::computed_field(&mut c[0], t.t("step7.vIncCard"), &w::fmt(rr.v_fire_reserve, 2), m3, None, false);
        w::computed_field(&mut c[1], t.t("step7.vTotalCard"), &w::fmt(rr.v_total, 2), m3, None, false);
    });
    let mut lines = vec![
        format!("V_comp = c × Q_s_zi_max = {} × {} = {} m³", rz.c, w::fmt(r.water_demand.q_s_zi_max, 3), w::fmt(rr.v_compensation, 3)),
        format!("V_av = Q_min × (T_av – T_i) – Q_a × T_av = {} × ({} – {}) – {} × {} = {} m³", w::fmt(rr.q_min, 3), rz.t_av, rz.ti, rz.qa, rz.t_av, w::fmt(rr.v_emergency, 3)),
    ];
    if rr.v_emergency < 0.0 {
        lines.push(t.t("step7.vAvarieNote").to_string());
    }
    lines.push(format!("V_rez = {} + {} + {} = {} m³", w::fmt(rr.v_compensation, 3), w::fmt(rr.v_fire_reserve, 3), w::fmt(rr.v_emergency.max(0.0), 3), w::fmt(rr.v_total, 3)));
    w::formula(ui, &lines);
}
