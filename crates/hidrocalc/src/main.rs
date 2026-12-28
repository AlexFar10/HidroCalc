// Fără fereastră de consolă pe Windows în release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod art;
mod canvas;
mod charts;
mod check_ui;
mod db;
mod estimate;
mod export3d;
mod i18n;
mod map_ui;
mod mesh3d;
mod network_ui;
mod offscreen;
mod results_ui;
mod sizing_ui;
mod steps;
mod terrain_sync;
mod theme;
mod tiles;
mod tint;
mod view3d;
mod widgets;

/// Iconița ferestrei (aceeași ca a aplicației Tauri).
fn window_icon() -> eframe::egui::IconData {
    let img = image::load_from_memory_with_format(include_bytes!("../../../assets/icons/icon.png"), image::ImageFormat::Png).map(|i| i.to_rgba8()).unwrap_or_else(|_| image::RgbaImage::new(1, 1));
    eframe::egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() }
}

/// Jurnal minimal pe stderr (avertismente și erori; totul în build-urile de dezvoltare).
struct StderrLog;

impl log::Log for StderrLog {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.target().starts_with("hidro") && m.level() <= log::max_level()
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            eprintln!("[{}] {}", r.level(), r.args());
        }
    }
    fn flush(&self) {}
}

fn main() -> eframe::Result {
    if log::set_logger(&StderrLog).is_ok() {
        log::set_max_level(if cfg!(debug_assertions) { log::LevelFilter::Debug } else { log::LevelFilter::Warn });
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_title("HidroCalc").with_inner_size([1360.0, 880.0]).with_min_inner_size([960.0, 640.0]).with_icon(window_icon()),
        ..Default::default()
    };
    eframe::run_native("HidroCalc", options, Box::new(|cc| Ok(Box::new(app::HidroApp::new(cc)))))
}
