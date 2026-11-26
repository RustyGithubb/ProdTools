//! Demandes (congés, absences) telles que renvoyées par le script (`mesDemandes`).

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub id: String,
    /// `conge` ou `absence`.
    #[serde(rename = "type")]
    pub kind: String,
    pub email: String,
    /// « AAAA-MM-JJ ».
    pub debut: String,
    pub fin: String,
    /// `journee`, `matin`, `apres_midi`.
    pub demi: String,
    pub motif: String,
    pub statut: String,
    /// `app`, `form`, `admin`.
    pub source: String,
    pub jours: f64,
    #[serde(default)]
    pub justif_nom: String,
    #[serde(default)]
    pub commentaire: String,
}

/// Mes demandes dans un projet + compteur de congés.
#[derive(Clone, Serialize, Deserialize)]
pub struct Mine {
    pub projet: String,
    pub demandes: Vec<Request>,
    pub quota: Option<f64>,
    pub restant: Option<f64>,
    #[serde(default)]
    pub compteur: Option<Compteur>,
}

impl Request {
    /// Absence pour laquelle on peut (encore) déposer un justificatif.
    pub fn justifiable(&self) -> bool {
        self.kind == "absence" && self.statut != "justifiee"
    }
}

pub fn kind_label(kind: &str) -> &'static str {
    if kind == "conge" { "Congé" } else { "Absence" }
}

pub fn status_label(statut: &str) -> &'static str {
    match statut {
        "deposee" => "En attente",
        "acceptee" => "Accepté",
        "refusee" => "Refusé",
        "signalee" => "Signalée",
        "connue" => "Connue",
        "a_justifier" => "À justifier",
        "justifiee" => "Justifiée",
        _ => "—",
    }
}

/// « 27/11 » ou « 27/11 → 30/11 » (+ demi-journée).
pub fn period_label(r: &Request) -> String {
    let short = |d: &str| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").map(|d| d.format("%d/%m/%y").to_string()).unwrap_or_else(|_| d.to_string());
    let base = if r.debut == r.fin { short(&r.debut) } else { format!("{} → {}", short(&r.debut), short(&r.fin)) };
    match r.demi.as_str() {
        "matin" => format!("{base} (matin)"),
        "apres_midi" => format!("{base} (après-midi)"),
        _ => base,
    }
}

/// « 2 j » / « 0,5 j ».
pub fn days_label(n: f64) -> String {
    let s = if n.fract() == 0.0 { format!("{n:.0}") } else { format!("{n:.1}").replace('.', ",") };
    format!("{s} j")
}

/// Jours en plus accordés (groupe entier ou personne).
#[derive(Clone, Serialize, Deserialize)]
pub struct BonusDetail {
    pub jours: f64,
    pub motif: String,
    pub groupe: bool,
    pub date: String,
}

/// Compteur de congés : les jours en plus sont consommés en premier.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Compteur {
    pub quota: f64,
    pub bonus: f64,
    pub pris: f64,
    pub restant: f64,
    pub restant_base: f64,
    pub restant_bonus: f64,
    pub bonus_details: Vec<BonusDetail>,
}
