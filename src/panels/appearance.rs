//! Section « Apparence » du panneau Réglages (pour tous, propre à ce PC) : thème, polices,
//! animations. Reprise des Réglages de WorkTable (`WorkTable/src/tabs/settings.rs` : `themes`,
//! `fonts`, `animations`).

use eframe::egui::{self, RichText};

use crate::liquid::Liquid;
use crate::overlay;
use crate::prefs::{Animation, Curve, Prefs};
use crate::theme;
use crate::widgets::chrome::segmented;

/// Thème, polices et animations, séparés par des filets.
pub fn show(ui: &mut egui::Ui, prefs: &mut Prefs) {
    themes(ui, prefs);
    overlay::rule(ui);
    fonts(ui, prefs);
    overlay::rule(ui);
    animations(ui, prefs);
}

/// Choix du thème, chacun montré par un aperçu de ses couleurs.
fn themes(ui: &mut egui::Ui, prefs: &mut Prefs) {
    use crate::theme::{ThemeId, rgb};
    overlay::section(ui, "Apparence");
    ui.label(RichText::new("Thème de couleurs, appliqué immédiatement à toute l'application. Propre à ce PC.").small().color(theme::TEXT_FAINT()));
    ui.add_space(10.0);
    let gap = 10.0;
    let cols = 3;
    let w = ((ui.available_width() - gap * (cols - 1) as f32) / cols as f32).floor();
    for line in ThemeId::ALL.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for &t in line {
                let p = t.palette();
                let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 74.0), egui::Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                let sel = prefs.theme == t;
                let painter = ui.painter();
                // Aperçu : fond, carte, texte, accent.
                painter.rect_filled(r, egui::CornerRadius::same(10), rgb(p.bg));
                let card = egui::Rect::from_min_size(r.min + egui::vec2(10.0, 10.0), egui::vec2(r.width() - 20.0, 30.0));
                painter.rect(card, egui::CornerRadius::same(6), rgb(p.surface), egui::Stroke::new(1.0, rgb(p.border)), egui::StrokeKind::Inside);
                painter.rect_filled(egui::Rect::from_min_size(card.min + egui::vec2(8.0, 8.0), egui::vec2(card.width() * 0.45, 5.0)), egui::CornerRadius::same(3), rgb(p.text));
                painter.rect_filled(egui::Rect::from_min_size(card.min + egui::vec2(8.0, 18.0), egui::vec2(card.width() * 0.3, 4.0)), egui::CornerRadius::same(2), rgb(p.muted));
                painter.circle_filled(egui::pos2(card.right() - 12.0, card.center().y), 5.0, rgb(p.accent));
                painter.circle_filled(egui::pos2(card.right() - 26.0, card.center().y), 5.0, rgb(p.link));
                painter.text(egui::pos2(r.left() + 10.0, r.bottom() - 15.0), egui::Align2::LEFT_CENTER, t.label(), egui::FontId::proportional(12.5), rgb(p.text));
                let stroke = if sel {
                    egui::Stroke::new(2.0, rgb(p.accent))
                } else if resp.hovered() {
                    egui::Stroke::new(1.0, rgb(p.muted))
                } else {
                    egui::Stroke::new(1.0, rgb(p.border))
                };
                painter.rect_stroke(r, egui::CornerRadius::same(10), stroke, egui::StrokeKind::Inside);
                if resp.clicked() {
                    prefs.theme = t;
                }
            }
        });
        ui.add_space(gap);
    }
}

/// Police et taille de chaque groupe de textes, avec aperçu.
fn fonts(ui: &mut egui::Ui, prefs: &mut Prefs) {
    use crate::theme::{FontChoice, FontGroup, FontPrefs};
    overlay::section(ui, "Polices");
    ui.label(RichText::new("Chaque groupe de textes a sa police et sa taille, appliquées dans tous les onglets.").small().color(theme::TEXT_FAINT()));
    ui.add_space(8.0);
    let f = &mut prefs.fonts;
    let groups: [(&str, &str, &mut FontGroup, egui::FontId, &str); 4] = [
        ("Titres", "Titres d'onglets et de sections", &mut f.titles, theme::title_font(20.0), "Tableau de bord"),
        ("Interface", "Menus, listes, boutons, étiquettes", &mut f.interface, egui::FontId::proportional(14.0), "Demandes · 3 à valider"),
        ("Texte", "Commentaires, motifs, documents", &mut f.content, theme::editor_font(14.5, false), "Congé accepté, bon repos 🙂"),
        ("Code", "Chasse fixe", &mut f.code, egui::FontId::monospace(13.0), "M4-GA · Prog"),
    ];
    for (i, (label, hint, g, preview, sample)) in groups.into_iter().enumerate() {
        if i > 0 {
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);
        }
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(200.0);
                ui.label(label);
                ui.label(RichText::new(hint).small().color(theme::TEXT_FAINT()));
            });
            egui::ComboBox::from_id_salt(("pt_font_group", i)).width(200.0).selected_text(g.font.label()).show_ui(ui, |ui| {
                for c in FontChoice::ALL {
                    ui.selectable_value(&mut g.font, c, c.label());
                }
            });
            let mut pct = (g.scale * 100.0).round();
            if ui.add(egui::Slider::new(&mut pct, 80.0..=140.0).suffix(" %").step_by(5.0).fixed_decimals(0)).changed() {
                g.scale = pct / 100.0;
            }
        });
        ui.horizontal(|ui| {
            ui.add_space(208.0);
            ui.label(RichText::new(sample).font(preview).color(theme::TEXT_MUTED()));
        });
    }
    ui.add_space(6.0);
    if ui.button("Réinitialiser").clicked() {
        *f = FontPrefs::default();
    }
}

/// Réglages de l'animation liquide (sélection d'onglets, de listes…).
fn animations(ui: &mut egui::Ui, prefs: &mut Prefs) {
    overlay::section(ui, "Animations");
    let a = &mut prefs.animation;
    let row = |ui: &mut egui::Ui, label: &str, hint: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(200.0);
                ui.label(label);
                ui.label(RichText::new(hint).small().color(theme::TEXT_FAINT()));
            });
            add(ui);
        });
        ui.add_space(6.0);
    };
    row(ui, "Vitesse", "Durée d'un déplacement", &mut |ui| {
        ui.add(egui::Slider::new(&mut a.duration_ms, 100.0..=1500.0).suffix(" ms").step_by(10.0).fixed_decimals(0));
    });
    row(ui, "Opacité", "Intensité de la forme liquide", &mut |ui| {
        let mut pct = a.opacity * 100.0;
        if ui.add(egui::Slider::new(&mut pct, 10.0..=100.0).suffix(" %").step_by(1.0).fixed_decimals(0)).changed() {
            a.opacity = pct / 100.0;
        }
    });
    row(ui, "Courbe de mouvement", "Accélération du déplacement", &mut |ui| {
        let opts: Vec<(Curve, &str)> = Curve::ALL.iter().map(|c| (*c, c.label())).collect();
        segmented(ui, "curve", &opts, &mut a.curve);
    });
    // Aperçu : la forme passe d'une case à l'autre en continu.
    row(ui, "Aperçu", "Avec les réglages ci-dessus", &mut |ui| preview(ui));
    if ui.button("Réinitialiser").clicked() {
        *a = Animation::default();
    }
}

fn preview(ui: &mut egui::Ui) {
    let anim = crate::liquid::settings(ui.ctx());
    let period = (anim.duration_ms / 1000.0) as f64 + 0.7;
    let step = (ui.input(|i| i.time) / period) as usize % 4;
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    egui::Frame::new().fill(theme::BG()).stroke(egui::Stroke::new(1.0, theme::BORDER())).corner_radius(egui::CornerRadius::same(255)).inner_margin(egui::Margin::same(4)).show(
        ui,
        |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let mut hl = Liquid::begin(ui, "anim_preview");
                for i in 0..4 {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(36.0, 26.0), egui::Sense::hover());
                    if i == step {
                        hl.target(r, i);
                    }
                    let c = crate::sidebar::lerp_color(theme::TEXT_FAINT(), theme::BG(), hl.coverage(r));
                    ui.painter().circle_filled(r.center(), 3.0, c);
                }
                hl.end(ui, theme::TEXT(), 13.0);
            });
        },
    );
}
