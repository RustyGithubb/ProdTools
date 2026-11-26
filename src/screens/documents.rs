//! Onglet Documents (étape 10) : bandes horizontales empilées, une carte par bande.
//!
//! Ordre : « Commun », listes communes, « Projet en cours », listes du projet. Chaque bande défile
//! horizontalement ; un fichier = une vignette (miniature Drive, ou son type) + son nom.
//! Clic : PDF → liseuse, image → aperçu, autre → application Windows par défaut.
//! Selon les droits : ajouter / supprimer des fichiers, créer / renommer / ordonner / supprimer
//! des listes (les suppressions demandent une confirmation).

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, vec2};

use crate::documents::{Band, Documents, FileInfo, Opened, kind_of};
use crate::net::Net;
use crate::theme;
use crate::widgets;

const CARD_W: f32 = 136.0;
const THUMB_H: f32 = 150.0;
const NAME_H: f32 = 36.0;

/// Suppression en attente de confirmation.
enum Confirm {
    File { band: String, file: FileInfo },
    List(Band),
}

/// État de l'écran (saisies en cours, confirmations).
#[derive(Default)]
pub struct DocumentsScreen {
    /// Nouvelle liste : (portée `commune` | `projet`, nom).
    new_list: Option<(String, String)>,
    /// Liste en cours de renommage : (bande, nom).
    renaming: Option<(String, String)>,
    confirm: Option<Confirm>,
}

/// Action demandée pendant l'image (appliquée une fois la liste relâchée).
enum Act {
    Open(FileInfo),
    Upload(Band),
    DeleteFile(String, FileInfo),
    DeleteList(Band),
    Move(String, i32),
    Rename(String, String),
    Create(String, String),
}

pub fn show(ui: &mut egui::Ui, s: &mut DocumentsScreen, docs: &mut Documents, net: &Net) -> Option<Opened> {
    // Performance : la liste est sortie le temps de l'affichage (pas de copie à chaque image).
    let Some(data) = docs.data.take() else {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("Chargement des documents…").color(theme::TEXT_MUTED()));
        });
        error_line(ui, docs);
        return None;
    };
    let mut acts = Vec::new();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        toolbar(ui, s, docs, data.can_create_commune, data.can_create_projet, &mut acts);
        for (i, band) in data.bands.iter().enumerate() {
            // Séparation entre les documents communs et ceux du projet.
            if band.kind == "projet" && i > 0 {
                ui.add_space(6.0);
            }
            band_card(ui, s, docs, band, &mut acts);
            ui.add_space(12.0);
        }
    });
    docs.data = Some(data);

    let mut opened = None;
    for act in acts {
        match act {
            Act::Open(f) => opened = docs.open(net, &f).or(opened),
            Act::Upload(b) => docs.upload(ui.ctx(), &b),
            Act::DeleteFile(band, f) => docs.delete_file(net, &band, &f),
            Act::DeleteList(b) => docs.delete_list(net, &b),
            Act::Move(band, sens) => docs.move_list(net, &band, sens),
            Act::Rename(band, nom) => docs.rename_list(net, &band, &nom),
            Act::Create(portee, nom) => docs.create_list(net, &portee, &nom),
        }
    }
    opened
}

fn error_line(ui: &mut egui::Ui, docs: &Documents) {
    if let Some(e) = &docs.error {
        ui.label(RichText::new(e).small().color(theme::TODAY()));
    }
}

/// Création de listes, modification en cours, erreur.
fn toolbar(ui: &mut egui::Ui, s: &mut DocumentsScreen, docs: &Documents, commune: bool, projet: bool, acts: &mut Vec<Act>) {
    if commune || projet || docs.busy.is_some() || docs.error.is_some() {
        ui.horizontal(|ui| {
            match &mut s.new_list {
                None => {
                    if commune && ui.button("+ Liste commune").on_hover_text("Visible dans tous les projets").clicked() {
                        s.new_list = Some(("commune".into(), String::new()));
                    }
                    if projet && ui.button("+ Liste du projet").clicked() {
                        s.new_list = Some(("projet".into(), String::new()));
                    }
                }
                Some((portee, nom)) => {
                    ui.label(RichText::new(if portee == "commune" { "Nouvelle liste commune :" } else { "Nouvelle liste du projet :" }).color(theme::TEXT_MUTED()));
                    let edit = ui.add(egui::TextEdit::singleline(nom).desired_width(220.0).hint_text("Nom de la liste"));
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.button("Créer").clicked() || enter) && !nom.trim().is_empty() {
                        acts.push(Act::Create(portee.clone(), nom.trim().to_string()));
                        s.new_list = None;
                    } else if ui.button("Annuler").clicked() {
                        s.new_list = None;
                    }
                }
            }
            if let Some(b) = &docs.busy {
                ui.add_space(12.0);
                ui.spinner();
                ui.label(RichText::new(b).color(theme::TEXT_MUTED()));
            }
        });
        error_line(ui, docs);
        ui.add_space(10.0);
    }
}

/// Une bande : en-tête (nom, nombre, actions) puis vignettes qui défilent horizontalement.
fn band_card(ui: &mut egui::Ui, s: &mut DocumentsScreen, docs: &mut Documents, band: &Band, acts: &mut Vec<Act>) {
    widgets::chrome::card(ui, |ui| {
        ui.horizontal(|ui| {
            let renaming = s.renaming.as_ref().is_some_and(|(k, _)| *k == band.key);
            if renaming {
                if let Some((_, nom)) = &mut s.renaming {
                    let edit = ui.add(egui::TextEdit::singleline(nom).desired_width(220.0));
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.button("OK").clicked() || enter) && !nom.trim().is_empty() {
                        acts.push(Act::Rename(band.key.clone(), nom.trim().to_string()));
                        s.renaming = None;
                    } else if ui.button("Annuler").clicked() {
                        s.renaming = None;
                    }
                }
            } else {
                ui.label(widgets::chrome::section_title(&band.nom));
                let n = band.files.len();
                ui.label(RichText::new(if n == 1 { "1 fichier".to_string() } else { format!("{n} fichiers") }).small().color(theme::TEXT_FAINT()));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if band.can_manage && !renaming {
                    if ui.small_button("Supprimer la liste").clicked() {
                        s.confirm = Some(Confirm::List(band.clone()));
                    }
                    if ui.small_button("Renommer").clicked() {
                        s.renaming = Some((band.key.clone(), band.nom.clone()));
                    }
                    if ui.small_button("↓").on_hover_text("Descendre").clicked() {
                        acts.push(Act::Move(band.key.clone(), 1));
                    }
                    if ui.small_button("↑").on_hover_text("Monter").clicked() {
                        acts.push(Act::Move(band.key.clone(), -1));
                    }
                }
                if band.can_edit && ui.button("+ Ajouter un fichier").on_hover_text("20 Mo maximum").clicked() {
                    acts.push(Act::Upload(band.clone()));
                }
            });
        });
        confirm_row(ui, s, band, acts);
        ui.add_space(8.0);
        if let Some(e) = &band.erreur {
            ui.label(RichText::new(e).color(theme::TODAY()));
            return;
        }
        if band.files.is_empty() {
            ui.label(RichText::new("Aucun fichier.").color(theme::TEXT_FAINT()));
            return;
        }
        egui::ScrollArea::horizontal().id_salt(("pt_band", &band.key)).auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                for f in &band.files {
                    match file_card(ui, docs, band, f) {
                        Some(true) => acts.push(Act::Open(f.clone())),
                        Some(false) => s.confirm = Some(Confirm::File { band: band.key.clone(), file: f.clone() }),
                        None => {}
                    }
                }
            });
        });
    });
}

/// Confirmation d'une suppression concernant cette bande.
fn confirm_row(ui: &mut egui::Ui, s: &mut DocumentsScreen, band: &Band, acts: &mut Vec<Act>) {
    let text = match &s.confirm {
        Some(Confirm::File { band: b, file }) if *b == band.key => format!("Supprimer « {} » ? (corbeille Drive, récupérable 30 jours)", file.nom),
        Some(Confirm::List(b)) if b.key == band.key => format!("Supprimer la liste « {} » et ses {} fichiers ? (corbeille Drive)", b.nom, b.files.len()),
        _ => return,
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).color(theme::TODAY()));
        if ui.button("Supprimer").clicked() {
            match s.confirm.take() {
                Some(Confirm::File { band, file }) => acts.push(Act::DeleteFile(band, file)),
                Some(Confirm::List(b)) => acts.push(Act::DeleteList(b)),
                None => {}
            }
        }
        if ui.button("Annuler").clicked() {
            s.confirm = None;
        }
    });
}

/// Vignette d'un fichier. `Some(true)` = ouvrir, `Some(false)` = demander la suppression.
fn file_card(ui: &mut egui::Ui, docs: &mut Documents, band: &Band, f: &FileInfo) -> Option<bool> {
    let (r, resp) = ui.allocate_exact_size(vec2(CARD_W, THUMB_H + NAME_H), Sense::click());
    if !ui.is_rect_visible(r) {
        // Hors de la zone visible : rien à dessiner, et la miniature n'est pas demandée.
        return None;
    }
    let ctx = ui.ctx().clone();
    let lift = ctx.animate_bool_with_time(egui::Id::unique(("pt_doc_card", &f.id)), resp.hovered(), 0.12);
    let thumb = Rect::from_min_size(r.min - vec2(0.0, 3.0 * lift), vec2(CARD_W, THUMB_H));
    let p = ui.painter().clone();
    let border = if resp.hovered() { theme::TEXT_MUTED() } else { theme::BORDER() };
    p.rect(thumb, CornerRadius::same(10), theme::SURFACE_HI(), Stroke::new(1.0, border), egui::StrokeKind::Inside);

    // Miniature ajustée (proportions gardées), ou type du fichier.
    match docs.thumb(&ctx, f) {
        Some(t) => {
            let inner = thumb.shrink(8.0);
            let size = t.size_vec2();
            let scale = (inner.width() / size.x).min(inner.height() / size.y);
            let img = Rect::from_center_size(inner.center(), size * scale);
            p.image(t.id(), img, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            let label = match kind_of(f) {
                "pdf" => "PDF".to_string(),
                "image" => "IMAGE".to_string(),
                _ => f.nom.rsplit_once('.').map(|(_, e)| e.to_uppercase()).unwrap_or_else(|| "FICHIER".into()),
            };
            p.text(thumb.center(), Align2::CENTER_CENTER, label, theme::title_font(18.0), theme::TEXT_FAINT());
        }
    }
    if docs.downloading.contains(&f.id) {
        p.rect_filled(thumb, CornerRadius::same(10), Color32::from_black_alpha(120));
        ui.put(Rect::from_center_size(thumb.center(), vec2(24.0, 24.0)), egui::Spinner::new().size(22.0));
    }

    // Nom (deux lignes au plus).
    let galley = p.layout(f.nom.clone(), FontId::proportional(12.0), theme::TEXT(), CARD_W - 4.0);
    let name_rect = Rect::from_min_size(Pos2::new(r.left() + 2.0, thumb.bottom() + 5.0), vec2(CARD_W - 4.0, NAME_H - 6.0));
    p.with_clip_rect(name_rect).galley(name_rect.min, galley, theme::TEXT());

    // Suppression (au survol, selon les droits).
    let mut delete = false;
    if band.can_edit && resp.hovered() {
        let x = Rect::from_center_size(Pos2::new(thumb.right() - 14.0, thumb.top() + 14.0), vec2(22.0, 22.0));
        let over = ui.ctx().pointer_hover_pos().is_some_and(|pt| x.contains(pt));
        p.circle_filled(x.center(), 11.0, if over { theme::TODAY() } else { Color32::from_black_alpha(160) });
        p.text(x.center(), Align2::CENTER_CENTER, "✕", FontId::proportional(11.0), Color32::WHITE);
        delete = over;
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{}\n{}", f.nom, size_label(f.taille)));
    resp.clicked().then_some(!delete)
}

fn size_label(bytes: f64) -> String {
    match bytes {
        b if b <= 0.0 => "Document Google".into(),
        b if b < 1024.0 * 1024.0 => format!("{:.0} Ko", (b / 1024.0).max(1.0)),
        b => format!("{:.1} Mo", b / 1024.0 / 1024.0).replace('.', ","),
    }
}
