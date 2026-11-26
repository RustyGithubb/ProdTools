/**
 * HyperPlanning : accès au service web (compte dédié ProdTools), configuration des Follow ups
 * par projet, séances envoyées par les apps.
 *
 * - Accès : propriétés HPP_URL, HPP_LOGIN, HPP_PASSWORD ; modifiables par les Masters seulement ;
 *   le mot de passe n'est jamais renvoyé au panneau Administration. Les apps des membres le
 *   reçoivent (`getHppAccess`) et le gardent en mémoire : compte HyperPlanning en lecture seule.
 * - Les apps (réseau de l'école) interrogent HyperPlanning, puis envoient les séances filtrées
 *   (`pushFollowUps`) : les membres hors réseau les voient aussi (onglet FollowUps).
 * - Configuration (droit `choisir_matieres`) : onglet FollowUps_config (classes, matières → corps).
 */

const CORPS_ = ['prog', 'art', 'design'];
const FU_CONFIG_TAB_ = { FollowUps_config: ['type', 'cle', 'nom', 'corps'] };
const FU_TAB_ = { FollowUps: ['debut', 'minutes', 'matiere', 'corps', 'salles', 'enseignants', 'cours', 'maj'] };

/** Le compte est-il membre d'un projet (ou Master) ? */
function isKnown_(email) {
  return globalRole_(email) !== null || membres_().some((m) => m.email === email);
}

/** Projet `id` accessible à ses membres et aux Masters. */
function memberProject_(user, id) {
  const p = projets_().find((x) => String(x.id) === String(id));
  if (!p) throw new AppError_('introuvable', 'Projet introuvable.');
  if (!projectRole_(String(p.id), user.email) && globalRole_(user.email) === null) throw new AppError_('interdit', 'Tu ne fais pas partie de ce projet.');
  return p;
}

// --- Accès au service web -------------------------------------------------------------------

function getHppSettings_(user) {
  requireMaster_(user);
  const props = PropertiesService.getScriptProperties();
  return { url: props.getProperty('HPP_URL') || '', login: props.getProperty('HPP_LOGIN') || '', passwordSet: !!props.getProperty('HPP_PASSWORD') };
}

/** data : {url, login, password (vide = inchangé)}. Masters seulement. */
function setHppSettings_(user, data) {
  requireMaster_(user);
  const url = String(data.url || '').trim();
  const login = String(data.login || '').trim();
  if (!/^https?:\/\//.test(url) || !login) throw new AppError_('invalide', 'Adresse (http…) et identifiant obligatoires.');
  const props = { HPP_URL: url, HPP_LOGIN: login };
  if (data.password) props.HPP_PASSWORD = String(data.password);
  PropertiesService.getScriptProperties().setProperties(props);
  journal_(user.email, 'setHppSettings', '', url + ' · ' + login + (data.password ? ' · mot de passe modifié' : ''));
  return getHppSettings_(user);
}

/** Accès complet, pour l'app (mémoire seulement). Membres d'un projet et Masters. */
function getHppAccess_(user) {
  if (!isKnown_(user.email)) throw new AppError_('interdit', 'Réservé aux membres d\'un projet.');
  const props = PropertiesService.getScriptProperties();
  const url = props.getProperty('HPP_URL');
  const login = props.getProperty('HPP_LOGIN');
  const password = props.getProperty('HPP_PASSWORD');
  if (!url || !login || !password) throw new AppError_('non_configure', 'HyperPlanning n\'est pas configuré (Administration › HyperPlanning).');
  return { url: url, login: login, password: password };
}

// --- Configuration du projet ----------------------------------------------------------------

function fuConfig_(ss) {
  ensureTabs_(ss, FU_CONFIG_TAB_);
  const rows = readTable_(ss.getSheetByName('FollowUps_config'));
  return {
    promotions: rows.filter((r) => r.type === 'promotion').map((r) => ({ cle: Number(r.cle), nom: String(r.nom) })),
    matieres: rows.filter((r) => r.type === 'matiere' && CORPS_.indexOf(String(r.corps)) >= 0).map((r) => ({ cle: Number(r.cle), nom: String(r.nom), corps: String(r.corps) })),
  };
}

function getFollowConfig_(user, data) {
  const p = memberProject_(user, data.id);
  return Object.assign({ projet: String(p.id) }, fuConfig_(projectSs_(p)));
}

/** data : {id, promotions: [{cle, nom}], matieres: [{cle, nom, corps}]} (matières ignorées : absentes). */
function setFollowConfig_(user, data) {
  const p = requireRight_(user, data.id, 'choisir_matieres');
  const rows = [];
  (data.promotions || []).forEach((x) => {
    if (!Number.isInteger(Number(x.cle))) throw new AppError_('invalide', 'Classe invalide.');
    rows.push(['promotion', Number(x.cle), String(x.nom || '').slice(0, 120), '']);
  });
  (data.matieres || []).forEach((x) => {
    if (!Number.isInteger(Number(x.cle)) || CORPS_.indexOf(x.corps) < 0) throw new AppError_('invalide', 'Matière ou corps de métier invalide.');
    rows.push(['matiere', Number(x.cle), String(x.nom || '').slice(0, 200), x.corps]);
  });
  const ss = projectSs_(p);
  ensureTabs_(ss, FU_CONFIG_TAB_);
  const sh = ss.getSheetByName('FollowUps_config');
  if (sh.getLastRow() > 1) sh.getRange(2, 1, sh.getLastRow() - 1, 4).clearContent();
  if (rows.length) sh.getRange(2, 1, rows.length, 4).setValues(rows);
  journal_(user.email, 'setFollowConfig', p.id, (data.promotions || []).map((x) => x.nom).join(', ') + ' · ' + (data.matieres || []).length + ' matières');
  return fuConfig_(ss);
}

// --- Séances --------------------------------------------------------------------------------

/**
 * data : {id, du, au, seances: [{debut « AAAA-MM-JJTHH:MM », minutes, matiere, corps, salles, enseignants, cours}]}.
 * Remplace les séances de la période [du, au] (membres du projet).
 */
function pushFollowUps_(user, data) {
  const p = memberProject_(user, data.id);
  const du = dayKey_(parseDay_(data.du, 'Début'));
  const au = dayKey_(parseDay_(data.au, 'Fin'));
  const list = (data.seances || []).slice(0, 3000);
  const now = new Date();
  const rows = list.map((s) => {
    const debut = String(s.debut || '');
    if (!/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$/.test(debut) || debut.slice(0, 10) < du || debut.slice(0, 10) > au) throw new AppError_('invalide', 'Séance hors période : ' + debut);
    if (CORPS_.indexOf(s.corps) < 0) throw new AppError_('invalide', 'Corps de métier invalide.');
    return [debut, Math.max(0, Math.min(1440, Number(s.minutes) || 0)), String(s.matiere || '').slice(0, 200), s.corps, String(s.salles || '').slice(0, 200), String(s.enseignants || '').slice(0, 300), Number(s.cours) || '', now];
  });
  const ss = projectSs_(p);
  ensureTabs_(ss, FU_TAB_);
  const sh = ss.getSheetByName('FollowUps');
  sh.getRange('A:A').setNumberFormat('@');
  const lock = LockService.getScriptLock();
  lock.waitLock(30000);
  try {
    const old = sh.getLastRow() > 1 ? sh.getRange(2, 1, sh.getLastRow() - 1, 8).getValues().filter((r) => r[0]) : [];
    const keep = old.filter((r) => {
      const d = String(r[0]).slice(0, 10);
      return d < du || d > au;
    });
    const all = keep.concat(rows).sort((a, b) => (String(a[0]) < String(b[0]) ? -1 : 1));
    if (old.length) sh.getRange(2, 1, old.length, 8).clearContent();
    if (all.length) sh.getRange(2, 1, all.length, 8).setValues(all);
  } finally {
    lock.releaseLock();
  }
  return { count: rows.length };
}

/** Séances enregistrées entre deux jours (pour `planning`). */
function followUps_(ss, du, au) {
  ensureTabs_(ss, FU_TAB_);
  return readTable_(ss.getSheetByName('FollowUps'))
    .filter((r) => r.debut && String(r.debut).slice(0, 10) >= du && String(r.debut).slice(0, 10) <= au)
    .map((r) => ({ debut: String(r.debut), minutes: Number(r.minutes) || 0, matiere: String(r.matiere), corps: String(r.corps), salles: String(r.salles || ''), enseignants: String(r.enseignants || '') }));
}
