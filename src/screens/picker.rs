//! Choix du projet : « Mes projets », « Tous les projets » (Master), bouton « Nouveau projet ».

use eframe::egui::{self, RichText, Sense, Stroke, vec2};

use crate::projects::{Projects, Summary, role_label};
use crate::theme;
use crate::widgets;

pub enum Action {
    Open(String),
    New,
}

pub fn show(ui: &mut egui::Ui, projects: &Projects, master: bool) -> Option<Action> {
    let mut action = None;
    widgets::chrome::page_header_with(ui, "ProdTools", "Projets", |ui| {
        if projects.list().is_some_and(|l| l.can_create) {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("+  Nouveau projet").clicked() {
                    action = Some(Action::New);
                }
            });
        }
    });

    let Some(list) = projects.list() else {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("Chargement des projets…").color(theme::TEXT_MUTED()));
        });
        return action;
    };

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let mine: Vec<&Summary> = list.projects.iter().filter(|p| p.mine).collect();
        section(ui, "Mes projets");
        if mine.is_empty() {
            ui.label(RichText::new("Tu ne fais partie d'aucun projet pour l'instant. Un admin doit t'y ajouter.").color(theme::TEXT_MUTED()));
        }
        cards(ui, &mine, &mut action);

        if master {
            let others: Vec<&Summary> = list.projects.iter().filter(|p| !p.mine).collect();
            ui.add_space(16.0);
            section(ui, "Tous les projets");
            if others.is_empty() {
                ui.label(RichText::new("Aucun autre projet.").color(theme::TEXT_MUTED()));
            }
            cards(ui, &others, &mut action);
        }
    });
    action
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.label(widgets::chrome::section_title(title));
    ui.add_space(4.0);
}

/// Cartes de projets, en grille qui passe à la ligne.
fn cards(ui: &mut egui::Ui, list: &[&Summary], action: &mut Option<Action>) {
    const W: f32 = 240.0;
    const H: f32 = 84.0;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
        for p in list {
            let (rect, resp) = ui.allocate_exact_size(vec2(W, H), Sense::click());
            let fill = if resp.hovered() { theme::SURFACE_HI() } else { theme::SURFACE() };
            let stroke = if resp.hovered() { theme::TEXT_MUTED() } else { theme::BORDER() };
            let painter = ui.painter();
            painter.rect(rect, 12.0, fill, Stroke::new(1.0, stroke), egui::StrokeKind::Inside);
            painter.text(rect.left_top() + vec2(16.0, 18.0), egui::Align2::LEFT_TOP, &p.nom, theme::title_font(17.0), theme::TEXT());
            let role = p.role.as_deref().map(role_label).unwrap_or("Master");
            painter.text(rect.left_bottom() + vec2(16.0, -16.0), egui::Align2::LEFT_BOTTOM, role, egui::FontId::proportional(12.0), theme::TEXT_MUTED());
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *action = Some(Action::Open(p.id.clone()));
            }
        }
    });
}
