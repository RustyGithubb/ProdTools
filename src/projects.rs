//! Projets : liste, projet ouvert, interrogation régulière du script et cache local.
//!
//! - Cache : `data/cache/projects_<compte>.json` (liste + détails), relu au lancement : la dernière
//!   version connue s'affiche tout de suite, même hors ligne.
//! - Interrogation toutes les [`POLL_EVERY`] : liste, et détail du projet ouvert.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::net::Net;
use crate::requests::Mine;

pub const POLL_EVERY: Duration = Duration::from_secs(60);
/// Clé de la réponse groupée d'ouverture d'un projet.
pub const OPEN_KEY: &str = "ouvrirProjet";

#[derive(Clone, Serialize, Deserialize)]
pub struct Summary {
    pub id: String,
    pub nom: String,
    /// Rôle dans le projet (`admin`, `lead`, `membre`) ; absent pour un Master non membre.
    pub role: Option<String>,
    pub mine: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct List {
    pub projects: Vec<Summary>,
    pub can_create: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub quota: Option<u32>,
    pub seuil: Option<u32>,
    pub form_conge_url: String,
    pub form_absence_url: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Member {
    pub email: String,
    pub role: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct RightDef {
    pub key: String,
    pub label: String,
    pub locked: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Override {
    pub role: String,
    pub droit: String,
    pub valeur: bool,
}

/// Grille des droits (envoyée seulement à qui peut la modifier).
#[derive(Clone, Serialize, Deserialize)]
pub struct Matrix {
    pub catalogue: Vec<RightDef>,
    pub defaults: HashMap<String, Vec<String>>,
    pub overrides: Vec<Override>,
}

impl Matrix {
    /// (valeur effective, surchargée ?) d'une case.
    pub fn cell(&self, role: &str, droit: &str) -> (bool, bool) {
        if let Some(o) = self.overrides.iter().find(|o| o.role == role && o.droit == droit) {
            return (o.valeur, true);
        }
        (self.defaults.get(role).is_some_and(|v| v.iter().any(|k| k == droit)), false)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub id: String,
    pub nom: String,
    pub my_role: Option<String>,
    pub master: bool,
    #[serde(default)]
    pub rights: Vec<String>,
    #[serde(default)]
    pub matrix: Option<Matrix>,
    pub options: Options,
    pub members: Vec<Member>,
    /// Jours en plus (seulement avec le droit `gerer_options`).
    #[serde(default)]
    pub bonus: Vec<Bonus>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Bonus {
    pub id: String,
    /// E-mail, ou « * » pour tout le groupe.
    pub email: String,
    pub jours: f64,
    pub motif: String,
    pub par: String,
    pub date: String,
}

impl Detail {
    pub fn can(&self, right: &str) -> bool {
        self.rights.iter().any(|r| r == right)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Cache {
    list: Option<List>,
    details: HashMap<String, Detail>,
    /// Mes demandes, par projet.
    #[serde(default)]
    mine: HashMap<String, Mine>,
}

/// Libellé d'un rôle de projet.
pub fn role_label(role: &str) -> &'static str {
    match role {
        "admin" => "Admin",
        "lead" => "Lead / Prod",
        _ => "Membre",
    }
}

pub struct Projects {
    cache: Cache,
    path: PathBuf,
    /// Projet ouvert.
    pub open: Option<String>,
    /// Dernière erreur du script (affichée discrètement).
    pub error: Option<String>,
    last_poll: Option<Instant>,
    /// Liste reçue au moins une fois depuis le lancement ?
    pub fresh: bool,
}

impl Projects {
    pub fn new(email: &str) -> Projects {
        let h = Sha256::digest(email.as_bytes());
        let path = PathBuf::from("data/cache").join(format!("projects_{:02x}{:02x}{:02x}{:02x}.json", h[0], h[1], h[2], h[3]));
        let cache = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Projects { cache, path, open: None, error: None, last_poll: None, fresh: false }
    }

    pub fn list(&self) -> Option<&List> {
        self.cache.list.as_ref()
    }

    pub fn detail(&self, id: &str) -> Option<&Detail> {
        self.cache.details.get(id)
    }

    fn save(&self) {
        let _ = std::fs::create_dir_all("data/cache");
        if let Ok(t) = serde_json::to_string(&self.cache) {
            let _ = std::fs::write(&self.path, t);
        }
    }

    /// Ouvre le projet `id` : détail, mes demandes et planning (`du` → `au`) en un seul appel
    /// (`ouvrirProjet`, clé [`OPEN_KEY`]) ; la réponse est répartie par [`Projects::handle_open`].
    pub fn open(&mut self, net: &Net, id: &str, du: &str, au: &str) {
        self.open = Some(id.to_string());
        net.request(OPEN_KEY, "ouvrirProjet", json!({ "id": id, "du": du, "au": au }));
    }

    /// Réponse de `ouvrirProjet` : garde le détail et mes demandes, renvoie la partie planning.
    pub fn handle_open(&mut self, result: &Result<Value, String>) -> Option<Result<Value, String>> {
        match result {
            Ok(v) => {
                self.handle("getProject", &Ok(v["detail"].clone()));
                self.handle("mesDemandes", &Ok(v["mine"].clone()));
                Some(Ok(v["planning"].clone()))
            }
            Err(e) => {
                self.error = Some(e.clone());
                None
            }
        }
    }

    /// Relit mes demandes dans le projet ouvert.
    pub fn refresh_mine(&self, net: &Net) {
        if let Some(id) = &self.open {
            net.background("mesDemandes", "mesDemandes", json!({ "id": id }));
        }
    }

    /// Mes demandes dans le projet `id` (dernière version connue).
    pub fn mine(&self, id: &str) -> Option<&Mine> {
        self.cache.mine.get(id)
    }

    /// Relance l'interrogation (immédiatement au premier appel, puis toutes les `POLL_EVERY`).
    pub fn tick(&mut self, net: &Net) {
        if self.last_poll.is_some_and(|t| t.elapsed() < POLL_EVERY) {
            return;
        }
        self.refresh(net);
    }

    pub fn refresh(&mut self, net: &Net) {
        self.last_poll = Some(Instant::now());
        net.background("listProjects", "listProjects", Value::Null);
        if let Some(id) = &self.open {
            net.background("getProject", "getProject", json!({ "id": id }));
        }
        self.refresh_mine(net);
    }

    /// Traite une réponse du script. Renvoie `true` si elle concernait les projets.
    pub fn handle(&mut self, key: &str, result: &Result<Value, String>) -> bool {
        match (key, result) {
            ("listProjects", Ok(v)) => match serde_json::from_value::<List>(v.clone()) {
                Ok(list) => {
                    self.cache.list = Some(list);
                    self.fresh = true;
                    self.error = None;
                    self.save();
                }
                Err(e) => self.error = Some(format!("Liste des projets illisible : {e}")),
            },
            ("getProject", Ok(v)) => match serde_json::from_value::<Detail>(v.clone()) {
                Ok(d) => {
                    self.cache.details.insert(d.id.clone(), d);
                    self.error = None;
                    self.save();
                }
                Err(e) => self.error = Some(format!("Projet illisible : {e}")),
            },
            ("mesDemandes", Ok(v)) => match serde_json::from_value::<Mine>(v.clone()) {
                Ok(m) => {
                    self.cache.mine.insert(m.projet.clone(), m);
                    self.save();
                }
                Err(e) => self.error = Some(format!("Demandes illisibles : {e}")),
            },
            ("listProjects" | "getProject" | "mesDemandes", Err(e)) => self.error = Some(e.clone()),
            _ => return false,
        }
        true
    }
}
