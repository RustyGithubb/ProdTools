/**
 * Projets : liste, création, détail.
 *
 * - Registre › Projets : un projet par ligne ; Registre › Membres : rôle de chaque compte par projet.
 * - Par projet : dossier `ProdTools/<nom>/` (Documents, Justificatifs), Sheet « ProdTools – <nom> »
 *   (onglet Options), Forms Congé et Absence reliés au Sheet.
 * - Création : Masters, et toute personne Admin d'au moins un projet.
 */

const ROLES_ = ['admin', 'lead', 'membre'];
const EMAIL_RE_ = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

function projets_() {
  return memo_get_('projets', () => readTable_(registre_().getSheetByName('Projets')).filter((p) => p.id && !p.archive));
}

function membres_() {
  return memo_get_('membres', () => readTable_(registre_().getSheetByName('Membres')).map((m) => ({ projet: String(m.projet), email: String(m.email).toLowerCase(), role: String(m.role) })));
}

/** Rôle de `email` dans le projet `id` (ou null). */
function projectRole_(id, email) {
  const m = membres_().find((m) => m.projet === id && m.email === email);
  return m ? m.role : null;
}

function canCreateProject_(email) {
  return globalRole_(email) !== null || membres_().some((m) => m.email === email && m.role === 'admin');
}

/** Mes projets (+ tous les projets pour un Master) et droit de création. */
function listProjects_(user) {
  const master = globalRole_(user.email) !== null;
  const mine = {};
  membres_()
    .filter((m) => m.email === user.email)
    .forEach((m) => (mine[m.projet] = m.role));
  const projects = projets_()
    .filter((p) => master || mine[p.id])
    .map((p) => ({ id: String(p.id), nom: String(p.nom), role: mine[p.id] || null, mine: !!mine[p.id] }));
  return { projects: projects, canCreate: master || Object.keys(mine).some((k) => mine[k] === 'admin') };
}

/** data : {nom, quota (null | nombre), seuil (null | nombre), membres: [{email, role}]}. */
function createProject_(user, data) {
  if (!canCreateProject_(user.email)) throw new AppError_('interdit', 'Tu ne peux pas créer de projet.');

  const nom = String(data.nom || '').trim();
  if (!nom || nom.length > 80) throw new AppError_('invalide', 'Nom de projet manquant ou trop long (80 caractères max).');
  if (/[\\/]/.test(nom)) throw new AppError_('invalide', 'Le nom ne peut pas contenir / ni \\.');
  const quota = optInt_(data.quota, 0, 365, 'Quota de congés');
  const seuil = optInt_(data.seuil, 0, 60, 'Seuil de justificatif');

  const membres = {};
  (data.membres || []).forEach((m) => {
    const email = String(m.email || '').trim().toLowerCase();
    if (!EMAIL_RE_.test(email)) throw new AppError_('invalide', 'Adresse e-mail invalide : ' + m.email);
    if (ROLES_.indexOf(m.role) < 0) throw new AppError_('invalide', 'Rôle inconnu : ' + m.role);
    membres[email] = m.role;
  });
  // Un non-Master qui crée un projet en est Admin d'office.
  if (globalRole_(user.email) === null) membres[user.email] = 'admin';

  const lock = LockService.getScriptLock();
  lock.waitLock(30000);
  try {
    if (projets_().some((p) => String(p.nom).toLowerCase() === nom.toLowerCase())) throw new AppError_('invalide', 'Un projet porte déjà ce nom.');

    const id = Utilities.getUuid().slice(0, 8);
    const root = DriveApp.getFolderById(PropertiesService.getScriptProperties().getProperty('DOSSIER_ID'));
    const folder = root.createFolder(nom);
    const docs = folder.createFolder('Documents');
    const just = folder.createFolder('Justificatifs');

    const ss = SpreadsheetApp.create('ProdTools – ' + nom);
    DriveApp.getFileById(ss.getId()).moveTo(folder);
    const conge = createForm_(ss, folder, nom, 'Congé');
    const absence = createForm_(ss, folder, nom, 'Absence');

    const options = ss.getSheets()[0].setName('Options');
    options.getRange(1, 1, 1, 2).setValues([['cle', 'valeur']]).setFontWeight('bold');
    options.setFrozenRows(1);
    const rows = [
      ['quota_conges', quota === null ? '' : quota],
      ['seuil_justificatif', seuil === null ? '' : seuil],
      ['dossier_documents', docs.getId()],
      ['dossier_justificatifs', just.getId()],
      ['form_conge_id', conge.getId()],
      ['form_conge_url', conge.getPublishedUrl()],
      ['form_absence_id', absence.getId()],
      ['form_absence_url', absence.getPublishedUrl()],
    ];
    options.getRange(2, 1, rows.length, 2).setValues(rows);

    const reg = registre_();
    const now = new Date();
    reg.getSheetByName('Projets').appendRow([id, nom, ss.getId(), folder.getId(), user.email, now, '']);
    const mRows = Object.keys(membres).map((email) => [id, email, membres[email], user.email, now]);
    if (mRows.length) {
      const sh = reg.getSheetByName('Membres');
      sh.getRange(sh.getLastRow() + 1, 1, mRows.length, 5).setValues(mRows);
    }
    oublier_();
    journal_(user.email, 'createProject', id, nom + ' (' + mRows.length + ' membres)');
    return { id: id };
  } finally {
    lock.releaseLock();
  }
}

/** Détail d'un projet : réservé à ses membres et aux Masters. */
function getProject_(user, data) {
  const id = String(data.id || '');
  const p = projets_().find((p) => String(p.id) === id);
  if (!p) throw new AppError_('introuvable', 'Projet introuvable.');
  const myRole = projectRole_(id, user.email);
  const master = globalRole_(user.email) !== null;
  if (!myRole && !master) throw new AppError_('interdit', 'Tu ne fais pas partie de ce projet.');

  const opts = {};
  readTable_(projectSs_(p).getSheetByName('Options')).forEach((r) => (opts[r.cle] = r.valeur));
  const num = (v) => (v === '' || v === null || v === undefined ? null : Number(v));
  const rights = effectiveRights_(p, user.email);
  return {
    id: id,
    nom: String(p.nom),
    myRole: myRole,
    master: master,
    rights: rights,
    matrix: rights.indexOf('gerer_droits') >= 0 ? matrixFor_(p) : null,
    bonus: rights.indexOf('gerer_options') >= 0 ? bonus_(projectSs_(p)) : [],
    options: { quota: num(opts.quota_conges), seuil: num(opts.seuil_justificatif), formCongeUrl: String(opts.form_conge_url || ''), formAbsenceUrl: String(opts.form_absence_url || '') },
    members: membres_()
      .filter((m) => m.projet === id)
      .map((m) => ({ email: m.email, role: m.role })),
  };
}

/**
 * data : {id, changes: [{email, role}]} ; role null = retirer du projet.
 * Refus si le projet perd son dernier Admin.
 */
function updateMembers_(user, data) {
  const p = requireRight_(user, data.id, 'gerer_membres');
  const id = String(p.id);
  const lock = LockService.getScriptLock();
  lock.waitLock(30000);
  try {
    const sh = registre_().getSheetByName('Membres');
    const values = sh.getDataRange().getValues();
    const head = values.shift();
    const others = values.filter((r) => String(r[0]) !== id);
    const current = {};
    values.filter((r) => String(r[0]) === id).forEach((r) => (current[String(r[1]).toLowerCase()] = r));
    const hadAdmin = Object.keys(current).some((e) => current[e][2] === 'admin');

    const log = [];
    (data.changes || []).forEach((c) => {
      const email = String(c.email || '').trim().toLowerCase();
      if (!EMAIL_RE_.test(email)) throw new AppError_('invalide', 'Adresse e-mail invalide : ' + c.email);
      if (c.role === null || c.role === undefined) {
        if (current[email]) log.push('retrait ' + email);
        delete current[email];
      } else {
        if (ROLES_.indexOf(c.role) < 0) throw new AppError_('invalide', 'Rôle inconnu : ' + c.role);
        log.push((current[email] ? 'rôle ' : 'ajout ') + email + ' → ' + c.role);
        current[email] = current[email] ? [id, email, c.role, current[email][3], current[email][4]] : [id, email, c.role, user.email, new Date()];
      }
    });
    if (hadAdmin && !Object.keys(current).some((e) => current[e][2] === 'admin')) {
      throw new AppError_('invalide', 'Le projet doit garder au moins un Admin.');
    }

    const rows = others.concat(Object.keys(current).map((e) => current[e]));
    sh.getRange(2, 1, Math.max(sh.getLastRow() - 1, 1), head.length).clearContent();
    if (rows.length) sh.getRange(2, 1, rows.length, head.length).setValues(rows);
    oublier_();
    if (log.length) journal_(user.email, 'updateMembers', id, log.join(' ; '));
    return { ok: true };
  } finally {
    lock.releaseLock();
  }
}

/** data : {id, quota (null | nombre), seuil (null | nombre)}. */
function updateOptions_(user, data) {
  const p = requireRight_(user, data.id, 'gerer_options');
  const quota = optInt_(data.quota, 0, 365, 'Quota de congés');
  const seuil = optInt_(data.seuil, 0, 60, 'Seuil de justificatif');
  const sh = projectSs_(p).getSheetByName('Options');
  const values = sh.getDataRange().getValues();
  const set = { quota_conges: quota === null ? '' : quota, seuil_justificatif: seuil === null ? '' : seuil };
  Object.keys(set).forEach((cle) => {
    const i = values.findIndex((r) => r[0] === cle);
    if (i >= 1) sh.getRange(i + 1, 2).setValue(set[cle]);
    else sh.appendRow([cle, set[cle]]);
  });
  journal_(user.email, 'updateOptions', p.id, 'quota ' + (quota === null ? 'désactivé' : quota) + ' · seuil ' + (seuil === null ? 'désactivé' : seuil));
  return { ok: true };
}

function optInt_(v, min, max, label) {
  if (v === null || v === undefined || v === '') return null;
  const n = Number(v);
  if (!Number.isInteger(n) || n < min || n > max) throw new AppError_('invalide', label + ' : entier entre ' + min + ' et ' + max + ' attendu.');
  return n;
}

/**
 * Form Congé ou Absence relié au Sheet du projet (onglet « Form <type> »).
 * Note : Apps Script ne sait pas créer de question « envoi de fichier » : le justificatif se
 * dépose dans l'app (ou la question s'ajoute à la main dans le Form).
 */
function createForm_(ss, folder, nom, type) {
  const form = FormApp.create('ProdTools – ' + nom + ' – ' + type);
  DriveApp.getFileById(form.getId()).moveTo(folder);
  form.setDescription(type === 'Congé' ? 'Demande de congé (day off) pour le projet ' + nom + '.' : 'Signalement d\'absence pour le projet ' + nom + '. Le justificatif se dépose dans ProdTools.');
  if (form.setEmailCollectionType) form.setEmailCollectionType(FormApp.EmailCollectionType.VERIFIED);
  else form.setCollectEmail(true);

  form.addDateItem().setTitle('Date de début').setRequired(true);
  form.addDateItem().setTitle('Date de fin').setRequired(true);
  form.addMultipleChoiceItem().setTitle('Demi-journée').setChoiceValues(['Journée entière', 'Matin', 'Après-midi']).setRequired(true);
  form.addTextItem().setTitle('Motif').setRequired(type === 'Absence');
  form.addCheckboxItem().setTitle('Je prends bien en compte le règlement').setChoiceValues(['Oui']).setRequired(true);

  form.setDestination(FormApp.DestinationType.SPREADSHEET, ss.getId());
  installFormTrigger_(form.getId());
  SpreadsheetApp.flush();
  // L'onglet des réponses créé par Google : renommé « Form Congé » / « Form Absence ».
  ss.getSheets().forEach((sh) => {
    const url = sh.getFormUrl();
    if (url && url.indexOf(form.getId()) >= 0) sh.setName('Form ' + type);
  });
  return form;
}

/**
 * Ouverture d'un projet en UN aller-retour (performance) : détail, mes demandes et planning.
 * data : {id, du, au}. Chaque partie fait ses propres contrôles d'accès, exactement comme les
 * actions séparées `getProject`, `mesDemandes` et `planning` (toujours disponibles).
 */
function ouvrirProjet_(user, data) {
  return {
    detail: getProject_(user, { id: data.id }),
    mine: mesDemandes_(user, { id: data.id }),
    planning: planning_(user, { id: data.id, du: data.du, au: data.au }),
  };
}
