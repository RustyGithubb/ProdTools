//! Liseuse plein écran (étape 11), au-dessus de toute l'app, sur fond flouté (DA des panneaux).
//!
//! - **PDF façon magazine** : couverture seule à droite, puis doubles pages (2–3, 4–5…) ; la page
//!   tourne autour de la reliure (voir [`flip`]). Pages rendues par Windows dans un fil dédié
//!   (voir [`pdf`]), seulement autour de la double page affichée (mémoire limitée).
//! - **Image** : aperçu ajusté à la fenêtre.
//!
//! Commandes : → / Page suivante / Espace = page suivante ; ← / Page précédente = page précédente ;
//! clic sur la moitié droite ou gauche du magazine ; ‹ › sur les côtés ; Échap, ✕ ou clic hors du
//! document = fermer.

pub mod flip;
pub mod pdf;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use eframe::egui::{self, Align2, Color32, ColorImage, CornerRadius, FontId, Key, Modifiers, Pos2, Rect, Sense, Stroke, TextureHandle, vec2};

use crate::overlay::Backdrop;
use crate::theme;
use flip::Side;

/// Durée d'une page tournée.
const FLIP: f64 = 0.65;
/// Marges autour du magazine (haut : titre, bas : numéros de page, côtés : boutons ‹ ›).
const MARGIN_TOP: f32 = 64.0;
const MARGIN_BOTTOM: f32 = 64.0;
const MARGIN_SIDE: f32 = 90.0;

#[derive(Default)]
pub struct Reader {
    view: Option<View>,
    bg: Backdrop,
}

enum View {
    Book(Box<Book>),
    Picture(Picture),
}

/// Animation de page : de la double page `from` vers `to` (voisines), commencée à `start`.
struct Flip {
    from: usize,
    to: usize,
    start: f64,
}

struct Book {
    nom: String,
    path: PathBuf,
    doc: pdf::Doc,
    /// Taille (points) de chaque page, connue à l'ouverture.
    sizes: Option<Vec<[f32; 2]>>,
    pages: HashMap<u32, TextureHandle>,
    requested: HashSet<u32>,
    /// Largeur de rendu des pages (pixels).
    render_w: u32,
    spread: usize,
    flip: Option<Flip>,
    error: Option<String>,
}

struct Picture {
    nom: String,
    rx: Option<Receiver<Option<ColorImage>>>,
    tex: Option<TextureHandle>,
    error: bool,
}

/// Pages (gauche, droite) de la double page `s` d'un document de `n` pages.
fn spread_pages(s: usize, n: u32) -> [Option<u32>; 2] {
    if s == 0 {
        return [None, (n > 0).then_some(0)];
    }
    let (l, r) = (2 * s as u32 - 1, 2 * s as u32);
    [(l < n).then_some(l), (r < n).then_some(r)]
}

/// Nombre de doubles pages (la couverture compte pour une).
fn spread_count(n: u32) -> usize {
    if n == 0 { 0 } else { 1 + n as usize / 2 }
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

impl Reader {
    pub fn open_pdf(&mut self, ctx: &egui::Context, path: PathBuf, nom: String) {
        self.bg.start(ctx);
        let doc = pdf::Doc::open(path.clone(), ctx);
        self.view =
            Some(View::Book(Box::new(Book { nom, path, doc, sizes: None, pages: HashMap::new(), requested: HashSet::new(), render_w: 1200, spread: 0, flip: None, error: None })));
    }

    pub fn open_image(&mut self, ctx: &egui::Context, path: PathBuf, nom: String) {
        self.bg.start(ctx);
        let (tx, rx) = channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(std::fs::read(&path).ok().and_then(|b| crate::documents::decode(&b)));
            ctx2.request_repaint();
        });
        self.view = Some(View::Picture(Picture { nom, rx: Some(rx), tex: None, error: false }));
    }

    fn close(&mut self) {
        self.view = None;
        self.bg.clear();
    }

    /// Dessine la liseuse si elle est ouverte.
    pub fn show(&mut self, ctx: &egui::Context) {
        if self.view.is_none() {
            return;
        }
        let (k, _) = self.bg.show(ctx, "reader_backdrop");
        let mut close = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let screen = ctx.content_rect();
        let id = egui::Id::unique("pt_reader");
        egui::Area::new(id).order(egui::Order::Tooltip).fixed_pos(screen.min).show(ctx, |ui| {
            ui.multiply_opacity(k);
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            // Voile plus sombre que celui des panneaux : le document ressort.
            ui.painter().rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(110));
            let content = match self.view.as_mut() {
                Some(View::Book(b)) => b.show(ui, rect, &resp),
                Some(View::Picture(p)) => p.show(ui, rect),
                None => None,
            };
            // Clic hors du document : fermeture.
            if resp.clicked()
                && let (Some(c), Some(pt)) = (content, resp.interact_pointer_pos())
                && !c.contains(pt)
            {
                close = true;
            }
            if close_button(ui, rect) {
                close = true;
            }
        });
        ctx.move_to_top(egui::LayerId::new(egui::Order::Tooltip, id));
        if close {
            self.close();
        }
    }
}

/// Bouton ✕ en haut à droite ; `true` au clic.
fn close_button(ui: &mut egui::Ui, screen: Rect) -> bool {
    let r = Rect::from_center_size(Pos2::new(screen.right() - 36.0, screen.top() + 32.0), vec2(32.0, 32.0));
    let resp = ui.interact(r, egui::Id::unique("pt_reader_close"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let fill = if resp.hovered() { theme::overlay(40) } else { theme::overlay(18) };
    ui.painter().circle_filled(r.center(), 16.0, fill);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, "✕", FontId::proportional(15.0), theme::TEXT());
    resp.clicked()
}

/// Bouton rond ‹ ou › ; `true` au clic.
fn side_button(ui: &mut egui::Ui, center: Pos2, label: &str, enabled: bool) -> bool {
    let r = Rect::from_center_size(center, vec2(44.0, 44.0));
    let resp = ui.interact(r, egui::Id::unique(("pt_reader_side", label)), Sense::click());
    let alpha = if !enabled {
        8
    } else if resp.hovered() {
        44
    } else {
        20
    };
    ui.painter().circle_filled(center, 22.0, theme::overlay(alpha));
    let c = if enabled { theme::TEXT() } else { theme::TEXT_FAINT() };
    ui.painter().text(center, Align2::CENTER_CENTER, label, FontId::proportional(24.0), c);
    enabled && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn title(ui: &egui::Ui, screen: Rect, text: &str) {
    ui.painter().text(Pos2::new(screen.left() + 32.0, screen.top() + 32.0), Align2::LEFT_CENTER, text, theme::title_font(17.0), theme::TEXT());
}

impl Book {
    /// Messages du fil de rendu.
    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.doc.rx.try_recv() {
            match m {
                pdf::Msg::Opened(sizes) => {
                    // Largeur de rendu : pages nettes à la hauteur de l'écran (écrans haute densité compris).
                    let screen = ctx.content_rect();
                    let max_aspect = sizes.iter().map(|s| s[0] / s[1].max(1.0)).fold(0.0_f32, f32::max);
                    let h_px = (screen.height() - MARGIN_TOP - MARGIN_BOTTOM) * ctx.pixels_per_point();
                    self.render_w = (h_px * max_aspect).clamp(400.0, 2400.0) as u32;
                    self.sizes = Some(sizes);
                }
                pdf::Msg::Page(i, img) => {
                    self.pages.insert(i, ctx.load_texture(format!("pt_reader_page_{i}"), img, egui::TextureOptions::LINEAR));
                }
                pdf::Msg::Error(e) => self.error = Some(e),
            }
        }
    }

    /// Demande les pages autour de la double page affichée ; libère les plus éloignées.
    ///
    /// Ordre : double page affichée, puis celle visée par l'animation, puis les voisines (les
    /// pages visibles arrivent en premier). Largeur bornée par la taille de texture du GPU
    /// (`max_side`) : une page très haute et étroite ne dépasse jamais la limite.
    fn keep_pages(&mut self, n: u32, sizes: &[[f32; 2]], max_side: usize) {
        let mut order: Vec<u32> = spread_pages(self.spread, n).into_iter().flatten().collect();
        if let Some(f) = &self.flip {
            order.extend(spread_pages(f.to, n).into_iter().flatten());
        }
        let around = |s: usize| (s.saturating_sub(1)..=s + 1).flat_map(move |x| spread_pages(x, n)).flatten();
        order.extend(around(self.spread));
        if let Some(f) = &self.flip {
            order.extend(around(f.to));
        }
        let wanted: HashSet<u32> = order.iter().copied().collect();
        for i in order {
            if self.requested.insert(i) {
                let [w, h] = sizes[i as usize];
                let limit = (max_side as f32 * w / h.max(1.0)).min(max_side as f32) as u32;
                self.doc.request(i, self.render_w.min(limit).max(1));
            }
        }
        // Mémoire : seules les pages à ±2 doubles pages restent chargées.
        let far = |i: &u32| {
            let s = (*i as usize).div_ceil(2);
            s + 2 < self.spread || s > self.spread + 2
        };
        self.pages.retain(|i, _| !far(i));
        self.requested.retain(|i| !far(i) || wanted.contains(i));
    }

    /// Lance l'animation vers la double page voisine (`dir` = ±1), si elle existe.
    fn turn(&mut self, dir: i32, now: f64, n: u32) {
        if self.flip.is_some() {
            return;
        }
        let to = self.spread as i64 + dir as i64;
        if to < 0 || to as usize >= spread_count(n) {
            return;
        }
        self.flip = Some(Flip { from: self.spread, to: to as usize, start: now });
    }

    /// Dessine le magazine ; renvoie son rectangle (clic dehors = fermeture).
    fn show(&mut self, ui: &mut egui::Ui, screen: Rect, resp: &egui::Response) -> Option<Rect> {
        self.poll(ui.ctx());
        title(ui, screen, &self.nom);
        let Some(sizes) = self.sizes.clone() else {
            let c = screen.center();
            match &self.error {
                Some(e) => {
                    ui.painter().text(c, Align2::CENTER_CENTER, e, FontId::proportional(14.0), theme::TEXT_MUTED());
                    let r = Rect::from_center_size(c + vec2(0.0, 36.0), vec2(280.0, 30.0));
                    if ui.put(r, egui::Button::new("Ouvrir avec l'application par défaut")).clicked() {
                        let _ = open::that(&self.path);
                    }
                }
                None => {
                    ui.put(Rect::from_center_size(c, vec2(32.0, 32.0)), egui::Spinner::new().size(28.0));
                }
            }
            return None;
        };
        let n = sizes.len() as u32;
        let (now, max_side) = ui.input(|i| (i.time, i.max_texture_side));

        // Commandes clavier.
        let (next, prev) = ui
            .input(|i| (i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::PageDown) || i.key_pressed(Key::Space), i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::PageUp)));
        if next {
            self.turn(1, now, n);
        }
        if prev {
            self.turn(-1, now, n);
        }

        // Fin de l'animation.
        let mut t = 1.0;
        if let Some(f) = &self.flip {
            t = ((now - f.start) / FLIP) as f32;
            if t >= 1.0 {
                self.spread = f.to;
                self.flip = None;
                t = 1.0;
            } else {
                ui.ctx().request_repaint();
            }
        }
        self.keep_pages(n, &sizes, max_side);

        // Mise en page : hauteur commune, largeur de chaque page selon ses proportions.
        let area = Rect::from_min_max(Pos2::new(screen.left() + MARGIN_SIDE, screen.top() + MARGIN_TOP), Pos2::new(screen.right() - MARGIN_SIDE, screen.bottom() - MARGIN_BOTTOM));
        let max_aspect = sizes.iter().map(|s| s[0] / s[1].max(1.0)).fold(0.1_f32, f32::max);
        let h = area.height().min(area.width() / 2.0 / max_aspect);
        let (top, bottom) = (area.center().y - h / 2.0, area.center().y + h / 2.0);
        let spine = area.center().x;
        let width_of = |i: u32| h * sizes[i as usize][0] / sizes[i as usize][1].max(1.0);
        let page_rect = |i: u32, side: Side| match side {
            Side::Left => Rect::from_min_max(Pos2::new(spine - width_of(i), top), Pos2::new(spine, bottom)),
            Side::Right => Rect::from_min_max(Pos2::new(spine, top), Pos2::new(spine + width_of(i), bottom)),
        };
        let p = ui.painter().clone();
        let draw_flat = |i: Option<u32>, side: Side, pages: &HashMap<u32, TextureHandle>| {
            let Some(i) = i else { return };
            let r = page_rect(i, side);
            // Ombre portée du magazine sur le fond.
            p.add(egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(140) }.as_shape(r, CornerRadius::ZERO));
            match pages.get(&i) {
                Some(t) => flip::flat(&p, t.id(), r),
                None => {
                    p.rect_filled(r, CornerRadius::ZERO, Color32::from_gray(232));
                }
            }
            flip::spine_shadow(&p, spine, top, bottom, side, 1.0);
        };

        // Pages à plat, et page qui tourne.
        let mut bounds = Rect::NOTHING;
        match &self.flip {
            None => {
                let [l, r] = spread_pages(self.spread, n);
                draw_flat(l, Side::Left, &self.pages);
                draw_flat(r, Side::Right, &self.pages);
                for (i, s) in [(l, Side::Left), (r, Side::Right)] {
                    if let Some(i) = i {
                        bounds = bounds.union(page_rect(i, s));
                    }
                }
            }
            Some(f) => {
                let forward = f.to > f.from;
                let [from_l, from_r] = spread_pages(f.from, n);
                let [to_l, to_r] = spread_pages(f.to, n);
                // Dessous : ce qui reste immobile de part et d'autre.
                let (under_l, under_r) = if forward { (from_l, to_r) } else { (to_l, from_r) };
                draw_flat(under_l, Side::Left, &self.pages);
                draw_flat(under_r, Side::Right, &self.pages);
                let e = ease(t);
                // Première moitié : la page quitte son côté ; seconde : elle se pose de l'autre.
                let (page, side, fold) = match (forward, e < 0.5) {
                    (true, true) => (from_r, Side::Right, (std::f32::consts::PI * e).cos()),
                    (true, false) => (to_l, Side::Left, -(std::f32::consts::PI * e).cos()),
                    (false, true) => (from_l, Side::Left, (std::f32::consts::PI * e).cos()),
                    (false, false) => (to_r, Side::Right, -(std::f32::consts::PI * e).cos()),
                };
                if let Some(i) = page {
                    let leaf = flip::Leaf { spine_x: spine, width: width_of(i), top, bottom };
                    flip::cast_shadow(&p, leaf, fold, if side == Side::Right { Side::Left } else { Side::Right });
                    flip::turning(&p, self.pages.get(&i).map(|t| t.id()), leaf, fold, side);
                }
                bounds = Rect::from_min_max(Pos2::new(spine - h * max_aspect, top), Pos2::new(spine + h * max_aspect, bottom));
            }
        }

        // Numéros de page.
        let shown = self.flip.as_ref().map_or(self.spread, |f| f.to);
        let label = match spread_pages(shown, n) {
            [None, Some(_)] => format!("Couverture · {n} pages"),
            [Some(l), Some(r)] => format!("Pages {}–{} / {n}", l + 1, r + 1),
            [Some(l), None] => format!("Page {} / {n}", l + 1),
            _ => String::new(),
        };
        p.text(Pos2::new(screen.center().x, screen.bottom() - MARGIN_BOTTOM / 2.0), Align2::CENTER_CENTER, label, FontId::proportional(13.0), theme::TEXT_MUTED());
        if let Some(e) = &self.error {
            p.text(Pos2::new(screen.center().x, screen.bottom() - 14.0), Align2::CENTER_CENTER, e, FontId::proportional(11.0), theme::TODAY());
        }

        // Boutons ‹ › et clic sur une moitié du magazine.
        let last = spread_count(n).saturating_sub(1);
        if side_button(ui, Pos2::new(screen.left() + MARGIN_SIDE / 2.0, area.center().y), "‹", self.spread > 0) {
            self.turn(-1, now, n);
        }
        if side_button(ui, Pos2::new(screen.right() - MARGIN_SIDE / 2.0, area.center().y), "›", self.spread < last) {
            self.turn(1, now, n);
        }
        if resp.clicked()
            && let Some(pt) = resp.interact_pointer_pos()
            && bounds.contains(pt)
        {
            self.turn(if pt.x >= spine { 1 } else { -1 }, now, n);
        }
        // Page lancée par un bouton ou un clic : l'animation démarre tout de suite.
        if self.flip.is_some() {
            ui.ctx().request_repaint();
        }
        // Le cadre englobe aussi les boutons : un clic dessus ne ferme pas la liseuse.
        Some(bounds.union(Rect::from_min_max(Pos2::new(screen.left(), area.center().y - 22.0), Pos2::new(screen.right(), area.center().y + 22.0))))
    }
}

impl Picture {
    fn show(&mut self, ui: &mut egui::Ui, screen: Rect) -> Option<Rect> {
        if let Some(rx) = &self.rx
            && let Ok(img) = rx.try_recv()
        {
            match img {
                Some(i) => self.tex = Some(ui.ctx().load_texture("pt_reader_picture", i, egui::TextureOptions::LINEAR)),
                None => self.error = true,
            }
            self.rx = None;
        }
        title(ui, screen, &self.nom);
        let area = screen.shrink2(vec2(MARGIN_SIDE, MARGIN_TOP));
        match &self.tex {
            Some(t) => {
                let size = t.size_vec2();
                // Ajustée à la fenêtre, agrandie au plus ×2 (les petites images restent nettes).
                let scale = (area.width() / size.x).min(area.height() / size.y).min(2.0);
                let r = Rect::from_center_size(area.center(), size * scale);
                ui.painter().add(egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(140) }.as_shape(r, CornerRadius::same(6)));
                ui.painter().image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, theme::overlay(30)), egui::StrokeKind::Outside);
                Some(r)
            }
            None if self.error => {
                ui.painter().text(area.center(), Align2::CENTER_CENTER, "Image illisible.", FontId::proportional(14.0), theme::TEXT_MUTED());
                None
            }
            None => {
                ui.put(Rect::from_center_size(area.center(), vec2(32.0, 32.0)), egui::Spinner::new().size(28.0));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magazine_spreads() {
        // 5 pages : couverture, 2–3, 4–5.
        assert_eq!(spread_count(5), 3);
        assert_eq!(spread_pages(0, 5), [None, Some(0)]);
        assert_eq!(spread_pages(1, 5), [Some(1), Some(2)]);
        assert_eq!(spread_pages(2, 5), [Some(3), Some(4)]);
        // 4 pages : la dernière est seule à gauche.
        assert_eq!(spread_count(4), 3);
        assert_eq!(spread_pages(2, 4), [Some(3), None]);
    }
}
