/**
 * Droits de projet.
 *
 * - Catalogue : DROITS_ (clé, libellé, verrouillé pour Admin).
 * - Matrice par défaut : Registre › Droits (droit | admin | lead | membre), remplie au premier accès.
 * - Surcharges : Sheet du projet › Droits (role | droit | valeur), seulement les cases modifiées.
 * - Master : tous les droits. Droits verrouillés : jamais retirés au rôle Admin.
 */

const DROITS_ = [
  { key: 'gerer_membres', label: 'Gérer les membres et les rôles', locked: true },
  { key: 'gerer_droits', label: 'Surcharger les droits du projet', locked: true },
  { key: 'gerer_options', label: 'Régler les options (quota, seuil)', locked: false },
  { key: 'valider', label: 'Valider / refuser une demande', locked: false },
  { key: 'saisir_absence', label: 'Saisir une absence pour un étudiant', locked: false },
  { key: 'voir_validation', label: 'Voir l\'onglet Validation', locked: false },
  { key: 'choisir_matieres', label: 'Choisir les matières HPP', locked: false },
  { key: 'gerer_documents', label: 'Gérer les documents du projet', locked: false },
  { key: 'creer_listes', label: 'Créer, renommer, ordonner les listes de documents', locked: true },
  { key: 'voir_justificatifs', label: 'Voir les justificatifs des autres', locked: false },
  { key: 'deposer', label: 'Déposer congé / absence / justificatif', locked: false },
];

const DEFAULTS_ = {
  admin: DROITS_.map((d) => d.key),
  lead: ['voir_validation', 'choisir_matieres', 'gerer_documents', 'deposer'],
  membre: ['deposer'],
};

const OVERRIDES_TAB_ = { Droits: ['role', 'droit', 'valeur'] };

function droitDef_(key) {
  return DROITS_.find((d) => d.key === key);
}

/** Matrice par défaut {role: [clés]} (Registre › Droits, complétée si le catalogue a grandi). */
function defaultMatrix_() {
  const reg = registre_();
  let sh = reg.getSheetByName('Droits');
  if (!sh) {
    sh = reg.insertSheet('Droits');
    sh.getRange(1, 1, 1, 4).setValues([['droit', 'admin', 'lead', 'membre']]).setFontWeight('bold');
    sh.setFrozenRows(1);
  }
  const rows = readTable_(sh);
  const known = rows.map((r) => r.droit);
  const missing = DROITS_.filter((d) => known.indexOf(d.key) < 0).map((d) => [d.key].concat(ROLES_.map((r) => DEFAULTS_[r].indexOf(d.key) >= 0)));
  if (missing.length) {
    sh.getRange(sh.getLastRow() + 1, 1, missing.length, 4).setValues(missing);
    missing.forEach((m) => rows.push({ droit: m[0], admin: m[1], lead: m[2], membre: m[3] }));
  }
  const matrix = { admin: [], lead: [], membre: [] };
  rows.forEach((r) => {
    if (!droitDef_(r.droit)) return;
    ROLES_.forEach((role) => {
      if (r[role] === true || r[role] === 'TRUE') matrix[role].push(r.droit);
    });
  });
  // Verrouillés : toujours à l'Admin.
  DROITS_.filter((d) => d.locked && matrix.admin.indexOf(d.key) < 0).forEach((d) => matrix.admin.push(d.key));
  return matrix;
}

function overridesSheet_(ss) {
  ensureTabs_(ss, OVERRIDES_TAB_);
  return ss.getSheetByName('Droits');
}

/** Surcharges du projet : [{role, droit, valeur}]. */
function overrides_(ss) {
  return readTable_(overridesSheet_(ss)).map((r) => ({ role: String(r.role), droit: String(r.droit), valeur: r.valeur === true || r.valeur === 'TRUE' }));
}

/** Droits effectifs de `email` dans le projet `p` (ligne du Registre). */
function effectiveRights_(p, email) {
  if (globalRole_(email) !== null) return DROITS_.map((d) => d.key);
  const role = projectRole_(String(p.id), email);
  if (!role) return [];
  const set = {};
  defaultMatrix_()[role].forEach((k) => (set[k] = true));
  overrides_(projectSs_(p))
    .filter((o) => o.role === role && droitDef_(o.droit))
    .forEach((o) => (set[o.droit] = o.valeur));
  if (role === 'admin') DROITS_.filter((d) => d.locked).forEach((d) => (set[d.key] = true));
  return Object.keys(set).filter((k) => set[k]);
}

/** Projet `id` + vérification du droit `droit` pour `user` (sinon erreur). */
function requireRight_(user, id, droit) {
  const p = projets_().find((p) => String(p.id) === String(id));
  if (!p) throw new AppError_('introuvable', 'Projet introuvable.');
  if (effectiveRights_(p, user.email).indexOf(droit) < 0) throw new AppError_('interdit', 'Droit manquant : ' + droitDef_(droit).label + '.');
  return p;
}

/** data : {id, role, droit, valeur (true | false | null = rétablir le défaut)}. */
function setOverride_(user, data) {
  const p = requireRight_(user, data.id, 'gerer_droits');
  const role = String(data.role);
  const def = droitDef_(String(data.droit));
  if (ROLES_.indexOf(role) < 0 || !def) throw new AppError_('invalide', 'Rôle ou droit inconnu.');
  if (role === 'admin' && def.locked) throw new AppError_('invalide', 'Ce droit est verrouillé pour le rôle Admin.');

  const sh = overridesSheet_(projectSs_(p));
  const values = sh.getDataRange().getValues();
  for (let i = values.length - 1; i >= 1; i--) {
    if (values[i][0] === role && values[i][1] === def.key) sh.deleteRow(i + 1);
  }
  const byDefault = defaultMatrix_()[role].indexOf(def.key) >= 0;
  const valeur = data.valeur === null || data.valeur === undefined ? null : !!data.valeur;
  if (valeur !== null && valeur !== byDefault) sh.appendRow([role, def.key, valeur]);
  journal_(user.email, 'setOverride', p.id, role + ' · ' + def.key + ' → ' + (valeur === null || valeur === byDefault ? 'défaut' : valeur));
  return { ok: true };
}

function resetOverride_(user, data) {
  return setOverride_(user, { id: data.id, role: data.role, droit: data.droit, valeur: null });
}

/** Ce qu'il faut pour afficher la grille des droits. */
function matrixFor_(p) {
  return {
    catalogue: DROITS_,
    defaults: defaultMatrix_(),
    overrides: overrides_(projectSs_(p)),
  };
}
