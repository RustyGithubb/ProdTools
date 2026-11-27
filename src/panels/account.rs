//! Panneau « Compte » (pilule Compte en haut à gauche), même DA que WorkTable : en-tête centré
//! (photo du compte Google en grand, nom, e-mail, rôle global), autres comptes déjà connectés sur
//! ce PC en bulles derrière la photo (clic : ouvrir ce compte), « Connecter un nouveau compte » et
//! « Se déconnecter » centrés ; puis le projet ouvert (« Changer de projet »).

use eframe::egui::{self, Rect, RichText, Sense, vec2};

use crate::accounts::{self, Known};
use crate::avatar::{Avatar, Photos};
use crate::backend::Whoami;
use crate::overlay::{self, Backdrop};
use crate::theme;

/// Rayon de la photo du compte (et des bulles des autres comptes) ; décalage de chaque bulle.
const AVATAR_R: f32 = 48.0;
const BUBBLE_SHIFT: f32 = 26.0;

pub enum Action {
    ChangeProject,
    Logout,
    /// Connecter un autre compte Google (navigateur).
    AddAccount,
    /// Ouvrir un compte déjà connecté sur ce PC.
    Switch(String),
}

#[derive(Default)]
pub struct AccountPanel {
    open: bool,
    bg: Backdrop,
    confirm_logout: bool,
    /// Autres comptes de ce PC (relus à l'ouverture) et leurs photos.
    others: Vec<Known>,
    photos: Photos,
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
            self.others = accounts::list();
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
        let mut change_project = false;
        let name = if me.name.is_empty() { me.email.clone() } else { me.name.clone() };
        let others: Vec<&Known> = self.others.iter().filter(|k| !k.email.eq_ignore_ascii_case(&me.email)).collect();
        let photos = &mut self.photos;
        let confirm = &mut self.confirm_logout;
        let close = overlay::panel(
            ctx,
            &mut self.bg,
            "account_panel",
            |ui| {
                ui.vertical_centered(|ui| {
                    let size = vec2(2.0 * AVATAR_R, 2.0 * AVATAR_R);
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    // Autres comptes : du plus loin au plus proche (la bulle la plus proche devant).
                    for (i, k) in others.iter().enumerate().rev() {
                        let c = rect.center() + vec2(BUBBLE_SHIFT * (i + 1) as f32, 0.0);
                        let resp = ui.interact(Rect::from_center_size(c, size), ui.scope_id().with(("account_other", i)), Sense::click());
                        let mut p = ui.painter().clone();
                        p.set_opacity(if resp.hovered() { 0.7 } else { 0.4 });
                        let label = if k.name.is_empty() { k.email.as_str() } else { k.name.as_str() };
                        photos.paint(ui.ctx(), &p, c, AVATAR_R, &k.picture, label);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("Ouvrir {}", k.email)).clicked() {
                            action = Some(Action::Switch(k.email.clone()));
                        }
                    }
                    // Photo du compte ouvert, au-dessus : elle prend les clics de la partie recouverte.
                    let _ = ui.interact(rect, ui.scope_id().with("account_current"), Sense::click());
                    avatar.paint(ui.painter(), rect.center(), AVATAR_R, &name);
                    ui.add_space(10.0);
                    ui.label(RichText::new(&name).font(theme::title_font(26.0)).color(theme::TEXT()));
                    ui.label(RichText::new(&me.email).color(theme::TEXT_MUTED()));
                    match me.role.as_deref() {
                        Some("fondateur") => role_badge(ui, "Master ★"),
                        Some("master") => role_badge(ui, "Master"),
                        _ => {}
                    }
                });
                ui.add_space(10.0);
                centered_row(ui, "account_actions", |ui| {
                    if ui.button(RichText::new("Connecter un nouveau compte").size(15.0)).clicked() {
                        action = Some(Action::AddAccount);
                    }
                    ui.add_space(8.0);
                    if ui.add_enabled(!*confirm, egui::Button::new(RichText::new("Se déconnecter").size(15.0))).clicked() {
                        *confirm = true;
                    }
                });
                if *confirm {
                    ui.add_space(6.0);
                    ui.vertical_centered(|ui| {
                        ui.label("Ce compte sera retiré de ce PC. Se déconnecter de ProdTools ?");
                    });
                    centered_row(ui, "account_logout_confirm", |ui| {
                        if ui.button("Se déconnecter").clicked() {
                            action = Some(Action::Logout);
                        }
                        if ui.button("Annuler").clicked() {
                            *confirm = false;
                        }
                    });
                }
            },
            |ui| {
                overlay::section(ui, "Projet");
                match project {
                    Some(p) => {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(p).color(theme::TEXT()));
                            if ui.button("Changer de projet").clicked() {
                                change_project = true;
                            }
                        });
                    }
                    None => {
                        ui.label(RichText::new("Aucun projet ouvert.").color(theme::TEXT_MUTED()));
                    }
                }
            },
        );
        if change_project {
            action = Some(Action::ChangeProject);
        }
        if close || action.is_some() {
            self.close();
        }
        action
    }
}

/// Rangée centrée : sa largeur est retenue d'une image à l'autre pour la centrer.
fn centered_row(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    let id = ui.scope_id().with(id);
    let w: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0.0);
    ui.horizontal(|ui| {
        ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
        let start = ui.cursor().left();
        add(ui);
        let used = ui.min_rect().right() - start;
        if (used - w).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(id, used));
            ui.ctx().request_repaint();
        }
    });
}

/// Badge de rôle global (Master ★ / Master).
fn role_badge(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    egui::Frame::new().stroke(egui::Stroke::new(1.0, theme::TODAY())).corner_radius(10).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
        ui.label(RichText::new(text).small().color(theme::TODAY()));
    });
}
