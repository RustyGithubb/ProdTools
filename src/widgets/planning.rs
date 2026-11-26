//! Grille du planning, façon HyperPlanning : une semaine (une colonne par jour ouvré), heures de
//! [`START_H`] à [`END_H`] à gauche.
//!
//! - **Bande « Absents »** sous l'en-tête : une pastille par congé ou absence du jour (photo + nom),
//!   congé = `LINK`, absence = `TODAY` ; pleine si validée, hachurée si en attente ; « matin » /
//!   « ap.-midi » pour une demi-journée.
//! - **Séances (Follow ups)** : un bloc à l'heure exacte, teinté de la couleur du corps (Prog / Art /
//!   Design), liseré à gauche, matière + enseignant (+ salle) centrés ; les séances qui se
//!   chevauchent se partagent la colonne.
//! - Jours fériés grisés, colonne du jour mise en évidence, trait « maintenant ».
//!
//! La grille occupe au moins `min_h` : la hauteur libre agrandit les heures.

use chrono::{Datelike, Local, NaiveDate, Timelike};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, vec2};

use crate::avatar::{Photos, name_from_email};
use crate::hyperplanning::corps_label;
use crate::planning::{Data, Event, FollowUp};
use crate::theme;

/// Première et dernière heure affichées.
const START_H: u32 = 8;
const END_H: u32 = 19;
/// Colonne des heures.
const HOURS_W: f32 = 56.0;
const HEAD_H: f32 = 30.0;
/// Hauteur minimale d'une heure.
const HOUR_MIN: f32 = 40.0;
/// Bande « Absents » : hauteur d'une pastille, marge, hauteur minimale.
const ABS_LINE: f32 = 26.0;
const ABS_PAD: f32 = 6.0;
const ABS_MIN: f32 = 34.0;
const CORPS: [&str; 3] = ["prog", "art", "design"];

/// Couleur d'un corps de métier (distincte des congés et absences).
pub fn corps_color(c: &str) -> Color32 {
    match c {
        "prog" => Color32::from_rgb(0x3F, 0xA7, 0xB5),
        "art" => Color32::from_rgb(0xC9, 0x5B, 0x8F),
        _ => Color32::from_rgb(0x4C, 0xAF, 0x7A),
    }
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

/// Barre d'un événement (pleine ou hachurée).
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

// --- Heures ----------------------------------------------------------------------------------

/// Minutes depuis minuit du début d'une séance (« AAAA-MM-JJTHH:MM »).
fn start_min(f: &FollowUp) -> u32 {
    let h: u32 = f.debut.get(11..13).and_then(|x| x.parse().ok()).unwrap_or(0);
    let m: u32 = f.debut.get(14..16).and_then(|x| x.parse().ok()).unwrap_or(0);
    h * 60 + m
}

fn hm(mins: u32) -> String {
    if mins.is_multiple_of(60) { format!("{}h", mins / 60) } else { format!("{}h{:02}", mins / 60, mins % 60) }
}

/// Infobulle d'une séance : horaire, matière, salle, enseignant.
fn follow_up_line(f: &FollowUp) -> String {
    let s = start_min(f);
    let mut out = format!("{}–{} · {}", hm(s), hm(s + f.minutes), f.matiere);
    if !f.salles.is_empty() {
        out += &format!(" · {}", f.salles);
    }
    if !f.enseignants.is_empty() {
        out += &format!(" · {}", f.enseignants);
    }
    out
}

/// « lun. 23 novembre ».
fn day_label(d: NaiveDate) -> String {
    const DAY: [&str; 7] = ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."];
    const MONTH: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
    format!("{} {} {}", DAY[d.weekday().num_days_from_monday() as usize], d.day(), MONTH[d.month0() as usize])
}

/// Colonne et nombre de colonnes de chaque séance : les séances qui se chevauchent (même
/// indirectement) forment un groupe et se partagent la largeur. `items` triés par début.
fn columns(items: &[(u32, u32)]) -> Vec<(usize, usize)> {
    let mut out = Vec::with_capacity(items.len());
    let mut group_start = 0;
    let mut col_end: Vec<u32> = Vec::new();
    let mut group_end = 0;
    for (i, &(s, e)) in items.iter().enumerate() {
        if i > 0 && s >= group_end {
            // Nouveau groupe : on fixe le nombre de colonnes du précédent.
            let n = col_end.len();
            out[group_start..i].iter_mut().for_each(|c: &mut (usize, usize)| c.1 = n);
            group_start = i;
            col_end.clear();
        }
        let c = col_end.iter().position(|&end| end <= s).unwrap_or(col_end.len());
        if c == col_end.len() {
            col_end.push(e);
        } else {
            col_end[c] = e;
        }
        group_end = if i == group_start { e } else { group_end.max(e) };
        out.push((c, 0));
    }
    let n = col_end.len();
    out[group_start..].iter_mut().for_each(|c| c.1 = n);
    out
}

// --- Grille ----------------------------------------------------------------------------------

/// Dessine la semaine `days` (5 jours ouvrés).
pub fn show(ui: &mut egui::Ui, data: &Data, days: &[NaiveDate], photos: &mut Photos, min_h: f32) {
    let keys: Vec<String> = days.iter().map(|d| d.format("%Y-%m-%d").to_string()).collect();
    // Absents de chaque jour (hors fériés), triés par nom.
    let name_of = |email: &str| -> (String, String) {
        match data.members.iter().find(|m| m.email == email) {
            Some(m) if !m.nom.is_empty() => (m.nom.clone(), m.photo.clone()),
            Some(m) => (name_from_email(email), m.photo.clone()),
            None => (name_from_email(email), String::new()),
        }
    };
    let absents: Vec<Vec<(&Event, String, String)>> = keys
        .iter()
        .map(|k| {
            if data.feries.contains(k) {
                return Vec::new();
            }
            let mut v: Vec<(&Event, String, String)> = data
                .events_on(k)
                .map(|e| {
                    let (n, photo) = name_of(&e.email);
                    (e, n, photo)
                })
                .collect();
            v.sort_by(|a, b| a.1.cmp(&b.1));
            v
        })
        .collect();

    let band_h = (absents.iter().map(Vec::len).max().unwrap_or(0) as f32 * ABS_LINE + 2.0 * ABS_PAD).max(ABS_MIN);
    let n_hours = (END_H - START_H) as f32;
    let grid_h = (min_h - HEAD_H - band_h).max(n_hours * HOUR_MIN);
    let hour_h = grid_h / n_hours;
    let w = ui.available_width().max(HOURS_W + 5.0 * 120.0);
    let col = (w - HOURS_W) / days.len() as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(w, HEAD_H + band_h + grid_h), Sense::hover());
    let p = ui.painter_at(rect);
    let x0 = rect.left() + HOURS_W;
    let band_top = rect.top() + HEAD_H;
    let grid_top = band_top + band_h;
    let y_of = |mins: u32| grid_top + (mins as f32 / 60.0 - START_H as f32).clamp(0.0, n_hours) * hour_h;
    let pointer = ui.ctx().pointer_hover_pos();
    let mut tip: Option<String> = None;

    // Fond des cases, colonne du jour, fériés.
    p.rect_filled(Rect::from_min_max(Pos2::new(x0, band_top), rect.max), CornerRadius::ZERO, theme::overlay(6));
    let today = days.iter().position(|d| d.format("%Y-%m-%d").to_string() == data.today);
    for (i, k) in keys.iter().enumerate() {
        let column = Rect::from_min_size(Pos2::new(x0 + col * i as f32, band_top), vec2(col, band_h + grid_h));
        if data.feries.contains(k) {
            p.rect_filled(column, CornerRadius::ZERO, theme::overlay(14));
            p.text(Pos2::new(column.center().x, band_top + band_h / 2.0), Align2::CENTER_CENTER, "férié", FontId::proportional(12.0), theme::TEXT_FAINT());
        } else if today == Some(i) {
            p.rect_filled(column, CornerRadius::ZERO, theme::TODAY().gamma_multiply(0.06));
        }
    }

    // Heures : libellés et traits.
    for h in START_H..=END_H {
        let y = y_of(h * 60);
        p.hline(x0..=rect.right(), y, Stroke::new(1.0, theme::BORDER()));
        if h < END_H || y - 8.0 > grid_top {
            p.text(Pos2::new(x0 - 6.0, y), Align2::RIGHT_CENTER, format!("{h:02}h00"), FontId::proportional(11.0), theme::TEXT_MUTED());
        }
    }
    p.text(Pos2::new(x0 - 6.0, band_top + band_h / 2.0), Align2::RIGHT_CENTER, "Absents", FontId::proportional(10.5), theme::TEXT_FAINT());
    p.hline(x0..=rect.right(), band_top, Stroke::new(1.0, theme::BORDER()));

    // En-têtes et séparations des jours.
    for (i, d) in days.iter().enumerate() {
        let cx = x0 + col * i as f32;
        p.vline(cx, band_top..=rect.bottom(), Stroke::new(1.0, theme::BORDER()));
        let c = if today == Some(i) { theme::TODAY() } else { theme::TEXT() };
        p.text(Pos2::new(cx + col / 2.0, rect.top() + HEAD_H / 2.0), Align2::CENTER_CENTER, day_label(*d), FontId::proportional(13.0), c);
    }

    // Bande « Absents ».
    for (i, day) in absents.iter().enumerate() {
        for (j, (e, name, photo)) in day.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(x0 + col * i as f32 + 4.0, band_top + ABS_PAD + ABS_LINE * j as f32), vec2(col - 8.0, ABS_LINE - 4.0));
            bar(&p, r, color(&e.kind), e.confirmed());
            photos.paint(ui.ctx(), &p, Pos2::new(r.left() + r.height() / 2.0 + 1.0, r.center().y), r.height() / 2.0 - 2.0, photo, name);
            let demi = match (e.debut == e.fin, e.demi.as_str()) {
                (true, "matin") => " · matin",
                (true, "apres_midi") => " · ap.-midi",
                _ => "",
            };
            let text_color = if e.confirmed() { Color32::WHITE } else { theme::TEXT() };
            p.with_clip_rect(r.shrink(2.0)).text(
                Pos2::new(r.left() + r.height() + 4.0, r.center().y),
                Align2::LEFT_CENTER,
                format!("{name}{demi}"),
                FontId::proportional(11.5),
                text_color,
            );
            if pointer.is_some_and(|pt| r.contains(pt)) {
                tip = Some(format!("{name} · {}", status_text(e)));
            }
        }
    }

    // Séances.
    for (i, k) in keys.iter().enumerate() {
        let mut day: Vec<(&str, &FollowUp)> = CORPS.iter().flat_map(|c| data.followups_on(c, k).map(move |f| (*c, f))).collect();
        day.sort_by_key(|(_, f)| start_min(f));
        let spans: Vec<(u32, u32)> = day.iter().map(|(_, f)| (start_min(f), start_min(f) + f.minutes)).collect();
        let cx = x0 + col * i as f32 + 2.0;
        for ((corps, f), ((s, e), (c_i, n))) in day.iter().zip(spans.iter().zip(columns(&spans))) {
            let slot = (col - 4.0) / n.max(1) as f32;
            let r = Rect::from_min_max(Pos2::new(cx + slot * c_i as f32, y_of(*s)), Pos2::new(cx + slot * (c_i + 1) as f32 - 2.0, y_of(*e)));
            if r.height() < 2.0 {
                continue;
            }
            let c = corps_color(corps);
            p.rect(r, CornerRadius::same(3), c.gamma_multiply(0.28), Stroke::new(1.0, c), egui::StrokeKind::Inside);
            p.rect_filled(Rect::from_min_max(r.min, Pos2::new(r.left() + 4.0, r.bottom())), CornerRadius { nw: 3, sw: 3, ne: 0, se: 0 }, c);
            block_text(&p, r.with_min_x(r.left() + 4.0), f);
            if pointer.is_some_and(|pt| r.contains(pt)) {
                tip = Some(format!("{} — {}\n{}", corps_label(corps), keys[i], follow_up_line(f)));
            }
        }
    }

    // Trait « maintenant » : fin sur toute la semaine, épais dans la colonne du jour.
    if let Some(t) = today {
        let now = Local::now().time();
        let mins = now.hour() * 60 + now.minute();
        if (START_H * 60..=END_H * 60).contains(&mins) {
            let y = y_of(mins);
            p.hline(x0..=rect.right(), y, Stroke::new(1.0, theme::TODAY().gamma_multiply(0.5)));
            let cx = x0 + col * t as f32;
            p.hline(cx..=cx + col, y, Stroke::new(2.0, theme::TODAY()));
            p.circle_filled(Pos2::new(cx, y), 3.5, theme::TODAY());
            // Redessin chaque minute pour faire avancer le trait (sans animer en continu).
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(60));
        }
    }

    if let Some(t) = tip {
        egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::unique("planning_tip"), egui::PopupAnchor::Pointer).show(|ui| {
            ui.label(t);
        });
    }
}

/// Texte centré d'un bloc de séance : matière, enseignant, puis salle si la place le permet.
fn block_text(p: &egui::Painter, r: Rect, f: &FollowUp) {
    let wrap = (r.width() - 8.0).max(10.0);
    let mut lines = vec![p.layout(f.matiere.clone(), FontId::proportional(12.0), theme::TEXT(), wrap)];
    if !f.enseignants.is_empty() {
        lines.push(p.layout(f.enseignants.clone(), FontId::proportional(11.0), theme::TEXT_MUTED(), wrap));
    }
    if !f.salles.is_empty() {
        lines.push(p.layout(f.salles.clone(), FontId::proportional(10.5), theme::TEXT_FAINT(), wrap));
    }
    // Lignes retirées par le bas tant que l'ensemble dépasse la hauteur du bloc.
    while lines.len() > 1 && lines.iter().map(|g| g.size().y).sum::<f32>() > r.height() - 4.0 {
        lines.pop();
    }
    let total: f32 = lines.iter().map(|g| g.size().y).sum();
    let clip = p.with_clip_rect(r.shrink(1.0));
    let mut y = r.center().y - total / 2.0;
    for g in lines {
        let x = r.center().x - g.size().x / 2.0;
        let h = g.size().y;
        clip.galley(Pos2::new(x, y), g, theme::TEXT());
        y += h;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_sessions_share_the_column() {
        // 9h–12h et 10h–11h se chevauchent ; 14h–15h est seule.
        let cols = columns(&[(540, 720), (600, 660), (840, 900)]);
        assert_eq!(cols, [(0, 2), (1, 2), (0, 1)]);
    }
}
