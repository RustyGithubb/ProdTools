//! Session de l'utilisateur : connexion Google + `whoami`, en arrière-plan.
//!
//! Au lancement : jeton de rafraîchissement présent → reconnexion silencieuse ; sinon écran de connexion.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui;

use crate::backend::{self, Whoami};
use crate::google_auth::{self, Config, Tokens};

pub enum State {
    /// Reconnexion silencieuse ou connexion navigateur en cours.
    Connecting,
    /// Pas de session (message d'erreur éventuel de la dernière tentative).
    LoggedOut(Option<String>),
    Connected {
        me: Whoami,
        tokens: Tokens,
    },
}

type Outcome = Result<(Tokens, Whoami), String>;

pub struct Session {
    pub state: State,
    rx: Option<Receiver<Outcome>>,
    ctx: egui::Context,
}

impl Session {
    pub fn new(ctx: &egui::Context) -> Session {
        let mut s = Session { state: State::LoggedOut(None), rx: None, ctx: ctx.clone() };
        if google_auth::stored_refresh_token().is_some() {
            s.start(false);
        }
        s
    }

    /// Ouvre le navigateur pour se connecter.
    pub fn login(&mut self) {
        self.start(true);
    }

    pub fn logout(&mut self) {
        google_auth::forget_refresh_token();
        self.rx = None;
        self.state = State::LoggedOut(None);
    }

    fn start(&mut self, interactive: bool) {
        let cfg = match Config::load() {
            Ok(c) => c,
            Err(e) => {
                self.state = State::LoggedOut(Some(e));
                return;
            }
        };
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let agent = backend::agent();
            let outcome = (|| {
                let tokens = match (interactive, google_auth::stored_refresh_token()) {
                    (false, Some(r)) => google_auth::refresh(&agent, &cfg, &r)?,
                    _ => google_auth::login(&agent, &cfg)?,
                };
                let me = backend::whoami(&agent, &tokens.id_token)?;
                Ok((tokens, me))
            })();
            let _ = tx.send(outcome);
            ctx.request_repaint();
        });
        self.rx = Some(rx);
        self.state = State::Connecting;
    }

    /// À appeler à chaque image : récupère le résultat de la connexion.
    pub fn tick(&mut self) {
        let Some(rx) = &self.rx else { return };
        match rx.try_recv() {
            Ok(Ok((tokens, me))) => {
                self.state = State::Connected { me, tokens };
                self.rx = None;
            }
            Ok(Err(e)) => {
                self.state = State::LoggedOut(Some(e));
                self.rx = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.state = State::LoggedOut(Some("Connexion interrompue".into()));
                self.rx = None;
            }
        }
    }
}

impl Session {
    /// Met à jour l'identité (ex. après un renoncement au rôle Master).
    pub fn set_me(&mut self, new: Whoami) {
        if let State::Connected { me, .. } = &mut self.state {
            *me = new;
        }
    }
}
