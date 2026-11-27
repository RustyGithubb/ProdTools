//! Panneaux superposés, DA de WorkTable (repris de `search.rs` : `Backdrop`, `overlay_frame`, `blur`).
//!
//! - Fond : capture floutée + voile sombre, fondu 0,14 s ; clic dessus ou Échap = fermeture.
//! - Boîte : 640 px (min(largeur − 40)), centrée, haut à 16 % de la fenêtre, glissement de 12 px,
//!   étirée jusqu'à 16 % du bas ; en-tête fixe, contenu qui défile.
//!
//! Performance : le flou est calculé hors du fil de l'interface (voir [`Backdrop`]).

use std::sync::{Arc, Mutex};
use std::time::Instant;

use eframe::egui::{self, Color32, ColorImage, CornerRadius, Key, Modifiers, Pos2, Rect, RichText, Sense, Stroke};

use crate::theme;

/// Durée des fondus du fond.
const FADE: f32 = 0.14;

/// Fond flouté d'un panneau.
///
/// La capture arrive sur le fil de l'interface ; le flou part dans un fil d'arrière-plan pour ne
/// jamais figer le fondu d'ouverture. En attendant, seul le voile sombre s'affiche, puis l'image
/// floutée apparaît en fondu.
#[derive(Default)]
pub struct Backdrop {
    /// Image floutée prête, avec le numéro d'ouverture qui l'a demandée.
    shot: Arc<Mutex<Option<(u64, ColorImage)>>>,
    /// Numéro de l'ouverture en cours (le résultat d'une ouverture précédente est ignoré).
    generation: u64,
    texture: Option<egui::TextureHandle>,
    opened_at: Option<Instant>,
    /// Arrivée de l'image floutée (début de son fondu).
    texture_at: Option<Instant>,
    /// Ouverture : le fond passe une fois au premier plan (voir [`panel`]).
    raise: bool,
}

impl Backdrop {
    /// Ouverture : capture de l'image affichée (le panneau est encore transparent).
    pub fn start(&mut self, ctx: &egui::Context) {
        self.texture = None;
        self.texture_at = None;
        self.opened_at = Some(Instant::now());
        self.raise = true;
        self.generation += 1;
        let generation = self.generation;
        let slot = self.shot.clone();
        let c = ctx.clone();
        ctx.request_screenshot(move |img| {
            // Rien de lourd ici (fil de l'interface) : le flou part en arrière-plan.
            std::thread::spawn(move || {
                let blurred = blur(&img, 4, 3);
                if let Ok(mut s) = slot.lock() {
                    *s = Some((generation, blurred));
                }
                c.request_repaint();
            });
        });
    }

    pub fn clear(&mut self) {
        self.texture = None;
        self.texture_at = None;
    }

    /// Dessine le fond ; renvoie (avancement du fondu 0..1, clic sur le fond).
    pub fn show(&mut self, ctx: &egui::Context, id: &str) -> (f32, bool) {
        self.show_in(ctx, id, egui::Order::Tooltip)
    }

    /// Même fond, à un autre niveau (panneaux : `Foreground`, pour que leurs listes déroulantes
    /// s'ouvrent devant eux).
    pub fn show_in(&mut self, ctx: &egui::Context, id: &str, order: egui::Order) -> (f32, bool) {
        let screen = ctx.content_rect();
        if let Some((generation, img)) = self.shot.lock().ok().and_then(|mut s| s.take())
            && generation == self.generation
        {
            self.texture = Some(ctx.load_texture(format!("{id}_tex"), img, egui::TextureOptions::LINEAR));
            self.texture_at = Some(Instant::now());
        }
        let fade = |t: Option<Instant>| t.map(|t| (t.elapsed().as_secs_f32() / FADE).min(1.0)).unwrap_or(1.0);
        let k = fade(self.opened_at);
        let image_k = fade(self.texture_at);
        if k < 1.0 || image_k < 1.0 {
            ctx.request_repaint();
        }
        let mut clicked = false;
        egui::Area::new(egui::Id::unique(id)).order(order).fixed_pos(screen.min).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            let p = ui.painter();
            if let Some(t) = &self.texture {
                let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                p.image(t.id(), r, uv, theme::overlay((255.0 * k * image_k) as u8));
            }
            p.rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha((80.0 * k) as u8));
            clicked = resp.clicked();
        });
        (k, clicked)
    }
}

/// Cadre de la boîte d'un panneau. Fond = surface du thème choisi (légèrement transparente), jamais
/// une couleur fixe : le panneau change avec le thème (clair ou sombre).
pub fn overlay_frame() -> egui::Frame {
    let s = theme::SURFACE();
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(s.r(), s.g(), s.b(), 0xF4))
        .stroke(Stroke::new(1.0, theme::overlay(28)))
        .corner_radius(CornerRadius::same(16))
        .shadow(egui::Shadow { offset: [0, 18], blur: 48, spread: 0, color: Color32::from_black_alpha(170) })
        .inner_margin(egui::Margin::same(14))
}

/// Panneau complet : fond, boîte de 640 px, en-tête fixe, corps qui défile. Renvoie `true` s'il
/// faut fermer.
pub fn panel(ctx: &egui::Context, bg: &mut Backdrop, id: &str, header: impl FnOnce(&mut egui::Ui), body: impl FnOnce(&mut egui::Ui)) -> bool {
    panel_with(ctx, bg, id, false, header, body)
}

/// Même panneau, large comme les Réglages de WorkTable (16 % de marge de chaque côté) : listes,
/// tableaux de droits, matières.
pub fn wide_panel(ctx: &egui::Context, bg: &mut Backdrop, id: &str, header: impl FnOnce(&mut egui::Ui), body: impl FnOnce(&mut egui::Ui)) -> bool {
    panel_with(ctx, bg, id, true, header, body)
}

fn panel_with(ctx: &egui::Context, bg: &mut Backdrop, id: &str, wide: bool, header: impl FnOnce(&mut egui::Ui), body: impl FnOnce(&mut egui::Ui)) -> bool {
    // Niveau Foreground (comme les Réglages de WorkTable) : les listes déroulantes (rôles, corps
    // de métier, filtres…) s'ouvrent au-dessus du panneau, pas dessous.
    let backdrop_id = format!("{id}_backdrop");
    let (k, mut close) = bg.show_in(ctx, &backdrop_id, egui::Order::Foreground);
    // Liste ouverte : Échap et le clic à côté la ferment, elle, pas le panneau.
    if egui::Popup::is_any_open(ctx) {
        close = false;
    } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        close = true;
    }
    let screen = ctx.content_rect();
    let w = if wide { screen.width() * (1.0 - 2.0 * 0.16) } else { 640.0_f32.min(screen.width() - 40.0) };
    let top = screen.top() + screen.height() * 0.16 - (1.0 - k) * 12.0;
    let box_id = egui::Id::unique(id);
    egui::Area::new(box_id).order(egui::Order::Foreground).fixed_pos(Pos2::new(screen.center().x - w / 2.0, top)).show(ctx, |ui| {
        ui.multiply_opacity(k);
        overlay_frame().show(ui, |ui| {
            ui.set_width(w - 28.0);
            header(ui);
            rule(ui);
            let bottom = screen.bottom() - screen.height() * 0.16;
            let h = (bottom - 14.0 - ui.cursor().top()).max(120.0);
            egui::ScrollArea::vertical().min_scrolled_height(h).max_height(h).auto_shrink([false, false]).show(ui, body);
        });
    });
    let backdrop = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique(&backdrop_id));
    // À l'ouverture, le fond passe devant les pilules (même niveau) ; ensuite les listes
    // déroulantes ouvertes plus tard restent devant lui.
    if std::mem::take(&mut bg.raise) {
        ctx.move_to_top(backdrop);
    }
    // La boîte reste juste au-dessus de son fond, même après un clic sur le fond.
    ctx.set_sublayer(backdrop, egui::LayerId::new(egui::Order::Foreground, box_id));
    close
}

/// Filet `BORDER` avec 8 px avant et après.
pub fn rule(ui: &mut egui::Ui) {
    ui.add_space(8.0);
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, theme::BORDER()));
    ui.add_space(8.0);
}

/// Titre de section (gras).
pub fn section(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).strong().color(theme::TEXT()));
    ui.add_space(4.0);
}

/// Rayon des flous boîte.
const BLUR_R: usize = 3;

/// Flou approchant un flou gaussien : réduction d'un facteur `down`, puis `passes` flous boîte
/// horizontaux et verticaux.
///
/// Performance : entiers et somme glissante (coût indépendant du rayon) ; appelé hors du fil de
/// l'interface (voir [`Backdrop::start`]).
pub fn blur(img: &ColorImage, down: usize, passes: usize) -> ColorImage {
    let (w, h) = (img.size[0], img.size[1]);
    let (sw, sh) = ((w / down).max(1), (h / down).max(1));
    // 1. Réduction : moyenne de chaque bloc `down` × `down`.
    let mut px: Vec<[u32; 3]> = vec![[0; 3]; sw * sh];
    for y in 0..sh {
        for x in 0..sw {
            let mut acc = [0u32; 3];
            let mut n = 0u32;
            for iy in (y * down)..((y + 1) * down).min(h) {
                for ix in (x * down)..((x + 1) * down).min(w) {
                    let c = img.pixels[iy * w + ix];
                    acc[0] += c.r() as u32;
                    acc[1] += c.g() as u32;
                    acc[2] += c.b() as u32;
                    n += 1;
                }
            }
            let n = n.max(1);
            px[y * sw + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
        }
    }
    // 2. Flous boîte : lignes puis colonnes.
    let mut line = Vec::with_capacity(sw.max(sh));
    for _ in 0..passes {
        for y in 0..sh {
            box_line(&mut px, &mut line, sw, |x| y * sw + x);
        }
        for x in 0..sw {
            box_line(&mut px, &mut line, sh, |y| y * sw + x);
        }
    }
    let rgba: Vec<u8> = px.iter().flat_map(|c| [c[0] as u8, c[1] as u8, c[2] as u8, 255]).collect();
    ColorImage::from_rgba_unmultiplied([sw, sh], &rgba)
}

/// Flou boîte d'une ligne (ou colonne) de `len` pixels, repérés par `at(i)` ; bords répétés.
/// `line` : tampon réutilisé (copie de la ligne avant modification).
fn box_line(px: &mut [[u32; 3]], line: &mut Vec<[u32; 3]>, len: usize, at: impl Fn(usize) -> usize) {
    line.clear();
    line.extend((0..len).map(|i| px[at(i)]));
    let get = |i: isize| line[i.clamp(0, len as isize - 1) as usize];
    let r = BLUR_R as isize;
    let mut acc = [0u32; 3];
    for k in -r..=r {
        let c = get(k);
        for ch in 0..3 {
            acc[ch] += c[ch];
        }
    }
    let n = (2 * BLUR_R + 1) as u32;
    for i in 0..len {
        px[at(i)] = [acc[0] / n, acc[1] / n, acc[2] / n];
        // Fenêtre suivante : on ajoute le pixel qui entre, on retire celui qui sort.
        let (add, sub) = (get(i as isize + r + 1), get(i as isize - r));
        for ch in 0..3 {
            acc[ch] = acc[ch] + add[ch] - sub[ch];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_keeps_flat_color() {
        let img = ColorImage::new([40, 24], vec![Color32::from_rgb(100, 150, 200); 40 * 24]);
        let out = blur(&img, 4, 3);
        assert_eq!(out.size, [10, 6]);
        assert!(out.pixels.iter().all(|c| *c == Color32::from_rgb(100, 150, 200)));
    }
}
