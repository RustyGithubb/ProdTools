//! Panneau « Compte » (pilule Compte en haut à gauche), comme dans WorkTable : image, nom, e-mail,
//! rôle global ; projet ouvert (« Changer de projet ») ; « Se déconnecter » (avec confirmation).

use eframe::egui::{self, RichText, Sense, vec2};

use crate::avatar::Avatar;
use crate::backend::Whoami;
use crate::overlay::{self, Backdrop};
use crate::theme;

pub enum Action {
    ChangeProject,
    Logout,
}

#[derive(Default)]
pub struct AccountPanel {
    open: bool,
    bg: Backdrop,
    confirm_logout: bool,
}

impl AccountPanel {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn toggle(&mut self, ctx: &egui::Context) {
        if self.open {
            self.close();
        } else {
            self.open = true;
            self.confirm_logout = false;
            self.bg.start(ctx);
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.bg.clear();
    }

    /// `project` : nom du projet ouvert, s'il y en a un.
    pub fn show(&mut self, ctx: &egui::Context, me: &Whoami, avatar: &Avatar, project: Option<&str>) -> Option<Action> {
        if !self.open {
            return None;
        }
        let mut action = None;
        let name = if me.name.is_empty() { me.email.clone() } else { me.name.clone() };
        let close = overlay::panel(
            ctx,
            &mut self.bg,
            "account_panel",
            |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
                    avatar.paint(ui.painter(), r.center(), 28.0, &name);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.add_space(6.0);
                        ui.label(RichText::new("Compte").small().color(theme::TEXT_FAINT()));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&name).font(theme::title_font(18.0)).color(theme::TEXT()));
                            match me.role.as_deref() {
                                Some("fondateur") => role_badge(ui, "Master ★"),
                                Some("master") => role_badge(ui, "Master"),
                                _ => {}
                            }
                        });
                        ui.label(RichText::new(&me.email).small().color(theme::TEXT_MUTED()));
                    });
                });
            },
            |ui| {
                overlay::section(ui, "Projet");
                match project {
                    Some(p) => {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(p).color(theme::TEXT()));
                            if ui.button("Changer de projet").clicked() {
                                action = Some(Action::ChangeProject);
                            }
                        });
                    }
                    None => {
                        ui.label(RichText::new("Aucun projet ouvert.").color(theme::TEXT_MUTED()));
                    }
                }
                overlay::rule(ui);
                overlay::section(ui, "Session");
                ui.label(RichText::new("Compte Google utilisé pour se connecter à ProdTools.").small().color(theme::TEXT_FAINT()));
                ui.add_space(6.0);
                if self.confirm_logout {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Se déconnecter de ProdTools ?").color(theme::TODAY()));
                        if ui.button("Confirmer").clicked() {
                            action = Some(Action::Logout);
                        }
                        if ui.button("Annuler").clicked() {
                            self.confirm_logout = false;
                        }
                    });
                } else if ui.button("Se déconnecter").clicked() {
                    self.confirm_logout = true;
                }
            },
        );
        if close || action.is_some() {
            self.close();
        }
        action
    }
}

/// Badge de rôle global (Master ★ / Master).
fn role_badge(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new().stroke(egui::Stroke::new(1.0, theme::TODAY())).corner_radius(10).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
        ui.label(RichText::new(text).small().color(theme::TODAY()));
    });
}
