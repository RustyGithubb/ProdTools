//! Boucle principale. Étape 1 : fenêtre vide aux couleurs de la DA.

use crate::theme;
use eframe::egui;

#[derive(Default)]
pub struct ProdToolsApp;

impl eframe::App for ProdToolsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::no_frame().frame(egui::Frame::new().fill(theme::BG())).show(ui, |ui| {
            ui.centered_and_justified(|ui| {
                ui.label(egui::RichText::new("ProdTools").font(theme::title_font(28.0)).color(theme::TEXT_MUTED()));
            });
        });
    }
}
