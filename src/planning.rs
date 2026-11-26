//! Données du tableau de bord : planning de 2 semaines (jours ouvrés), absents du jour.
//! Relu à l'ouverture, à chaque changement de période, après un dépôt ou une décision, et toutes les 60 s.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use chrono::{Datelike, Duration as Days, Local, NaiveDate};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::net::Net;

pub const KEY: &str = "planning";
const RELOAD_EVERY: Duration = Duration::from_secs(60);

#[derive(Clone, Deserialize)]
pub struct Person {
    pub email: String,
    pub nom: String,
    pub photo: String,
}

#[derive(Clone, Deserialize)]
pub struct Event {
    pub email: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub debut: String,
    pub fin: String,
    pub demi: String,
    pub statut: String,
}

#[derive(Clone, Deserialize)]
pub struct Absent {
    #[serde(flatten)]
    pub event: Event,
    pub nom: String,
    pub photo: String,
}

#[derive(Clone, Deserialize)]
pub struct Data {
    pub projet: String,
    pub du: String,
    pub today: String,
    pub members: Vec<Person>,
    pub events: Vec<Event>,
    pub absents: Vec<Absent>,
    pub feries: Vec<String>,
    /// Séances HyperPlanning des matières suivies.
    #[serde(default)]
    pub followups: Vec<FollowUp>,
    /// Index calculé une fois à la réception (voir [`Data::build_index`]).
    #[serde(skip)]
    index: Index,
}

/// Performance : la grille lisait toutes les séances et tous les événements pour chaque case, à
/// chaque image. Cet index les range une fois pour toutes, à la réception des données.
#[derive(Clone, Default)]
struct Index {
    /// corps → jour (« AAAA-MM-JJ ») → séances triées par heure (positions dans `followups`).
    followups: HashMap<String, HashMap<String, Vec<usize>>>,
    /// jour (« AAAA-MM-JJ ») → événements qui le couvrent (positions dans `events`).
    events: HashMap<String, Vec<usize>>,
}

impl Data {
    /// Range séances et événements ; à appeler après la désérialisation.
    fn build_index(&mut self) {
        let mut index = Index::default();
        let mut order: Vec<usize> = (0..self.followups.len()).collect();
        order.sort_by(|&a, &b| self.followups[a].debut.cmp(&self.followups[b].debut));
        for i in order {
            let f = &self.followups[i];
            let day = f.debut.get(..10).unwrap_or_default().to_string();
            index.followups.entry(f.corps.clone()).or_default().entry(day).or_default().push(i);
        }
        // Chaque événement est rangé sous chacun de ses jours, limités aux 14 jours chargés.
        let parse = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
        if let Some(first) = parse(&self.du) {
            let last = first + Days::days(13);
            for (i, e) in self.events.iter().enumerate() {
                let (Some(debut), Some(fin)) = (parse(&e.debut), parse(&e.fin)) else { continue };
                let mut d = debut.max(first);
                while d <= fin.min(last) {
                    index.events.entry(d.format("%Y-%m-%d").to_string()).or_default().push(i);
                    d += Days::days(1);
                }
            }
        }
        self.index = index;
    }

    /// Séances du corps `corps` le jour `day`, triées par heure.
    pub fn followups_on<'a>(&'a self, corps: &str, day: &str) -> impl Iterator<Item = &'a FollowUp> + 'a {
        let idx = self.index.followups.get(corps).and_then(|d| d.get(day)).map(Vec::as_slice).unwrap_or(&[]);
        idx.iter().map(|&i| &self.followups[i])
    }

    /// Événements (congés, absences) qui couvrent le jour `day`.
    pub fn events_on<'a>(&'a self, day: &str) -> impl Iterator<Item = &'a Event> + 'a {
        let idx = self.index.events.get(day).map(Vec::as_slice).unwrap_or(&[]);
        idx.iter().map(|&i| &self.events[i])
    }
}

#[derive(Clone, Deserialize)]
pub struct FollowUp {
    /// « AAAA-MM-JJTHH:MM ».
    pub debut: String,
    pub minutes: u32,
    pub matiere: String,
    /// `prog`, `art`, `design`.
    pub corps: String,
    pub salles: String,
    pub enseignants: String,
}

impl Event {
    /// Validé (barre pleine) ou en attente (barre hachurée) ?
    pub fn confirmed(&self) -> bool {
        matches!(self.statut.as_str(), "acceptee" | "connue" | "a_justifier" | "justifiee")
    }
}

#[derive(Default)]
pub struct Planning {
    project: Option<String>,
    /// Décalage en semaines par rapport à la semaine en cours.
    pub offset: i64,
    pub data: Option<Data>,
    last_load: Option<Instant>,
    pub error: Option<String>,
}

/// Les 10 jours ouvrés affichés (lundi de la semaine visée → vendredi de la suivante).
pub fn days(offset: i64) -> Vec<NaiveDate> {
    let today = Local::now().date_naive();
    let monday = today - Days::days(today.weekday().num_days_from_monday() as i64) + Days::weeks(offset);
    (0..14).map(|i| monday + Days::days(i)).filter(|d| d.weekday().num_days_from_monday() < 5).collect()
}

impl Planning {
    /// À chaque image : (re)charge si besoin pour le projet `id`.
    pub fn tick(&mut self, net: &Net, id: &str) {
        if self.project.as_deref() != Some(id) {
            *self = Planning { project: Some(id.to_string()), ..Default::default() };
        }
        if self.last_load.is_none_or(|t| t.elapsed() >= RELOAD_EVERY) {
            self.load(net);
        }
    }

    /// Ouverture du projet `id` : le planning de la semaine en cours arrive avec `ouvrirProjet`
    /// (voir `Projects::open`) ; pas de relecture séparée avant [`RELOAD_EVERY`].
    pub fn expect(&mut self, id: &str) {
        *self = Planning { project: Some(id.to_string()), last_load: Some(Instant::now()), ..Default::default() };
    }

    /// Relit au prochain `tick` (après un dépôt, une décision…).
    pub fn invalidate(&mut self) {
        self.last_load = None;
    }

    pub fn shift(&mut self, net: &Net, weeks: i64) {
        self.offset = if weeks == 0 { 0 } else { self.offset + weeks };
        self.load(net);
    }

    fn load(&mut self, net: &Net) {
        let Some(id) = &self.project else { return };
        self.last_load = Some(Instant::now());
        let d = days(self.offset);
        let (du, au) = (d[0], d[d.len() - 1]);
        net.background(KEY, "planning", json!({ "id": id, "du": du.format("%Y-%m-%d").to_string(), "au": au.format("%Y-%m-%d").to_string() }));
    }

    pub fn handle(&mut self, result: &Result<Value, String>) {
        match result {
            Ok(v) => match serde_json::from_value::<Data>(v.clone()) {
                // Réponse d'un autre projet ou d'une autre période (changement rapide) : ignorée.
                Ok(data) if Some(&data.projet) == self.project.as_ref() && data.du == days(self.offset)[0].format("%Y-%m-%d").to_string() => {
                    let mut data = data;
                    data.build_index();
                    self.data = Some(data);
                    self.error = None;
                }
                Ok(_) => {}
                Err(e) => self.error = Some(format!("Planning illisible : {e}")),
            },
            Err(e) => self.error = Some(e.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_sorts_followups_and_groups_events() {
        let v = json!({
            "projet": "p", "du": "2026-11-23", "today": "2026-11-25", "members": [], "absents": [], "feries": [],
            "events": [
                { "email": "a@x", "type": "conge", "debut": "2026-11-23", "fin": "2026-11-24", "demi": "", "statut": "acceptee" },
                { "email": "b@x", "type": "absence", "debut": "2026-11-25", "fin": "2026-11-25", "demi": "", "statut": "connue" }
            ],
            "followups": [
                { "debut": "2026-11-23T14:00", "minutes": 60, "matiere": "B", "corps": "art", "salles": "", "enseignants": "" },
                { "debut": "2026-11-23T09:00", "minutes": 60, "matiere": "A", "corps": "art", "salles": "", "enseignants": "" }
            ]
        });
        let mut d: Data = serde_json::from_value(v).unwrap();
        d.build_index();
        let art: Vec<&str> = d.followups_on("art", "2026-11-23").map(|f| f.matiere.as_str()).collect();
        assert_eq!(art, ["A", "B"]);
        assert_eq!(d.followups_on("prog", "2026-11-23").count(), 0);
        // Congé du 23 au 24 : rangé sous les deux jours.
        assert_eq!(d.events_on("2026-11-24").count(), 1);
        assert_eq!(d.events_on("2026-11-25").count(), 1);
    }
}
