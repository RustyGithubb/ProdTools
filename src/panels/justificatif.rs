//! Panneau de dépôt d'un justificatif : choix de l'absence, puis du fichier (PDF, JPG, PNG, 20 Mo).

use std::path::PathBuf;

use base64::Engine;
use eframe::egui::{self, RichText};
use serde_json::{Value, json};

use crate::net::Net;
use crate::overlay::{self, Backdrop};
use crate::projects::Detail;
use crate::requests::{Request, period_label, status_label};
use crate::theme;

pub const KEY: &str = "justificatif";
const MAX: u64 = 20 * 1024 * 1024;

#[derive(Default)]
pub struct Justificatif {
    pub open: bool,
    bg: Backdrop,
    demande: Option<String>,
    file: Option<PathBuf>,
    error: Option<String>,
    pending: bool,
    done: bool,
}

fn mime(path: &std::path::Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "pdf" => Some("application/pdf"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        _ => None,
    }
}

impl Justificatif {
    /// Ouverture, éventuellement sur une absence précise.
    pub fn start(&mut self, ctx: &egui::Context, demande: Option<String>) {
        let bg = std::mem::take(&mut self.bg);
        *self = Justificatif { open: true, bg, demande, ..Default::default() };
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
            Ok(_) => {
                self.done = true;
                true
            }
            Err(e) => {
                self.error = Some(e.clone());
                false
            }
        }
    }

    fn pick(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("Justificatif (PDF, JPG, PNG)", &["pdf", "jpg", "jpeg", "png"]).pick_file() else { return };
        self.error = None;
        match std::fs::metadata(&path) {
            Ok(m) if m.len() > MAX => self.error = Some("Fichier trop lourd (20 Mo maximum).".into()),
            Ok(_) if mime(&path).is_none() => self.error = Some("Format refusé : PDF, JPG ou PNG uniquement.".into()),
            Ok(_) => self.file = Some(path),
            Err(e) => self.error = Some(format!("Fichier illisible : {e}")),
        }
    }

    fn submit(&mut self, net: &Net, d: &Detail) {
        let (Some(demande), Some(path)) = (&self.demande, &self.file) else { return };
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.error = Some(format!("Fichier illisible : {e}"));
                return;
            }
        };
        let nom = path.file_name().and_then(|n| n.to_str()).unwrap_or("justificatif").to_string();
        let data = json!({
            "id": d.id,
            "demande": demande,
            "nom": nom,
            "mime": mime(path).unwrap_or("application/pdf"),
            "contenu": base64::engine::general_purpose::STANDARD.encode(bytes),
        });
        self.error = None;
        self.pending = true;
        net.request(KEY, "deposerJustificatif", data);
    }

    pub fn show(&mut self, ctx: &egui::Context, d: &Detail, mine: &[Request], net: &Net) {
        if !self.open {
            return;
        }
        let absences: Vec<&Request> = mine.iter().filter(|r| r.justifiable()).collect();
        let (mut submit, mut pick, mut close_now) = (false, false, false);
        let close = overlay::panel(
            ctx,
            &mut self.bg,
            "justificatif",
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Déposer un justificatif").font(theme::title_font(18.0)).color(theme::TEXT()));
                    ui.label(RichText::new(&d.nom).color(theme::TEXT_MUTED()));
                });
            },
            |ui| {
                if self.done {
                    ui.label("Justificatif envoyé. Il sera vérifié par un admin.");
                    ui.add_space(8.0);
                    close_now = ui.button("Fermer").clicked();
                    return;
                }
                if absences.is_empty() {
                    ui.label(RichText::new("Aucune absence à justifier. Signale d'abord ton absence avec « Déposer une absence ».").color(theme::TEXT_MUTED()));
                    return;
                }
                ui.add_enabled_ui(!self.pending, |ui| {
                    overlay::section(ui, "Absence concernée");
                    for r in &absences {
                        let text = format!(
                            "{} · {}{}",
                            period_label(r),
                            status_label(&r.statut),
                            if r.justif_nom.is_empty() { String::new() } else { format!(" · déjà déposé : {}", r.justif_nom) }
                        );
                        ui.radio_value(&mut self.demande, Some(r.id.clone()), text);
                    }
                    ui.add_space(8.0);
                    overlay::section(ui, "Fichier");
                    ui.horizontal(|ui| {
                        pick = ui.button("Choisir un fichier…").clicked();
                        if let Some(p) = &self.file {
                            ui.label(p.file_name().and_then(|n| n.to_str()).unwrap_or(""));
                        }
                    });
                    ui.label(RichText::new("PDF, JPG ou PNG, 20 Mo maximum.").small().color(theme::TEXT_FAINT()));
                });
                ui.add_space(12.0);
                if let Some(e) = &self.error {
                    ui.label(RichText::new(e).color(theme::TODAY()));
                    ui.add_space(6.0);
                }
                ui.horizontal(|ui| {
                    if self.pending {
                        ui.spinner();
                        ui.label(RichText::new("Envoi du fichier…").color(theme::TEXT_MUTED()));
                    } else {
                        submit = ui.add_enabled(self.demande.is_some() && self.file.is_some(), egui::Button::new("Envoyer")).clicked();
                        close_now = ui.button("Annuler").clicked();
                    }
                });
            },
        );
        if pick {
            self.pick();
        }
        if submit {
            self.submit(net, d);
        }
        if close || close_now {
            self.close();
        }
    }
}
