/**
 * Demandes : congés, absences, justificatifs (Sheet du projet › Demandes).
 *
 * - Jours comptés : jours ouvrés (lun.–ven.), jours fériés français exclus ; demi-journée = 0,5.
 * - Statuts à l'arrivée : congé `deposee` ; absence de l'étudiant `signalee` ; absence saisie par
 *   un admin `connue` (≤ seuil) ou `a_justifier` (> seuil, ou pas de seuil).
 * - Congé refusé au dépôt (app) s'il dépasse les jours restants (quota − acceptés − en attente).
 * - Forms : déclencheur « à l'envoi » (`onProdToolsForm`), installé par `installerDeclencheurs()`.
 */

const DEMANDES_HEAD_ = ['id', 'type', 'email', 'debut', 'fin', 'demi', 'motif', 'statut', 'source', 'saisi_par', 'date_depot', 'jours', 'justif_id', 'justif_nom', 'commentaire', 'traite_par', 'date_traitement'];
const DEMIS_ = ['journee', 'matin', 'apres_midi'];
const JUSTIF_MIMES_ = { 'application/pdf': 'pdf', 'image/jpeg': 'jpg', 'image/png': 'png' };
const JUSTIF_MAX_ = 20 * 1024 * 1024;

/** Onglet Demandes (créé au besoin ; colonnes début/fin en texte pour garder « AAAA-MM-JJ »). */
function demandesSheet_(ss) {
  let sh = ss.getSheetByName('Demandes');
  if (!sh) {
    sh = ss.insertSheet('Demandes');
    sh.getRange(1, 1, 1, DEMANDES_HEAD_.length).setValues([DEMANDES_HEAD_]).setFontWeight('bold');
    sh.setFrozenRows(1);
    sh.getRange('D:E').setNumberFormat('@');
  }
  return sh;
}

function options_(ss) {
  const o = {};
  readTable_(ss.getSheetByName('Options')).forEach((r) => (o[r.cle] = r.valeur));
  return o;
}

function numOpt_(v) {
  return v === '' || v === null || v === undefined ? null : Number(v);
}

// --- Dates et jours ouvrés ------------------------------------------------------------------

function parseDay_(s, label) {
  if (s instanceof Date) return new Date(Date.UTC(s.getFullYear(), s.getMonth(), s.getDate()));
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(s || ''));
  if (!m) throw new AppError_('invalide', label + ' : date attendue au format AAAA-MM-JJ.');
  return new Date(Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3])));
}

function dayKey_(d) {
  return d.toISOString().slice(0, 10);
}

/** Jours fériés français (métropole) de l'année. */
function feries_(year) {
  // Pâques (algorithme grégorien anonyme).
  const a = year % 19, b = Math.floor(year / 100), c = year % 100, d = Math.floor(b / 4), e = b % 4;
  const f = Math.floor((b + 8) / 25), g = Math.floor((b - f + 1) / 3), h = (19 * a + b - d - g + 15) % 30;
  const i = Math.floor(c / 4), k = c % 4, l = (32 + 2 * e + 2 * i - h - k) % 7, m = Math.floor((a + 11 * h + 22 * l) / 451);
  const month = Math.floor((h + l - 7 * m + 114) / 31), day = ((h + l - 7 * m + 114) % 31) + 1;
  const easter = Date.UTC(year, month - 1, day);
  const plus = (n) => dayKey_(new Date(easter + n * 86400000));
  const fixed = ['01-01', '05-01', '05-08', '07-14', '08-15', '11-01', '11-11', '12-25'].map((md) => year + '-' + md);
  return fixed.concat([plus(1), plus(39), plus(50)]);
}

/** Jours ouvrés entre deux dates incluses (demi-journée : 0,5 si début = fin). */
function countDays_(debut, fin, demi) {
  if (fin < debut) throw new AppError_('invalide', 'La date de fin est avant la date de début.');
  if (fin - debut > 366 * 86400000) throw new AppError_('invalide', 'Période trop longue (un an maximum).');
  const holidays = {};
  for (let y = debut.getUTCFullYear(); y <= fin.getUTCFullYear(); y++) feries_(y).forEach((k) => (holidays[k] = true));
  let n = 0;
  for (let t = debut.getTime(); t <= fin.getTime(); t += 86400000) {
    const d = new Date(t);
    const wd = d.getUTCDay();
    if (wd !== 0 && wd !== 6 && !holidays[dayKey_(d)]) n++;
  }
  if (n === 0) throw new AppError_('invalide', 'Aucun jour ouvré dans cette période (week-end ou jour férié).');
  return demi !== 'journee' && n === 1 ? 0.5 : n;
}

/** Valide {debut, fin, demi} → {debut, fin, demi, jours} (dates « AAAA-MM-JJ »). */
function period_(data) {
  const debut = parseDay_(data.debut, 'Date de début');
  const fin = parseDay_(data.fin, 'Date de fin');
  let demi = DEMIS_.indexOf(data.demi) >= 0 ? data.demi : 'journee';
  if (dayKey_(debut) !== dayKey_(fin)) demi = 'journee';
  return { debut: dayKey_(debut), fin: dayKey_(fin), demi: demi, jours: countDays_(debut, fin, demi) };
}

// --- Lecture --------------------------------------------------------------------------------

function demandes_(ss) {
  const fmt = (v) => (v instanceof Date ? Utilities.formatDate(v, 'Europe/Paris', 'yyyy-MM-dd') : String(v || ''));
  return readTable_(demandesSheet_(ss))
    .filter((r) => r.id)
    .map((r) => ({
      id: String(r.id),
      type: String(r.type),
      email: String(r.email).toLowerCase(),
      debut: fmt(r.debut),
      fin: fmt(r.fin),
      demi: String(r.demi || 'journee'),
      motif: String(r.motif || ''),
      statut: String(r.statut),
      source: String(r.source),
      saisiPar: String(r.saisi_par || ''),
      dateDepot: r.date_depot instanceof Date ? r.date_depot.toISOString() : '',
      jours: Number(r.jours) || 0,
      justifNom: String(r.justif_nom || ''),
      commentaire: String(r.commentaire || ''),
    }));
}

/** Jours de congé restants (null si pas de quota). */
function restant_(ss, email) {
  const c = compteurs_(ss)(email);
  return c === null ? null : c.restant;
}

function appendDemande_(ss, row) {
  const sh = demandesSheet_(ss);
  const values = DEMANDES_HEAD_.map((h) => (row[h] === undefined ? '' : row[h]));
  sh.getRange(sh.getLastRow() + 1, 1, 1, values.length).setValues([values]);
}

// --- Actions --------------------------------------------------------------------------------

/** data : {id, type: conge | absence, debut, fin, demi, motif, reglement: true}. */
function deposer_(user, data) {
  const p = requireRight_(user, data.id, 'deposer');
  if (!projectRole_(String(p.id), user.email)) throw new AppError_('interdit', 'Seuls les membres du projet déposent des demandes.');
  if (data.type !== 'conge' && data.type !== 'absence') throw new AppError_('invalide', 'Type de demande inconnu.');
  if (data.reglement !== true) throw new AppError_('invalide', 'Il faut confirmer la prise en compte du règlement.');
  const motif = String(data.motif || '').trim().slice(0, 500);
  if (data.type === 'absence' && !motif) throw new AppError_('invalide', 'Le motif est obligatoire pour une absence.');
  const per = period_(data);

  const ss = projectSs_(p);
  const lock = LockService.getScriptLock();
  lock.waitLock(30000);
  try {
    if (data.type === 'conge') {
      const reste = restant_(ss, user.email);
      if (reste !== null && per.jours > reste) throw new AppError_('quota', 'Jours de congé insuffisants : ' + per.jours + ' demandé(s), ' + reste + ' restant(s).');
    }
    const id = Utilities.getUuid().slice(0, 8);
    appendDemande_(ss, {
      id: id, type: data.type, email: user.email, debut: per.debut, fin: per.fin, demi: per.demi, motif: motif,
      statut: data.type === 'conge' ? 'deposee' : 'signalee', source: 'app', saisi_par: user.email, date_depot: new Date(), jours: per.jours,
    });
    return { id: id, jours: per.jours };
  } finally {
    lock.releaseLock();
  }
}

/** Absence saisie par un admin pour un membre. data : {id, email, debut, fin, demi, motif}. */
function saisirAbsence_(user, data) {
  const p = requireRight_(user, data.id, 'saisir_absence');
  const email = String(data.email || '').trim().toLowerCase();
  if (!projectRole_(String(p.id), email)) throw new AppError_('invalide', email + ' ne fait pas partie du projet.');
  const per = period_(data);
  const ss = projectSs_(p);
  const seuil = numOpt_(options_(ss).seuil_justificatif);
  const statut = seuil !== null && per.jours <= seuil ? 'connue' : 'a_justifier';
  const id = Utilities.getUuid().slice(0, 8);
  appendDemande_(ss, {
    id: id, type: 'absence', email: email, debut: per.debut, fin: per.fin, demi: per.demi, motif: String(data.motif || '').trim().slice(0, 500),
    statut: statut, source: 'admin', saisi_par: user.email, date_depot: new Date(), jours: per.jours,
  });
  journal_(user.email, 'saisirAbsence', p.id, email + ' · ' + per.debut + ' → ' + per.fin + ' (' + statut + ')');
  return { id: id, statut: statut };
}

/** data : {id, demande, nom, mime, contenu (base64)}. Seulement pour sa propre absence. */
function deposerJustificatif_(user, data) {
  const p = requireRight_(user, data.id, 'deposer');
  const ext = JUSTIF_MIMES_[data.mime];
  if (!ext) throw new AppError_('invalide', 'Format refusé : PDF, JPG ou PNG uniquement.');
  const bytes = Utilities.base64Decode(String(data.contenu || ''));
  if (!bytes.length) throw new AppError_('invalide', 'Fichier vide.');
  if (bytes.length > JUSTIF_MAX_) throw new AppError_('invalide', 'Fichier trop lourd (20 Mo maximum).');

  const ss = projectSs_(p);
  const sh = demandesSheet_(ss);
  const values = sh.getDataRange().getValues();
  const col = (h) => DEMANDES_HEAD_.indexOf(h);
  const i = values.findIndex((r, n) => n > 0 && String(r[col('id')]) === String(data.demande));
  if (i < 1) throw new AppError_('introuvable', 'Demande introuvable.');
  const row = values[i];
  if (String(row[col('email')]).toLowerCase() !== user.email || row[col('type')] !== 'absence') throw new AppError_('interdit', 'Tu ne peux justifier que tes propres absences.');
  if (row[col('statut')] === 'justifiee') throw new AppError_('invalide', 'Cette absence est déjà justifiée.');

  const nom = String(data.nom || 'justificatif').replace(/[\\/]/g, '_').slice(0, 120);
  const debut = row[col('debut')] instanceof Date ? Utilities.formatDate(row[col('debut')], 'Europe/Paris', 'yyyy-MM-dd') : String(row[col('debut')]);
  const folder = DriveApp.getFolderById(options_(ss).dossier_justificatifs);
  const file = folder.createFile(Utilities.newBlob(bytes, data.mime, user.email + ' – ' + debut + ' – ' + nom));

  sh.getRange(i + 1, col('justif_id') + 1, 1, 2).setValues([[file.getId(), nom]]);
  if (row[col('statut')] === 'refusee') sh.getRange(i + 1, col('statut') + 1).setValue('a_justifier');
  return { ok: true };
}

/** Mes demandes dans le projet + compteur de congés. */
function mesDemandes_(user, data) {
  const p = projets_().find((p) => String(p.id) === String(data.id));
  if (!p) throw new AppError_('introuvable', 'Projet introuvable.');
  if (!projectRole_(String(p.id), user.email) && globalRole_(user.email) === null) throw new AppError_('interdit', 'Tu ne fais pas partie de ce projet.');
  const ss = projectSs_(p);
  const mine = demandes_(ss)
    .filter((d) => d.email === user.email)
    .sort((a, b) => (a.debut < b.debut ? 1 : -1));
  const c = compteurs_(ss)(user.email);
  return { projet: String(p.id), demandes: mine, quota: c && c.quota, restant: c && c.restant, compteur: c };
}

// --- Google Forms ---------------------------------------------------------------------------

/** Déclencheur « à l'envoi » d'un Form (pas de « _ » final : les déclencheurs l'exigent). */
function onProdToolsForm(e) {
  try {
    handleForm_(e);
  } catch (err) {
    console.error(err && err.stack ? err.stack : err);
  }
}

function handleForm_(e) {
  const form = e.source;
  const p = projets_().find((p) => p.sheet_id === form.getDestinationId());
  if (!p) return;
  const ss = projectSs_(p);
  const opts = options_(ss);
  const type = form.getId() === opts.form_conge_id ? 'conge' : 'absence';
  const email = String(e.response.getRespondentEmail() || '').toLowerCase();
  if (!email || !projectRole_(String(p.id), email)) {
    journal_(email || '(inconnu)', 'formIgnore', p.id, 'Réponse au Form ' + type + ' hors projet : ignorée');
    return;
  }

  const answers = {};
  let fileIds = [];
  e.response.getItemResponses().forEach((ir) => {
    const item = ir.getItem();
    if (item.getType() === FormApp.ItemType.FILE_UPLOAD) fileIds = ir.getResponse() || [];
    else answers[item.getTitle()] = ir.getResponse();
  });
  const demi = { 'Journée entière': 'journee', Matin: 'matin', 'Après-midi': 'apres_midi' }[answers['Demi-journée']] || 'journee';
  let per;
  try {
    per = period_({ debut: answers['Date de début'], fin: answers['Date de fin'], demi: demi });
  } catch (err) {
    journal_(email, 'formErreur', p.id, 'Form ' + type + ' : ' + err.message);
    return;
  }

  const row = {
    id: Utilities.getUuid().slice(0, 8), type: type, email: email, debut: per.debut, fin: per.fin, demi: per.demi,
    motif: String(answers['Motif'] || '').slice(0, 500), statut: type === 'conge' ? 'deposee' : 'signalee', source: 'form',
    saisi_par: email, date_depot: new Date(), jours: per.jours,
  };
  if (type === 'conge') {
    const reste = restant_(ss, email);
    if (reste !== null && per.jours > reste) row.commentaire = 'Quota dépassé au dépôt (' + per.jours + ' demandé(s), ' + reste + ' restant(s)).';
  }
  if (fileIds.length) {
    const file = DriveApp.getFileById(fileIds[0]);
    file.moveTo(DriveApp.getFolderById(opts.dossier_justificatifs));
    row.justif_id = file.getId();
    row.justif_nom = file.getName();
  }
  appendDemande_(ss, row);
}

function installFormTrigger_(formId) {
  const exists = ScriptApp.getProjectTriggers().some((t) => t.getTriggerSourceId() === formId && t.getHandlerFunction() === 'onProdToolsForm');
  if (!exists) ScriptApp.newTrigger('onProdToolsForm').forForm(formId).onFormSubmit().create();
}

/** À lancer une fois dans l'éditeur (autorisation des déclencheurs) : couvre tous les projets existants. */
function installerDeclencheurs() {
  projets_().forEach((p) => {
    const opts = options_(projectSs_(p));
    [opts.form_conge_id, opts.form_absence_id].filter(Boolean).forEach(installFormTrigger_);
    Logger.log('Déclencheurs installés : ' + p.nom);
  });
}
