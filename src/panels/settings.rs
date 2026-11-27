//! Panneau « Réglages » (pilule ⚙️) : réglages de l'app, propres à ce PC et modifiables par tout
//! le monde (apparence). Visible dès qu'on est connecté, même sans projet ouvert. La gestion des
//! projets et les réglages réservés aux Masters sont dans l'Administration.

use eframe::egui::{self, RichText};

use crate::overlay::{self, Backdrop};
use crate::prefs::Prefs;
use crate::theme;

#[derive(Default)]
pub struct AppSettings {
    pub open: bool,
    bg: Backdrop,
}

impl AppSettings {
    pub fn toggle(&mut self, ctx: &egui::Context) {
        if self.open {
            self.close();
        } else {
            self.open = true;
            self.bg.start(ctx);
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.bg.clear();
    }

    pub fn show(&mut self, ctx: &egui::Context, prefs: &mut Prefs) {
        if !self.open {
            return;
        }
        let close = overlay::wide_panel(
            ctx,
            &mut self.bg,
            "app_settings",
            |ui| {
                // Comme les Réglages de WorkTable : sur-titre discret, titre en dessous.
                ui.label(RichText::new("ProdTools").small().color(theme::TEXT_FAINT()));
                ui.label(RichText::new("Réglages").font(theme::title_font(18.0)).color(theme::TEXT()));
            },
            |ui| super::appearance::show(ui, prefs),
        );
        if close {
            self.close();
        }
    }
}
