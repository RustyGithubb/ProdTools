//! ProdTools (nom provisoire) — v0.1
//! Suivi humain de la production des projets de jeux : congés, absences, follow ups, documents.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod app;
mod avatar;
mod backend;
mod calendar;
mod documents;
mod google_auth;
mod hyperplanning;
mod liquid;
mod net;
mod overlay;
mod panels;
mod planning;
mod prefs;
mod projects;
mod reader;
mod requests;
mod screens;
mod session;
mod sidebar;
mod theme;
mod titlebar;
mod widgets;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("ProdTools")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([880.0, 560.0])
            // Pas de cadre Windows : l'app dessine sa barre de titre (déplacement, boutons, bords).
            .with_decorations(false),
        ..Default::default()
    };
    eframe::run_native(
        "ProdTools",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::ProdToolsApp::new(&cc.egui_ctx)))
        }),
    )
}
