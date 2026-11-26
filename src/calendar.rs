//! Champ de date avec petit calendrier intégré (pas de fenêtre surgissante : il s'ouvre dans le
//! panneau, sous le bouton, et ne passe donc jamais derrière un panneau superposé).

use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{self, RichText, vec2};

use crate::theme;

const MONTHS: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];

/// Bouton « lun. 27/11/2026 » ; un clic déplie le calendrier (`open` = id du champ ouvert).
/// Renvoie `true` si la date a changé.
pub fn date_field(ui: &mut egui::Ui, id: &str, date: &mut NaiveDate, open: &mut Option<String>) -> bool {
    const DAYS: [&str; 7] = ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."];
    let is_open = open.as_deref() == Some(id);
    let text = format!("{} {}", DAYS[date.weekday().num_days_from_monday() as usize], date.format("%d/%m/%Y"));
    if ui.selectable_label(is_open, text).clicked() {
        *open = if is_open { None } else { Some(id.to_string()) };
    }
    if !is_open {
        return false;
    }
    let mut changed = false;
    let first = date.with_day(1).unwrap_or(*date);
    egui::Frame::new().stroke(egui::Stroke::new(1.0, theme::BORDER())).corner_radius(8).inner_margin(8).show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.small_button("‹").clicked() {
                *date = shift_month(*date, -1);
            }
            ui.label(RichText::new(format!("{} {}", MONTHS[first.month0() as usize], first.year())).strong());
            if ui.small_button("›").clicked() {
                *date = shift_month(*date, 1);
            }
        });
        egui::Grid::new((id, "grid")).spacing(vec2(2.0, 2.0)).show(ui, |ui| {
            for d in ["L", "M", "M", "J", "V", "S", "D"] {
                ui.label(RichText::new(d).small().color(theme::TEXT_FAINT()));
            }
            ui.end_row();
            let offset = first.weekday().num_days_from_monday() as i64;
            let mut day = first - Duration::days(offset);
            for _ in 0..6 {
                for _ in 0..7 {
                    let other = day.month() != first.month();
                    let weekend = day.weekday().num_days_from_monday() >= 5;
                    let color = if other || weekend { theme::TEXT_FAINT() } else { theme::TEXT() };
                    let resp = ui.add_sized([28.0, 22.0], egui::Button::selectable(day == *date, RichText::new(day.day().to_string()).color(color)));
                    if resp.clicked() {
                        *date = day;
                        changed = true;
                        *open = None;
                    }
                    day += Duration::days(1);
                }
                ui.end_row();
                if day.month() != first.month() && day > first {
                    break;
                }
            }
        });
    });
    changed
}

fn shift_month(d: NaiveDate, delta: i32) -> NaiveDate {
    let m = d.month0() as i32 + delta;
    let (y, m) = (d.year() + m.div_euclid(12), m.rem_euclid(12) as u32 + 1);
    (1..=d.day()).rev().find_map(|day| NaiveDate::from_ymd_opt(y, m, day)).unwrap_or(d)
}
