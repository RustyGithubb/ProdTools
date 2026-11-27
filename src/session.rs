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
    /// Ajout ou changement de compte en cours : jeton du compte d'avant, remis comme jeton actif
    /// et rouvert si la tentative échoue (refus, réseau, navigateur fermé).
    previous: Option<String>,
}

impl Session {
    pub fn new(ctx: &egui::Context) -> Session {
        let mut s = Session { state: State::LoggedOut(None), rx: None, ctx: ctx.clone(), previous: None };
        if google_auth::stored_refresh_token().is_some() {
            s.start(false);
        }
        s
    }

    /// Ouvre le navigateur pour se connecter.
    pub fn login(&mut self) {
        self.start(true);
    }

    /// « Connecter un nouveau compte » : navigateur ; le compte actuel reste sur ce PC.
    pub fn add_account(&mut self) {
        self.previous = google_auth::stored_refresh_token();
        self.start(true);
    }

    /// Ouvre un autre compte déjà connecté sur ce PC (sans navigateur).
    pub fn switch(&mut self, email: &str) {
        let previous = google_auth::stored_refresh_token();
        match google_auth::account_token(email).map(|t| google_auth::set_refresh_token(&t)) {
            Some(Ok(())) => {
                self.previous = previous;
                self.start(false);
            }
            Some(Err(e)) => self.state = State::LoggedOut(Some(e)),
            None => {
                // Jeton perdu : ce compte doit repasser par le navigateur.
                crate::accounts::forget(email);
                self.state = State::LoggedOut(Some(format!("Reconnecte {email} avec Google.")));
            }
        }
    }

    /// Déconnexion du compte ouvert : retiré de ce PC (les autres comptes restent).
    pub fn logout(&mut self) {
        if let State::Connected { me, .. } = &self.state {
            google_auth::forget_account(&me.email);
            crate::accounts::forget(&me.email);
        }
        google_auth::forget_refresh_token();
        self.rx = None;
        self.state = State::LoggedOut(None);
    }

    fn start(&mut self, interactive: bool) {
        let cfg = Config::embedded();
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
                // Compte gardé sur ce PC (bulles du panneau Compte).
                google_auth::remember_account(&me.email, &tokens.refresh);
                crate::accounts::remember(&me);
                self.state = State::Connected { me, tokens };
                self.rx = None;
                self.previous = None;
            }
            Ok(Err(e)) => self.failed(e),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.failed("Connexion interrompue".into()),
        }
    }

    fn failed(&mut self, e: String) {
        self.rx = None;
        // Ajout ou changement de compte raté : le jeton actif a pu être remplacé par celui du compte
        // essayé ; celui du compte d'avant est remis, puis ce compte est rouvert.
        if let Some(prev) = self.previous.take()
            && google_auth::set_refresh_token(&prev).is_ok()
        {
            self.start(false);
        } else {
            self.state = State::LoggedOut(Some(e));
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
