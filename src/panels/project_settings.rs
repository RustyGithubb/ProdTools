//! Panneau « Paramètres du projet » : membres, options, droits (chaque section selon les droits).

use eframe::egui::{self, RichText};
use serde_json::{Value, json};

use crate::hyperplanning::{Hpp, Promotion, corps_label};
use crate::net::Net;
use crate::overlay::{self, Backdrop};
use crate::projects::{Detail, role_label};
use crate::theme;

const ROLES: [&str; 3] = ["admin", "lead", "membre"];
/// Clé des requêtes de ce panneau (voir `Net`).
pub const KEY: &str = "projectSettings";

pub struct ProjectSettings {
    pub open: bool,
    bg: Backdrop,
    error: Option<String>,
    /// Requête envoyée, réponse attendue.
    pending: bool,
    new_email: String,
    new_role: &'static str,
    quota_on: bool,
    quota: u32,
    seuil_on: bool,
    seuil: u32,
    bonus_draft: BonusDraft,
    /// Follow ups en cours d'édition (initialisés depuis la configuration du projet).
    fu: Option<FollowDraft>,
}

impl Default for ProjectSettings {
    fn default() -> Self {
        ProjectSettings {
            open: false,
            bg: Backdrop::default(),
            error: None,
            pending: false,
            new_email: String::new(),
            new_role: "membre",
            quota_on: false,
            quota: 5,
            seuil_on: false,
            seuil: 2,
            bonus_draft: BonusDraft { email: "*".into(), jours: 1.0, motif: String::new() },
            fu: None,
        }
    }
}

/// Le compte a-t-il au moins un droit de gestion (bouton ⚙ visible) ?
pub fn visible(d: &Detail) -> bool {
    d.can("gerer_membres") || d.can("gerer_options") || d.can("gerer_droits") || d.can("choisir_matieres")
}

impl ProjectSettings {
    pub fn toggle(&mut self, ctx: &egui::Context, d: &Detail) {
        if self.open {
            self.close();
            return;
        }
        self.open = true;
        self.error = None;
        self.quota_on = d.options.quota.is_some();
        self.quota = d.options.quota.unwrap_or(5);
        self.seuil_on = d.options.seuil.is_some();
        self.seuil = d.options.seuil.unwrap_or(2);
        self.fu = None;
        self.bg.start(ctx);
    }

    fn close(&mut self) {
        self.open = false;
        self.bg.clear();
    }

    /// Réponse du script à une modification. Renvoie `true` si le projet doit être relu.
    pub fn handle(&mut self, result: &Result<Value, String>) -> bool {
        self.pending = false;
        match result {
            Ok(_) => {
                self.error = None;
                true
            }
            Err(e) => {
                self.error = Some(e.clone());
                false
            }
        }
    }

    fn send(&mut self, net: &Net, action: &str, data: Value) {
        self.pending = true;
        self.error = None;
        net.request(KEY, action, data);
    }

    pub fn show(&mut self, ctx: &egui::Context, d: &Detail, net: &Net, hpp: &mut Hpp) {
        if !self.open {
            return;
        }
        let mut requests: Vec<(&str, Value)> = Vec::new();
        let close = overlay::panel(
            ctx,
            &mut self.bg,
            "project_settings",
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Paramètres du projet").font(theme::title_font(18.0)).color(theme::TEXT()));
                    ui.label(RichText::new(&d.nom).color(theme::TEXT_MUTED()));
                    if self.pending {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.spinner());
                    }
                });
                if let Some(e) = &self.error {
                    ui.label(RichText::new(e).small().color(theme::TODAY()));
                }
            },
            |ui| {
                ui.add_enabled_ui(!self.pending, |ui| {
                    let mut first = true;
                    if d.can("gerer_membres") {
                        first = false;
                        members(ui, d, &mut self.new_email, &mut self.new_role, &mut requests);
                    }
                    if d.can("gerer_options") {
                        if !std::mem::take(&mut first) {
                            overlay::rule(ui);
                        }
                        options(ui, d, &mut self.quota_on, &mut self.quota, &mut self.seuil_on, &mut self.seuil, &mut requests);
                        if d.options.quota.is_some() {
                            ui.add_space(8.0);
                            bonus(ui, d, &mut self.bonus_draft, &mut requests);
                        }
                    }
                    if d.can("gerer_droits")
                        && let Some(m) = &d.matrix
                    {
                        if !std::mem::take(&mut first) {
                            overlay::rule(ui);
                        }
                        rights(ui, d, m, &mut requests);
                    }
                    if d.can("choisir_matieres") {
                        if !first {
                            overlay::rule(ui);
                        }
                        follow_ups(ui, d, hpp, &mut self.fu, &mut requests);
                    }
                });
            },
        );
        if let Some((action, data)) = requests.pop() {
            self.send(net, action, data);
        }
        if close {
            self.close();
        }
    }
}

fn members(ui: &mut egui::Ui, d: &Detail, new_email: &mut String, new_role: &mut &'static str, requests: &mut Vec<(&'static str, Value)>) {
    overlay::section(ui, "Membres");
    egui::Grid::new("members").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
        for m in &d.members {
            ui.label(&m.email);
            let mut role = m.role.as_str();
            egui::ComboBox::from_id_salt(("member_role", &m.email)).selected_text(role_label(role)).width(130.0).show_ui(ui, |ui| {
                for r in ROLES {
                    ui.selectable_value(&mut role, r, role_label(r));
                }
            });
            if role != m.role {
                requests.push(("updateMembers", json!({ "id": d.id, "changes": [{ "email": m.email, "role": role }] })));
            }
            if ui.small_button("✕").on_hover_text("Retirer du projet").clicked() {
                requests.push(("updateMembers", json!({ "id": d.id, "changes": [{ "email": m.email, "role": null }] })));
            }
            ui.end_row();
        }
    });
    if d.members.is_empty() {
        ui.label(RichText::new("Aucun membre.").color(theme::TEXT_MUTED()));
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(new_email).hint_text("prenom.nom@exemple.fr").desired_width(260.0));
        egui::ComboBox::from_id_salt("new_member_role").selected_text(role_label(new_role)).width(130.0).show_ui(ui, |ui| {
            for r in ROLES {
                ui.selectable_value(new_role, r, role_label(r));
            }
        });
        if ui.add_enabled(!new_email.trim().is_empty(), egui::Button::new("Ajouter")).clicked() {
            requests.push(("updateMembers", json!({ "id": d.id, "changes": [{ "email": new_email.trim().to_lowercase(), "role": *new_role }] })));
            new_email.clear();
        }
    });
}

fn options(ui: &mut egui::Ui, d: &Detail, quota_on: &mut bool, quota: &mut u32, seuil_on: &mut bool, seuil: &mut u32, requests: &mut Vec<(&'static str, Value)>) {
    overlay::section(ui, "Options");
    ui.horizontal(|ui| {
        ui.checkbox(quota_on, "Compteur de congés");
        if *quota_on {
            ui.add(egui::DragValue::new(quota).range(0..=365).suffix(" jours"));
        }
    });
    ui.horizontal(|ui| {
        ui.checkbox(seuil_on, "Seuil de justificatif");
        if *seuil_on {
            ui.add(egui::DragValue::new(seuil).range(0..=60).suffix(" jours"));
        }
    });
    let (q, s) = (quota_on.then_some(*quota), seuil_on.then_some(*seuil));
    let changed = q != d.options.quota || s != d.options.seuil;
    if ui.add_enabled(changed, egui::Button::new("Enregistrer les options")).clicked() {
        requests.push(("updateOptions", json!({ "id": d.id, "quota": q, "seuil": s })));
    }
}

fn rights(ui: &mut egui::Ui, d: &Detail, m: &crate::projects::Matrix, requests: &mut Vec<(&'static str, Value)>) {
    overlay::section(ui, "Droits");
    ui.label(RichText::new("En couleur : case modifiée pour ce projet (↺ rétablit le défaut). 🔒 : toujours accordé à l'Admin.").small().color(theme::TEXT_FAINT()));
    ui.add_space(6.0);
    egui::Grid::new("rights").num_columns(4).spacing([16.0, 6.0]).striped(true).show(ui, |ui| {
        ui.label("");
        for r in ROLES {
            ui.label(RichText::new(role_label(r)).strong());
        }
        ui.end_row();
        for def in &m.catalogue {
            ui.label(&def.label);
            for r in ROLES {
                ui.horizontal(|ui| {
                    if r == "admin" && def.locked {
                        ui.add_enabled(false, egui::Checkbox::new(&mut true, "🔒"));
                        return;
                    }
                    let (mut on, overridden) = m.cell(r, &def.key);
                    let before = on;
                    let text = if overridden { RichText::new("●").color(theme::TODAY()) } else { RichText::new("") };
                    ui.checkbox(&mut on, text);
                    if on != before {
                        requests.push(("setOverride", json!({ "id": d.id, "role": r, "droit": def.key, "valeur": on })));
                    }
                    if overridden && ui.small_button("↺").on_hover_text("Rétablir le défaut").clicked() {
                        requests.push(("resetOverride", json!({ "id": d.id, "role": r, "droit": def.key })));
                    }
                });
            }
            ui.end_row();
        }
    });
}

/// Jours en plus en cours de saisie (« * » = tout le groupe).
pub struct BonusDraft {
    email: String,
    jours: f64,
    motif: String,
}

/// Jours en plus : liste (retrait) et ajout (groupe entier ou une personne, motif obligatoire).
fn bonus(ui: &mut egui::Ui, d: &Detail, draft: &mut BonusDraft, requests: &mut Vec<(&'static str, Value)>) {
    ui.label(RichText::new("Jours en plus").strong());
    ui.label(RichText::new("Ajoutés au quota, consommés en premier. Affichés « +N » dans le compteur.").small().color(theme::TEXT_FAINT()));
    for b in &d.bonus {
        ui.horizontal(|ui| {
            let who = if b.email == "*" { "Tout le groupe".to_string() } else { b.email.clone() };
            ui.label(format!("+{} · {who}", crate::requests::days_label(b.jours)));
            ui.label(RichText::new(&b.motif).small().color(theme::TEXT_MUTED()));
            if ui.small_button("✕").on_hover_text("Retirer").clicked() {
                requests.push(("removeBonus", json!({ "id": d.id, "bonus": b.id })));
            }
        });
    }
    ui.horizontal(|ui| {
        let label = if draft.email == "*" { "Tout le groupe".to_string() } else { draft.email.clone() };
        egui::ComboBox::from_id_salt("bonus_who").selected_text(label).width(200.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut draft.email, "*".to_string(), "Tout le groupe");
            for m in &d.members {
                ui.selectable_value(&mut draft.email, m.email.clone(), &m.email);
            }
        });
        ui.add(egui::DragValue::new(&mut draft.jours).range(0.5..=365.0).speed(0.5).fixed_decimals(1).suffix(" j"));
        ui.add(egui::TextEdit::singleline(&mut draft.motif).hint_text("Motif (obligatoire)").desired_width(160.0));
        let ok = !draft.motif.trim().is_empty() && (draft.jours * 2.0).fract() == 0.0;
        if ui.add_enabled(ok, egui::Button::new("Ajouter")).clicked() {
            requests.push(("addBonus", json!({ "id": d.id, "email": draft.email, "jours": draft.jours, "motif": draft.motif.trim() })));
            draft.motif.clear();
        }
    });
}

/// Follow ups en cours d'édition : classes choisies, matières → corps (`""` = ignorée).
pub struct FollowDraft {
    promotions: Vec<Promotion>,
    corps: std::collections::BTreeMap<u32, (String, String)>,
    filter: String,
}

/// Section « Follow ups » (droit `choisir_matieres`) : classes HyperPlanning et matières suivies.
fn follow_ups(ui: &mut egui::Ui, d: &Detail, hpp: &mut Hpp, slot: &mut Option<FollowDraft>, requests: &mut Vec<(&'static str, Value)>) {
    overlay::section(ui, "Follow ups (HyperPlanning)");
    ui.label(RichText::new("Classes du projet et matières à suivre, rangées par corps de métier. Affichées dans le planning.").small().color(theme::TEXT_FAINT()));
    ui.add_space(6.0);
    if !hpp.available() {
        let why = hpp.access_error.clone().unwrap_or_else(|| "Connexion à HyperPlanning en cours…".into());
        ui.label(RichText::new(why).color(theme::TEXT_MUTED()));
        return;
    }
    let Some(cfg) = hpp.config(&d.id) else {
        ui.spinner();
        return;
    };
    let fu = slot.get_or_insert_with(|| FollowDraft {
        promotions: cfg.promotions.clone(),
        corps: cfg.matieres.iter().map(|m| (m.cle, (m.nom.clone(), m.corps.clone()))).collect(),
        filter: String::new(),
    });
    hpp.load_promotions();

    // Classes choisies.
    ui.label(RichText::new("Classes").strong());
    ui.horizontal_wrapped(|ui| {
        let mut remove = None;
        for (i, p) in fu.promotions.iter().enumerate() {
            if ui.small_button(format!("{}  ✕", p.nom)).on_hover_text("Retirer").clicked() {
                remove = Some(i);
            }
        }
        if let Some(i) = remove {
            fu.promotions.remove(i);
        }
        if fu.promotions.is_empty() {
            ui.label(RichText::new("Aucune classe choisie.").color(theme::TEXT_MUTED()));
        }
    });
    ui.add(egui::TextEdit::singleline(&mut fu.filter).hint_text("Chercher une classe (ex. M4-GA)").desired_width(260.0));
    match &hpp.promotions {
        Some(Ok(all)) if !fu.filter.trim().is_empty() => {
            let q = fu.filter.trim().to_lowercase();
            egui::ScrollArea::vertical().id_salt("fu_promos").max_height(140.0).show(ui, |ui| {
                for p in all.iter().filter(|p| p.nom.to_lowercase().contains(&q)) {
                    let mut on = fu.promotions.iter().any(|x| x.cle == p.cle);
                    if ui.checkbox(&mut on, &p.nom).changed() {
                        if on {
                            fu.promotions.push(p.clone());
                        } else {
                            fu.promotions.retain(|x| x.cle != p.cle);
                        }
                    }
                }
            });
        }
        Some(Err(e)) => {
            ui.label(RichText::new(e).small().color(theme::TODAY()));
        }
        None => {
            ui.spinner();
        }
        _ => {}
    }

    // Matières des classes choisies.
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Matières").strong());
        let can = !fu.promotions.is_empty() && !hpp.loading;
        if ui.add_enabled(can, egui::Button::new("Charger les matières de ces classes").small()).clicked() {
            hpp.load_matieres(fu.promotions.iter().map(|p| p.cle).collect());
        }
        if hpp.loading {
            ui.spinner();
        }
    });
    if let Some(Ok(list)) = &hpp.matieres {
        for m in list {
            fu.corps.entry(m.cle).or_insert_with(|| (m.nom.clone(), String::new()));
        }
    }
    if let Some(Err(e)) = &hpp.matieres {
        ui.label(RichText::new(e).small().color(theme::TODAY()));
    }
    if fu.corps.is_empty() {
        ui.label(RichText::new("Choisis des classes puis charge leurs matières.").color(theme::TEXT_MUTED()));
    }
    egui::ScrollArea::vertical().id_salt("fu_matieres").max_height(260.0).show(ui, |ui| {
        egui::Grid::new("fu_matieres_grid").num_columns(2).spacing([12.0, 4.0]).striped(true).show(ui, |ui| {
            let mut rows: Vec<(&u32, &mut (String, String))> = fu.corps.iter_mut().collect();
            rows.sort_by_key(|a| a.1.0.to_lowercase());
            for (cle, (nom, corps)) in rows {
                ui.label(nom.as_str());
                egui::ComboBox::from_id_salt(("fu_corps", *cle)).selected_text(corps_label(corps)).width(110.0).show_ui(ui, |ui| {
                    for c in ["", "prog", "art", "design"] {
                        ui.selectable_value(corps, c.to_string(), corps_label(c));
                    }
                });
                ui.end_row();
            }
        });
    });
    let suivies: Vec<Value> = fu.corps.iter().filter(|(_, (_, c))| !c.is_empty()).map(|(k, (n, c))| json!({ "cle": k, "nom": n, "corps": c })).collect();
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Enregistrer les Follow ups").clicked() {
            let promos: Vec<Value> = fu.promotions.iter().map(|p| json!({ "cle": p.cle, "nom": p.nom })).collect();
            requests.push(("setFollowConfig", json!({ "id": d.id, "promotions": promos, "matieres": suivies })));
        }
        ui.label(RichText::new(format!("{} matière(s) suivie(s)", suivies.len())).small().color(theme::TEXT_MUTED()));
    });
    if let Some(e) = &hpp.error {
        ui.label(RichText::new(e).small().color(theme::TODAY()));
    }
}
