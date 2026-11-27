//! OAuth 2.0 Google pour application de bureau (repris de WorkTable `src/google/auth.rs`) :
//! redirection locale (127.0.0.1) + PKCE, autorisations d'identité seulement (`openid email profile`).
//!
//! - Identifiant OAuth : intégré à l'exécutable à la compilation (voir `build.rs`) ; l'app
//!   distribuée n'a besoin d'aucun fichier.
//! - Jeton de rafraîchissement : Gestionnaire d'identification Windows (service `ProdTools`).
//! - Ce qu'on garde en mémoire : le **jeton d'identité** (ID token, 1 h), envoyé au script à chaque appel.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;
use sha2::{Digest, Sha256};

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const SCOPES: &str = "openid email profile";

const KEYRING_SERVICE: &str = "ProdTools";
const KEYRING_USER: &str = "google-refresh-token";

/// Identifiant OAuth de l'app (client « Application de bureau »).
#[derive(Clone)]
pub struct Config {
    pub client_id: &'static str,
    pub client_secret: &'static str,
}

impl Config {
    /// Identifiant intégré à la compilation par `build.rs`.
    pub fn embedded() -> Config {
        Config { client_id: env!("PRODTOOLS_OAUTH_ID"), client_secret: env!("PRODTOOLS_OAUTH_SECRET") }
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    id_token: Option<String>,
    expires_in: u64,
    refresh_token: Option<String>,
}

#[derive(Clone)]
pub struct Tokens {
    pub id_token: String,
    pub expires_at: Instant,
    pub refresh: String,
}

impl Tokens {
    /// Le jeton d'identité expire-t-il bientôt (ou déjà) ?
    pub fn stale(&self) -> bool {
        Instant::now() >= self.expires_at
    }
}

// --- Coffre d'identifiants -------------------------------------------------

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())
}

pub fn stored_refresh_token() -> Option<String> {
    entry().ok()?.get_password().ok().filter(|t| !t.trim().is_empty())
}

pub fn forget_refresh_token() {
    if let Ok(e) = entry() {
        let _ = e.delete_credential();
    }
}

/// Jeton du compte actif remplacé par celui d'un autre compte déjà connecté sur ce PC.
pub fn set_refresh_token(token: &str) -> Result<(), String> {
    entry()?.set_password(token).map_err(|e| format!("Jeton non enregistré : {e}"))
}

// Comptes déjà connectés sur ce PC (changement de compte sans repasser par le navigateur) : un
// jeton de rafraîchissement par compte, dans le même coffre.

fn account_entry(email: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, &format!("account:{}", email.to_lowercase())).map_err(|e| e.to_string())
}

pub fn remember_account(email: &str, refresh: &str) {
    if let Ok(e) = account_entry(email) {
        let _ = e.set_password(refresh);
    }
}

pub fn account_token(email: &str) -> Option<String> {
    account_entry(email).ok()?.get_password().ok().filter(|t| !t.trim().is_empty())
}

pub fn forget_account(email: &str) {
    if let Ok(e) = account_entry(email) {
        let _ = e.delete_credential();
    }
}

// --- Flux de connexion -----------------------------------------------------

fn random_string(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).expect("générateur aléatoire indisponible");
    URL_SAFE_NO_PAD.encode(buf)
}

fn http_err(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, resp) => format!("HTTP {code} : {}", resp.into_string().unwrap_or_default()),
        e => e.to_string(),
    }
}

fn tokens(resp: TokenResponse, previous_refresh: Option<&str>) -> Result<Tokens, String> {
    Ok(Tokens {
        id_token: resp.id_token.ok_or("Google n'a pas renvoyé de jeton d'identité")?,
        expires_at: Instant::now() + Duration::from_secs(resp.expires_in.saturating_sub(120)),
        refresh: resp.refresh_token.or(previous_refresh.map(str::to_string)).ok_or("Google n'a pas renvoyé de jeton de rafraîchissement")?,
    })
}

/// Ouvre le navigateur sur la page de consentement Google et attend le retour.
pub fn login(agent: &ureq::Agent, cfg: &Config) -> Result<Tokens, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}");

    let verifier = random_string(48);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random_string(16);

    let url = format!(
        "{AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}\
         &code_challenge={challenge}&code_challenge_method=S256\
         &access_type=offline&prompt=consent&state={state}",
        urlencoding::encode(cfg.client_id.trim()),
        urlencoding::encode(&redirect),
        urlencoding::encode(SCOPES),
    );
    webbrowser::open(&url).map_err(|e| format!("Impossible d'ouvrir le navigateur : {e}"))?;

    let code = wait_for_code(&listener, &state)?;

    let resp: TokenResponse = agent
        .post(TOKEN_URL)
        .send_form(&[
            ("code", code.as_str()),
            ("client_id", cfg.client_id.trim()),
            ("client_secret", cfg.client_secret.trim()),
            ("redirect_uri", redirect.as_str()),
            ("grant_type", "authorization_code"),
            ("code_verifier", verifier.as_str()),
        ])
        .map_err(http_err)?
        .into_json()
        .map_err(|e| e.to_string())?;

    let t = tokens(resp, None)?;
    entry()?.set_password(&t.refresh).map_err(|e| format!("Jeton non enregistré : {e}"))?;
    Ok(t)
}

/// Attend (5 min max) la redirection du navigateur et renvoie le code d'autorisation.
fn wait_for_code(listener: &TcpListener, state: &str) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(300);

    while Instant::now() < deadline {
        let (mut stream, _) = match listener.accept() {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(150));
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));

        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).unwrap_or(0);
        let request = String::from_utf8_lossy(&buf[..n]);
        let path = request.split_whitespace().nth(1).unwrap_or("");
        let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");

        let param = |key: &str| {
            query.split('&').find_map(|kv| {
                let (k, v) = kv.split_once('=')?;
                (k == key).then(|| urlencoding::decode(v).map(|s| s.into_owned()).ok())?
            })
        };

        let (ok, result) = if let Some(err) = param("error") {
            (false, Err(format!("Connexion refusée : {err}")))
        } else if let Some(code) = param("code") {
            if param("state").as_deref() == Some(state) { (true, Ok(code)) } else { (false, Err("Réponse OAuth invalide (state)".to_string())) }
        } else {
            // Requête parasite (favicon…) : on ignore.
            let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\n\r\n");
            continue;
        };

        let msg = if ok { "Connexion réussie. Tu peux fermer cet onglet et revenir sur ProdTools." } else { "La connexion a échoué. Reviens sur ProdTools pour réessayer." };
        let body = format!(
            "<!doctype html><meta charset=utf-8><title>ProdTools</title>\
             <body style=\"background:#0e0e0e;color:#ededed;font-family:sans-serif;\
             display:grid;place-items:center;height:100vh;margin:0\"><p>{msg}</p></body>"
        );
        let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        return result;
    }
    Err("Délai de connexion dépassé".into())
}

/// Nouveau jeton d'identité à partir du jeton de rafraîchissement.
pub fn refresh(agent: &ureq::Agent, cfg: &Config, refresh: &str) -> Result<Tokens, String> {
    let resp: TokenResponse = agent
        .post(TOKEN_URL)
        .send_form(&[("refresh_token", refresh), ("client_id", cfg.client_id.trim()), ("client_secret", cfg.client_secret.trim()), ("grant_type", "refresh_token")])
        .map_err(http_err)?
        .into_json()
        .map_err(|e| e.to_string())?;
    tokens(resp, Some(refresh))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;

    #[test]
    fn loopback_receives_code() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let browser = std::thread::spawn(move || {
            // Requête parasite puis vraie redirection, comme un navigateur.
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(b"GET /favicon.ico HTTP/1.1\r\n\r\n").unwrap();
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(b"GET /?state=xyz&code=4%2F0Abc&scope=openid HTTP/1.1\r\n\r\n").unwrap();
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            out
        });
        assert_eq!(wait_for_code(&listener, "xyz").unwrap(), "4/0Abc");
        assert!(browser.join().unwrap().contains("Connexion réussie"));
    }
}
