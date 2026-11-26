//! Grille du planning : une colonne par jour ouvré, trois lignes Follow ups (Prog / Art / Design,
//! toutes les séances du jour empilées), une ligne par membre.
//! Congé = `LINK`, absence = `TODAY` ; barre pleine si validée, hachurée si en attente, libellé écrit
//! dans la barre s'il tient ; demi-journée = demi-case (matin à gauche, après-midi à droite) ; jours fériés grisés.
//! La grille occupe au moins `min_h` : la hauteur libre est répartie entre les lignes des membres.

use chrono::{Datelike, NaiveDate};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, vec2};

use crate::avatar::{Photos, name_from_email};
use crate::hyperplanning::corps_label;
use crate::planning::{Data, Event, FollowUp};
use crate::projects::role_label;
use crate::theme;

const NAME_W: f32 = 200.0;
const HEAD_H: f32 = 48.0;
/// Hauteur minimale d'une ligne de membre.
const ROW_MIN: f32 = 44.0;
/// Hauteur d'une séance dans une ligne Follow ups.
const LINE_H: f32 = 22.0;
const FU_PAD: f32 = 6.0;
const FU_MIN: f32 = 36.0;
const CORPS: [&str; 3] = ["prog", "art", "design"];

/// Couleur d'un corps de métier (distincte des congés et absences).
pub fn corps_color(c: &str) -> Color32 {
    match c {
        "prog" => Color32::from_rgb(0x3F, 0xA7, 0xB5),
        "art" => Color32::from_rgb(0xC9, 0x5B, 0x8F),
        _ => Color32::from_rgb(0x4C, 0xAF, 0x7A),
    }
}

fn hm(mins: u32) -> String {
    if mins.is_multiple_of(60) { format!("{}h", mins / 60) } else { format!("{}h{:02}", mins / 60, mins % 60) }
}

/// « 2026-11-25T09:30 » + 150 min → « 9h30–12h ».
fn span(f: &FollowUp) -> String {
    let h: u32 = f.debut.get(11..13).and_then(|x| x.parse().ok()).unwrap_or(0);
    let m: u32 = f.debut.get(14..16).and_then(|x| x.parse().ok()).unwrap_or(0);
    let start = h * 60 + m;
    format!("{}–{}", hm(start), hm(start + f.minutes))
}

/// Texte d'une séance dans la grille : horaire, matière, salle.
fn chip_text(f: &FollowUp) -> String {
    let mut s = format!("{} · {}", span(f), f.matiere);
    if !f.salles.is_empty() {
        s += &format!(" · {}", f.salles);
    }
    s
}

/// Infobulle d'une séance : horaire, matière, salle, enseignant.
fn follow_up_line(f: &FollowUp) -> String {
    let mut s = chip_text(f);
    if !f.enseignants.is_empty() {
        s += &format!(" · {}", f.enseignants);
    }
    s
}

pub fn color(kind: &str) -> Color32 {
    if kind == "conge" { theme::LINK() } else { theme::TODAY() }
}

fn status_text(e: &Event) -> &'static str {
    match (e.kind.as_str(), e.statut.as_str()) {
        ("conge", "deposee") => "Congé (en attente)",
        ("conge", _) => "Congé",
        (_, "signalee") => "Absence (signalée)",
        (_, "a_justifier") => "Absence (à justifier)",
        (_, "justifiee") => "Absence (justifiée)",
        _ => "Absence",
    }
}

/// Barre d'un événement dans une case (pleine ou hachurée).
pub fn bar(p: &egui::Painter, r: Rect, c: Color32, confirmed: bool) {
    if confirmed {
        p.rect_filled(r, CornerRadius::same(4), c.gamma_multiply(0.85));
        return;
    }
    p.rect(r, CornerRadius::same(4), c.gamma_multiply(0.18), Stroke::new(1.0, c), egui::StrokeKind::Inside);
    let clip = p.with_clip_rect(r.shrink(1.0));
    let mut x = r.left() - r.height();
    while x < r.right() {
        clip.line_segment([Pos2::new(x, r.bottom()), Pos2::new(x + r.height(), r.top())], Stroke::new(1.5, c.gamma_multiply(0.7)));
        x += 7.0;
    }
}

pub fn show(ui: &mut egui::Ui, data: &Data, days: &[NaiveDate], photos: &mut Photos, min_h: f32) {
    const DAY: [&str; 5] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi"];
    let keys: Vec<String> = days.iter().map(|d| d.format("%Y-%m-%d").to_string()).collect();

    // Hauteur de chaque ligne Follow ups selon le jour le plus chargé (lu dans l'index des données).
    let lane_h: Vec<f32> = CORPS.iter().map(|corps| (keys.iter().map(|k| data.followups_count(corps, k)).max().unwrap_or(0) as f32 * LINE_H + 2.0 * FU_PAD).max(FU_MIN)).collect();
    let fu_total: f32 = lane_h.iter().sum();
    let rows = data.members.len().max(1);
    let row_h = ((min_h - HEAD_H - fu_total) / rows as f32).max(ROW_MIN);

    let w = ui.available_width().max(NAME_W + 10.0 * 60.0);
    let col = (w - NAME_W) / days.len() as f32;
    let h = HEAD_H + fu_total + row_h * rows as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let p = ui.painter_at(rect);
    let x0 = rect.left() + NAME_W;

    // Colonnes : en-têtes, fériés, aujourd'hui, séparation des semaines.
    for (i, (d, k)) in days.iter().zip(&keys).enumerate() {
        let cx = x0 + col * i as f32;
        let column = Rect::from_min_size(Pos2::new(cx, rect.top()), vec2(col, h));
        let ferie = data.feries.contains(k);
        let today = *k == data.today;
        if ferie {
            p.rect_filled(column.with_min_y(rect.top() + HEAD_H), CornerRadius::ZERO, theme::overlay(10));
        }
        if i == 5 {
            p.vline(cx, rect.y_range(), Stroke::new(2.0, theme::TEXT_FAINT()));
        }
        let text_color = if today {
            theme::TODAY()
        } else if ferie {
            theme::TEXT_FAINT()
        } else {
            theme::TEXT()
        };
        let label = format!("{} {}", DAY[d.weekday().num_days_from_monday() as usize], d.format("%d/%m"));
        p.text(Pos2::new(column.center().x, rect.top() + 17.0), Align2::CENTER_CENTER, label, FontId::proportional(14.0), text_color);
        if ferie {
            p.text(Pos2::new(column.center().x, rect.top() + 35.0), Align2::CENTER_CENTER, "férié", FontId::proportional(11.0), theme::TEXT_FAINT());
        }
        if today {
            p.rect_stroke(column.shrink(1.0), CornerRadius::same(6), Stroke::new(1.0, theme::TODAY()), egui::StrokeKind::Inside);
        }
    }

    // Follow ups : une ligne par corps de métier, toutes les séances du jour empilées.
    let pointer = ui.ctx().pointer_hover_pos();
    let mut tip: Option<String> = None;
    let mut y = rect.top() + HEAD_H;
    for (corps, lh) in CORPS.iter().zip(&lane_h) {
        p.hline(rect.x_range(), y, Stroke::new(1.0, theme::BORDER()));
        let c = corps_color(corps);
        p.circle_filled(Pos2::new(rect.left() + 12.0, y + FU_MIN / 2.0), 4.0, c);
        p.text(
            Pos2::new(rect.left() + 24.0, y + FU_MIN / 2.0),
            Align2::LEFT_CENTER,
            format!("Follow ups · {}", corps_label(corps)),
            FontId::proportional(13.0),
            theme::TEXT_MUTED(),
        );
        for (i, k) in keys.iter().enumerate() {
            for (j, f) in data.followups_on(corps, k).enumerate() {
                let chip = Rect::from_min_size(Pos2::new(x0 + col * i as f32 + 3.0, y + FU_PAD + LINE_H * j as f32), vec2(col - 6.0, LINE_H - 3.0));
                p.rect(chip, CornerRadius::same(4), c.gamma_multiply(0.22), Stroke::new(1.0, c), egui::StrokeKind::Inside);
                p.with_clip_rect(chip.shrink(2.0)).text(
                    Pos2::new(chip.left() + 5.0, chip.center().y),
                    Align2::LEFT_CENTER,
                    chip_text(f),
                    FontId::proportional(11.0),
                    theme::TEXT(),
                );
                if pointer.is_some_and(|pt| chip.contains(pt)) {
                    tip = Some(format!("{} — {}\n{}", corps_label(corps), keys[i], follow_up_line(f)));
                }
            }
        }
        y += lh;
    }
    let rows_top = y;

    // Une ligne par membre.
    for (n, m) in data.members.iter().enumerate() {
        let y = rows_top + row_h * n as f32;
        let row = Rect::from_min_size(Pos2::new(rect.left(), y), vec2(w, row_h));
        p.hline(rect.x_range(), y, Stroke::new(1.0, theme::BORDER()));
        let name = if m.nom.is_empty() { name_from_email(&m.email) } else { m.nom.clone() };
        photos.paint(ui.ctx(), &p, Pos2::new(rect.left() + 20.0, row.center().y), 13.0, &m.photo, &name);
        p.with_clip_rect(Rect::from_min_size(row.min, vec2(NAME_W - 8.0, row_h))).text(
            Pos2::new(rect.left() + 42.0, row.center().y),
            Align2::LEFT_CENTER,
            &name,
            FontId::proportional(14.0),
            theme::TEXT(),
        );
        if pointer.is_some_and(|pt| Rect::from_min_size(row.min, vec2(NAME_W, row_h)).contains(pt)) {
            tip = Some(format!("{name}\n{}\n{}", m.email, role_label(&m.role)));
        }
        for e in data.events_of(&m.email) {
            for (i, k) in keys.iter().enumerate() {
                if !e.covers(k) || data.feries.contains(k) {
                    continue;
                }
                let cell = Rect::from_min_size(Pos2::new(x0 + col * i as f32, y), vec2(col, row_h)).shrink2(vec2(3.0, 8.0));
                let r = match (e.debut == e.fin, e.demi.as_str()) {
                    (true, "matin") => cell.with_max_x(cell.center().x),
                    (true, "apres_midi") => cell.with_min_x(cell.center().x),
                    _ => cell,
                };
                let c = color(&e.kind);
                bar(&p, r, c, e.confirmed());
                // Libellé écrit dans la barre, seulement s'il tient en entier.
                let (label, text_color) = match (e.confirmed(), e.kind.as_str()) {
                    (false, _) => ("En attente", theme::TEXT()),
                    (true, "conge") => ("Congé", Color32::WHITE),
                    (true, _) => ("Absence", Color32::WHITE),
                };
                let galley = p.layout_no_wrap(label.to_string(), FontId::proportional(12.0), text_color);
                if galley.size().x + 12.0 <= r.width() {
                    let pos = Pos2::new(r.left() + 6.0, r.center().y - galley.size().y / 2.0);
                    p.galley(pos, galley, text_color);
                }
                if pointer.is_some_and(|pt| r.contains(pt)) {
                    tip = Some(format!("{name} · {}", status_text(e)));
                }
            }
        }
    }
    if data.members.is_empty() {
        p.text(Pos2::new(x0 + 8.0, rows_top + row_h / 2.0), Align2::LEFT_CENTER, "Aucun membre dans ce projet.", FontId::proportional(12.0), theme::TEXT_FAINT());
    }
    if let Some(t) = tip {
        egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::unique("planning_tip"), egui::PopupAnchor::Pointer).show(|ui| {
            ui.label(t);
        });
    }
}
