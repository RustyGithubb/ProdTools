/**
 * Registre global : Sheet « ProdTools – Registre » dans le dossier Drive « ProdTools ».
 *
 * Onglets : Masters (Masters partagés, le fondateur n'y figure pas), Projets, Journal.
 * Propriétés du script : REGISTRE_ID, DOSSIER_ID, MASTER_EMAIL (fondateur), OAUTH_CLIENT_IDS.
 */

const TABS_ = {
  Masters: ['email', 'ajoute_par', 'date'],
  Projets: ['id', 'nom', 'sheet_id', 'dossier_id', 'cree_par', 'date', 'archive'],
  Journal: ['date', 'email', 'action', 'projet', 'details'],
  // Index « qui est dans quel projet » (rôle : admin, lead, membre).
  Membres: ['projet', 'email', 'role', 'ajoute_par', 'date'],
};

/** Crée les onglets manquants (en-têtes en gras, première ligne figée). */
function ensureTabs_(ss, defs) {
  Object.keys(defs).forEach((name) => {
    if (ss.getSheetByName(name)) return;
    const sh = ss.insertSheet(name);
    sh.getRange(1, 1, 1, defs[name].length).setValues([defs[name]]).setFontWeight('bold');
    sh.setFrozenRows(1);
  });
}

/** Lignes d'un onglet en objets (clés = en-têtes). */
function readTable_(sh) {
  const values = sh.getDataRange().getValues();
  const head = values.shift() || [];
  return values.map((row) => {
    const o = {};
    head.forEach((h, i) => (o[h] = row[i]));
    return o;
  });
}

/** À lancer UNE fois à la main dans l'éditeur, avec le compte propriétaire (= Master fondateur). */
function setup() {
  const props = PropertiesService.getScriptProperties();
  const existing = props.getProperty('REGISTRE_ID');
  if (existing) {
    Logger.log('Déjà initialisé : ' + SpreadsheetApp.openById(existing).getUrl());
    return;
  }
  const owner = Session.getEffectiveUser().getEmail().toLowerCase();

  const folder = DriveApp.createFolder('ProdTools');
  const ss = SpreadsheetApp.create('ProdTools – Registre');
  DriveApp.getFileById(ss.getId()).moveTo(folder);

  Object.keys(TABS_).forEach((name, i) => {
    const sh = i === 0 ? ss.getSheets()[0].setName(name) : ss.insertSheet(name);
    sh.getRange(1, 1, 1, TABS_[name].length).setValues([TABS_[name]]).setFontWeight('bold');
    sh.setFrozenRows(1);
  });

  props.setProperties({ REGISTRE_ID: ss.getId(), DOSSIER_ID: folder.getId(), MASTER_EMAIL: owner });
  journal_(owner, 'setup', '', 'Registre créé');
  Logger.log('Registre créé : ' + ss.getUrl());
}

let registreCache_ = null;

/** Sheet Registre (onglets manquants créés au premier accès de l'exécution). */
function registre_() {
  if (registreCache_) return registreCache_;
  const id = PropertiesService.getScriptProperties().getProperty('REGISTRE_ID');
  if (!id) throw new AppError_('non_initialise', 'Backend non initialisé : lancer setup() dans l\'éditeur.');
  registreCache_ = SpreadsheetApp.openById(id);
  ensureTabs_(registreCache_, TABS_);
  return registreCache_;
}

// --- Mémoire d'une exécution -----------------------------------------------------------------
//
// Performance : une requête relisait plusieurs fois les mêmes onglets du Registre et rouvrait le
// Sheet du projet jusqu'à 3 fois. Ces lectures sont gardées le temps d'UNE exécution (chaque
// `doPost` repart d'un état vide) : rien n'est partagé entre utilisateurs ni entre requêtes, et les
// droits sont donc toujours recalculés à chaque appel.
// Toute écriture dans Projets, Membres, Masters ou Comptes appelle `oublier_()`.

let memo_ = {};

/** Valeur gardée pour cette exécution (calculée par `fn` au premier accès). */
function memo_get_(key, fn) {
  if (!(key in memo_)) memo_[key] = fn();
  return memo_[key];
}

/** Oublie les lectures du Registre (après une écriture). */
function oublier_() {
  memo_ = {};
}

/** Sheet du projet `p` (ligne du Registre), ouvert une seule fois par exécution. */
function projectSs_(p) {
  return memo_get_('ss_' + p.sheet_id, () => SpreadsheetApp.openById(p.sheet_id));
}

/** Rôle global : 'fondateur', 'master' ou null. */
function globalRole_(email) {
  email = String(email).toLowerCase();
  if (email === PropertiesService.getScriptProperties().getProperty('MASTER_EMAIL')) return 'fondateur';
  const masters = memo_get_('masters', () => {
    const sh = registre_().getSheetByName('Masters');
    const n = sh.getLastRow() - 1;
    return n > 0 ? sh.getRange(2, 1, n, 1).getValues().map((r) => String(r[0]).toLowerCase()) : [];
  });
  return masters.indexOf(email) >= 0 ? 'master' : null;
}

/** Ajoute une ligne au journal. */
function journal_(email, action, projet, details) {
  registre_().getSheetByName('Journal').appendRow([new Date(), email, action, projet || '', details || '']);
}
