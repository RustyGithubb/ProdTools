//! Client de la Web App Apps Script (voir `script/`).
//!
//! - Requête : POST JSON `{action, idToken, data}`.
//! - La Web App répond 302 : la redirection est suivie **en GET** (un second POST → erreur 411).
//! - Réponse : `{ok: true, data}` ou `{ok: false, error: {code, message}}`.
//! - Appels bloquants : à faire dans un fil d'arrière-plan (voir `session`).

use serde::Deserialize;
use serde_json::Value;

pub const URL: &str = "https://script.google.com/macros/s/AKfycbyMOJ6Yfa6vpzbRKUCry5AvJrzkXX3EGrI4lk-0L-6UrZuweppbxnQS4I8z32Bmg6mY/exec";

/// Agent HTTP sans redirection automatique (gérée à la main dans `call`).
pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().redirects(0).timeout(std::time::Duration::from_secs(180)).build()
}

#[derive(Deserialize)]
struct Envelope {
    ok: bool,
    #[serde(default)]
    data: Value,
    error: Option<ApiError>,
}

#[derive(Deserialize)]
struct ApiError {
    code: String,
    message: String,
}

fn http_err(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, _) => format!("Serveur : HTTP {code}"),
        e => format!("Serveur injoignable : {e}"),
    }
}

/// Appelle une action du script et renvoie son `data`.
pub fn call(agent: &ureq::Agent, id_token: &str, action: &str, data: Value) -> Result<Value, String> {
    let body = serde_json::json!({ "action": action, "idToken": id_token, "data": data }).to_string();
    let mut resp = agent.post(URL).set("Content-Type", "application/json").send_string(&body).map_err(http_err)?;
    if (300..400).contains(&resp.status()) {
        let location = resp.header("Location").ok_or("Redirection sans adresse")?.to_string();
        resp = agent.get(&location).call().map_err(http_err)?;
    }
    let env: Envelope = resp.into_json().map_err(|e| format!("Réponse illisible : {e}"))?;
    if env.ok {
        Ok(env.data)
    } else {
        let err = env.error.unwrap_or(ApiError { code: "inconnu".into(), message: "Erreur sans détail".into() });
        Err(format!("{} ({})", err.message, err.code))
    }
}

/// Résultat de `whoami`.
#[derive(Clone, Deserialize)]
pub struct Whoami {
    pub email: String,
    pub name: String,
    pub picture: String,
    /// `fondateur`, `master` ou absent.
    pub role: Option<String>,
}

pub fn whoami(agent: &ureq::Agent, id_token: &str) -> Result<Whoami, String> {
    serde_json::from_value(call(agent, id_token, "whoami", Value::Null)?).map_err(|e| format!("whoami illisible : {e}"))
}
