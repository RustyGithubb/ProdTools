//! Pastille du compte : photo Google (téléchargée, gardée dans `data/cache/`) ou initiales.
//! DA de WorkTable : l'image remplit la pastille, liseré `BORDER`, `TEXT_MUTED` au survol,
//! `TEXT` et plus épais quand son menu est ouvert.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use eframe::egui::{self, Align2, Color32, ColorImage, CornerRadius, Pos2, Rect, TextureHandle, vec2};
use sha2::{Digest, Sha256};

use crate::theme;

#[derive(Default)]
pub struct Avatar {
    url: String,
    texture: Option<TextureHandle>,
    rx: Option<Receiver<Option<ColorImage>>>,
}

fn cache_path(url: &str) -> PathBuf {
    let h = Sha256::digest(url.as_bytes());
    PathBuf::from("data/cache").join(format!("avatar_{:02x}{:02x}{:02x}{:02x}.img", h[0], h[1], h[2], h[3]))
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
}

impl Avatar {
    /// Photo du compte (URL Google, vide = initiales). Chargée en arrière-plan, une seule fois.
    pub fn set_url(&mut self, ctx: &egui::Context, url: &str) {
        if url == self.url {
            return;
        }
        self.url = url.to_string();
        self.texture = None;
        self.rx = None;
        if url.is_empty() {
            return;
        }
        let (tx, rx) = channel();
        let (url, ctx) = (url.to_string(), ctx.clone());
        std::thread::spawn(move || {
            let path = cache_path(&url);
            let bytes = std::fs::read(&path).ok().or_else(|| {
                let mut buf = Vec::new();
                let resp = ureq::get(&url).call().ok()?;
                std::io::Read::read_to_end(&mut resp.into_reader(), &mut buf).ok()?;
                let _ = std::fs::create_dir_all("data/cache");
                let _ = std::fs::write(&path, &buf);
                Some(buf)
            });
            let _ = tx.send(bytes.as_deref().and_then(decode));
            ctx.request_repaint();
        });
        self.rx = Some(rx);
    }

    /// À chaque image : récupère la photo téléchargée.
    pub fn tick(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.rx
            && let Ok(img) = rx.try_recv()
        {
            self.texture = img.map(|i| ctx.load_texture("account_avatar", i, egui::TextureOptions::LINEAR));
            self.rx = None;
        }
    }

    /// Image du compte, ronde, centrée sur `c`, de rayon `r` (photo, sinon initiales).
    pub fn paint(&self, p: &egui::Painter, c: Pos2, r: f32, name: &str) {
        match &self.texture {
            Some(t) => {
                let rect = Rect::from_center_size(c, vec2(2.0 * r, 2.0 * r));
                let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                p.add(egui::epaint::RectShape::filled(rect, CornerRadius::same(r.min(255.0) as u8), Color32::WHITE).with_texture(t.id(), uv));
            }
            None => initials(p, c, r, name),
        }
    }
}

/// Initiales sur un disque de couleur tirée du nom (même palette que WorkTable).
pub fn initials(p: &egui::Painter, c: Pos2, r: f32, name: &str) {
    const PALETTE: [[u8; 3]; 8] =
        [[0x5B, 0x8D, 0xEF], [0xD0, 0x6A, 0x4E], [0x4C, 0xAF, 0x7A], [0xA3, 0x6A, 0xD6], [0xE0, 0xA4, 0x3A], [0x3F, 0xA7, 0xB5], [0xC9, 0x5B, 0x8F], [0x7D, 0x8A, 0x99]];
    let h = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let [cr, cg, cb] = PALETTE[(h % PALETTE.len() as u32) as usize];
    p.circle_filled(c, r, Color32::from_rgb(cr, cg, cb));
    let text: String = name.split_whitespace().take(2).filter_map(|w| w.chars().next()).flat_map(|ch| ch.to_uppercase()).collect();
    p.text(c, Align2::CENTER_CENTER, if text.is_empty() { "?".into() } else { text }, theme::editor_font(r * 0.8, true), Color32::WHITE);
}

/// « lea.martin@exemple.fr » → « Lea Martin » (nom d'affichage tant que la personne ne s'est pas connectée).
pub fn name_from_email(email: &str) -> String {
    let local = email.split('@').next().unwrap_or(email);
    local
        .split(['.', '_', '-'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

enum Photo {
    Loading(Receiver<Option<ColorImage>>),
    Ready(TextureHandle),
    Missing,
}

/// Photos des autres comptes (planning, absents du jour) : téléchargées une fois, en cache disque.
#[derive(Default)]
pub struct Photos {
    by_url: std::collections::HashMap<String, Photo>,
}

impl Photos {
    /// Dessine la photo (ou les initiales) ronde, centrée sur `c`, de rayon `r`.
    pub fn paint(&mut self, ctx: &egui::Context, p: &egui::Painter, c: Pos2, r: f32, url: &str, name: &str) {
        if !url.is_empty() && !self.by_url.contains_key(url) {
            let (tx, rx) = channel();
            let (u, ctx2) = (url.to_string(), ctx.clone());
            std::thread::spawn(move || {
                let path = cache_path(&u);
                let bytes = std::fs::read(&path).ok().or_else(|| {
                    let mut buf = Vec::new();
                    let resp = ureq::get(&u).call().ok()?;
                    std::io::Read::read_to_end(&mut resp.into_reader(), &mut buf).ok()?;
                    let _ = std::fs::create_dir_all("data/cache");
                    let _ = std::fs::write(&path, &buf);
                    Some(buf)
                });
                let _ = tx.send(bytes.as_deref().and_then(decode));
                ctx2.request_repaint();
            });
            self.by_url.insert(url.to_string(), Photo::Loading(rx));
        }
        if let Some(Photo::Loading(rx)) = self.by_url.get(url)
            && let Ok(img) = rx.try_recv()
        {
            let photo = match img {
                Some(i) => Photo::Ready(ctx.load_texture(format!("photo_{url}"), i, egui::TextureOptions::LINEAR)),
                None => Photo::Missing,
            };
            self.by_url.insert(url.to_string(), photo);
        }
        match self.by_url.get(url) {
            Some(Photo::Ready(t)) => {
                let rect = Rect::from_center_size(c, vec2(2.0 * r, 2.0 * r));
                let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                p.add(egui::epaint::RectShape::filled(rect, CornerRadius::same(r.min(255.0) as u8), Color32::WHITE).with_texture(t.id(), uv));
            }
            _ => initials(p, c, r, name),
        }
    }
}
