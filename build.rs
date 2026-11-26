//! Intègre l'identifiant OAuth Google (client « Application de bureau ») dans l'exécutable, pour
//! que l'app distribuée n'ait besoin d'aucun fichier à côté d'elle.
//!
//! Source, dans cet ordre :
//! 1. variables d'environnement `PRODTOOLS_OAUTH_ID` et `PRODTOOLS_OAUTH_SECRET` ;
//! 2. `data/google_oauth.json` (JSON « installed » téléchargé de Google Cloud, jamais versionné).
//!
//! Sécurité : pour une application de bureau, Google ne considère pas ce secret comme
//! confidentiel ; la protection repose sur PKCE (côté app) et sur la vérification du jeton
//! d'identité par le script (`aud` ∈ OAUTH_CLIENT_IDS). On évite seulement de le publier dans le
//! dépôt.

use std::env;

const FILE: &str = "data/google_oauth.json";

fn main() {
    println!("cargo:rerun-if-changed={FILE}");
    println!("cargo:rerun-if-env-changed=PRODTOOLS_OAUTH_ID");
    println!("cargo:rerun-if-env-changed=PRODTOOLS_OAUTH_SECRET");

    let (id, secret) = match (env::var("PRODTOOLS_OAUTH_ID"), env::var("PRODTOOLS_OAUTH_SECRET")) {
        (Ok(id), Ok(secret)) if !id.is_empty() && !secret.is_empty() => (id, secret),
        _ => from_file(),
    };
    println!("cargo:rustc-env=PRODTOOLS_OAUTH_ID={id}");
    println!("cargo:rustc-env=PRODTOOLS_OAUTH_SECRET={secret}");
}

/// Identifiant lu dans `data/google_oauth.json` ; arrête la compilation s'il manque.
fn from_file() -> (String, String) {
    let text = std::fs::read_to_string(FILE).unwrap_or_else(|_| {
        panic!(
            "\n\nIdentifiant OAuth Google introuvable.\n\
             Place le JSON « Application de bureau » de Google Cloud dans {FILE},\n\
             ou définis PRODTOOLS_OAUTH_ID et PRODTOOLS_OAUTH_SECRET avant de compiler.\n\n"
        )
    });
    let json: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{FILE} illisible : {e}"));
    let field = |k: &str| json["installed"][k].as_str().filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| panic!("{FILE} : champ installed.{k} manquant"));
    (field("client_id"), field("client_secret"))
}
