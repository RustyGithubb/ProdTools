//! Comptes Google déjà connectés sur ce PC (bulles du panneau Compte, comme dans WorkTable) :
//! `data/accounts.json` (e-mail, nom, adresse de la photo ; jamais de jeton — ceux-ci sont dans le
//! coffre du système, voir `google_auth::remember_account`). Le plus récent en premier.

use serde::{Deserialize, Serialize};

use crate::backend::Whoami;

const FILE: &str = "data/accounts.json";

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    pub email: String,
    pub name: String,
    pub picture: String,
}

pub fn list() -> Vec<Known> {
    std::fs::read_to_string(FILE).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(list: &[Known]) {
    let _ = std::fs::create_dir_all("data");
    if let Ok(s) = serde_json::to_string_pretty(list) {
        let _ = std::fs::write(FILE, s);
    }
}

/// Compte connecté : ajouté (ou remonté) en tête de liste.
pub fn remember(me: &Whoami) {
    let mut l = list();
    l.retain(|k| !k.email.eq_ignore_ascii_case(&me.email));
    l.insert(0, Known { email: me.email.clone(), name: me.name.clone(), picture: me.picture.clone() });
    save(&l);
}

/// Compte déconnecté : retiré de ce PC.
pub fn forget(email: &str) {
    let mut l = list();
    l.retain(|k| !k.email.eq_ignore_ascii_case(email));
    save(&l);
}
