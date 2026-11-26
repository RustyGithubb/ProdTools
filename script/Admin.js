/**
 * Administration (Masters) : partage du rôle Master, matrice de droits par défaut, journal.
 *
 * - Donner le rôle : tout Master. Retirer : fondateur seulement. Renoncer : tout Master non fondateur.
 * - Matrice par défaut : Registre › Droits (cases verrouillées de l'Admin non modifiables).
 */

function requireMaster_(user) {
  const role = globalRole_(user.email);
  if (role === null) throw new AppError_('interdit', 'Réservé aux Masters.');
  return role;
}

/** Masters, matrice par défaut et liste des projets (pour filtrer le journal). */
function adminOverview_(user) {
  const role = requireMaster_(user);
  const masters = readTable_(registre_().getSheetByName('Masters'))
    .filter((m) => m.email)
    .map((m) => ({ email: String(m.email).toLowerCase(), ajoutePar: String(m.ajoute_par || ''), date: m.date instanceof Date ? m.date.toISOString() : '' }));
  return {
    me: role,
    founder: PropertiesService.getScriptProperties().getProperty('MASTER_EMAIL'),
    masters: masters,
    catalogue: DROITS_,
    defaults: defaultMatrix_(),
    projects: projets_().map((p) => ({ id: String(p.id), nom: String(p.nom) })),
  };
}

/** data : {email}. */
function grantMaster_(user, data) {
  requireMaster_(user);
  const email = String(data.email || '').trim().toLowerCase();
  if (!EMAIL_RE_.test(email)) throw new AppError_('invalide', 'Adresse e-mail invalide : ' + data.email);
  if (globalRole_(email) !== null) throw new AppError_('invalide', 'Ce compte est déjà Master.');
  registre_().getSheetByName('Masters').appendRow([email, user.email, new Date()]);
  oublier_();
  journal_(user.email, 'grantMaster', '', email);
  return { ok: true };
}

function removeMasterRow_(email) {
  const sh = registre_().getSheetByName('Masters');
  const values = sh.getDataRange().getValues();
  let found = false;
  for (let i = values.length - 1; i >= 1; i--) {
    if (String(values[i][0]).toLowerCase() === email) {
      sh.deleteRow(i + 1);
      found = true;
    }
  }
  oublier_();
  if (!found) throw new AppError_('introuvable', 'Ce compte n\'est pas Master.');
}

/** data : {email}. Fondateur seulement. */
function revokeMaster_(user, data) {
  if (requireMaster_(user) !== 'fondateur') throw new AppError_('interdit', 'Seul le Master fondateur peut retirer le rôle Master.');
  const email = String(data.email || '').trim().toLowerCase();
  if (email === user.email) throw new AppError_('invalide', 'Le Master fondateur ne peut pas être retiré.');
  removeMasterRow_(email);
  journal_(user.email, 'revokeMaster', '', email);
  return { ok: true };
}

function renounceMaster_(user) {
  if (requireMaster_(user) === 'fondateur') throw new AppError_('invalide', 'Le Master fondateur ne peut pas renoncer à son rôle.');
  removeMasterRow_(user.email);
  journal_(user.email, 'renounceMaster', '', user.email);
  return { ok: true };
}

/** data : {role, droit, valeur}. */
function setDefaultRight_(user, data) {
  requireMaster_(user);
  const role = String(data.role);
  const def = droitDef_(String(data.droit));
  if (ROLES_.indexOf(role) < 0 || !def) throw new AppError_('invalide', 'Rôle ou droit inconnu.');
  if (role === 'admin' && def.locked) throw new AppError_('invalide', 'Ce droit est verrouillé pour le rôle Admin.');
  defaultMatrix_(); // complète l'onglet si besoin
  const sh = registre_().getSheetByName('Droits');
  const values = sh.getDataRange().getValues();
  const row = values.findIndex((r) => r[0] === def.key);
  const col = values[0].indexOf(role);
  if (row < 1 || col < 0) throw new AppError_('erreur_interne', 'Onglet Droits du Registre incomplet.');
  sh.getRange(row + 1, col + 1).setValue(!!data.valeur);
  journal_(user.email, 'setDefaultRight', '', role + ' · ' + def.key + ' → ' + !!data.valeur);
  return { ok: true };
}

/** data : {projet (optionnel), limit (200 par défaut)} → lignes les plus récentes d'abord. */
function getJournal_(user, data) {
  requireMaster_(user);
  const projet = data.projet ? String(data.projet) : null;
  const limit = Math.min(Number(data.limit) || 200, 1000);
  const rows = readTable_(registre_().getSheetByName('Journal'));
  const out = [];
  for (let i = rows.length - 1; i >= 0 && out.length < limit; i--) {
    const r = rows[i];
    if (projet && String(r.projet) !== projet) continue;
    out.push({ date: r.date instanceof Date ? r.date.toISOString() : String(r.date), email: String(r.email), action: String(r.action), projet: String(r.projet || ''), details: String(r.details || '') });
  }
  return { entries: out };
}
