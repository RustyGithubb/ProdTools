//! Appels au script en arrière-plan.
//!
//! - `request(clé, action, data)` : action de l'utilisateur (file prioritaire).
//! - `background(clé, action, data)` : relecture automatique (file de fond). Si la même clé attend
//!   déjà, sa demande est remplacée (pas d'empilement des relectures).
//! - Résultats par `poll()`, avec leur clé.
//!
//! Performance : [`WORKERS`] fils en parallèle (un appel au script prend 1 à 3 s) ; une action de
//! l'utilisateur passe toujours avant les relectures. Ordre garanti par clé : deux appels de même
//! clé ne tournent jamais en même temps, une réponse ancienne n'écrase donc jamais une récente.
//!
//! Sécurité : inchangée. Le jeton d'identité est partagé sous verrou et renouvelé une seule fois
//! (le premier fil qui le trouve périmé), jamais écrit sur disque. Les fils s'arrêtent quand `Net`
//! est libéré (déconnexion).

use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

use eframe::egui;
use serde_json::Value;

use crate::backend;
use crate::google_auth::{self, Tokens};

/// Nombre d'appels simultanés au script.
const WORKERS: usize = 3;

struct Job {
    key: String,
    action: String,
    data: Value,
}

pub type Reply = (String, Result<Value, String>);

/// Files d'attente, partagées entre l'interface et les fils.
#[derive(Default)]
struct Queues {
    urgent: VecDeque<Job>,
    background: VecDeque<Job>,
    /// Clés en cours d'exécution (ordre par clé).
    running: HashSet<String>,
    closed: bool,
}

impl Queues {
    /// Prochain appel exécutable : file prioritaire d'abord, en sautant les clés déjà en cours.
    fn next(&mut self) -> Option<Job> {
        for q in [&mut self.urgent, &mut self.background] {
            if let Some(i) = q.iter().position(|j| !self.running.contains(&j.key)) {
                let job = q.remove(i)?;
                self.running.insert(job.key.clone());
                return Some(job);
            }
        }
        None
    }
}

struct Shared {
    queues: Mutex<Queues>,
    wake: Condvar,
    tokens: Mutex<Tokens>,
}

pub struct Net {
    shared: Arc<Shared>,
    rx: Receiver<Reply>,
    ctx: egui::Context,
}

impl Net {
    pub fn start(ctx: &egui::Context, tokens: Tokens) -> Net {
        let shared = Arc::new(Shared { queues: Mutex::new(Queues::default()), wake: Condvar::new(), tokens: Mutex::new(tokens) });
        let (done, rx) = channel::<Reply>();
        let agent = backend::agent();
        for _ in 0..WORKERS {
            let (shared, done, agent, ctx) = (shared.clone(), done.clone(), agent.clone(), ctx.clone());
            std::thread::spawn(move || worker(&shared, &done, &agent, &ctx));
        }
        Net { shared, rx, ctx: ctx.clone() }
    }

    /// Action de l'utilisateur : passe avant les relectures automatiques.
    pub fn request(&self, key: &str, action: &str, data: Value) {
        self.push(key, action, data, true);
    }

    /// Relecture automatique : remplace une demande de même clé encore en attente.
    pub fn background(&self, key: &str, action: &str, data: Value) {
        self.push(key, action, data, false);
    }

    fn push(&self, key: &str, action: &str, data: Value, urgent: bool) {
        let job = Job { key: key.to_string(), action: action.to_string(), data };
        let Ok(mut q) = self.shared.queues.lock() else { return };
        if urgent {
            q.urgent.push_back(job);
        } else if let Some(waiting) = q.background.iter_mut().find(|j| j.key == job.key) {
            *waiting = job;
        } else {
            q.background.push_back(job);
        }
        drop(q);
        self.shared.wake.notify_one();
    }

    /// Résultats arrivés depuis le dernier appel.
    pub fn poll(&self) -> Vec<Reply> {
        self.rx.try_iter().collect()
    }

    /// Contexte egui (pour réveiller l'interface depuis un autre fil).
    pub fn ctx(&self) -> &egui::Context {
        &self.ctx
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        if let Ok(mut q) = self.shared.queues.lock() {
            q.closed = true;
        }
        self.shared.wake.notify_all();
    }
}

/// Boucle d'un fil : attend un appel, l'exécute, renvoie le résultat.
fn worker(shared: &Shared, done: &Sender<Reply>, agent: &ureq::Agent, ctx: &egui::Context) {
    loop {
        let job = {
            let Ok(mut q) = shared.queues.lock() else { return };
            loop {
                if q.closed {
                    return;
                }
                if let Some(job) = q.next() {
                    break job;
                }
                q = match shared.wake.wait(q) {
                    Ok(q) => q,
                    Err(_) => return,
                };
            }
        };
        let result = id_token(shared, agent).and_then(|t| backend::call(agent, &t, &job.action, job.data));
        // Clé libérée : un appel de même clé en attente peut partir.
        if let Ok(mut q) = shared.queues.lock() {
            q.running.remove(&job.key);
        }
        shared.wake.notify_all();
        if done.send((job.key, result)).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// Jeton d'identité valide ; renouvelé sous verrou (les autres fils attendent le nouveau).
fn id_token(shared: &Shared, agent: &ureq::Agent) -> Result<String, String> {
    let mut tokens = shared.tokens.lock().map_err(|_| "Jeton indisponible.".to_string())?;
    if tokens.stale() {
        let cfg = google_auth::Config::embedded();
        *tokens = google_auth::refresh(agent, &cfg, &tokens.refresh)?;
    }
    Ok(tokens.id_token.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(key: &str) -> Job {
        Job { key: key.into(), action: String::new(), data: Value::Null }
    }

    #[test]
    fn urgent_first_and_one_call_per_key() {
        let mut q = Queues::default();
        q.background.push_back(job("planning"));
        q.urgent.push_back(job("traiter"));
        q.urgent.push_back(job("traiter"));
        assert_eq!(q.next().unwrap().key, "traiter");
        // Le second « traiter » attend la fin du premier : la relecture passe.
        assert_eq!(q.next().unwrap().key, "planning");
        assert!(q.next().is_none());
        q.running.remove("traiter");
        assert_eq!(q.next().unwrap().key, "traiter");
    }
}
