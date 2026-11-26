//! Tableau de bord : absents du jour, boutons de dépôt, compteur de congés, planning de 2 semaines,
//! « Mes demandes » (repliable).

use eframe::egui::{self, RichText, Sense, vec2};

use crate::avatar::{Photos, name_from_email};
use crate::net::Net;
use crate::panels::request_form::Mode;
use crate::planning::{self, Planning};
use crate::projects::Detail;
use crate::requests::{Compteur, Mine, days_label, kind_label, period_label, status_label};
use crate::theme;
use crate::widgets;

pub enum Action {
    Request(Mode),
    /// Justificatif, éventuellement pour une absence précise.
    Justify(Option<String>),
}

/// Largeur de la carte du compteur (en haut à droite).
const COUNTER_W: f32 = 220.0;
/// Hauteur minimale de la grille du planning.
const PLANNING_MIN_H: f32 = 520.0;

pub fn show(ui: &mut egui::Ui, d: &Detail, mine: Option<&Mine>, plan: &mut Planning, photos: &mut Photos, net: &Net) -> Option<Action> {
    let mut action = None;
    let view_h = ui.available_height();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        // Bas de la zone visible (sans défilement) : le planning s'étire jusque-là.
        let bottom = ui.min_rect().top() + view_h;
        let compteur = mine.and_then(|m| m.compteur.as_ref());
        ui.horizontal_top(|ui| {
            let left_w = match compteur {
                Some(_) => ui.available_width() - COUNTER_W - ui.spacing().item_spacing.x,
                None => ui.available_width(),
            };
            let left = ui
                .allocate_ui_with_layout(vec2(left_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(left_w);
                    absents(ui, plan, photos);
                    ui.add_space(12.0);
                    buttons(ui, d, &mut action);
                })
                .response
                .rect;
            if let Some(c) = compteur {
                ui.allocate_ui_with_layout(vec2(COUNTER_W, left.height()), egui::Layout::top_down(egui::Align::Min), |ui| counter(ui, c, left.height()));
            }
        });
        ui.add_space(12.0);
        planning_card(ui, plan, photos, net, bottom);
        if d.my_role.is_some() {
            ui.add_space(12.0);
            my_requests(ui, mine, &mut action);
        }
    });
    action
}

fn absents(ui: &mut egui::Ui, plan: &Planning, photos: &mut Photos) {
    widgets::chrome::card(ui, |ui| {
        ui.label(widgets::chrome::section_title("Absents aujourd'hui"));
        ui.add_space(4.0);
        let Some(data) = &plan.data else {
            ui.spinner();
            return;
        };
        if data.absents.is_empty() {
            ui.label(RichText::new("Personne.").color(theme::TEXT_FAINT()));
            return;
        }
        egui::ScrollArea::horizontal().id_salt("absents").auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal(|ui| {
                for a in &data.absents {
                    let name = if a.nom.is_empty() { name_from_email(&a.event.email) } else { a.nom.clone() };
                    let what = match (a.event.kind.as_str(), a.event.debut == a.event.fin, a.event.demi.as_str()) {
                        (k, true, "matin") => format!("{} (matin)", kind_label(k)),
                        (k, true, "apres_midi") => format!("{} (après-midi)", kind_label(k)),
                        (k, _, _) => kind_label(k).to_string(),
                    };
                    egui::Frame::new().fill(theme::SURFACE_HI()).corner_radius(18).inner_margin(egui::Margin { left: 4, right: 12, top: 4, bottom: 4 }).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                            photos.paint(ui.ctx(), ui.painter(), r.center(), 14.0, &a.photo, &name);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&name).strong());
                                ui.label(RichText::new(what).small().color(widgets::planning::color(&a.event.kind)));
                            });
                        });
                    });
                }
            });
        });
    });
}

fn buttons(ui: &mut egui::Ui, d: &Detail, action: &mut Option<Action>) {
    ui.horizontal_wrapped(|ui| {
        if d.my_role.is_some() && d.can("deposer") {
            if ui.button("Déposer un congé").clicked() {
                *action = Some(Action::Request(Mode::Conge));
            }
            if ui.button("Déposer une absence").clicked() {
                *action = Some(Action::Request(Mode::Absence));
            }
            if ui.button("Déposer un justificatif").clicked() {
                *action = Some(Action::Justify(None));
            }
        }
        if d.can("saisir_absence") && ui.button("Saisir une absence pour un étudiant").clicked() {
            *action = Some(Action::Request(Mode::AbsenceFor));
        }
    });
}

/// « 6 » → « 6 », « 2.5 » → « 2,5 ».
fn number(n: f64) -> String {
    if n.fract() == 0.0 { format!("{n:.0}") } else { format!("{n:.1}").replace('.', ",") }
}

/// Carte du compteur : jours restants en grand, « +N » en accent ; le survol détaille les jours en plus.
fn counter(ui: &mut egui::Ui, c: &Compteur, height: f32) {
    widgets::chrome::card(ui, |ui| {
        // Marges intérieures (20) et bordure (1) de la carte, en haut et en bas.
        let h = (height - 42.0).max(110.0);
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        let p = ui.painter();
        let big = p.layout_no_wrap(number(c.restant_base), theme::title_font(56.0), theme::TEXT());
        let plus = (c.restant_bonus > 0.0).then(|| p.layout_no_wrap(format!("+{}", number(c.restant_bonus)), theme::title_font(22.0), theme::TODAY()));
        let plus_w = plus.as_ref().map_or(0.0, |g| g.size().x + 6.0);
        let top = r.center().y - (big.size().y + 22.0) / 2.0;
        let x = r.center().x - (big.size().x + plus_w) / 2.0;
        let big_size = big.size();
        p.galley(egui::pos2(x, top), big, theme::TEXT());
        if let Some(g) = plus {
            p.galley(egui::pos2(x + big_size.x + 6.0, top + 8.0), g, theme::TODAY());
        }
        let label = if c.restant_base + c.restant_bonus > 1.0 { "jours de congé restants" } else { "jour de congé restant" };
        p.text(egui::pos2(r.center().x, top + big_size.y + 12.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(13.0), theme::TEXT_MUTED());
        if c.restant_bonus > 0.0 {
            resp.on_hover_ui(|ui| {
                ui.label(RichText::new("Jours en plus").strong());
                for b in &c.bonus_details {
                    let who = if b.groupe { "tout le groupe" } else { "pour toi" };
                    ui.label(format!("+{} · {} ({who})", days_label(b.jours), b.motif));
                }
                ui.label(RichText::new("Consommés en premier.").small().color(theme::TEXT_FAINT()));
            });
        }
    });
}

fn planning_card(ui: &mut egui::Ui, plan: &mut Planning, photos: &mut Photos, net: &Net, bottom: f32) {
    widgets::chrome::card(ui, |ui| {
        // Une semaine à la fois (les 5 premiers jours ouvrés de la période chargée).
        let all = planning::days(plan.offset);
        let days = &all[..5];
        ui.horizontal(|ui| {
            ui.label(widgets::chrome::section_title("Planning"));
            if ui.small_button("‹").on_hover_text("Semaine précédente").clicked() {
                plan.shift(net, -1);
            }
            ui.label(format!("{} → {}", days[0].format("%d/%m"), days[4].format("%d/%m/%Y")));
            if ui.small_button("›").on_hover_text("Semaine suivante").clicked() {
                plan.shift(net, 1);
            }
            if plan.offset != 0 && ui.small_button("Aujourd'hui").clicked() {
                plan.shift(net, 0);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                legend(ui, "Absence", "absence", true);
                legend(ui, "Congé", "conge", true);
                legend(ui, "En attente", "conge", false);
                for corps in ["design", "art", "prog"] {
                    corps_legend(ui, corps);
                }
            });
        });
        if let Some(e) = &plan.error {
            ui.label(RichText::new(e).small().color(theme::TODAY()));
        }
        ui.add_space(6.0);
        match &plan.data {
            // Remplit la hauteur visible restante (marge basse de la carte : 21).
            Some(data) => widgets::planning::show(ui, data, days, photos, (bottom - ui.cursor().top() - 21.0).max(PLANNING_MIN_H)),
            None => {
                ui.spinner();
            }
        }
    });
}

fn legend(ui: &mut egui::Ui, label: &str, kind: &str, confirmed: bool) {
    ui.label(RichText::new(label).small().color(theme::TEXT_MUTED()));
    let (r, _) = ui.allocate_exact_size(vec2(18.0, 10.0), Sense::hover());
    widgets::planning::bar(ui.painter(), r, widgets::planning::color(kind), confirmed);
    ui.add_space(6.0);
}

/// Légende d'un corps de métier (séances) : pastille à liseré, comme les blocs de la grille.
fn corps_legend(ui: &mut egui::Ui, corps: &str) {
    ui.label(RichText::new(crate::hyperplanning::corps_label(corps)).small().color(theme::TEXT_MUTED()));
    let (r, _) = ui.allocate_exact_size(vec2(18.0, 10.0), Sense::hover());
    let c = widgets::planning::corps_color(corps);
    ui.painter().rect_filled(r, egui::CornerRadius::same(2), c.gamma_multiply(0.28));
    ui.painter().rect_filled(r.with_max_x(r.left() + 3.0), egui::CornerRadius::same(1), c);
    ui.add_space(6.0);
}

fn my_requests(ui: &mut egui::Ui, mine: Option<&Mine>, action: &mut Option<Action>) {
    egui::CollapsingHeader::new(widgets::chrome::section_title("Mes demandes")).default_open(false).show(ui, |ui| {
        let Some(m) = mine else {
            ui.spinner();
            return;
        };
        if m.demandes.is_empty() {
            ui.label(RichText::new("Aucune demande pour l'instant.").color(theme::TEXT_MUTED()));
            return;
        }
        egui::Grid::new("my_requests").num_columns(6).spacing([16.0, 6.0]).striped(true).show(ui, |ui| {
            for r in &m.demandes {
                ui.label(kind_label(&r.kind));
                ui.label(period_label(r));
                ui.label(RichText::new(days_label(r.jours)).color(theme::TEXT_MUTED()));
                let color = match r.statut.as_str() {
                    "refusee" | "a_justifier" => theme::TODAY(),
                    "acceptee" | "justifiee" | "connue" => theme::TEXT(),
                    _ => theme::TEXT_MUTED(),
                };
                ui.label(RichText::new(status_label(&r.statut)).color(color));
                ui.vertical(|ui| {
                    if !r.motif.is_empty() {
                        ui.label(RichText::new(&r.motif).small().color(theme::TEXT_MUTED()));
                    }
                    if !r.commentaire.is_empty() {
                        ui.label(RichText::new(format!("Commentaire : {}", r.commentaire)).small().color(theme::TEXT()));
                    }
                });
                if r.justifiable() && ui.small_button(if r.justif_nom.is_empty() { "Justifier" } else { "Remplacer le justificatif" }).clicked() {
                    *action = Some(Action::Justify(Some(r.id.clone())));
                }
                ui.end_row();
            }
        });
    });
}
