/**
 * Validation des demandes (droit `valider`), liste (droit `voir_validation`), justificatifs
 * (droit `voir_justificatifs`, ou sa propre demande), e-mail au demandeur.
 *
 * Transitions autorisées (TRANSITIONS_) ; commentaire obligatoire pour un refus.
 * Modèle d'e-mail : propriétés MAIL_EXPEDITEUR, MAIL_SUJET, MAIL_CORPS (fondateur seulement).
 */

const DECISIONS_ = {
  accepter: { label: 'Accepter', statut: 'acceptee' },
  refuser: { label: 'Refuser', statut: 'refusee', commentaire: true },
  connue: { label: 'Connue', statut: 'connue' },
  a_justifier: { label: 'À justifier', statut: 'a_justifier' },
  justifiee: { label: 'Justifiée', statut: 'justifiee' },
  refuser_justif: { label: 'Refuser le justificatif', statut: 'refusee', commentaire: true },
  demander_justif: { label: 'Demander un justificatif', statut: 'a_justifier' },
};

const MAIL_DEFAUTS_ = {
  MAIL_EXPEDITEUR: 'ProdTools',
  MAIL_SUJET: '[{projet}] {type} {periode} : {decision}',
  MAIL_CORPS:
    'Bonjour {prenom},\n\nTa demande ({type} {periode}) pour le projet {projet} a été traitée : {decision}.\n\n{commentaire}\n\nCe message est envoyé automatiquement par ProdTools.',
};

/** Décisions possibles pour une demande (d : objet de `demandes_` + `justif`). */
function decisionsFor_(d) {
  if (d.type === 'conge') return d.statut === 'deposee' ? ['accepter', 'refuser'] : [];
  if (d.statut === 'signalee') return ['connue', 'a_justifier', 'refuser'];
  if (d.statut === 'a_justifier') return d.justifNom ? ['justifiee', 'refuser_justif'] : [];
  if (d.statut === 'connue') return ['demander_justif'];
  return [];
}

function aTraiter_(d) {
  return (d.type === 'conge' && d.statut === 'deposee') || (d.type === 'absence' && (d.statut === 'signalee' || (d.statut === 'a_justifier' && d.justifNom)));
}

/** data : {id, filtre: 'a_traiter' | 'toutes'}. */
function listDemandes_(user, data) {
  const p = requireRight_(user, data.id, 'voir_validation');
  const rights = effectiveRights_(p, user.email);
  const ss = projectSs_(p);
  const all = demandes_(ss);
  const compteur = compteurs_(ss);
  const list = all
    .filter((d) => data.filtre !== 'a_traiter' || aTraiter_(d))
    .sort((a, b) => (a.dateDepot < b.dateDepot ? 1 : -1))
    .map((d) => {
      const decisions = rights.indexOf('valider') >= 0 ? decisionsFor_(d).map((k) => ({ key: k, label: DECISIONS_[k].label, commentaire: !!DECISIONS_[k].commentaire })) : [];
      const c = compteur(d.email);
      const out = Object.assign({}, d, { restant: c === null ? null : c.restant, decisions: decisions });
      if (rights.indexOf('voir_justificatifs') < 0) out.justifNom = d.justifNom ? '(déposé)' : '';
      out.voirJustif = !!d.justifNom && rights.indexOf('voir_justificatifs') >= 0;
      return out;
    });
  return { demandes: list };
}

/** data : {id, demande, decision, commentaire}. */
function traiter_(user, data) {
  const p = requireRight_(user, data.id, 'valider');
  const dec = DECISIONS_[data.decision];
  if (!dec) throw new AppError_('invalide', 'Décision inconnue.');
  const commentaire = String(data.commentaire || '').trim().slice(0, 1000);
  if (dec.commentaire && !commentaire) throw new AppError_('invalide', 'Un commentaire est obligatoire pour un refus.');

  const ss = projectSs_(p);
  const lock = LockService.getScriptLock();
  lock.waitLock(30000);
  let d;
  try {
    d = demandes_(ss).find((x) => x.id === String(data.demande));
    if (!d) throw new AppError_('introuvable', 'Demande introuvable.');
    if (decisionsFor_(d).indexOf(data.decision) < 0) throw new AppError_('invalide', 'Cette décision n\'est plus possible (la demande a peut-être déjà été traitée).');
    const sh = demandesSheet_(ss);
    const ids = sh.getRange(2, 1, Math.max(sh.getLastRow() - 1, 1), 1).getValues().map((r) => String(r[0]));
    const row = ids.indexOf(d.id) + 2;
    const col = (h) => DEMANDES_HEAD_.indexOf(h) + 1;
    sh.getRange(row, col('statut')).setValue(dec.statut);
    sh.getRange(row, col('commentaire'), 1, 3).setValues([[commentaire, user.email, new Date()]]);
  } finally {
    lock.releaseLock();
  }
  journal_(user.email, 'traiter', p.id, d.email + ' · ' + d.type + ' ' + d.debut + ' → ' + dec.statut + (commentaire ? ' · « ' + commentaire + ' »' : ''));

  let mail = true;
  try {
    sendDecisionMail_(String(p.nom), d, dec.statut, commentaire);
  } catch (err) {
    mail = false;
    journal_(user.email, 'mailErreur', p.id, d.email + ' : ' + err.message);
  }
  return { statut: dec.statut, mail: mail };
}

// --- E-mail ---------------------------------------------------------------------------------

function mailSettings_() {
  const props = PropertiesService.getScriptProperties();
  const out = {};
  Object.keys(MAIL_DEFAUTS_).forEach((k) => (out[k] = props.getProperty(k) || MAIL_DEFAUTS_[k]));
  return out;
}

function decisionLabel_(statut) {
  return {
    acceptee: 'acceptée',
    refusee: 'refusée',
    connue: 'prise en compte (pas de justificatif demandé)',
    a_justifier: 'à justifier : dépose un justificatif dans ProdTools',
    justifiee: 'justifiée',
  }[statut] || statut;
}

function periodeLabel_(d) {
  const f = (s) => s.slice(8, 10) + '/' + s.slice(5, 7) + '/' + s.slice(0, 4);
  const demi = { matin: ' (matin)', apres_midi: ' (après-midi)' }[d.demi] || '';
  return d.debut === d.fin ? 'du ' + f(d.debut) + demi : 'du ' + f(d.debut) + ' au ' + f(d.fin);
}

function fillTemplate_(tpl, vars) {
  return String(tpl).replace(/\{(\w+)\}/g, (m, k) => (k in vars ? vars[k] : m));
}

function mailVars_(projet, d, statut, commentaire) {
  const local = d.email.split('@')[0].split(/[._-]/)[0];
  return {
    prenom: local.charAt(0).toUpperCase() + local.slice(1),
    projet: projet,
    type: d.type === 'conge' ? 'Congé' : 'Absence',
    periode: periodeLabel_(d),
    decision: decisionLabel_(statut),
    commentaire: commentaire ? 'Commentaire : ' + commentaire : '',
  };
}

function sendDecisionMail_(projet, d, statut, commentaire) {
  const s = mailSettings_();
  const vars = mailVars_(projet, d, statut, commentaire);
  MailApp.sendEmail({ to: d.email, subject: fillTemplate_(s.MAIL_SUJET, vars), body: fillTemplate_(s.MAIL_CORPS, vars).replace(/\n{3,}/g, '\n\n'), name: s.MAIL_EXPEDITEUR });
}

/** Modèle d'e-mail (lecture : Masters ; modification : fondateur). */
function getMailSettings_(user) {
  const role = requireMaster_(user);
  const s = mailSettings_();
  const exemple = { email: 'prenom.nom@exemple.fr', type: 'conge', debut: '2026-12-21', fin: '2026-12-23', demi: 'journee' };
  const vars = mailVars_('Projet exemple', exemple, 'acceptee', 'Bonnes vacances !');
  return {
    expediteur: s.MAIL_EXPEDITEUR,
    sujet: s.MAIL_SUJET,
    corps: s.MAIL_CORPS,
    editable: role === 'fondateur',
    apercu: { sujet: fillTemplate_(s.MAIL_SUJET, vars), corps: fillTemplate_(s.MAIL_CORPS, vars) },
  };
}

/** data : {expediteur, sujet, corps}. Fondateur seulement. */
function setMailSettings_(user, data) {
  if (requireMaster_(user) !== 'fondateur') throw new AppError_('interdit', 'Seul le Master fondateur modifie le modèle d\'e-mail.');
  const expediteur = String(data.expediteur || '').trim();
  const sujet = String(data.sujet || '').trim();
  const corps = String(data.corps || '').trim();
  if (!expediteur || !sujet || !corps) throw new AppError_('invalide', 'Expéditeur, sujet et corps sont obligatoires.');
  PropertiesService.getScriptProperties().setProperties({ MAIL_EXPEDITEUR: expediteur.slice(0, 80), MAIL_SUJET: sujet.slice(0, 200), MAIL_CORPS: corps.slice(0, 5000) });
  journal_(user.email, 'setMailSettings', '', 'Modèle d\'e-mail modifié');
  return getMailSettings_(user);
}

// --- Justificatifs --------------------------------------------------------------------------

/** data : {id, demande} → {nom, mime, contenu (base64)}. Droit `voir_justificatifs`, ou sa propre demande. */
function getJustificatif_(user, data) {
  const p = projets_().find((x) => String(x.id) === String(data.id));
  if (!p) throw new AppError_('introuvable', 'Projet introuvable.');
  const ss = projectSs_(p);
  const sh = demandesSheet_(ss);
  const values = sh.getDataRange().getValues();
  const col = (h) => DEMANDES_HEAD_.indexOf(h);
  const row = values.find((r, i) => i > 0 && String(r[col('id')]) === String(data.demande));
  if (!row || !row[col('justif_id')]) throw new AppError_('introuvable', 'Aucun justificatif pour cette demande.');
  const own = String(row[col('email')]).toLowerCase() === user.email;
  if (!own && effectiveRights_(p, user.email).indexOf('voir_justificatifs') < 0) throw new AppError_('interdit', 'Droit manquant : voir les justificatifs des autres.');
  const blob = DriveApp.getFileById(String(row[col('justif_id')])).getBlob();
  return { nom: String(row[col('justif_nom')] || blob.getName()), mime: blob.getContentType(), contenu: Utilities.base64Encode(blob.getBytes()) };
}
