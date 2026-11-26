//! Panneau de dépôt : congé, absence, ou absence saisie par un admin pour un membre.

use chrono::{Local, NaiveDate};
use eframe::egui::{self, RichText};
use serde_json::{Value, json};

use crate::calendar::date_field;
use crate::net::Net;
use crate::overlay::{self, Backdrop};
use crate::projects::Detail;
use crate::theme;

pub const KEY: &str = "requestForm";

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Conge,
    Absence,
    /// Absence saisie par un admin pour un membre.
    AbsenceFor,
}

const DEMIS: [(&str, &str); 3] = [("journee", "Journée entière"), ("matin", "Matin"), ("apres_midi", "Après-midi")];

pub struct RequestForm {
    pub open: bool,
    bg: Backdrop,
    mode: Mode,
    debut: NaiveDate,
    fin: NaiveDate,
    demi: &'static str,
    motif: String,
    email: String,
    reglement: bool,
    calendar: Option<String>,
    error: Option<String>,
    pending: bool,
    done: Option<String>,
}

impl Default for RequestForm {
    fn default() -> Self {
        let today = Local::now().date_naive();
        RequestForm {
            open: false,
            bg: Backdrop::default(),
            mode: Mode::Conge,
            debut: today,
            fin: today,
            demi: "journee",
            motif: String::new(),
            email: String::new(),
            reglement: false,
            calendar: None,
            error: None,
            pending: false,
            done: None,
        }
    }
}

impl RequestForm {
    pub fn start(&mut self, ctx: &egui::Context, mode: Mode) {
        let bg = std::mem::take(&mut self.bg);
        *self = RequestForm { open: true, mode, bg, ..Default::default() };
        self.bg.start(ctx);
    }

    fn close(&mut self) {
        self.open = false;
        self.bg.clear();
    }

    /// Réponse du script. Renvoie `true` si les demandes doivent être relues.
    pub fn handle(&mut self, result: &Result<Value, String>) -> bool {
        self.pending = false;
        match result {
            Ok(v) => {
                self.done = Some(match self.mode {
                    Mode::Conge => "Demande de congé déposée. Tu seras prévenu par e-mail de la réponse.".into(),
                    Mode::Absence => "Absence signalée.".into(),
                    Mode::AbsenceFor => match v.get("statut").and_then(Value::as_str) {
                        Some("connue") => "Absence enregistrée (connue, sans justificatif exigé).".into(),
                        _ => "Absence enregistrée (justificatif à fournir).".into(),
                    },
                });
                true
            }
            Err(e) => {
                self.error = Some(e.clone());
                false
            }
        }
    }

    fn submit(&mut self, net: &Net, d: &Detail) {
        if self.fin < self.debut {
            self.error = Some("La date de fin est avant la date de début.".into());
            return;
        }
        let mut data = json!({
            "id": d.id,
            "debut": self.debut.format("%Y-%m-%d").to_string(),
            "fin": self.fin.format("%Y-%m-%d").to_string(),
            "demi": if self.debut == self.fin { self.demi } else { "journee" },
            "motif": self.motif.trim(),
        });
        let action = match self.mode {
            Mode::Conge | Mode::Absence => {
                if !self.reglement {
                    self.error = Some("Coche « Je prends bien en compte le règlement ».".into());
                    return;
                }
                data["type"] = json!(if self.mode == Mode::Conge { "conge" } else { "absence" });
                data["reglement"] = json!(true);
                "deposer"
            }
            Mode::AbsenceFor => {
                if self.email.is_empty() {
                    self.error = Some("Choisis l'étudiant concerné.".into());
                    return;
                }
                data["email"] = json!(self.email);
                "saisirAbsence"
            }
        };
        if self.mode != Mode::Conge && self.motif.trim().is_empty() {
            self.error = Some("Le motif est obligatoire pour une absence.".into());
            return;
        }
        self.error = None;
        self.pending = true;
        net.request(KEY, action, data);
    }

    pub fn show(&mut self, ctx: &egui::Context, d: &Detail, restant: Option<f64>, net: &Net) {
        if !self.open {
            return;
        }
        let mut submit = false;
        let mut close_now = false;
        let title = match self.mode {
            Mode::Conge => "Déposer un congé",
            Mode::Absence => "Déposer une absence",
            Mode::AbsenceFor => "Saisir une absence pour un étudiant",
        };
        let close = overlay::panel(
            ctx,
            &mut self.bg,
            "request_form",
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).font(theme::title_font(18.0)).color(theme::TEXT()));
                    ui.label(RichText::new(&d.nom).color(theme::TEXT_MUTED()));
                });
            },
            |ui| {
                if let Some(done) = &self.done {
                    ui.label(RichText::new(done).color(theme::TEXT()));
                    ui.add_space(8.0);
                    close_now = ui.button("Fermer").clicked();
                    return;
                }
                ui.add_enabled_ui(!self.pending, |ui| {
                    if self.mode == Mode::AbsenceFor {
                        overlay::section(ui, "Étudiant");
                        let label = if self.email.is_empty() { "Choisir…".to_string() } else { self.email.clone() };
                        egui::ComboBox::from_id_salt("absence_for").selected_text(label).width(320.0).show_ui(ui, |ui| {
                            for m in &d.members {
                                ui.selectable_value(&mut self.email, m.email.clone(), &m.email);
                            }
                        });
                        ui.add_space(8.0);
                    }
                    overlay::section(ui, "Période");
                    egui::Grid::new("period").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label("Du");
                        if date_field(ui, "debut", &mut self.debut, &mut self.calendar) && self.fin < self.debut {
                            self.fin = self.debut;
                        }
                        ui.end_row();
                        ui.label("Au");
                        date_field(ui, "fin", &mut self.fin, &mut self.calendar);
                        ui.end_row();
                        if self.debut == self.fin {
                            ui.label("Durée");
                            ui.horizontal(|ui| {
                                for (k, label) in DEMIS {
                                    ui.radio_value(&mut self.demi, k, label);
                                }
                            });
                            ui.end_row();
                        }
                    });
                    ui.label(RichText::new("Jours ouvrés seulement : week-ends et jours fériés ne sont pas comptés.").small().color(theme::TEXT_FAINT()));
                    if self.mode == Mode::Conge
                        && let Some(r) = restant
                    {
                        ui.label(RichText::new(format!("Jours de congé restants : {}", crate::requests::days_label(r))).small().color(theme::TEXT_MUTED()));
                    }
                    ui.add_space(8.0);
                    overlay::section(ui, if self.mode == Mode::Conge { "Motif (optionnel)" } else { "Motif" });
                    ui.add(egui::TextEdit::multiline(&mut self.motif).desired_rows(2).desired_width(f32::INFINITY));
                    if self.mode != Mode::AbsenceFor {
                        ui.add_space(8.0);
                        ui.checkbox(&mut self.reglement, "Je prends bien en compte le règlement");
                    }
                });
                ui.add_space(12.0);
                if let Some(e) = &self.error {
                    ui.label(RichText::new(e).color(theme::TODAY()));
                    ui.add_space(6.0);
                }
                ui.horizontal(|ui| {
                    if self.pending {
                        ui.spinner();
                        ui.label(RichText::new("Envoi…").color(theme::TEXT_MUTED()));
                    } else {
                        submit = ui.button("Envoyer").clicked();
                        close_now = ui.button("Annuler").clicked();
                    }
                });
            },
        );
        if submit {
            self.submit(net, d);
        }
        if close || close_now {
            self.close();
        }
    }
}
