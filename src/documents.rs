//! Données de l'onglet Documents (étape 10) : bandes de fichiers Drive, miniatures, ouverture.
//!
//! - Liste (`listDocuments`) relue à l'ouverture de l'onglet, après chaque modification et toutes
//!   les 60 s (file de fond).
//! - Miniatures : demandées par paquets de [`THUMBS_PER_CALL`] par bande (`getThumbnails`),
//!   gardées en cache disque `data/cache/thumbs/` (clé = fichier + date de modification) ;
//!   décodage et écriture hors du fil de l'interface.
//! - Ouverture (`getDocument`) : fichier gardé en cache `data/cache/docs/`, puis PDF → liseuse,
//!   image → aperçu (voir [`Opened`]), autre → application Windows par défaut.
//! - Modifications (ajout, suppression, listes) : file prioritaire, clé [`KEY_OP`].

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use eframe::egui::{self, ColorImage, TextureHandle};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::net::Net;

pub const KEY_LIST: &str = "documents";
pub const KEY_OP: &str = "docOp";
/// Préfixes des clés de miniatures (`thumbs:<n>`) et de téléchargement (`doc:<fichier>`).
const THUMBS: &str = "thumbs:";
const DOC: &str = "doc:";
const RELOAD_EVERY: Duration = Duration::from_secs(60);
/// Taille maximale d'un fichier déposé (même limite que le script).
pub const MAX_UPLOAD: u64 = 20 * 1024 * 1024;
/// Miniatures par appel au script.
const THUMBS_PER_CALL: usize = 12;

#[derive(Clone, Deserialize)]
pub struct FileInfo {
    pub id: String,
    pub nom: String,
    pub mime: String,
    pub taille: f64,
    /// Date de modification (ISO) : invalide les caches quand le fichier change.
    pub modifie: String,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Band {
    /// `commun`, `c:<id>`, `projet`, `p:<id>`.
    pub key: String,
    pub nom: String,
    /// `commun`, `liste_commune`, `projet`, `liste_projet`.
    pub kind: String,
    /// Ajouter / supprimer des fichiers.
    pub can_edit: bool,
    /// Renommer, déplacer, supprimer la liste.
    pub can_manage: bool,
    pub files: Vec<FileInfo>,
    /// Dossier Drive introuvable (cette bande seulement).
    #[serde(default)]
    pub erreur: Option<String>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    pub projet: String,
    pub bands: Vec<Band>,
    pub can_create_commune: bool,
    pub can_create_projet: bool,
}

/// Fichier téléchargé, prêt à être affiché dans l'app.
pub enum Opened {
    Pdf(PathBuf, String),
    Image(PathBuf, String),
}

enum Thumb {
    /// À demander au script (au prochain [`Documents::flush_thumbs`]).
    Wanted,
    Loading,
    Ready(TextureHandle),
    /// Pas de miniature (le type de fichier s'affiche à la place).
    Missing,
}

/// Résultats des fils d'arrière-plan (décodage, écriture du cache).
enum Done {
    /// Miniature : fichier, date de modification, image.
    Thumb(String, String, Option<ColorImage>),
    File(String, Result<PathBuf, String>),
    /// Fichier à déposer, lu et encodé : (données de l'appel, nom).
    Upload(Result<Value, String>, String),
}

pub struct Documents {
    project: Option<String>,
    pub data: Option<Listing>,
    last_load: Option<Instant>,
    pub error: Option<String>,
    /// Modification en cours (message affiché avec un indicateur).
    pub busy: Option<String>,
    /// Modifications envoyées sans réponse encore (l'indicateur reste tant qu'il y en a).
    ops: usize,
    /// Fichier → (date de modification, miniature) : un fichier remplacé recharge sa miniature.
    thumbs: HashMap<String, (String, Thumb)>,
    /// Paquets de miniatures en cours : clé → fichiers demandés.
    batches: HashMap<String, Vec<String>>,
    next_batch: u64,
    /// Fichiers en cours de téléchargement (indicateur sur la carte).
    pub downloading: HashSet<String>,
    /// Fichier et bande de chaque identifiant (dernière liste reçue).
    files: HashMap<String, (FileInfo, String)>,
    tx: Sender<Done>,
    rx: Receiver<Done>,
}

impl Default for Documents {
    fn default() -> Self {
        let (tx, rx) = channel();
        Documents {
            project: None,
            data: None,
            last_load: None,
            error: None,
            busy: None,
            ops: 0,
            thumbs: HashMap::new(),
            batches: HashMap::new(),
            next_batch: 0,
            downloading: HashSet::new(),
            files: HashMap::new(),
            tx,
            rx,
        }
    }
}

// --- Cache disque ----------------------------------------------------------------------------

/// Nom de cache d'un fichier : identifiant + empreinte de la date de modification.
fn cache_stem(f: &FileInfo) -> String {
    let h = Sha256::digest(f.modifie.as_bytes());
    let safe: String = f.id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    format!("{safe}_{:02x}{:02x}{:02x}{:02x}", h[0], h[1], h[2], h[3])
}

fn thumb_path(f: &FileInfo) -> PathBuf {
    PathBuf::from("data/cache/thumbs").join(format!("{}.png", cache_stem(f)))
}

/// Extension du fichier en cache (les fichiers Google arrivent en PDF).
fn cache_ext(f: &FileInfo) -> String {
    if f.mime.starts_with("application/vnd.google-apps.") {
        return "pdf".into();
    }
    let ext = f.nom.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    if ext.is_empty() || ext.len() > 8 || !ext.chars().all(|c| c.is_ascii_alphanumeric()) { "bin".into() } else { ext }
}

fn doc_path(f: &FileInfo) -> PathBuf {
    PathBuf::from("data/cache/docs").join(format!("{}.{}", cache_stem(f), cache_ext(f)))
}

/// Écrit `bytes` dans `path` (dossiers créés au besoin), de façon atomique : fichier temporaire
/// puis renommage, pour qu'un fichier à moitié écrit ne soit jamais pris pour le cache.
fn write(path: &PathBuf, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Types ouverts directement dans leur application Windows (documents, médias, archives) ;
/// jamais un type exécutable.
const SAFE_EXT: &[&str] = &[
    "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf", "txt", "md", "csv", "json", "gif", "bmp", "svg", "psd", "mp4", "mov", "mkv", "webm", "mp3", "wav",
    "ogg", "zip", "7z", "rar", "fbx", "obj", "blend",
];

/// Montre le fichier sélectionné dans l'Explorateur, sans l'ouvrir.
fn reveal(path: &std::path::Path) {
    let Ok(abs) = std::path::absolute(path) else { return };
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", abs.display())).spawn();
    #[cfg(not(windows))]
    let _ = abs.parent().map(open::that);
}

pub fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
}

/// Type d'affichage d'un fichier : `pdf` (liseuse), `image` (aperçu) ou `autre` (appli Windows).
pub fn kind_of(f: &FileInfo) -> &'static str {
    let ext = f.nom.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if f.mime == "application/pdf" || f.mime.starts_with("application/vnd.google-apps.") || ext == "pdf" {
        "pdf"
    } else if matches!(f.mime.as_str(), "image/png" | "image/jpeg" | "image/webp") || matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
        "image"
    } else {
        "autre"
    }
}

impl Documents {
    /// À chaque image de l'onglet : (re)charge la liste du projet `id` si besoin.
    pub fn tick(&mut self, net: &Net, id: &str) {
        if self.project.as_deref() != Some(id) {
            self.project = Some(id.to_string());
            self.data = None;
            self.files.clear();
            self.error = None;
            self.last_load = None;
        }
        if self.last_load.is_none_or(|t| t.elapsed() >= RELOAD_EVERY) {
            self.last_load = Some(Instant::now());
            net.background(KEY_LIST, "listDocuments", json!({ "id": id }));
        }
        self.flush_thumbs(net);
    }

    /// Relit la liste au prochain `tick`.
    fn reload(&mut self) {
        self.last_load = None;
    }

    // --- Miniatures ------------------------------------------------------------------------

    /// Miniature du fichier `f`, si elle est prête. Au premier affichage : lue dans le cache
    /// disque (en arrière-plan), sinon demandée au script.
    pub fn thumb(&mut self, ctx: &egui::Context, f: &FileInfo) -> Option<&TextureHandle> {
        // Inconnue, ou fichier remplacé depuis : (re)chargée.
        if self.thumbs.get(&f.id).is_none_or(|(m, _)| *m != f.modifie) {
            let path = thumb_path(f);
            if path.exists() {
                self.thumbs.insert(f.id.clone(), (f.modifie.clone(), Thumb::Loading));
                let (tx, id, modifie, ctx) = (self.tx.clone(), f.id.clone(), f.modifie.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let img = std::fs::read(&path).ok().and_then(|b| decode(&b));
                    let _ = tx.send(Done::Thumb(id, modifie, img));
                    ctx.request_repaint();
                });
            } else {
                self.thumbs.insert(f.id.clone(), (f.modifie.clone(), Thumb::Wanted));
                // Image suivante : le paquet part dans `flush_thumbs`, sans attendre la souris.
                ctx.request_repaint();
            }
        }
        match self.thumbs.get(&f.id) {
            Some((_, Thumb::Ready(t))) => Some(t),
            _ => None,
        }
    }

    /// Envoie les miniatures attendues, par paquets et par bande.
    fn flush_thumbs(&mut self, net: &Net) {
        let Some(project) = self.project.clone() else { return };
        let mut by_band: HashMap<String, Vec<String>> = HashMap::new();
        for (id, (_, t)) in &self.thumbs {
            if matches!(t, Thumb::Wanted)
                && let Some((_, band)) = self.files.get(id)
            {
                by_band.entry(band.clone()).or_default().push(id.clone());
            }
        }
        for (band, ids) in by_band {
            for chunk in ids.chunks(THUMBS_PER_CALL) {
                self.next_batch += 1;
                let key = format!("{THUMBS}{}", self.next_batch);
                for id in chunk {
                    if let Some((_, t)) = self.thumbs.get_mut(id) {
                        *t = Thumb::Loading;
                    }
                }
                net.background(&key, "getThumbnails", json!({ "id": project, "band": band, "fileIds": chunk }));
                self.batches.insert(key, chunk.to_vec());
            }
        }
    }

    // --- Ouverture -------------------------------------------------------------------------

    /// Ouvre le fichier `f` : depuis le cache s'il y est, sinon téléchargé (résultat par `poll`).
    pub fn open(&mut self, net: &Net, f: &FileInfo) -> Option<Opened> {
        let path = doc_path(f);
        if path.exists() {
            return self.show_file(path, f);
        }
        let (Some(project), Some((_, band))) = (&self.project, self.files.get(&f.id)) else { return None };
        if self.downloading.insert(f.id.clone()) {
            net.request(&format!("{DOC}{}", f.id), "getDocument", json!({ "id": project, "band": band, "fileId": f.id }));
        }
        None
    }

    /// Fichier en cache → liseuse, aperçu, ou application Windows par défaut.
    ///
    /// Sécurité : seuls les types de [`SAFE_EXT`] sont ouverts directement. Les autres (`.exe`,
    /// `.bat`, `.ps1`, `.lnk`…) pourraient s'exécuter d'un simple clic : ils sont seulement
    /// montrés dans l'Explorateur, et c'est à la personne de décider.
    fn show_file(&mut self, path: PathBuf, f: &FileInfo) -> Option<Opened> {
        match kind_of(f) {
            "pdf" => Some(Opened::Pdf(path, f.nom.clone())),
            "image" => Some(Opened::Image(path, f.nom.clone())),
            _ if SAFE_EXT.contains(&cache_ext(f).as_str()) => {
                if let Err(e) = open::that(&path) {
                    self.error = Some(format!("Impossible d'ouvrir « {} » : {e}", f.nom));
                }
                None
            }
            _ => {
                self.error = Some(format!("« {} » n'est pas ouvert automatiquement (type de fichier exécutable ou inconnu) : il est montré dans l'Explorateur.", f.nom));
                reveal(&path);
                None
            }
        }
    }

    /// Résultats des fils d'arrière-plan ; renvoie un fichier à afficher s'il vient d'arriver.
    /// Appelé à chaque image, quel que soit l'onglet (un téléchargement fini s'ouvre toujours).
    pub fn poll(&mut self, ctx: &egui::Context, net: &Net) -> Option<Opened> {
        let mut opened = None;
        while let Ok(done) = self.rx.try_recv() {
            match done {
                Done::Thumb(id, modifie, img) => {
                    let t = match img {
                        Some(i) => Thumb::Ready(ctx.load_texture(format!("doc_thumb_{id}"), i, egui::TextureOptions::LINEAR)),
                        None => Thumb::Missing,
                    };
                    // Réponse pour une version remplacée entre-temps : ignorée.
                    if self.thumbs.get(&id).is_none_or(|(m, _)| *m == modifie) {
                        self.thumbs.insert(id, (modifie, t));
                    }
                }
                Done::Upload(Ok(data), nom) => self.op(net, format!("Envoi de « {nom} »…"), "uploadDocument", data),
                Done::Upload(Err(e), _) => {
                    self.error = Some(e);
                    if self.ops == 0 {
                        self.busy = None;
                    }
                }
                Done::File(id, result) => {
                    self.downloading.remove(&id);
                    match (result, self.files.get(&id).map(|(f, _)| f.clone())) {
                        (Ok(path), Some(f)) => opened = self.show_file(path, &f).or(opened),
                        (Err(e), _) => self.error = Some(e),
                        _ => {}
                    }
                }
            }
        }
        opened
    }

    // --- Réponses du script ----------------------------------------------------------------

    /// Traite une réponse ; renvoie `true` si elle concernait les documents.
    pub fn handle(&mut self, ctx: &egui::Context, key: &str, result: &Result<Value, String>) -> bool {
        if key == KEY_LIST {
            match result.as_ref().map(|v| serde_json::from_value::<Listing>(v.clone())) {
                Ok(Ok(l)) if Some(&l.projet) == self.project.as_ref() => {
                    self.files = l.bands.iter().flat_map(|b| b.files.iter().map(|f| (f.id.clone(), (f.clone(), b.key.clone())))).collect();
                    self.data = Some(l);
                    self.error = None;
                    // Miniatures absentes (ou échec réseau) : nouvelle tentative avec la nouvelle liste.
                    self.thumbs.retain(|_, (_, t)| !matches!(t, Thumb::Missing));
                }
                Ok(Ok(_)) => {}
                Ok(Err(e)) => self.error = Some(format!("Documents illisibles : {e}")),
                Err(e) => self.error = Some(e.clone()),
            }
            return true;
        }
        if key == KEY_OP {
            self.ops = self.ops.saturating_sub(1);
            if self.ops == 0 {
                self.busy = None;
            }
            match result {
                Ok(_) => self.reload(),
                Err(e) => self.error = Some(e.clone()),
            }
            return true;
        }
        if let Some(ids) = self.batches.remove(key) {
            self.save_thumbs(ctx, ids, result);
            return true;
        }
        if let Some(id) = key.strip_prefix(DOC) {
            self.save_file(ctx, id, result);
            return true;
        }
        key.starts_with(THUMBS)
    }

    /// Miniatures reçues : décodées et écrites dans le cache en arrière-plan.
    fn save_thumbs(&mut self, ctx: &egui::Context, ids: Vec<String>, result: &Result<Value, String>) {
        let thumbs = result.as_ref().ok().and_then(|v| v["thumbs"].as_object().cloned()).unwrap_or_default();
        let jobs: Vec<(String, String, Option<String>, Option<PathBuf>)> = ids
            .into_iter()
            .map(|id| {
                let b64 = thumbs.get(&id).and_then(Value::as_str).map(str::to_string);
                let (path, modifie) = match self.files.get(&id) {
                    Some((f, _)) => (Some(thumb_path(f)), f.modifie.clone()),
                    None => (None, String::new()),
                };
                (id, modifie, b64, path)
            })
            .collect();
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            for (id, modifie, b64, path) in jobs {
                let bytes = b64.and_then(|s| STANDARD.decode(s).ok());
                let img = bytes.as_deref().and_then(decode);
                if let (Some(b), Some(p), true) = (&bytes, &path, img.is_some()) {
                    let _ = write(p, b);
                }
                let _ = tx.send(Done::Thumb(id, modifie, img));
            }
            ctx.request_repaint();
        });
    }

    /// Fichier reçu : décodé et écrit dans le cache en arrière-plan, puis ouvert (`poll`).
    fn save_file(&mut self, ctx: &egui::Context, id: &str, result: &Result<Value, String>) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        let id = id.to_string();
        let (contenu, path) = match (result, self.files.get(&id)) {
            (Ok(v), Some((f, _))) => (v["contenu"].as_str().unwrap_or_default().to_string(), doc_path(f)),
            (Err(e), _) => {
                self.downloading.remove(&id);
                self.error = Some(e.clone());
                return;
            }
            _ => {
                self.downloading.remove(&id);
                return;
            }
        };
        std::thread::spawn(move || {
            let r = STANDARD.decode(contenu).map_err(|e| format!("Fichier illisible : {e}")).and_then(|b| write(&path, &b)).map(|_| path);
            let _ = tx.send(Done::File(id, r));
            ctx.request_repaint();
        });
    }

    // --- Modifications ---------------------------------------------------------------------

    fn op(&mut self, net: &Net, busy: String, action: &str, mut data: Value) {
        let Some(project) = &self.project else { return };
        data["id"] = json!(project);
        self.error = None;
        self.busy = Some(busy);
        self.ops += 1;
        net.request(KEY_OP, action, data);
    }

    /// Choix d'un fichier (20 Mo maximum) et envoi dans la bande `band`.
    /// Performance : lecture et encodage dans un fil ; l'envoi part depuis `poll`.
    pub fn upload(&mut self, ctx: &egui::Context, band: &Band) {
        let Some(path) = rfd::FileDialog::new().set_title(format!("Ajouter à « {} »", band.nom)).pick_file() else { return };
        let nom = path.file_name().and_then(|n| n.to_str()).unwrap_or("document").to_string();
        self.error = None;
        self.busy = Some(format!("Préparation de « {nom} »…"));
        let (tx, ctx, band) = (self.tx.clone(), ctx.clone(), band.key.clone());
        std::thread::spawn(move || {
            let data = (|| {
                let len = std::fs::metadata(&path).map_err(|e| format!("Fichier illisible : {e}"))?.len();
                if len > MAX_UPLOAD {
                    return Err("Fichier trop lourd (20 Mo maximum).".to_string());
                }
                let bytes = std::fs::read(&path).map_err(|e| format!("Fichier illisible : {e}"))?;
                let mime = match nom.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
                    "pdf" => "application/pdf",
                    "png" => "image/png",
                    "jpg" | "jpeg" => "image/jpeg",
                    "webp" => "image/webp",
                    _ => "application/octet-stream",
                };
                Ok(json!({ "band": band, "nom": nom, "mime": mime, "contenu": STANDARD.encode(bytes) }))
            })();
            let _ = tx.send(Done::Upload(data, nom));
            ctx.request_repaint();
        });
    }

    pub fn delete_file(&mut self, net: &Net, band: &str, f: &FileInfo) {
        self.op(net, format!("Suppression de « {} »…", f.nom), "deleteDocument", json!({ "band": band, "fileId": f.id }));
    }

    /// `portee` : `commune` ou `projet`.
    pub fn create_list(&mut self, net: &Net, portee: &str, nom: &str) {
        self.op(net, format!("Création de la liste « {nom} »…"), "createList", json!({ "portee": portee, "nom": nom }));
    }

    pub fn rename_list(&mut self, net: &Net, band: &str, nom: &str) {
        self.op(net, "Renommage…".into(), "renameList", json!({ "band": band, "nom": nom }));
    }

    pub fn delete_list(&mut self, net: &Net, band: &Band) {
        self.op(net, format!("Suppression de la liste « {} »…", band.nom), "deleteList", json!({ "band": band.key }));
    }

    pub fn move_list(&mut self, net: &Net, band: &str, sens: i32) {
        self.op(net, "Déplacement…".into(), "moveList", json!({ "band": band, "sens": sens }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(nom: &str, mime: &str) -> FileInfo {
        FileInfo { id: "abc".into(), nom: nom.into(), mime: mime.into(), taille: 0.0, modifie: "2026-11-26T10:00:00Z".into() }
    }

    #[test]
    fn kinds_and_cache_names() {
        assert_eq!(kind_of(&file("Bible.pdf", "application/pdf")), "pdf");
        assert_eq!(kind_of(&file("Doc", "application/vnd.google-apps.document")), "pdf");
        assert_eq!(kind_of(&file("moodboard.JPG", "image/jpeg")), "image");
        assert_eq!(kind_of(&file("build.zip", "application/zip")), "autre");
        assert!(doc_path(&file("Doc", "application/vnd.google-apps.document")).to_string_lossy().ends_with(".pdf"));
        // Extension douteuse (chemin, caractères) : jamais reprise telle quelle.
        assert!(doc_path(&file("x.p/../df", "application/octet-stream")).to_string_lossy().ends_with(".bin"));
        // Aucun type exécutable n'est ouvert directement.
        for ext in ["exe", "bat", "cmd", "ps1", "vbs", "js", "hta", "msi", "lnk", "scr", "com", "jar", "bin"] {
            assert!(!SAFE_EXT.contains(&ext), "{ext}");
        }
    }
}
