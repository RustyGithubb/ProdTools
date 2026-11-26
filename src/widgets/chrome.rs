//! Composants communs de la DA de WorkTable : en-tête de page, cartes, sélecteur segmenté, états vides.

use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};

use crate::liquid::Liquid;
use crate::sidebar::lerp_color;
use crate::theme;

/// Hauteur de la ligne de titre (alignement identique d'un écran à l'autre).
const HEADER_TITLE_H: f32 = 40.0;

/// En-tête de page : sur-titre discret en capitales + grand titre (police « Titres »), suivis
/// d'éléments optionnels sur la même ligne.
pub fn page_header_with(ui: &mut egui::Ui, overline: &str, title: &str, extra: impl FnOnce(&mut egui::Ui)) {
    ui.label(RichText::new(overline.to_uppercase()).small().color(theme::TEXT_MUTED()).strong());
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.set_min_height(HEADER_TITLE_H);
        ui.label(RichText::new(title).font(theme::title_font(32.0)).color(theme::TEXT()));
        ui.add_space(4.0);
        extra(ui);
    });
    ui.add_space(18.0);
}

pub fn page_header(ui: &mut egui::Ui, overline: &str, title: &str) {
    page_header_with(ui, overline, title, |_| {});
}

/// Information à côté du titre (gris, ou terracotta si `accent`).
pub fn header_badge(ui: &mut egui::Ui, text: &str, accent: bool) {
    ui.label(RichText::new(text).size(14.0).color(if accent { theme::TODAY() } else { theme::TEXT_MUTED() }));
}

/// Titre de section (cartes, colonnes) : police « Titres ».
pub fn section_title(text: &str) -> RichText {
    RichText::new(text).font(theme::title_font(15.0)).color(theme::TEXT())
}

/// Carte de contenu avec bordure fine, sur toute la largeur.
pub fn card<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(theme::SURFACE())
        .stroke(Stroke::new(1.0, theme::BORDER()))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui)
        })
        .inner
}

/// État vide : message centré, en gris.
pub fn empty_state(ui: &mut egui::Ui, title: &str, hint: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(12.0);
        ui.label(RichText::new(title).color(theme::TEXT_MUTED()));
        if !hint.is_empty() {
            ui.label(RichText::new(hint).small().color(theme::TEXT_FAINT()));
        }
    });
}

/// Sélecteur segmenté (onglets, filtres) : gélule de fond `BG` + liseré, option choisie en `TEXT`.
/// Renvoie `true` si la valeur a changé.
pub fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, salt: &str, options: &[(T, &str)], value: &mut T) -> bool {
    let mut changed = false;
    egui::Frame::new().fill(theme::BG()).stroke(Stroke::new(1.0, theme::BORDER())).corner_radius(CornerRadius::same(255)).inner_margin(Margin::same(3)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            // La pastille de sélection s'écoule d'une option à l'autre (comme WorkTable).
            let mut hl = Liquid::begin(ui, ("segmented", salt));
            for (i, (opt, label)) in options.iter().enumerate() {
                let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(13.0), egui::Color32::PLACEHOLDER);
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + 24.0, 26.0), egui::Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if *opt == *value {
                    hl.target(rect, i);
                }
                let base = if resp.hovered() { theme::TEXT() } else { theme::TEXT_MUTED() };
                let color = lerp_color(base, theme::BG(), hl.coverage(rect));
                ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
                if resp.clicked() && *opt != *value {
                    *value = *opt;
                    changed = true;
                }
            }
            hl.end(ui, theme::TEXT(), 13.0);
        });
    });
    changed
}
