//! Boucle principale, structurée comme WorkTable :
//! 1. Contenu en pleine fenêtre (marge gauche réservée à la barre flottante).
//! 2. Barre verticale en pilule : logo (choix du projet) + onglets du projet ouvert.
//! 3. Pilule du bas : ⚙ Réglages (pour tous), 🛡 Administration (gestion du projet selon les droits, partie Masters).
//! 4. Pilule Compte en haut à gauche → panneau Compte.
//! 5. Barre de titre intégrée (fenêtre sans cadre Windows).

use crate::avatar::{Avatar, Photos};
use crate::backend::Whoami;
use crate::hyperplanning::{self, Hpp};
use crate::net::Net;
use crate::prefs::Prefs;

/// Clé de la demande d'accès HyperPlanning.
const HPP_ACCESS: &str = "hppAccess";
use crate::documents::{Documents, Opened};
use crate::panels::account::{self, AccountPanel};
use crate::panels::admin::{self, AdminPanel};
use crate::panels::justificatif::{self, Justificatif};
use crate::panels::project_settings::{self, ProjectSettings};
use crate::panels::request_form::{self, RequestForm};
use crate::panels::settings::AppSettings;
use crate::planning::{self, Planning};
use crate::projects::{self, Projects, role_label};
use crate::reader::Reader;
use crate::screens::dashboard;
use crate::screens::validation::Validation;
use crate::screens::{documents, new_project, picker};
use crate::session::{Session, State};
use crate::sidebar::{self, Bottom, Nav};
use crate::theme;
use crate::widgets;
use eframe::egui::{self, RichText};

/// Onglets d'un projet ouvert (barre verticale).
#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Dashboard,
    Documents,
    Validation,
}

enum Screen {
    Picker,
    New(new_project::NewProject),
    Project(Tab),
}

/// Ce qui n'existe qu'une fois connecté.
struct Conn {
    net: Net,
    projects: Projects,
    screen: Screen,
    settings: ProjectSettings,
    admin: AdminPanel,
    request_form: RequestForm,
    justificatif: Justificatif,
    validation: Validation,
    planning: Planning,
    /// Photos des autres comptes (planning, absents du jour).
    photos: Photos,
    /// HyperPlanning (Follow ups).
    hpp: Hpp,
    /// Onglet Documents : données et état de l'écran.
    documents: Documents,
    documents_screen: documents::DocumentsScreen,
    /// Liseuse plein écran (PDF magazine, aperçu d'image).
    reader: Reader,
    /// Identité relue (`whoami`) à appliquer à la session.
    new_me: Option<Whoami>,
}

pub struct ProdToolsApp {
    session: Session,
    avatar: Avatar,
    account: AccountPanel,
    conn: Option<Conn>,
    /// Apparence (Réglages › Apparence) ; `applied` : dernière version appliquée.
    prefs: Prefs,
    /// Panneau Réglages (pilule ⚙️) : réglages de l'app pour tous.
    app_settings: AppSettings,
    applied: Prefs,
    /// Réglages modifiés, enregistrés une demi-seconde après la dernière modification.
    prefs_dirty: Option<std::time::Instant>,
}

impl ProdToolsApp {
    pub fn new(ctx: &egui::Context) -> Self {
        let prefs = Prefs::load();
        theme::set_theme(ctx, prefs.theme);
        theme::set_fonts(ctx, &prefs.fonts);
        ProdToolsApp {
            session: Session::new(ctx),
            avatar: Avatar::default(),
            account: AccountPanel::default(),
            conn: None,
            applied: prefs.clone(),
            prefs,
            prefs_dirty: None,
            app_settings: AppSettings::default(),
        }
    }

    /// Thème et polices appliqués dès qu'ils changent ; enregistrement différé (pas à chaque
    /// image pendant le glisser d'un curseur).
    fn apply_prefs(&mut self, ctx: &egui::Context) {
        if self.prefs != self.applied {
            if self.prefs.theme != self.applied.theme {
                theme::set_theme(ctx, self.prefs.theme);
            }
            if self.prefs.fonts != self.applied.fonts {
                theme::set_fonts(ctx, &self.prefs.fonts);
            }
            self.applied = self.prefs.clone();
            self.prefs_dirty = Some(std::time::Instant::now());
        }
        if let Some(t) = self.prefs_dirty {
            let wait = std::time::Duration::from_millis(500);
            if t.elapsed() >= wait && !ctx.input(|i| i.pointer.any_down()) {
                self.prefs_dirty = None;
                self.prefs.save();
            } else {
                ctx.request_repaint_after(wait.saturating_sub(t.elapsed()).max(std::time::Duration::from_millis(50)));
            }
        }
    }
}

impl eframe::App for ProdToolsApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.prefs_dirty.take().is_some() {
            self.prefs.save();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.session.tick();
        crate::liquid::set_settings(ui.ctx(), self.prefs.animation);
        let window = ui.ctx().content_rect();
        let mut logout = false;
        // Autre compte : ajout (navigateur) ou compte déjà connecté sur ce PC.
        let mut add_account = false;
        let mut switch_to: Option<String> = None;
        let mut new_me = None;

        // 1. Contenu (marges de WorkTable : la barre flottante ne recouvre jamais le contenu).
        let connected = matches!(self.session.state, State::Connected { .. });
        let left = if connected { theme::CONTENT_LEFT_INSET } else { 32 };
        egui::CentralPanel::no_frame().frame(egui::Frame::new().fill(theme::BG()).inner_margin(egui::Margin { left, right: 32, top: 36, bottom: 32 })).show(ui, |ui| {
            match &self.session.state {
                State::Connecting => centered(ui, |ui| {
                    ui.spinner();
                    ui.label(RichText::new("Connexion…").color(theme::TEXT_MUTED()));
                }),
                State::LoggedOut(err) => {
                    self.conn = None;
                    let err = err.clone();
                    let mut login = false;
                    centered(ui, |ui| {
                        ui.label(RichText::new("ProdTools").font(theme::title_font(28.0)).color(theme::TEXT()));
                        ui.add_space(8.0);
                        login = ui.button("Se connecter avec Google").clicked();
                        if let Some(e) = &err {
                            ui.add_space(4.0);
                            ui.label(RichText::new(e).color(theme::TODAY()).small());
                        }
                    });
                    if login {
                        self.session.login();
                    }
                }
                State::Connected { me, tokens } => {
                    let me = me.clone();
                    let conn = self.conn.get_or_insert_with(|| {
                        let net = Net::start(ui.ctx(), tokens.clone());
                        // Accès HyperPlanning (compte ProdTools), gardé en mémoire seulement.
                        net.request(HPP_ACCESS, "getHppAccess", serde_json::Value::Null);
                        Conn {
                            net,
                            projects: Projects::new(&me.email),
                            screen: Screen::Picker,
                            settings: ProjectSettings::default(),
                            admin: AdminPanel::default(),
                            request_form: RequestForm::default(),
                            justificatif: Justificatif::default(),
                            validation: Validation::default(),
                            planning: Planning::default(),
                            photos: Photos::default(),
                            hpp: Hpp::default(),
                            documents: Documents::default(),
                            documents_screen: Default::default(),
                            reader: Reader::default(),
                            new_me: None,
                        }
                    });
                    conn.tick();
                    if let Some(new) = conn.new_me.take() {
                        new_me = Some(new);
                    }
                    conn.show(ui, &me);
                }
            }
        });

        if let State::Connected { me, .. } = &self.session.state
            && let Some(conn) = &mut self.conn
        {
            let me = me.clone();
            let ctx = ui.ctx().clone();
            // 2–3. Barre verticale et pilule du bas.
            // Performance : détail emprunté (plus cloné à chaque image) ; les changements d'écran
            // demandés pendant l'image (`go_home`, `nav_tab`) sont donc appliqués à la fin.
            let detail = match conn.screen {
                Screen::Project(_) => conn.projects.open.as_deref().and_then(|id| conn.projects.detail(id)),
                _ => None,
            };
            let mut go_home = false;
            let mut nav_tab = None;
            let mut bottom = Vec::new();
            let master = me.role.is_some();
            // Réglages de l'app : pour tous, dès qu'on est connecté (même sans projet ouvert).
            bottom.push(Bottom::Settings);
            // Administration : Master, ou droit de gestion sur le projet ouvert.
            if master || detail.is_some_and(project_settings::visible) {
                bottom.push(Bottom::Admin);
            }
            let (current, tabs, badges) = match (&conn.screen, detail) {
                (Screen::Project(tab), Some(d)) => {
                    let mut tabs = vec![Tab::Dashboard, Tab::Documents];
                    let mut badges = Vec::new();
                    if d.can("voir_validation") {
                        tabs.push(Tab::Validation);
                        if let Some(n) = conn.validation.to_treat(&d.id) {
                            badges.push((Tab::Validation, n));
                        }
                    }
                    (Some(*tab), tabs, badges)
                }
                (Screen::Project(tab), None) => (Some(*tab), Vec::new(), Vec::new()),
                _ => (None, Vec::new(), Vec::new()),
            };
            match sidebar::show(&ctx, window, current, &tabs, &badges, sidebar::bottom_height(bottom.len())) {
                Some(Nav::Home) => go_home = true,
                Some(Nav::Tab(t)) => nav_tab = Some(t),
                None => {}
            }
            let active = if self.app_settings.open {
                Some(Bottom::Settings)
            } else if conn.admin.open {
                Some(Bottom::Admin)
            } else {
                None
            };
            match sidebar::bottom_buttons(&ctx, window, &bottom, active) {
                Some(Bottom::Settings) => self.app_settings.toggle(&ctx),
                Some(Bottom::Admin) => {
                    if let Some(d) = detail {
                        conn.settings.prepare(d);
                    }
                    conn.admin.toggle(&ctx, &conn.net, master);
                }
                None => {}
            }
            // 4. Pilule Compte et panneaux superposés.
            self.avatar.set_url(&ctx, &me.picture);
            self.avatar.tick(&ctx);
            let name = if me.name.is_empty() { me.email.clone() } else { me.name.clone() };
            let avatar = &self.avatar;
            if sidebar::account_button(&ctx, window, self.account.is_open(), |p, c, r| avatar.paint(p, c, r, &name)) {
                self.account.toggle(&ctx);
            }
            self.app_settings.show(&ctx, &mut self.prefs);
            let status = admin::HppStatus { available: conn.hpp.available(), access_error: conn.hpp.access_error.clone(), test: conn.hpp.test.clone() };
            // Administration : gestion du projet ouvert (selon les droits), puis partie Masters.
            let (block, net, hpp) = (&mut conn.settings, &conn.net, &mut conn.hpp);
            conn.admin.show(&ctx, net, &status, |ui| {
                if let Some(d) = detail {
                    block.ui(ui, d, net, hpp);
                }
            });
            if std::mem::take(&mut conn.admin.test_requested) {
                conn.hpp.test();
            }
            match self.account.show(&ctx, &me, &self.avatar, detail.map(|d| d.nom.as_str())) {
                Some(account::Action::ChangeProject) => go_home = true,
                Some(account::Action::Logout) => logout = true,
                Some(account::Action::AddAccount) => add_account = true,
                Some(account::Action::Switch(email)) => switch_to = Some(email),
                None => {}
            }
            if go_home {
                conn.go_home();
            } else if let Some(t) = nav_tab {
                conn.screen = Screen::Project(t);
            }
        }

        // 5. Barre de titre intégrée : déplacement, réduire / agrandir / fermer, redimensionnement.
        crate::titlebar::show(ui.ctx(), window);
        self.apply_prefs(ui.ctx());

        if let Some(me) = new_me {
            self.session.set_me(me);
        }
        if logout {
            self.account.close();
            self.conn = None;
            self.session.logout();
        }
        // Changement de compte : les données du compte actuel sont oubliées (autre identité).
        if add_account || switch_to.is_some() {
            self.account.close();
            self.conn = None;
            match switch_to {
                Some(email) => self.session.switch(&email),
                None => self.session.add_account(),
            }
        }
    }
}

impl Conn {
    /// Réponses du script et interrogation régulière.
    fn tick(&mut self) {
        for (key, result) in self.net.poll() {
            if key == projects::OPEN_KEY {
                match self.projects.handle_open(&result) {
                    Some(plan) => self.planning.handle(&plan),
                    // Échec de l'ouverture : le planning est relu tout de suite, sans attendre 60 s.
                    None => self.planning.invalidate(),
                }
                continue;
            }
            if self.projects.handle(&key, &result) || self.documents.handle(self.net.ctx(), &key, &result) {
                continue;
            }
            if key == planning::KEY {
                self.planning.handle(&result);
                continue;
            }
            if let Some(mine_changed) = self.validation.handle(&self.net, &key, &result) {
                if mine_changed {
                    self.projects.refresh_mine(&self.net);
                    self.planning.invalidate();
                }
                continue;
            }
            if (key == request_form::KEY && self.request_form.handle(&result)) || (key == justificatif::KEY && self.justificatif.handle(&result)) {
                self.projects.refresh_mine(&self.net);
                self.planning.invalidate();
                continue;
            }
            if key == project_settings::KEY && self.settings.handle(&result) {
                self.projects.refresh(&self.net);
                self.planning.invalidate();
                if let Some(id) = &self.projects.open {
                    self.hpp.invalidate_config(id);
                }
                continue;
            }
            match key.as_str() {
                HPP_ACCESS => {
                    match &result {
                        Ok(v) => match serde_json::from_value::<hyperplanning::Access>(v.clone()) {
                            Ok(a) => self.hpp.set_access(self.net.ctx(), a),
                            Err(e) => self.hpp.set_access_error(format!("Accès HyperPlanning illisible : {e}")),
                        },
                        Err(e) => self.hpp.set_access_error(e.clone()),
                    }
                    continue;
                }
                "followConfig" => {
                    if let Ok(v) = &result {
                        self.hpp.set_config(v);
                    }
                    continue;
                }
                "pushFollowUps" => {
                    match &result {
                        Ok(_) => self.planning.invalidate(),
                        Err(e) => self.hpp.error = Some(e.clone()),
                    }
                    continue;
                }
                _ => {}
            }
            if let Some(event) = self.admin.handle(&self.net, &key, &result) {
                match event {
                    Some(admin::Event::Renounced) => {
                        self.net.request("whoami", "whoami", serde_json::Value::Null);
                        self.projects.refresh(&self.net);
                    }
                    Some(admin::Event::HppChanged) => self.net.request(HPP_ACCESS, "getHppAccess", serde_json::Value::Null),
                    None => {}
                }
                continue;
            }
            if key == "whoami"
                && let Ok(v) = &result
                && let Ok(me) = serde_json::from_value::<Whoami>(v.clone())
            {
                self.new_me = Some(me);
                continue;
            }
            if key == new_project::KEY
                && let Screen::New(np) = &mut self.screen
                && let Some(new_project::Action::Created(id)) = np.handle(&result)
            {
                self.projects.refresh(&self.net);
                self.open_project(&id);
            }
        }
        self.projects.tick(&self.net);
        // Séances HyperPlanning récupérées : envoyées au script (visibles hors du réseau de l'école).
        for push in self.hpp.poll() {
            let (du, au) = (push.du.format("%Y-%m-%d").to_string(), push.au.format("%Y-%m-%d").to_string());
            self.net.request("pushFollowUps", "pushFollowUps", serde_json::json!({ "id": push.project, "du": du, "au": au, "seances": push.seances }));
        }
        // Documents : miniatures, envois, téléchargements finis (même hors de l'onglet).
        let ctx = self.net.ctx().clone();
        match self.documents.poll(&ctx, &self.net) {
            Some(Opened::Pdf(path, nom)) => self.reader.open_pdf(&ctx, path, nom),
            Some(Opened::Image(path, nom)) => self.reader.open_image(&ctx, path, nom),
            None => {}
        }
    }

    /// Ouvre le projet `id` sur son tableau de bord (un seul appel : `ouvrirProjet`).
    fn open_project(&mut self, id: &str) {
        let days = planning::days(0);
        let (du, au) = (days[0].format("%Y-%m-%d").to_string(), days[days.len() - 1].format("%Y-%m-%d").to_string());
        self.projects.open(&self.net, id, &du, &au);
        self.planning.expect(id);
        self.screen = Screen::Project(Tab::Dashboard);
    }

    /// Retour au choix du projet.
    fn go_home(&mut self) {
        self.projects.open = None;
        self.screen = Screen::Picker;
    }

    fn show(&mut self, ui: &mut egui::Ui, me: &Whoami) {
        match &mut self.screen {
            Screen::Picker => match picker::show(ui, &self.projects, me.role.is_some()) {
                Some(picker::Action::Open(id)) => self.open_project(&id),
                Some(picker::Action::New) => self.screen = Screen::New(Default::default()),
                None => {}
            },
            Screen::New(np) => {
                if let Some(new_project::Action::Cancel) = np.show(ui, &self.net) {
                    self.screen = Screen::Picker;
                }
            }
            Screen::Project(tab) => {
                let Some(id) = self.projects.open.clone() else {
                    self.screen = Screen::Picker;
                    return;
                };
                // Performance : détail et demandes empruntés, plus clonés à chaque image.
                let Some(d) = self.projects.detail(&id) else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Ouverture du projet…").color(theme::TEXT_MUTED()));
                    });
                    error_line(ui, &self.projects.error);
                    return;
                };
                self.hpp.ensure_config(&self.net, &id);
                if *tab == Tab::Validation && !d.can("voir_validation") {
                    *tab = Tab::Dashboard;
                }
                // En-tête : nom du projet en sur-titre, onglet en titre, rôle à côté.
                let role = d.my_role.as_deref().map(role_label).unwrap_or("Master");
                widgets::chrome::page_header_with(ui, &d.nom, tab.label(), |ui| widgets::chrome::header_badge(ui, role, false));
                let mine = self.projects.mine(&id);
                match tab {
                    Tab::Dashboard => {
                        self.planning.tick(&self.net, &id);
                        let days = planning::days(self.planning.offset);
                        self.hpp.maybe_sync(&id, days[0], days[days.len() - 1]);
                        if let Some(action) = dashboard::show(ui, d, mine, &mut self.planning, &mut self.photos, &self.net) {
                            match action {
                                dashboard::Action::Request(mode) => self.request_form.start(ui.ctx(), mode),
                                dashboard::Action::Justify(demande) => self.justificatif.start(ui.ctx(), demande),
                            }
                        }
                    }
                    Tab::Documents => {
                        self.documents.tick(&self.net, &id);
                        match documents::show(ui, &mut self.documents_screen, &mut self.documents, &self.net) {
                            Some(Opened::Pdf(path, nom)) => self.reader.open_pdf(ui.ctx(), path, nom),
                            Some(Opened::Image(path, nom)) => self.reader.open_image(ui.ctx(), path, nom),
                            None => {}
                        }
                    }
                    Tab::Validation => self.validation.show(ui, d, &self.net),
                }
                let restant = mine.and_then(|m| m.restant);
                self.request_form.show(ui.ctx(), d, restant, &self.net);
                let demandes = mine.map(|m| m.demandes.as_slice()).unwrap_or(&[]);
                self.justificatif.show(ui.ctx(), d, demandes, &self.net);
                // Liseuse : au-dessus de tout le reste.
                self.reader.show(ui.ctx());
            }
        }
        error_line(ui, &self.projects.error);
    }
}

fn error_line(ui: &mut egui::Ui, error: &Option<String>) {
    if let Some(e) = error {
        ui.add_space(8.0);
        ui.label(RichText::new(e).small().color(theme::TODAY()));
    }
}

/// Contenu centré dans la place restante.
fn centered(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let h = ui.available_height();
    ui.vertical_centered(|ui| {
        ui.add_space((h * 0.4 - 40.0).max(0.0));
        add(ui);
    });
}
