//! Onglet « Validation » (droit `voir_validation`) : demandes du projet, décisions (droit `valider`),
//! justificatifs (droit `voir_justificatifs`, ouverts avec l'application Windows par défaut).

use std::time::{Duration, Instant};

use base64::Engine;
use eframe::egui::{self, RichText};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::net::Net;
use crate::projects::Detail;
use crate::requests::{Request, days_label, kind_label, period_label, status_label};
use crate::theme;
use crate::widgets;

const K_LIST: &str = "validation.list";
const K_TREAT: &str = "validation.treat";
const K_JUSTIF: &str = "validation.justif";
const RELOAD_EVERY: Duration = Duration::from_secs(60);

#[derive(Clone, Deserialize)]
pub struct Decision {
    pub key: String,
    pub label: String,
    /// Commentaire obligatoire ?
    pub commentaire: bool,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    #[serde(flatten)]
    req: Request,
    restant: Option<f64>,
    decisions: Vec<Decision>,
    voir_justif: bool,
}

#[derive(Deserialize)]
struct List {
    demandes: Vec<Row>,
}

#[derive(Deserialize)]
struct File {
    nom: String,
    contenu: String,
}

#[derive(Default)]
pub struct Validation {
    project: Option<String>,
    all: bool,
    rows: Option<Vec<Row>>,
    last_load: Option<Instant>,
    /// Décision en cours de saisie : (demande, décision).
    deciding: Option<(String, Decision)>,
    comment: String,
    pending: bool,
    info: Option<String>,
    error: Option<String>,
}

impl Validation {
    fn load(&mut self, net: &Net, id: &str) {
        self.last_load = Some(Instant::now());
        net.background(K_LIST, "listDemandes", json!({ "id": id, "filtre": if self.all { "toutes" } else { "a_traiter" } }));
    }

    /// Réponse du script. Renvoie `Some(relire mes demandes ?)` si la clé concerne cet onglet.
    pub fn handle(&mut self, net: &Net, key: &str, result: &Result<Value, String>) -> Option<bool> {
        match key {
            K_LIST => {
                match result {
                    Ok(v) => match serde_json::from_value::<List>(v.clone()) {
                        Ok(l) => self.rows = Some(l.demandes),
                        Err(e) => self.error = Some(format!("Demandes illisibles : {e}")),
                    },
                    Err(e) => self.error = Some(e.clone()),
                }
                Some(false)
            }
            K_TREAT => {
                self.pending = false;
                match result {
                    Ok(v) => {
                        self.deciding = None;
                        self.comment.clear();
                        self.error = None;
                        self.info = Some(if v.get("mail").and_then(Value::as_bool) == Some(false) {
                            "Décision enregistrée, mais l'e-mail n'a pas pu partir (voir le journal).".into()
                        } else {
                            "Décision enregistrée, e-mail envoyé.".into()
                        });
                        if let Some(id) = self.project.clone() {
                            self.load(net, &id);
                        }
                    }
                    Err(e) => self.error = Some(e.clone()),
                }
                Some(true)
            }
            K_JUSTIF => {
                self.pending = false;
                match result.as_ref().map_err(Clone::clone).and_then(|v| serde_json::from_value::<File>(v.clone()).map_err(|e| e.to_string())) {
                    Ok(f) => {
                        if let Err(e) = open_file(&f) {
                            self.error = Some(e);
                        }
                    }
                    Err(e) => self.error = Some(e),
                }
                Some(false)
            }
            _ => None,
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, d: &Detail, net: &Net) {
        if self.project.as_deref() != Some(d.id.as_str()) {
            *self = Validation { project: Some(d.id.clone()), ..Default::default() };
        }
        if self.last_load.is_none_or(|t| t.elapsed() >= RELOAD_EVERY) {
            self.load(net, &d.id);
        }

        ui.horizontal(|ui| {
            let before = self.all;
            widgets::chrome::segmented(ui, "validation_filter", &[(false, "À traiter"), (true, "Toutes")], &mut self.all);
            if self.all != before {
                self.rows = None;
                self.load(net, &d.id);
            }
            if !d.can("valider") {
                ui.label(RichText::new("Lecture seule").small().color(theme::TEXT_FAINT()));
            }
            if self.pending {
                ui.spinner();
            }
        });
        if let Some(e) = &self.error {
            ui.label(RichText::new(e).small().color(theme::TODAY()));
        } else if let Some(i) = &self.info {
            ui.label(RichText::new(i).small().color(theme::TEXT_MUTED()));
        }
        ui.add_space(8.0);

        let Some(rows) = self.rows.clone() else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Chargement…").color(theme::TEXT_MUTED()));
            });
            return;
        };
        if rows.is_empty() {
            widgets::chrome::empty_state(ui, if self.all { "Aucune demande dans ce projet." } else { "Rien à traiter." }, "");
            return;
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for row in &rows {
                self.row(ui, d, net, row);
                ui.add_space(4.0);
            }
        });
    }

    fn row(&mut self, ui: &mut egui::Ui, d: &Detail, net: &Net, row: &Row) {
        let r = &row.req;
        egui::Frame::new().fill(theme::SURFACE()).stroke(egui::Stroke::new(1.0, theme::BORDER())).corner_radius(12).inner_margin(14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(&r.email).strong());
                ui.label(kind_label(&r.kind));
                ui.label(period_label(r));
                ui.label(RichText::new(days_label(r.jours)).color(theme::TEXT_MUTED()));
                ui.label(RichText::new(status_label(&r.statut)).color(theme::TODAY()));
                if r.source == "form" {
                    ui.label(RichText::new("Form").small().color(theme::TEXT_FAINT()));
                }
                if r.kind == "conge"
                    && let Some(rest) = row.restant
                {
                    ui.label(RichText::new(format!("restant : {}", days_label(rest))).small().color(theme::TEXT_MUTED()));
                }
            });
            if !r.motif.is_empty() {
                ui.label(RichText::new(format!("Motif : {}", r.motif)).small().color(theme::TEXT_MUTED()));
            }
            if !r.commentaire.is_empty() {
                ui.label(RichText::new(format!("Commentaire : {}", r.commentaire)).small().color(theme::TEXT_MUTED()));
            }
            ui.horizontal(|ui| {
                if !r.justif_nom.is_empty() {
                    if row.voir_justif {
                        if ui.add_enabled(!self.pending, egui::Button::new(format!("Voir le justificatif ({})", r.justif_nom)).small()).clicked() {
                            self.pending = true;
                            self.error = None;
                            net.request(K_JUSTIF, "getJustificatif", json!({ "id": d.id, "demande": r.id }));
                        }
                    } else {
                        ui.label(RichText::new("Justificatif déposé").small().color(theme::TEXT_FAINT()));
                    }
                }
                for dec in &row.decisions {
                    let active = self.deciding.as_ref().is_some_and(|(id, x)| id == &r.id && x.key == dec.key);
                    if ui.add_enabled(!self.pending, egui::Button::selectable(active, &dec.label)).clicked() {
                        self.deciding = if active { None } else { Some((r.id.clone(), dec.clone())) };
                        self.comment.clear();
                    }
                }
            });
            if let Some((id, dec)) = self.deciding.clone()
                && id == r.id
            {
                ui.horizontal(|ui| {
                    let hint = if dec.commentaire { "Commentaire (obligatoire)" } else { "Commentaire (optionnel)" };
                    ui.add(egui::TextEdit::singleline(&mut self.comment).hint_text(hint).desired_width(360.0));
                    let ok = !dec.commentaire || !self.comment.trim().is_empty();
                    if ui.add_enabled(ok && !self.pending, egui::Button::new(format!("Confirmer : {}", dec.label))).clicked() {
                        self.pending = true;
                        self.error = None;
                        self.info = None;
                        net.request(K_TREAT, "traiter", json!({ "id": d.id, "demande": r.id, "decision": dec.key, "commentaire": self.comment.trim() }));
                    }
                });
            }
        });
    }
}

/// Écrit le justificatif dans `data/cache/justificatifs/` et l'ouvre avec l'application par défaut.
fn open_file(f: &File) -> Result<(), String> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(&f.contenu).map_err(|e| format!("Fichier illisible : {e}"))?;
    let dir = std::path::PathBuf::from("data/cache/justificatifs");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name: String = f.nom.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let path = dir.join(name);
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    open::that(&path).map_err(|e| format!("Impossible d'ouvrir le fichier : {e}"))
}

impl Validation {
    /// Nombre de demandes à traiter dans le projet `id` (connu une fois la liste « À traiter » chargée).
    pub fn to_treat(&self, id: &str) -> Option<usize> {
        (self.project.as_deref() == Some(id) && !self.all).then_some(())?;
        self.rows.as_ref().map(Vec::len)
    }
}
