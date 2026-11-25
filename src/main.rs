//! ProdTools (nom provisoire) — v0.1
//! Suivi humain de la production des projets de jeux : congés, absences, follow ups, documents.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod theme;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_title("ProdTools").with_inner_size([1280.0, 800.0]).with_min_inner_size([880.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "ProdTools",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::ProdToolsApp::default()))
        }),
    )
}
