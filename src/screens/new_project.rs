//! Création d'un projet (page entière) : nom, options, membres et rôles.

use eframe::egui::{self, RichText};
use serde_json::{Value, json};

use crate::net::Net;
use crate::projects::role_label;
use crate::theme;
use crate::widgets;

const ROLES: [&str; 3] = ["admin", "lead", "membre"];
pub const KEY: &str = "createProject";

pub enum Action {
    Cancel,
    /// Projet créé : son identifiant.
    Created(String),
}

pub struct NewProject {
    nom: String,
    quota_on: bool,
    quota: u32,
    seuil_on: bool,
    seuil: u32,
    members: Vec<(String, &'static str)>,
    error: Option<String>,
    sending: bool,
}

impl Default for NewProject {
    fn default() -> Self {
        NewProject { nom: String::new(), quota_on: false, quota: 5, seuil_on: false, seuil: 2, members: vec![(String::new(), "membre")], error: None, sending: false }
    }
}

fn valid_email(e: &str) -> bool {
    let e = e.trim();
    matches!(e.split_once('@'), Some((a, b)) if !a.is_empty() && b.contains('.') && !b.starts_with('.') && !b.ends_with('.') && !e.contains(char::is_whitespace))
}

impl NewProject {
    /// Réponse du script à la création.
    pub fn handle(&mut self, result: &Result<Value, String>) -> Option<Action> {
        self.sending = false;
        match result {
            Ok(v) => v.get("id").and_then(Value::as_str).map(|id| Action::Created(id.to_string())),
            Err(e) => {
                self.error = Some(e.clone());
                None
            }
        }
    }

    fn submit(&mut self, net: &Net) {
        let nom = self.nom.trim();
        if nom.is_empty() {
            self.error = Some("Donne un nom au projet.".into());
            return;
        }
        let members: Vec<&(String, &str)> = self.members.iter().filter(|(e, _)| !e.trim().is_empty()).collect();
        if let Some((bad, _)) = members.iter().find(|(e, _)| !valid_email(e)) {
            self.error = Some(format!("Adresse e-mail invalide : {bad}"));
            return;
        }
        let membres: Vec<Value> = members.iter().map(|(e, r)| json!({ "email": e.trim().to_lowercase(), "role": r })).collect();
        let data = json!({
            "nom": nom,
            "quota": if self.quota_on { Some(self.quota) } else { None },
            "seuil": if self.seuil_on { Some(self.seuil) } else { None },
            "membres": membres,
        });
        self.error = None;
        self.sending = true;
        net.request(KEY, "createProject", data);
    }

    pub fn show(&mut self, ui: &mut egui::Ui, net: &Net) -> Option<Action> {
        let mut action = None;
        widgets::chrome::page_header(ui, "Projets", "Nouveau projet");

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(640.0);
            ui.add_enabled_ui(!self.sending, |ui| {
                group(ui, "Nom");
                ui.add(egui::TextEdit::singleline(&mut self.nom).hint_text("Ex. : Projet de fin d'études 2027").desired_width(400.0));

                group(ui, "Options");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.quota_on, "Compteur de congés");
                    if self.quota_on {
                        ui.add(egui::DragValue::new(&mut self.quota).range(0..=365).suffix(" jours"));
                    }
                });
                hint(ui, "Désactivé : aucun compteur ni pastille de congés dans le projet.");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.seuil_on, "Seuil de justificatif");
                    if self.seuil_on {
                        ui.add(egui::DragValue::new(&mut self.seuil).range(0..=60).suffix(" jours"));
                    }
                });
                hint(ui, "Une absence de ce nombre de jours ou moins n'exige pas de justificatif.");

                group(ui, "Membres");
                let mut remove = None;
                for (i, (email, role)) in self.members.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(email).hint_text("prenom.nom@exemple.fr").desired_width(300.0));
                        egui::ComboBox::from_id_salt(("role", i)).selected_text(role_label(role)).width(130.0).show_ui(ui, |ui| {
                            for r in ROLES {
                                ui.selectable_value(role, r, role_label(r));
                            }
                        });
                        if ui.small_button("✕").on_hover_text("Retirer").clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    self.members.remove(i);
                }
                if ui.button("+  Ajouter un membre").clicked() {
                    self.members.push((String::new(), "membre"));
                }
                hint(ui, "Si tu n'es pas Master, tu seras Admin du projet d'office.");
            });

            ui.add_space(20.0);
            if let Some(e) = &self.error {
                ui.label(RichText::new(e).color(theme::TODAY()));
                ui.add_space(6.0);
            }
            ui.horizontal(|ui| {
                if self.sending {
                    ui.spinner();
                    ui.label(RichText::new("Création du projet (dossier, Sheet, formulaires)…").color(theme::TEXT_MUTED()));
                } else {
                    if ui.button("Créer le projet").clicked() {
                        self.submit(net);
                    }
                    if ui.button("Annuler").clicked() {
                        action = Some(Action::Cancel);
                    }
                }
            });
        });
        action
    }
}

/// Titre de section : texte en gras entre filets `BORDER` (8 px avant et après).
fn group(ui: &mut egui::Ui, title: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(title).strong().color(theme::TEXT()));
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, egui::Stroke::new(1.0, theme::BORDER()));
    ui.add_space(8.0);
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).small().color(theme::TEXT_FAINT()));
}
