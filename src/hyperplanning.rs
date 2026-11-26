//! HyperPlanning (service web SOAP, compte dédié ProdTools) — **lecture seule**.
//!
//! - Accès (adresse, identifiant, mot de passe) reçu du script (`getHppAccess`), gardé en mémoire.
//! - Client SOAP repris de WorkTable (`hyperplanning/soap.rs`) : toute opération d'écriture est refusée.
//! - Fil d'arrière-plan : liste des classes, matières de classes, séances d'une période.
//! - Séances d'une classe : `CoursPromotionEntre2Dates` → cours placés → `DetailDesSeancesPlaceesTableauDeCours`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use base64::Engine;
use chrono::{Duration as Days, Local, NaiveDate};
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const NS: &str = "http://www.indexeducation.com/frahtm/HpSvcW.html";
const ACTION: &str = "urn:HpSvcW2022";
/// Préfixes des opérations qui modifient la base : refusées avant l'envoi.
const WRITE_PREFIXES: &[&str] =
    &["Ajouter", "Creer", "Modifier", "Supprimer", "Placer", "Deplacer", "Affecter", "Retirer", "Desaffecter", "Set", "Importer", "Annuler", "Valider", "Reserver"];
/// Délai minimal entre deux récupérations de la même période d'un projet.
pub const SYNC_EVERY: Duration = Duration::from_secs(3600);

#[derive(Clone, Deserialize)]
pub struct Access {
    pub url: String,
    pub login: String,
    pub password: String,
}

/// Classe (promotion) HyperPlanning.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Promotion {
    pub cle: u32,
    pub nom: String,
}

/// Matière suivie et son corps de métier (`prog`, `art`, `design`).
#[derive(Clone, Serialize, Deserialize)]
pub struct Matiere {
    pub cle: u32,
    pub nom: String,
    #[serde(default)]
    pub corps: String,
}

/// Configuration des Follow ups d'un projet (onglet FollowUps_config).
#[derive(Clone, Default, Deserialize)]
pub struct FollowConfig {
    pub promotions: Vec<Promotion>,
    pub matieres: Vec<Matiere>,
}

pub fn corps_label(c: &str) -> &'static str {
    match c {
        "prog" => "Prog",
        "art" => "Art",
        "design" => "Design",
        _ => "Ignorée",
    }
}

// --- Client SOAP ----------------------------------------------------------------------------

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn arg_list<T: ToString>(item: &str, values: &[T]) -> String {
    values.iter().map(|v| format!("<hp:{item}>{}</hp:{item}>", escape(&v.to_string()))).collect()
}

/// Contenu texte de tous les éléments de nom local `local` (préfixe ignoré), dans l'ordre.
fn elements(xml: &str, local: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        rest = &rest[lt + 1..];
        let end = rest.find(['>', ' ', '/', '\t', '\r', '\n']).unwrap_or(rest.len());
        let name = &rest[..end];
        let bare = name.rsplit(':').next().unwrap_or(name);
        if bare != local || name.starts_with('/') {
            continue;
        }
        let Some(gt) = rest.find('>') else { break };
        if rest[..gt].ends_with('/') {
            out.push(String::new());
            rest = &rest[gt + 1..];
            continue;
        }
        let body = &rest[gt + 1..];
        let close = format!("</{name}>");
        let Some(c) = body.find(&close) else { break };
        out.push(unescape(&body[..c]));
        rest = &body[c + close.len()..];
    }
    out
}

fn keys(xml: &str, item: &str) -> Vec<u32> {
    elements(xml, item).iter().filter_map(|k| k.trim().parse().ok()).collect()
}

struct Client {
    base: String,
    auth: String,
    agent: ureq::Agent,
}

impl Client {
    fn new(a: &Access) -> Client {
        let mut base = a.url.trim().trim_end_matches('/').to_string();
        if let Some(i) = base.find("/hpsw") {
            base.truncate(i + "/hpsw".len());
        } else {
            base.push_str("/hpsw");
        }
        let token = base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", a.login, a.password));
        let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout(Duration::from_secs(120)).build();
        Client { base, auth: format!("Basic {token}"), agent }
    }

    fn call(&self, iface: &str, op: &str, params: &[(&str, String)]) -> Result<String, String> {
        if WRITE_PREFIXES.iter().any(|p| op.starts_with(p)) {
            return Err(format!("Opération d'écriture refusée : {op}"));
        }
        let args: String = params.iter().map(|(n, v)| format!("<{n}>{v}</{n}>")).collect();
        let body = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><soap:Envelope xmlns:soap="http://www.w3.org/2003/05/soap-envelope" xmlns:hp="{NS}"><soap:Body><hp:{op}>{args}</hp:{op}></soap:Body></soap:Envelope>"#
        );
        let ct = format!(r#"application/soap+xml; charset=utf-8; action="{ACTION}:IHpSvcW{iface}#{op}""#);
        let fault = |xml: &str| {
            xml.contains("Fault").then(|| {
                elements(xml, "Text").into_iter().chain(elements(xml, "faultstring")).find(|t| !t.trim().is_empty()).unwrap_or_else(|| "Erreur du serveur HyperPlanning".into())
            })
        };
        match self.agent.post(&format!("{}/{iface}", self.base)).set("Content-Type", &ct).set("Authorization", &self.auth).send_string(&body) {
            Ok(r) => {
                let text = r.into_string().map_err(|e| e.to_string())?;
                fault(&text).map_or(Ok(text), Err)
            }
            Err(ureq::Error::Status(401, _)) => Err("HyperPlanning : identifiants non transmis (401)".into()),
            Err(ureq::Error::Status(403, _)) => Err("HyperPlanning : identifiant ou mot de passe refusé (403)".into()),
            Err(ureq::Error::Status(code, r)) => Err(fault(&r.into_string().unwrap_or_default()).unwrap_or_else(|| format!("HyperPlanning : erreur HTTP {code}"))),
            Err(ureq::Error::Transport(_)) => Err("HyperPlanning injoignable (hors du réseau de l'école ?)".into()),
        }
    }

    /// Noms de `ks` via une opération `…TableauDe…` renvoyant des `string`.
    fn names(&self, iface: &str, op: &str, item: &str, ks: &[u32]) -> Result<BTreeMap<u32, String>, String> {
        if ks.is_empty() {
            return Ok(BTreeMap::new());
        }
        let ns = elements(&self.call(iface, op, &[("ATableau", arg_list(item, ks))])?, "string");
        Ok(ks.iter().copied().zip(ns).collect())
    }

    fn version(&self) -> Result<String, String> {
        elements(&self.call("Admin", "Version", &[])?, "return").into_iter().next().ok_or_else(|| "Réponse inattendue".into())
    }

    fn promotions(&self) -> Result<Vec<Promotion>, String> {
        const P: &str = "THpSvcWClePromotion";
        let ks = keys(&self.call("Promotions", "ToutesLesPromotions", &[])?, P);
        let mut out: Vec<Promotion> = self.names("Promotions", "NomsTableauDePromotions", P, &ks)?.into_iter().map(|(cle, nom)| Promotion { cle, nom }).collect();
        out.sort_by_key(|a| a.nom.to_lowercase());
        Ok(out)
    }

    /// Séances placées des classes `promos` entre deux dates incluses.
    fn seances(&self, promos: &[u32], du: NaiveDate, au: NaiveDate) -> Result<Vec<Seance>, String> {
        const C: &str = "THpSvcWCleCours";
        let (d1, d2) = (du.format("%Y-%m-%d").to_string(), au.format("%Y-%m-%d").to_string());
        let mut cours = BTreeSet::new();
        for p in promos {
            cours.extend(keys(&self.call("Promotions", "CoursPromotionEntre2Dates", &[("APromotion", p.to_string()), ("ADate1", d1.clone()), ("ADate2", d2.clone())])?, C));
        }
        let cours: Vec<u32> = cours.into_iter().collect();
        let mut out = Vec::new();
        for chunk in cours.chunks(500) {
            let placed = keys(&self.call("Cours", "RestreindreTableauDeCoursAuxCoursPlaces", &[("ATableau", arg_list(C, chunk))])?, C);
            if placed.is_empty() {
                continue;
            }
            let body = self.call("Cours", "DetailDesSeancesPlaceesTableauDeCours", &[("ATableau", arg_list(C, &placed))])?;
            for x in elements(&body, "THpSvcWTypeSeance") {
                let one = |tag: &str| elements(&x, tag).into_iter().next().unwrap_or_default();
                let start = one("JourEtHeureDebut");
                let Some(debut) = start.trim().get(..16) else { continue };
                if debut[..10] < *d1 || debut[..10] > *d2 {
                    continue;
                }
                let days: f64 = one("Duree").trim().parse().unwrap_or(0.0);
                let s = Seance {
                    cours: one("Cours").trim().parse().unwrap_or(0),
                    matiere: one("Matiere").trim().parse().unwrap_or(0),
                    debut: debut.to_string(),
                    minutes: (days * 1440.0).round().max(0.0) as u32,
                    salles: keys(&x, "THpSvcWCleSalle"),
                    enseignants: keys(&x, "THpSvcWCleEnseignant"),
                };
                if !out.contains(&s) {
                    out.push(s);
                }
            }
        }
        Ok(out)
    }

    /// Matières enseignées aux classes `promos` (de 2 mois avant à 10 mois après aujourd'hui).
    fn matieres(&self, promos: &[u32]) -> Result<Vec<Matiere>, String> {
        let today = Local::now().date_naive();
        let seances = self.seances(promos, today - Days::days(60), today + Days::days(300))?;
        let ks: Vec<u32> = seances.iter().map(|s| s.matiere).collect::<BTreeSet<_>>().into_iter().collect();
        let mut out: Vec<Matiere> =
            self.names("Matieres", "LibellesTableauDeMatieres", "THpSvcWCleMatiere", &ks)?.into_iter().map(|(cle, nom)| Matiere { cle, nom, corps: String::new() }).collect();
        out.sort_by_key(|a| a.nom.to_lowercase());
        Ok(out)
    }

    /// Séances des matières suivies, prêtes à envoyer au script (`pushFollowUps`).
    fn follow_ups(&self, cfg: &FollowConfig, du: NaiveDate, au: NaiveDate) -> Result<Vec<Value>, String> {
        let promos: Vec<u32> = cfg.promotions.iter().map(|p| p.cle).collect();
        let suivies: HashMap<u32, &Matiere> = cfg.matieres.iter().map(|m| (m.cle, m)).collect();
        let seances: Vec<Seance> = self.seances(&promos, du, au)?.into_iter().filter(|s| suivies.contains_key(&s.matiere)).collect();
        let salles_k: Vec<u32> = seances.iter().flat_map(|s| s.salles.clone()).collect::<BTreeSet<_>>().into_iter().collect();
        let ens_k: Vec<u32> = seances.iter().flat_map(|s| s.enseignants.clone()).collect::<BTreeSet<_>>().into_iter().collect();
        let salles = self.names("Salles", "NomsTableauDeSalles", "THpSvcWCleSalle", &salles_k)?;
        let noms = self.names("Enseignants", "NomsTableauDEnseignants", "THpSvcWCleEnseignant", &ens_k)?;
        let prenoms = self.names("Enseignants", "PrenomsTableauDEnseignants", "THpSvcWCleEnseignant", &ens_k)?;
        let join = |ks: &[u32], f: &dyn Fn(u32) -> String| ks.iter().map(|k| f(*k)).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        Ok(seances
            .iter()
            .map(|s| {
                let m = suivies[&s.matiere];
                json!({
                    "debut": s.debut,
                    "minutes": s.minutes,
                    "matiere": m.nom,
                    "corps": m.corps,
                    "salles": join(&s.salles, &|k| salles.get(&k).cloned().unwrap_or_default()),
                    "enseignants": join(&s.enseignants, &|k| format!("{} {}", prenoms.get(&k).map(String::as_str).unwrap_or(""), noms.get(&k).map(String::as_str).unwrap_or("")).trim().to_string()),
                    "cours": s.cours,
                })
            })
            .collect())
    }
}

#[derive(PartialEq)]
struct Seance {
    cours: u32,
    matiere: u32,
    /// « AAAA-MM-JJTHH:MM ».
    debut: String,
    minutes: u32,
    salles: Vec<u32>,
    enseignants: Vec<u32>,
}

// --- Fil d'arrière-plan et état ---------------------------------------------------------------

enum Job {
    Test,
    Promotions,
    Matieres(Vec<u32>),
    Sync { project: String, du: NaiveDate, au: NaiveDate, cfg: FollowConfig },
}

enum Done {
    Test(Result<String, String>),
    Promotions(Result<Vec<Promotion>, String>),
    Matieres(Result<Vec<Matiere>, String>),
    Sync { project: String, du: NaiveDate, au: NaiveDate, result: Result<Vec<Value>, String> },
}

/// Séances prêtes à envoyer au script pour un projet et une période.
pub struct Push {
    pub project: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub seances: Vec<Value>,
}

#[derive(Default)]
pub struct Hpp {
    tx: Option<Sender<Job>>,
    rx: Option<Receiver<Done>>,
    /// Accès indisponible (non configuré, pas membre…).
    pub access_error: Option<String>,
    /// Dernière erreur HyperPlanning (réseau, identifiants…).
    pub error: Option<String>,
    pub test: Option<Result<String, String>>,
    pub promotions: Option<Result<Vec<Promotion>, String>>,
    pub matieres: Option<Result<Vec<Matiere>, String>>,
    /// Une liste (classes / matières) est en cours de chargement.
    pub loading: bool,
    configs: HashMap<String, FollowConfig>,
    config_requested: BTreeSet<String>,
    last_sync: HashMap<(String, NaiveDate), Instant>,
}

impl Hpp {
    pub fn available(&self) -> bool {
        self.tx.is_some()
    }

    /// Accès reçu du script : (re)démarre le fil d'arrière-plan.
    pub fn set_access(&mut self, ctx: &egui::Context, access: Access) {
        let (tx, jobs) = channel::<Job>();
        let (done, rx) = channel::<Done>();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let c = Client::new(&access);
            for job in jobs {
                let d = match job {
                    Job::Test => Done::Test(c.version()),
                    Job::Promotions => Done::Promotions(c.promotions()),
                    Job::Matieres(p) => Done::Matieres(c.matieres(&p)),
                    Job::Sync { project, du, au, cfg } => Done::Sync { result: c.follow_ups(&cfg, du, au), project, du, au },
                };
                if done.send(d).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        self.tx = Some(tx);
        self.rx = Some(rx);
        self.access_error = None;
        self.error = None;
        self.last_sync.clear();
    }

    pub fn set_access_error(&mut self, e: String) {
        self.tx = None;
        self.rx = None;
        self.access_error = Some(e);
    }

    fn send(&self, job: Job) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(job);
        }
    }

    pub fn test(&mut self) {
        self.test = None;
        self.send(Job::Test);
    }

    pub fn load_promotions(&mut self) {
        if self.promotions.is_none() && self.available() && !self.loading {
            self.loading = true;
            self.send(Job::Promotions);
        }
    }

    pub fn load_matieres(&mut self, promos: Vec<u32>) {
        self.matieres = None;
        self.loading = true;
        self.send(Job::Matieres(promos));
    }

    // Configuration des projets (relue depuis le script).

    pub fn config(&self, id: &str) -> Option<&FollowConfig> {
        self.configs.get(id)
    }

    /// Demande la configuration du projet `id` au script (une fois).
    pub fn ensure_config(&mut self, net: &crate::net::Net, id: &str) {
        if !self.configs.contains_key(id) && self.config_requested.insert(id.to_string()) {
            net.background("followConfig", "getFollowConfig", json!({ "id": id }));
        }
    }

    /// Configuration modifiée : relue, et séances récupérées de nouveau.
    pub fn invalidate_config(&mut self, id: &str) {
        self.configs.remove(id);
        self.config_requested.remove(id);
        self.last_sync.retain(|(p, _), _| p != id);
    }

    pub fn set_config(&mut self, v: &Value) {
        #[derive(Deserialize)]
        struct WithId {
            projet: String,
            #[serde(flatten)]
            cfg: FollowConfig,
        }
        if let Ok(w) = serde_json::from_value::<WithId>(v.clone()) {
            self.configs.insert(w.projet, w.cfg);
        }
    }

    /// Récupère les séances de la période si besoin (au plus une fois par heure et par période).
    pub fn maybe_sync(&mut self, id: &str, du: NaiveDate, au: NaiveDate) {
        let Some(cfg) = self.configs.get(id) else { return };
        if !self.available() || cfg.promotions.is_empty() || cfg.matieres.is_empty() {
            return;
        }
        let key = (id.to_string(), du);
        if self.last_sync.get(&key).is_some_and(|t| t.elapsed() < SYNC_EVERY) {
            return;
        }
        self.last_sync.insert(key, Instant::now());
        self.send(Job::Sync { project: id.to_string(), du, au, cfg: cfg.clone() });
    }

    /// Résultats du fil : renvoie les séances à envoyer au script.
    pub fn poll(&mut self) -> Vec<Push> {
        let mut out = Vec::new();
        let Some(rx) = &self.rx else { return out };
        for d in rx.try_iter().collect::<Vec<_>>() {
            match d {
                Done::Test(r) => self.test = Some(r),
                Done::Promotions(r) => {
                    self.loading = false;
                    self.promotions = Some(r);
                }
                Done::Matieres(r) => {
                    self.loading = false;
                    self.matieres = Some(r);
                }
                Done::Sync { project, du, au, result } => match result {
                    Ok(seances) => {
                        self.error = None;
                        out.push(Push { project, du, au, seances });
                    }
                    Err(e) => {
                        // Nouvel essai au prochain passage (réseau revenu…).
                        self.last_sync.remove(&(project, du));
                        self.error = Some(e);
                    }
                },
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elements_and_writes() {
        let r = r#"<env:Envelope><env:Body><ns1:Rep><return><ns2:THpSvcWCleCours>3</ns2:THpSvcWCleCours><ns2:THpSvcWCleCours/><THpSvcWCleCours>R&amp;D</THpSvcWCleCours></return></ns1:Rep></env:Body></env:Envelope>"#;
        assert_eq!(elements(r, "THpSvcWCleCours"), vec!["3", "", "R&D"]);
        assert_eq!(keys(r, "THpSvcWCleCours"), vec![3]);
        let c = Client::new(&Access { url: "http://localhost:1/hpsw".into(), login: "x".into(), password: "y".into() });
        assert!(c.call("Cours", "ModifierCours", &[]).unwrap_err().contains("écriture refusée"));
    }

    /// Essai réel (réseau de l'école + `data/hpp.json`) : `cargo test -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_m4_ga() {
        let a: Access = serde_json::from_str(&std::fs::read_to_string("data/hpp.json").expect("data/hpp.json")).unwrap();
        let c = Client::new(&a);
        println!("Version : {}", c.version().unwrap());
        let promos = c.promotions().unwrap();
        let ga = promos.iter().find(|p| p.nom == "M4-GA").expect("M4-GA");
        let today = Local::now().date_naive();
        let s = c.seances(&[ga.cle], today, today + Days::days(13)).unwrap();
        let mats = c.matieres(&[ga.cle]).unwrap();
        println!("{} classes ; M4-GA : {} séances sur 2 semaines, {} matières dans l'année", promos.len(), s.len(), mats.len());
        let cfg = FollowConfig { promotions: vec![ga.clone()], matieres: mats.iter().take(3).map(|m| Matiere { corps: "art".into(), ..m.clone() }).collect() };
        let fu = c.follow_ups(&cfg, today, today + Days::days(13)).unwrap();
        println!("Follow ups (3 premières matières) : {} séances ; exemple : {}", fu.len(), fu.first().map(|v| v.to_string()).unwrap_or_default());
    }
}
