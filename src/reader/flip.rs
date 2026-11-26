//! Dessin des pages de la liseuse : page plate, page en train de tourner, ombres de la reliure.
//!
//! La page qui tourne est un maillage texturé en bandes verticales : son bord de reliure reste
//! fixe, son bord extérieur se rapproche de la reliure (largeur × |cos πt|) et s'agrandit un peu
//! en hauteur (perspective : le bord « vient vers nous »), avec un ombrage qui fonce vers
//! l'extérieur. Ça donne l'illusion d'une page de magazine qui se soulève, sans calcul 3D.

use eframe::egui::{self, Color32, Mesh, Pos2, Rect, TextureId, epaint::Vertex, pos2};

/// Nombre de bandes du maillage (finesse de l'ombrage).
const STRIPS: usize = 16;

/// Côté de la page par rapport à la reliure.
#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Left,
    Right,
}

/// Page posée à plat dans `r`.
pub fn flat(p: &egui::Painter, tex: TextureId, r: Rect) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    p.image(tex, r, uv, Color32::WHITE);
}

/// Géométrie d'une page à plat, accrochée à la reliure.
#[derive(Clone, Copy)]
pub struct Leaf {
    /// Abscisse de la reliure.
    pub spine_x: f32,
    pub width: f32,
    pub top: f32,
    pub bottom: f32,
}

/// Page en train de tourner.
///
/// - `fold` : 1 = à plat, 0 = perpendiculaire (vue par la tranche) ;
/// - `side` : côté où la page se trouve en ce moment.
pub fn turning(p: &egui::Painter, tex: Option<TextureId>, leaf: Leaf, fold: f32, side: Side) {
    let Leaf { spine_x, width, top, bottom } = leaf;
    let fold = fold.clamp(0.0, 1.0);
    let dir = if side == Side::Right { 1.0 } else { -1.0 };
    // Soulèvement maximal à mi-course (fold proche de 0).
    let lift = (bottom - top) * 0.07 * (1.0 - fold);
    let mut mesh = match tex {
        Some(t) => Mesh::with_texture(t),
        None => Mesh::default(),
    };
    for k in 0..=STRIPS {
        let s = k as f32 / STRIPS as f32;
        let x = spine_x + dir * width * fold * s;
        let grow = lift * s;
        // u : 0 au bord gauche de la page, 1 au bord droit.
        let u = if side == Side::Right { s } else { 1.0 - s };
        let shade = 1.0 - 0.45 * (1.0 - fold) * s;
        let g = (255.0 * shade) as u8;
        let color = if tex.is_some() { Color32::from_gray(g) } else { Color32::from_gray((235.0 * shade) as u8) };
        // Sans texture (page pas encore rendue) : UV du pixel blanc d'egui, donc un gris uni.
        let (uv_top, uv_bottom) = if tex.is_some() { (pos2(u, 0.0), pos2(u, 1.0)) } else { (egui::epaint::WHITE_UV, egui::epaint::WHITE_UV) };
        mesh.vertices.push(Vertex { pos: pos2(x, top - grow), uv: uv_top, color });
        mesh.vertices.push(Vertex { pos: pos2(x, bottom + grow), uv: uv_bottom, color });
        if k > 0 {
            let i = (2 * k) as u32;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i + 1, i);
        }
    }
    p.add(mesh);
}

/// Ombre douce le long de la reliure, sur une page à plat (`side` : côté de cette page).
pub fn spine_shadow(p: &egui::Painter, spine_x: f32, top: f32, bottom: f32, side: Side, strength: f32) {
    let w = 36.0;
    let dir = if side == Side::Right { 1.0 } else { -1.0 };
    gradient(p, Pos2::new(spine_x, top), Pos2::new(spine_x + dir * w, bottom), Color32::from_black_alpha((110.0 * strength) as u8));
}

/// Ombre portée par la page qui tourne sur la page qu'elle recouvre (plus forte à mi-course).
pub fn cast_shadow(p: &egui::Painter, leaf: Leaf, fold: f32, side: Side) {
    let Leaf { spine_x, width, top, bottom } = leaf;
    let dir = if side == Side::Right { 1.0 } else { -1.0 };
    let reach = width * fold + 40.0;
    let alpha = (90.0 * (1.0 - fold)).clamp(0.0, 90.0) as u8;
    gradient(p, Pos2::new(spine_x, top), Pos2::new(spine_x + dir * reach.min(width), bottom), Color32::from_black_alpha(alpha));
}

/// Dégradé horizontal de `c` (en `a.x`) vers transparent (en `b.x`), de `a.y` à `b.y`.
fn gradient(p: &egui::Painter, a: Pos2, b: Pos2, c: Color32) {
    let mut mesh = Mesh::default();
    let clear = Color32::TRANSPARENT;
    mesh.colored_vertex(pos2(a.x, a.y), c);
    mesh.colored_vertex(pos2(a.x, b.y), c);
    mesh.colored_vertex(pos2(b.x, a.y), clear);
    mesh.colored_vertex(pos2(b.x, b.y), clear);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    p.add(mesh);
}
