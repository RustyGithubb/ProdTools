//! Panneau « Administration » (Masters) : partage du rôle Master, matrice par défaut, journal.

use std::collections::HashMap;

use eframe::egui::{self, RichText};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::net::Net;
use crate::overlay::{self, Backdrop};
use crate::projects::{RightDef, role_label};
use crate::theme;

const ROLES: [&str; 3] = ["admin", "lead", "membre"];
const K_OVERVIEW: &str = "admin.overview";
const K_JOURNAL: &str = "admin.journal";
const K_EDIT: &str = "admin.edit";
const K_RENOUNCE: &str = "admin.renounce";
const K_MAIL: &str = "admin.mail";
const K_HPP: &str = "admin.hpp";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HppSettings {
    url: String,
    login: String,
    password_set: bool,
}

#[derive(Deserialize)]
struct Preview {
    sujet: String,
    corps: String,
}

#[derive(Deserialize)]
struct MailSettings {
    expediteur: String,
    sujet: String,
    corps: String,
    /// Fondateur seulement.
    editable: bool,
    apercu: Preview,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MasterRow {
    email: String,
    ajoute_par: String,
    date: String,
}

#[derive(Deserialize)]
struct ProjectRef {
    id: String,
    nom: String,
}

#[derive(Deserialize)]
struct Overview {
    me: String,
    founder: String,
    masters: Vec<MasterRow>,
    catalogue: Vec<RightDef>,
    defaults: HashMap<String, Vec<String>>,
    projects: Vec<ProjectRef>,
}

#[derive(Deserialize)]
struct Entry {
    date: String,
    email: String,
    action: String,
    projet: String,
    details: String,
}

#[derive(Deserialize)]
struct Journal {
    entries: Vec<Entry>,
}

/// Ce que l'app doit faire après une réponse.
pub enum Event {
    /// Le compte a renoncé au rôle Master : relire `whoami`.
    Renounced,
    /// Accès HyperPlanning modifié : relire l'accès.
    HppChanged,
}

#[derive(Default)]
pub struct AdminPanel {
    pub open: bool,
    bg: Backdrop,
    /// Compte Master à l'ouverture : partie ProdTools visible.
    master: bool,
    error: Option<String>,
    pending: usize,
    overview: Option<Overview>,
    journal: Vec<Entry>,
    /// Filtre du journal (identifiant de projet).
    filter: Option<String>,
    new_master: String,
    /// Retrait (e-mail) ou renoncement (« moi ») en attente de confirmation.
    confirm: Option<String>,
    mail: Option<MailSettings>,
    /// Modèle en cours d'édition : (expéditeur, sujet, corps).
    mail_draft: (String, String, String),
    hpp: Option<HppSettings>,
    /// Réglages HyperPlanning en cours d'édition : (adresse, identifiant, nouveau mot de passe).
    hpp_draft: (String, String, String),
    hpp_saving: bool,
    /// « Tester » cliqué : l'app lance le test de connexion.
    pub test_requested: bool,
}

/// État de la connexion HyperPlanning de l'app (affiché dans la section).
pub struct HppStatus {
    pub available: bool,
    pub access_error: Option<String>,
    pub test: Option<Result<String, String>>,
}

/// Date ISO (UTC) → « 25/11 13:42 » en heure locale.
fn short_date(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso).map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%y %H:%M").to_string()).unwrap_or_else(|_| iso.to_string())
}

impl AdminPanel {
    /// `master` : le compte est Master (sinon rien n'est demandé au script pour la partie ProdTools).
    pub fn toggle(&mut self, ctx: &egui::Context, net: &Net, master: bool) {
        if self.open {
            self.close();
            return;
        }
        self.open = true;
        self.master = master;
        self.error = None;
        self.confirm = None;
        self.bg.start(ctx);
        if master {
            self.reload(net);
        }
    }

    fn close(&mut self) {
        self.open = false;
        self.bg.clear();
    }

    fn reload(&mut self, net: &Net) {
        self.pending += 4;
        net.request(K_HPP, "getHppSettings", Value::Null);
        net.request(K_OVERVIEW, "adminOverview", Value::Null);
        net.request(K_JOURNAL, "getJournal", json!({ "projet": self.filter }));
        net.request(K_MAIL, "getMailSettings", Value::Null);
    }

    fn send(&mut self, net: &Net, key: &str, action: &str, data: Value) {
        self.pending += 1;
        self.error = None;
        net.request(key, action, data);
    }

    /// Réponse du script. `None` : la clé ne concerne pas ce panneau.
    pub fn handle(&mut self, net: &Net, key: &str, result: &Result<Value, String>) -> Option<Option<Event>> {
        if ![K_OVERVIEW, K_JOURNAL, K_EDIT, K_RENOUNCE, K_MAIL, K_HPP].contains(&key) {
            return None;
        }
        self.pending = self.pending.saturating_sub(1);
        let v = match result {
            Ok(v) => v.clone(),
            Err(e) => {
                self.error = Some(e.clone());
                return Some(None);
            }
        };
        match key {
            K_OVERVIEW => match serde_json::from_value(v) {
                Ok(o) => self.overview = Some(o),
                Err(e) => self.error = Some(format!("Administration illisible : {e}")),
            },
            K_JOURNAL => match serde_json::from_value::<Journal>(v) {
                Ok(j) => self.journal = j.entries,
                Err(e) => self.error = Some(format!("Journal illisible : {e}")),
            },
            K_RENOUNCE => {
                self.close();
                return Some(Some(Event::Renounced));
            }
            K_MAIL => match serde_json::from_value::<MailSettings>(v) {
                Ok(m) => {
                    self.mail_draft = (m.expediteur.clone(), m.sujet.clone(), m.corps.clone());
                    self.mail = Some(m);
                }
                Err(e) => self.error = Some(format!("Modèle d'e-mail illisible : {e}")),
            },
            K_HPP => match serde_json::from_value::<HppSettings>(v) {
                Ok(h) => {
                    self.hpp_draft = (h.url.clone(), h.login.clone(), String::new());
                    self.hpp = Some(h);
                    // Réponse à un enregistrement : l'app doit relire l'accès.
                    if std::mem::take(&mut self.hpp_saving) {
                        return Some(Some(Event::HppChanged));
                    }
                }
                Err(e) => self.error = Some(format!("Réglages HyperPlanning illisibles : {e}")),
            },
            _ => self.reload(net),
        }
        Some(None)
    }

    /// `project` dessine la gestion du projet ouvert (selon les droits) ; la partie ProdTools
    /// (Masters, matrice, e-mails, HyperPlanning, journal) n'est montrée qu'à un Master.
    pub fn show(&mut self, ctx: &egui::Context, net: &Net, hpp: &HppStatus, project: impl FnOnce(&mut egui::Ui)) {
        if !self.open {
            return;
        }
        let master = self.master;
        let mut requests: Vec<(&'static str, &'static str, Value)> = Vec::new();
        let mut reload_journal = false;
        let pending = self.pending > 0;
        let close = overlay::wide_panel(
            ctx,
            &mut self.bg,
            "admin_panel",
            |ui| {
                // Comme les Réglages de WorkTable : sur-titre discret, titre en dessous.
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("ProdTools").small().color(theme::TEXT_FAINT()));
                        ui.label(RichText::new("Administration").font(theme::title_font(18.0)).color(theme::TEXT()));
                    });
                    if pending {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.spinner());
                    }
                });
                if let Some(e) = &self.error {
                    ui.label(RichText::new(e).small().color(theme::TODAY()));
                }
            },
            |ui| {
                // 1. Projet ouvert : sections selon les droits du compte sur ce projet.
                let before = ui.cursor().top();
                project(ui);
                let has_project = ui.cursor().top() > before;
                // 2. ProdTools : Masters seulement (les autres ne voient rien de cette partie).
                if !master {
                    if !has_project {
                        ui.label(RichText::new("Aucune gestion disponible ici.").color(theme::TEXT_MUTED()));
                    }
                    return;
                }
                if has_project {
                    overlay::rule(ui);
                }
                ui.label(RichText::new("ProdTools · Masters").small().color(theme::TEXT_FAINT()));
                ui.add_space(4.0);
                let Some(o) = &self.overview else {
                    ui.label(RichText::new("Chargement…").color(theme::TEXT_MUTED()));
                    return;
                };
                ui.add_enabled_ui(!pending, |ui| {
                    masters(ui, o, &mut self.new_master, &mut self.confirm, &mut requests);
                    overlay::rule(ui);
                    matrix(ui, o, &mut requests);
                    overlay::rule(ui);
                    if let Some(m) = &self.mail {
                        mail(ui, m, &mut self.mail_draft, &mut requests);
                        overlay::rule(ui);
                    }
                    if let Some(h) = &self.hpp {
                        if hyperplanning_section(ui, h, &mut self.hpp_draft, hpp, &mut requests) {
                            self.test_requested = true;
                        }
                        overlay::rule(ui);
                    }
                    reload_journal = journal(ui, o, &self.journal, &mut self.filter);
                });
            },
        );
        for (key, action, data) in requests {
            if key == K_HPP {
                self.hpp_saving = true;
            }
            self.send(net, key, action, data);
        }
        if reload_journal {
            self.pending += 1;
            net.request(K_JOURNAL, "getJournal", json!({ "projet": self.filter }));
        }
        if close {
            self.close();
        }
    }
}

type Requests = Vec<(&'static str, &'static str, Value)>;

fn masters(ui: &mut egui::Ui, o: &Overview, new_master: &mut String, confirm: &mut Option<String>, requests: &mut Requests) {
    overlay::section(ui, "Masters");
    ui.horizontal(|ui| {
        ui.label(&o.founder);
        ui.label(RichText::new("Master ★ fondateur").small().color(theme::TODAY()));
    });
    let founder = o.me == "fondateur";
    for m in &o.masters {
        ui.horizontal(|ui| {
            ui.label(&m.email);
            ui.label(RichText::new(format!("ajouté par {} · {}", m.ajoute_par, short_date(&m.date))).small().color(theme::TEXT_FAINT()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !founder {
                    return;
                }
                if confirm.as_deref() == Some(m.email.as_str()) {
                    if ui.small_button("Annuler").clicked() {
                        *confirm = None;
                    }
                    if ui.small_button(RichText::new("Confirmer le retrait").color(theme::TODAY())).clicked() {
                        requests.push((K_EDIT, "revokeMaster", json!({ "email": m.email })));
                        *confirm = None;
                    }
                } else if ui.small_button("Retirer").clicked() {
                    *confirm = Some(m.email.clone());
                }
            });
        });
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(new_master).hint_text("prenom.nom@exemple.fr").desired_width(260.0));
        if ui.add_enabled(!new_master.trim().is_empty(), egui::Button::new("Donner le rôle Master")).clicked() {
            requests.push((K_EDIT, "grantMaster", json!({ "email": new_master.trim().to_lowercase() })));
            new_master.clear();
        }
    });
    if !founder {
        ui.add_space(6.0);
        if confirm.as_deref() == Some("moi") {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Renoncer au rôle Master ?").color(theme::TODAY()));
                if ui.small_button("Confirmer").clicked() {
                    requests.push((K_RENOUNCE, "renounceMaster", Value::Null));
                    *confirm = None;
                }
                if ui.small_button("Annuler").clicked() {
                    *confirm = None;
                }
            });
        } else if ui.small_button("Renoncer à mon rôle Master").clicked() {
            *confirm = Some("moi".into());
        }
    }
}

fn matrix(ui: &mut egui::Ui, o: &Overview, requests: &mut Requests) {
    overlay::section(ui, "Matrice de droits par défaut");
    ui.label(RichText::new("Appliquée à tous les projets, sauf surcharge propre à un projet. 🔒 : toujours accordé à l'Admin.").small().color(theme::TEXT_FAINT()));
    ui.add_space(6.0);
    egui::Grid::new("default_matrix").num_columns(4).spacing([16.0, 6.0]).striped(true).show(ui, |ui| {
        ui.label("");
        for r in ROLES {
            ui.label(RichText::new(role_label(r)).strong());
        }
        ui.end_row();
        for def in &o.catalogue {
            ui.label(&def.label);
            for r in ROLES {
                if r == "admin" && def.locked {
                    ui.add_enabled(false, egui::Checkbox::new(&mut true, "🔒"));
                    continue;
                }
                let before = o.defaults.get(r).is_some_and(|v| v.contains(&def.key));
                let mut on = before;
                ui.checkbox(&mut on, "");
                if on != before {
                    requests.push((K_EDIT, "setDefaultRight", json!({ "role": r, "droit": def.key, "valeur": on })));
                }
            }
            ui.end_row();
        }
    });
}

/// Renvoie `true` si le filtre a changé (journal à relire).
fn journal(ui: &mut egui::Ui, o: &Overview, entries: &[Entry], filter: &mut Option<String>) -> bool {
    overlay::section(ui, "Journal");
    let before = filter.clone();
    let name = |id: &str| o.projects.iter().find(|p| p.id == id).map(|p| p.nom.clone()).unwrap_or_else(|| id.to_string());
    let label = filter.as_deref().map(name).unwrap_or_else(|| "Tous les projets".into());
    egui::ComboBox::from_id_salt("journal_filter").selected_text(label).width(220.0).show_ui(ui, |ui| {
        ui.selectable_value(filter, None, "Tous les projets");
        for p in &o.projects {
            ui.selectable_value(filter, Some(p.id.clone()), &p.nom);
        }
    });
    ui.add_space(6.0);
    if entries.is_empty() {
        ui.label(RichText::new("Aucune entrée.").color(theme::TEXT_MUTED()));
    }
    egui::Grid::new("journal").num_columns(4).spacing([16.0, 6.0]).striped(true).show(ui, |ui| {
        for e in entries {
            ui.label(RichText::new(short_date(&e.date)).small().color(theme::TEXT_MUTED()));
            ui.label(RichText::new(&e.email).small());
            let projet = if e.projet.is_empty() { String::new() } else { format!(" · {}", name(&e.projet)) };
            ui.label(RichText::new(format!("{}{projet}", e.action)).small().strong());
            ui.label(RichText::new(&e.details).small().color(theme::TEXT_MUTED()));
            ui.end_row();
        }
    });
    *filter != before
}

/// Modèle de l'e-mail de décision (modifiable par le fondateur seulement).
fn mail(ui: &mut egui::Ui, m: &MailSettings, draft: &mut (String, String, String), requests: &mut Requests) {
    overlay::section(ui, "E-mails");
    ui.label(
        RichText::new("E-mail envoyé au demandeur à chaque décision. Variables : {prenom} {projet} {type} {periode} {decision} {commentaire}").small().color(theme::TEXT_FAINT()),
    );
    ui.add_space(6.0);
    ui.add_enabled_ui(m.editable, |ui| {
        egui::Grid::new("mail_settings").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
            ui.label("Expéditeur");
            ui.add(egui::TextEdit::singleline(&mut draft.0).desired_width(ui.available_width()));
            ui.end_row();
            ui.label("Sujet");
            ui.add(egui::TextEdit::singleline(&mut draft.1).desired_width(ui.available_width()));
            ui.end_row();
            ui.label("Corps");
            ui.add(egui::TextEdit::multiline(&mut draft.2).desired_rows(6).desired_width(ui.available_width()));
            ui.end_row();
        });
    });
    if m.editable {
        let changed = draft.0 != m.expediteur || draft.1 != m.sujet || draft.2 != m.corps;
        if ui.add_enabled(changed, egui::Button::new("Enregistrer le modèle")).clicked() {
            requests.push((K_MAIL, "setMailSettings", json!({ "expediteur": draft.0, "sujet": draft.1, "corps": draft.2 })));
        }
    } else {
        ui.label(RichText::new("Seul le Master fondateur peut modifier ce modèle.").small().color(theme::TEXT_FAINT()));
    }
    ui.add_space(6.0);
    ui.label(RichText::new("Aperçu (exemple)").small().strong());
    egui::Frame::new().stroke(egui::Stroke::new(1.0, theme::BORDER())).corner_radius(8).inner_margin(8).show(ui, |ui| {
        ui.label(RichText::new(&m.apercu.sujet).strong());
        ui.label(RichText::new(&m.apercu.corps).small());
    });
}

/// Accès HyperPlanning du compte ProdTools (Masters). Renvoie `true` si « Tester » est cliqué.
fn hyperplanning_section(ui: &mut egui::Ui, h: &HppSettings, draft: &mut (String, String, String), status: &HppStatus, requests: &mut Requests) -> bool {
    overlay::section(ui, "HyperPlanning");
    ui.label(
        RichText::new("Compte du service web utilisé par toutes les apps pour les Follow ups (lecture seule). Le mot de passe n'est jamais réaffiché.")
            .small()
            .color(theme::TEXT_FAINT()),
    );
    ui.add_space(6.0);
    egui::Grid::new("hpp_settings").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
        ui.label("Adresse");
        ui.add(egui::TextEdit::singleline(&mut draft.0).hint_text("http://serveur:8086/hpsw").desired_width(ui.available_width()));
        ui.end_row();
        ui.label("Identifiant");
        ui.add(egui::TextEdit::singleline(&mut draft.1).desired_width(ui.available_width()));
        ui.end_row();
        ui.label("Mot de passe");
        let hint = if h.password_set { "•••••• (laisser vide pour ne pas le changer)" } else { "Mot de passe" };
        ui.add(egui::TextEdit::singleline(&mut draft.2).password(true).hint_text(hint).desired_width(ui.available_width()));
        ui.end_row();
    });
    let changed = draft.0 != h.url || draft.1 != h.login || !draft.2.is_empty();
    let mut test = false;
    ui.horizontal(|ui| {
        if ui.add_enabled(changed && !draft.0.trim().is_empty() && !draft.1.trim().is_empty(), egui::Button::new("Enregistrer")).clicked() {
            requests.push((K_HPP, "setHppSettings", json!({ "url": draft.0.trim(), "login": draft.1.trim(), "password": draft.2 })));
            draft.2.clear();
        }
        test = ui.add_enabled(status.available, egui::Button::new("Tester la connexion")).clicked();
    });
    match (&status.test, &status.access_error) {
        (Some(Ok(v)), _) => {
            ui.label(RichText::new(format!("Connexion réussie : {v}")).small().color(theme::TEXT()));
        }
        (Some(Err(e)), _) | (None, Some(e)) => {
            ui.label(RichText::new(e).small().color(theme::TODAY()));
        }
        _ => {}
    }
    test
}
