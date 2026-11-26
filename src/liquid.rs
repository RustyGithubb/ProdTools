//! Surlignage « liquide » (repris de WorkTable `liquid.rs`) : la forme de sélection s'écoule d'un
//! élément à l'autre. Le bord avant part en premier, le bord arrière suit ; la forme s'étire pendant
//! le trajet puis se resserre sur la cible. Réglages fixes : ceux par défaut de WorkTable
//! (450 ms, opacité 1, courbe « ease in-out »).
//!
//! ```ignore
//! let mut hl = Liquid::begin(ui, "nav");   // avant les éléments
//! … pour l'élément sélectionné : hl.target(rect, clé);
//! hl.end(ui, couleur, rayon);             // après les éléments
//! ```

use std::f32::consts::PI;

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Shape, layers::ShapeIdx, vec2};

const DURATION: f64 = 0.45;

/// Courbe « ease in-out » cubique.
fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

#[derive(Clone, Default)]
struct State {
    /// Rectangles relatifs à l'origine du conteneur (suivent le défilement).
    from: Option<Rect>,
    to: Option<Rect>,
    key: Option<u64>,
    start: f64,
}

pub struct Liquid {
    id: egui::Id,
    slot: ShapeIdx,
    origin: Pos2,
    /// Forme affichée cette image (coordonnées écran) et son opacité.
    current: Option<(Rect, f32)>,
    target: Option<(Rect, u64)>,
}

impl Liquid {
    pub fn begin(ui: &egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        let id = egui::Id::unique(("pt_liquid", salt));
        let origin = ui.min_rect().min;
        let slot = ui.painter().add(Shape::Noop);
        let state: State = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
        let now = ui.input(|i| i.time);
        let current = frame_rect(&state, now).map(|(r, a)| (r.translate(origin.to_vec2()), a));
        Liquid { id, slot, origin, current, target: None }
    }

    /// Déclare l'élément sélectionné (`key` l'identifie ; un changement de clé lance l'animation).
    pub fn target(&mut self, rect: Rect, key: impl std::hash::Hash + std::fmt::Debug) {
        self.target = Some((rect, egui::Id::unique(key).value()));
    }

    /// Part de `rect` recouverte par la forme (0 à 1) : sert à inverser la couleur du contenu.
    pub fn coverage(&self, rect: Rect) -> f32 {
        let Some((cur, alpha)) = self.current else { return 0.0 };
        let i = cur.intersect(rect);
        if i.width() <= 0.0 || i.height() <= 0.0 {
            return 0.0;
        }
        (i.area() / rect.area()).clamp(0.0, 1.0) * alpha
    }

    pub fn end(self, ui: &egui::Ui, fill: Color32, radius: f32) {
        let ctx = ui.ctx();
        let now = ui.input(|i| i.time);
        let mut state: State = ctx.data(|d| d.get_temp(self.id)).unwrap_or_default();
        let new_to = self.target.map(|(r, _)| r.translate(-self.origin.to_vec2()));
        let new_key = self.target.map(|(_, k)| k);
        if new_key != state.key {
            // Nouvelle sélection : on part de la forme actuellement affichée.
            state.from = frame_rect(&state, now).map(|(r, _)| r);
            state.to = new_to;
            state.key = new_key;
            state.start = now;
        } else {
            // Même élément : il a pu bouger (redimensionnement) → on suit sans animer.
            state.to = new_to;
        }
        if let Some((r, alpha)) = frame_rect(&state, now) {
            let r = r.translate(self.origin.to_vec2());
            let rr = radius.min(r.height() / 2.0).min(r.width() / 2.0).max(0.0) as u8;
            ui.painter().set(self.slot, Shape::rect_filled(r, CornerRadius::same(rr), fill.gamma_multiply(alpha.clamp(0.0, 1.0))));
        }
        if progress(&state, now) < 1.0 {
            ctx.request_repaint();
        }
        ctx.data_mut(|d| d.insert_temp(self.id, state));
    }
}

fn progress(s: &State, now: f64) -> f32 {
    ((now - s.start) / DURATION).clamp(0.0, 1.0) as f32
}

/// Forme (relative) et opacité à l'instant `now`.
fn frame_rect(s: &State, now: f64) -> Option<(Rect, f32)> {
    let t = progress(s, now);
    match (s.from, s.to) {
        (Some(from), Some(to)) => Some((flow(from, to, t), 1.0)),
        // Apparition : la goutte gonfle depuis son centre.
        (None, Some(to)) => Some((Rect::from_center_size(to.center(), to.size() * (0.55 + 0.45 * ease_in_out(t))), t.min(1.0))),
        // Disparition : elle se résorbe.
        (Some(from), None) => (t < 1.0).then(|| (Rect::from_center_size(from.center(), from.size() * (1.0 - 0.45 * ease_in_out(t))), 1.0 - t)),
        (None, None) => None,
    }
}

/// Déplacement liquide de `from` vers `to`.
fn flow(from: Rect, to: Rect, t: f32) -> Rect {
    if t >= 1.0 {
        return to;
    }
    // Bord avant en avance, bord arrière en retard.
    let lead = ease_in_out((t / 0.8).min(1.0));
    let trail = ease_in_out(((t - 0.2) / 0.8).max(0.0));
    let lerp = |a: f32, b: f32, k: f32| a + (b - a) * k;
    let (dx, dy) = (to.center().x - from.center().x, to.center().y - from.center().y);
    let (left, right) = if dx >= 0.0 {
        (lerp(from.left(), to.left(), trail), lerp(from.right(), to.right(), lead))
    } else {
        (lerp(from.left(), to.left(), lead), lerp(from.right(), to.right(), trail))
    };
    let (top, bottom) = if dy >= 0.0 {
        (lerp(from.top(), to.top(), trail), lerp(from.bottom(), to.bottom(), lead))
    } else {
        (lerp(from.top(), to.top(), lead), lerp(from.bottom(), to.bottom(), trail))
    };
    let mut r = Rect::from_min_max(Pos2::new(left.min(right), top.min(bottom)), Pos2::new(left.max(right), top.max(bottom)));
    // Amincissement perpendiculaire au mouvement, maximal à mi-parcours.
    let squeeze = 1.0 - 0.22 * (PI * t).sin();
    let c = r.center();
    r = if dy.abs() >= dx.abs() { Rect::from_center_size(c, vec2(r.width() * squeeze, r.height())) } else { Rect::from_center_size(c, vec2(r.width(), r.height() * squeeze)) };
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flow_stretches_then_lands() {
        let a = Rect::from_min_size(Pos2::new(0.0, 0.0), vec2(40.0, 40.0));
        let b = Rect::from_min_size(Pos2::new(0.0, 200.0), vec2(40.0, 40.0));
        assert_eq!(flow(a, b, 0.0), Rect::from_center_size(a.center(), a.size()));
        let mid = flow(a, b, 0.5);
        assert!(mid.height() > 40.0, "étirée pendant le trajet : {mid:?}");
        assert!(mid.width() < 40.0, "amincie : {mid:?}");
        assert_eq!(flow(a, b, 1.0), b);
    }
}
