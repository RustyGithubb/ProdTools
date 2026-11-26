//! Barre de navigation verticale en pilule, flottante à gauche (reprise de WorkTable `sidebar.rs`,
//! simplifiée : pas d'aperçu des notifications ni de galerie).
//!
//! - Pilule principale : logo « PT » (clic = choix du projet), filet, onglets du projet ouvert.
//! - Pilule du bas : ⚙ Paramètres du projet, 🛡 Administration (selon les droits).
//! - Pilule Compte en haut à gauche : image du compte.
//!
//! Sélection « liquide », loupe au survol et petite animation au clic, comme dans WorkTable.

use eframe::egui::{self, Color32, CornerRadius, Margin, Order, Painter, Pos2, Rect, Sense, Shadow, Stroke, vec2};

use crate::app::Tab;
use crate::liquid::Liquid;
use crate::theme;

const PILL_WIDTH: f32 = 56.0;
const BUTTON: f32 = 40.0;
const SCREEN_MARGIN: f32 = 16.0;
/// Haut de la pilule Compte : à hauteur des en-têtes de page.
const ACCOUNT_TOP: f32 = 36.0;
const ACCOUNT_H: f32 = PILL_WIDTH;

/// Résultat d'un clic dans la pilule principale.
pub enum Nav {
    /// Logo : retour au choix du projet.
    Home,
    Tab(Tab),
}

/// Boutons de la pilule du bas.
#[derive(Clone, Copy, PartialEq)]
pub enum Bottom {
    Settings,
    Admin,
}

impl Tab {
    pub fn label(self) -> &'static str {
        match self {
            Tab::Dashboard => "Tableau de bord",
            Tab::Documents => "Documents",
            Tab::Validation => "Validation",
        }
    }
}

impl Bottom {
    fn label(self) -> &'static str {
        match self {
            Bottom::Settings => "Paramètres du projet",
            Bottom::Admin => "Administration",
        }
    }
}

fn pill_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::SIDEBAR_BG())
        .stroke(Stroke::new(1.0, theme::BORDER()))
        .corner_radius(CornerRadius::same((PILL_WIDTH / 2.0) as u8))
        .inner_margin(Margin::same(8))
        .shadow(Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(140) })
}

/// Pilule principale. `current` : onglet affiché (`None` : choix du projet) ; `tabs` : onglets
/// disponibles (vide sans projet ouvert) ; `badges` : nombre affiché sur un onglet.
pub fn show(ctx: &egui::Context, window: Rect, current: Option<Tab>, tabs: &[Tab], badges: &[(Tab, usize)], bottom_h: f32) -> Option<Nav> {
    let n = tabs.len() as f32;
    let inner_h = BUTTON + if tabs.is_empty() { 0.0 } else { 17.0 + n * BUTTON + (n - 1.0) * 8.0 };
    let pill_h = inner_h + 16.0;
    // Centrée, sans chevaucher la pilule Compte en haut ni la pilule du bas.
    let max_y = window.bottom() - 2.0 * SCREEN_MARGIN - bottom_h - pill_h;
    let y = (window.center().y - pill_h / 2.0).min(max_y).max(window.top() + ACCOUNT_TOP + ACCOUNT_H + SCREEN_MARGIN);
    let pos = Pos2::new(window.left() + SCREEN_MARGIN, y);
    let mut nav = None;

    egui::Area::new(egui::Id::unique("pt_sidebar")).order(Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
        pill_frame().show(ui, |ui| {
            ui.set_width(BUTTON);
            ui.spacing_mut().item_spacing.y = 8.0;

            // Logo : retour au choix du projet (anneau quand on y est).
            let (logo, resp) = ui.allocate_exact_size(vec2(BUTTON, BUTTON), Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Choisir un projet");
            let color = if resp.hovered() { theme::TEXT() } else { theme::TEXT_MUTED() };
            spinning_logo(ui, logo, resp.clicked(), color);
            if current.is_none() {
                ui.painter().circle_stroke(logo.center(), BUTTON / 2.0, Stroke::new(1.5, theme::TEXT_MUTED()));
            }
            if resp.clicked() {
                nav = Some(Nav::Home);
            }
            if tabs.is_empty() {
                return;
            }

            let (sep, _) = ui.allocate_exact_size(vec2(BUTTON, 1.0), Sense::hover());
            ui.painter().hline(sep.x_range().shrink(8.0), sep.center().y, Stroke::new(1.0, theme::BORDER()));

            // La pastille de sélection s'écoule d'un onglet à l'autre.
            let mut hl = Liquid::begin(ui, "pt_sidebar_nav");
            let mut dots = Vec::new();
            for &tab in tabs {
                let r = nav_button(ui, tab.label(), current == Some(tab), &mut hl, |p, r, c, ph| draw_tab(p, r, tab, c, ph));
                if r.clicked() {
                    nav = Some(Nav::Tab(tab));
                }
                if let Some((_, n)) = badges.iter().find(|(t, n)| *t == tab && *n > 0) {
                    dots.push((r.rect, *n));
                }
            }
            hl.end(ui, theme::TEXT(), BUTTON / 2.0);
            for (rect, n) in dots {
                badge(ui.painter(), rect, n);
            }
        });
    });
    nav
}

/// État du logo qui tourne.
#[derive(Clone, Copy)]
struct Spin {
    angle: f32,
    vel: f32,
    scale: f32,
    scale_vel: f32,
}

impl Default for Spin {
    fn default() -> Self {
        Spin { angle: 0.0, vel: 0.0, scale: 1.0, scale_vel: 0.0 }
    }
}

/// Logo « PT » : chaque clic le fait tourner (plus on clique, plus il va vite) et grossir avec un
/// ressort ; il freine puis revient à l'endroit (même physique que le logo de WorkTable).
fn spinning_logo(ui: &mut egui::Ui, cell: Rect, clicked: bool, color: Color32) {
    use std::f32::consts::TAU;
    let id = egui::Id::unique("pt_logo_spin");
    let dt = ui.input(|i| i.stable_dt).clamp(0.0, 1.0 / 30.0);
    let mut s: Spin = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
    if clicked {
        s.vel += 8.0 + s.vel * 0.4;
        s.scale_vel += 3.0;
    }
    s.vel *= (-dt).exp();
    let target = (s.angle / TAU).round() * TAU;
    if s.vel.abs() < 3.0 {
        s.vel += (25.0 * (target - s.angle) - 7.0 * s.vel) * dt;
    }
    s.angle += s.vel * dt;
    let goal = 1.0 + (s.vel.abs() / 25.0).min(0.7);
    s.scale_vel += (160.0 * (goal - s.scale) - 10.0 * s.scale_vel) * dt;
    s.scale += s.scale_vel * dt;
    let resting = s.vel.abs() < 0.02 && (s.angle - target).abs() < 0.002 && (s.scale - 1.0).abs() < 0.001 && s.scale_vel.abs() < 0.01;
    if resting {
        s = Spin::default();
    } else {
        ui.ctx().request_repaint();
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, s));
    let galley = ui.painter().layout_no_wrap("PT".to_string(), theme::title_font(16.0 * s.scale), color);
    // La rotation se fait autour du coin haut-gauche du texte : on le place pour tourner autour du centre.
    let rot = egui::emath::Rot2::from_angle(s.angle);
    let pos = cell.center() - rot * (galley.size() / 2.0);
    let shape = egui::epaint::TextShape::new(pos, galley, color).with_angle(s.angle);
    if resting {
        ui.painter().add(shape);
    } else {
        // Au-dessus du reste de la barre pendant qu'il est agrandi.
        ui.ctx().layer_painter(egui::LayerId::new(Order::Tooltip, egui::Id::unique("pt_logo_spin_layer"))).add(shape);
    }
}

/// Hauteur de la pilule du bas pour `n` boutons (0 si aucun).
pub fn bottom_height(n: usize) -> f32 {
    if n == 0 { 0.0 } else { n as f32 * BUTTON + (n as f32 - 1.0) * 8.0 + 16.0 }
}

/// Pilule du bas, ancrée en bas à gauche. `active` : bouton dont le panneau est ouvert.
pub fn bottom_buttons(ctx: &egui::Context, window: Rect, items: &[Bottom], active: Option<Bottom>) -> Option<Bottom> {
    if items.is_empty() {
        return None;
    }
    let pos = Pos2::new(window.left() + SCREEN_MARGIN, window.bottom() - SCREEN_MARGIN - bottom_height(items.len()));
    let mut clicked = None;
    egui::Area::new(egui::Id::unique("pt_sidebar_bottom")).order(Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
        pill_frame().show(ui, |ui| {
            ui.set_width(BUTTON);
            ui.spacing_mut().item_spacing.y = 8.0;
            let mut hl = Liquid::begin(ui, "pt_sidebar_bottom");
            for &b in items {
                let r = nav_button(ui, b.label(), active == Some(b), &mut hl, |p, r, c, ph| match b {
                    Bottom::Settings => draw_gear(p, r, c, ph),
                    Bottom::Admin => draw_shield(p, r, c, ph),
                });
                if r.clicked() {
                    clicked = Some(b);
                }
            }
            hl.end(ui, theme::TEXT(), BUTTON / 2.0);
        });
    });
    clicked
}

/// Pilule « Compte », en haut à gauche : image ronde du compte, dessinée par `paint` (centre,
/// rayon). `open` : panneau Compte ouvert (anneau). Renvoie `true` au clic.
pub fn account_button(ctx: &egui::Context, window: Rect, open: bool, paint: impl FnOnce(&Painter, Pos2, f32)) -> bool {
    let pos = Pos2::new(window.left() + SCREEN_MARGIN, window.top() + ACCOUNT_TOP);
    let mut clicked = false;
    egui::Area::new(egui::Id::unique("pt_account")).order(Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
        // L'image remplit toute la pastille (même taille et même ombre que les autres pilules).
        pill_frame().inner_margin(Margin::ZERO).show(ui, |ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(PILL_WIDTH, ACCOUNT_H), Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Compte");
            let phase = click_phase(ui, "account", resp.clicked());
            let press = 1.0 - 0.09 * (std::f32::consts::PI * phase.min(1.0)).sin().max(0.0) * (1.0 - phase).max(0.0).sqrt();
            paint(ui.painter(), rect.center(), PILL_WIDTH / 2.0 * press);
            let ring = if open {
                theme::TEXT()
            } else if resp.hovered() {
                theme::TEXT_MUTED()
            } else {
                theme::BORDER()
            };
            ui.painter().circle_stroke(rect.center(), PILL_WIDTH / 2.0 - 0.5, Stroke::new(if open { 2.0 } else { 1.0 }, ring));
            clicked = resp.clicked();
        });
    });
    clicked
}

fn nav_button(ui: &mut egui::Ui, label: &'static str, active: bool, hl: &mut Liquid, icon: impl FnOnce(&Painter, Rect, Color32, f32)) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(BUTTON, BUTTON), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label);
    if active {
        hl.target(rect, label);
    }
    let phase = click_phase(ui, label, resp.clicked());
    let zoom = magnify(ui, label, rect);
    // `coverage` : part du bouton recouverte par la pastille liquide (l'icône s'inverse).
    let coverage = hl.coverage(rect);
    let base = if resp.hovered() { theme::TEXT() } else { theme::TEXT_MUTED() };
    let fg = lerp_color(base, theme::BG(), coverage);
    if resp.hovered() && coverage < 0.5 {
        ui.painter().rect_filled(rect, CornerRadius::same((BUTTON / 2.0) as u8), theme::SURFACE_HI());
    }
    // Petit « enfoncement » au clic, puis loupe : l'icône grossit sur place.
    let press = 1.0 - 0.09 * (std::f32::consts::PI * phase.min(1.0)).sin().max(0.0) * (1.0 - phase).max(0.0).sqrt();
    let size = 18.0 * zoom * press;
    icon(ui.painter(), Rect::from_center_size(rect.center(), vec2(size, size)), fg, phase);
    resp
}

// --- Effets : animation au clic, loupe façon Dock macOS --------------------------------------

const CLICK_ANIM: f64 = 0.43;
const HOVER_ANIM: f32 = 0.08;

/// Avancement (0 → 1) de l'animation de clic de l'icône `key` ; 1 = au repos.
fn click_phase(ui: &egui::Ui, key: &str, clicked: bool) -> f32 {
    let id = egui::Id::unique(("pt_icon_click", key));
    let now = ui.input(|i| i.time);
    if clicked {
        ui.ctx().data_mut(|d| d.insert_temp(id, now));
    }
    let Some(start) = ui.ctx().data(|d| d.get_temp::<f64>(id)) else { return 1.0 };
    let a = ((now - start) / CLICK_ANIM) as f32;
    if a < 1.0 {
        ui.ctx().request_repaint();
        a.max(0.0)
    } else {
        1.0
    }
}

/// Loupe limitée à l'icône survolée (les voisines ne bougent pas).
fn magnify(ui: &egui::Ui, key: &str, rect: Rect) -> f32 {
    const MAX: f32 = 0.42;
    let hovered = ui.ctx().pointer_hover_pos().is_some_and(|p| rect.contains(p));
    1.0 + ui.ctx().animate_value_with_time(egui::Id::unique(("pt_icon_zoom", key)), if hovered { MAX } else { 0.0 }, HOVER_ANIM)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Enveloppe aller-retour : 0 → 1 → 0.
fn bump(t: f32) -> f32 {
    (std::f32::consts::PI * t.clamp(0.0, 1.0)).sin()
}

/// Pastille terracotta avec un nombre, en haut à droite de l'icône.
fn badge(p: &Painter, rect: Rect, n: usize) {
    let text = if n > 99 { "99+".to_string() } else { n.to_string() };
    let g = p.layout_no_wrap(text, egui::FontId::proportional(9.5), Color32::WHITE);
    let w = (g.size().x + 8.0).max(15.0);
    let r = Rect::from_center_size(rect.right_top() + vec2(-6.0, 7.0), vec2(w, 15.0));
    p.rect(r, CornerRadius::same(8), theme::TODAY(), Stroke::new(1.5, theme::SIDEBAR_BG()), egui::StrokeKind::Outside);
    p.galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
}

// --- Icônes vectorielles (`phase` : animation de clic, 1 = au repos) -------------------------

fn draw_tab(p: &Painter, r: Rect, tab: Tab, c: Color32, phase: f32) {
    let w = (r.width() / 18.0).max(0.5);
    let s = Stroke::new(1.6 * w.sqrt(), c);
    let k = CornerRadius::same(2);
    match tab {
        // Quatre tuiles qui s'écartent en diagonale au clic (WorkTable).
        Tab::Dashboard => {
            let g = 3.0 * w;
            let side = (r.width() - g) / 2.0;
            for (n, (i, j)) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].into_iter().enumerate() {
                let spread = bump((phase - n as f32 * 0.08) / 0.75) * 1.6 * w;
                let dir = vec2(i * 2.0 - 1.0, j * 2.0 - 1.0);
                let min = r.min + vec2(i * (side + g), j * (side + g)) + dir * spread;
                p.rect_stroke(Rect::from_min_size(min, vec2(side, side)), k, s, egui::StrokeKind::Inside);
            }
        }
        // Feuille au coin replié ; au clic, petit saut et les lignes se réécrivent.
        Tab::Documents => {
            let hop = -bump(phase) * 1.8 * w;
            let page = r.shrink2(vec2(2.5 * w, 0.0)).translate(vec2(0.0, hop));
            let fold = 5.0 * w;
            let pts = vec![
                page.left_top(),
                Pos2::new(page.right() - fold, page.top()),
                Pos2::new(page.right(), page.top() + fold),
                page.right_bottom(),
                page.left_bottom(),
                page.left_top(),
            ];
            p.add(egui::Shape::line(pts, s));
            p.line_segment([Pos2::new(page.right() - fold, page.top()), Pos2::new(page.right() - fold, page.top() + fold)], s);
            p.line_segment([Pos2::new(page.right() - fold, page.top() + fold), Pos2::new(page.right(), page.top() + fold)], s);
            for (i, len) in [0.62, 0.62, 0.4].into_iter().enumerate() {
                let reveal = ease((phase - i as f32 * 0.15) / 0.55);
                let y = page.top() + page.height() * (0.45 + 0.17 * i as f32);
                let x0 = page.left() + 2.5 * w;
                p.line_segment([Pos2::new(x0, y), Pos2::new(x0 + (page.width() - 5.0 * w) * len / 0.62 * reveal.max(0.05), y)], s);
            }
        }
        // Cercle et coche ; au clic, la coche se redessine.
        Tab::Validation => {
            let c0 = r.center();
            let rad = r.width() / 2.0 - 0.5 * w;
            p.circle_stroke(c0, rad, s);
            let a = c0 + vec2(-0.42, 0.02) * rad;
            let b = c0 + vec2(-0.1, 0.34) * rad;
            let d = c0 + vec2(0.45, -0.3) * rad;
            let t = ease(phase);
            if t <= 0.35 {
                p.line_segment([a, a + (b - a) * (t / 0.35)], s);
            } else {
                p.line_segment([a, b], s);
                p.line_segment([b, b + (d - b) * ((t - 0.35) / 0.65)], s);
            }
        }
    }
}

/// Engrenage : au clic, il tourne d'un huitième de tour (WorkTable).
fn draw_gear(p: &Painter, r: Rect, c: Color32, phase: f32) {
    let center = r.center();
    let rad = r.width() / 2.0;
    let spin = ease(phase) * std::f32::consts::FRAC_PI_8;
    p.circle_stroke(center, rad * 0.62, Stroke::new(1.6, c));
    p.circle_stroke(center, rad * 0.24, Stroke::new(1.6, c));
    for i in 0..8 {
        let a = spin + i as f32 * std::f32::consts::TAU / 8.0;
        let d = vec2(a.cos(), a.sin());
        p.line_segment([center + d * rad * 0.62, center + d * rad], Stroke::new(2.6, c));
    }
}

/// Bouclier (Administration) ; au clic, petit saut.
fn draw_shield(p: &Painter, r: Rect, c: Color32, phase: f32) {
    let w = (r.width() / 18.0).max(0.5);
    let s = Stroke::new(1.6 * w.sqrt(), c);
    let r = r.shrink2(vec2(2.0 * w, 0.0)).translate(vec2(0.0, -bump(phase) * 1.8 * w));
    let top = r.top() + 1.5 * w;
    let pts = vec![
        Pos2::new(r.center().x, r.top()),
        Pos2::new(r.right(), top),
        Pos2::new(r.right(), r.top() + r.height() * 0.5),
        Pos2::new(r.center().x, r.bottom()),
        Pos2::new(r.left(), r.top() + r.height() * 0.5),
        Pos2::new(r.left(), top),
        Pos2::new(r.center().x, r.top()),
    ];
    p.add(egui::Shape::line(pts, s));
    p.circle_filled(Pos2::new(r.center().x, r.top() + r.height() * 0.45), 1.6 * w, c);
}
