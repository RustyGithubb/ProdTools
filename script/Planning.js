/**
 * Tableau de bord : comptes (noms, photos), jours en plus (bonus), compteurs de congés, planning.
 *
 * - Registre › Comptes : nom et photo Google, mis à jour à chaque `whoami`.
 * - Sheet du projet › Bonus : jours en plus (email ou « * » = tout le groupe), consommés en premier.
 * - `planning` : membres, demandes non refusées sur la période (sans motif ni justificatif),
 *   absents du jour, jours fériés. Visible de tous les membres.
 */

const COMPTES_TAB_ = { Comptes: ['email', 'nom', 'photo', 'vu'] };
const BONUS_TAB_ = { Bonus: ['id', 'email', 'jours', 'motif', 'par', 'date'] };

// --- Comptes --------------------------------------------------------------------------------

/** Enregistre (ou met à jour) le nom et la photo du compte connecté. */
function upsertCompte_(user) {
  const reg = registre_();
  ensureTabs_(reg, COMPTES_TAB_);
  const sh = reg.getSheetByName('Comptes');
  const emails = sh.getLastRow() > 1 ? sh.getRange(2, 1, sh.getLastRow() - 1, 1).getValues().map((r) => String(r[0]).toLowerCase()) : [];
  const i = emails.indexOf(user.email);
  const row = [user.email, user.name || '', user.picture || '', new Date()];
  if (i >= 0) sh.getRange(i + 2, 1, 1, 4).setValues([row]);
  else sh.appendRow(row);
  oublier_();
}

/** {email: {nom, photo}}. */
function comptes_() {
  return memo_get_('comptes', comptes_lire_);
}

function comptes_lire_() {
  const reg = registre_();
  ensureTabs_(reg, COMPTES_TAB_);
  const out = {};
  readTable_(reg.getSheetByName('Comptes')).forEach((r) => {
    if (r.email) out[String(r.email).toLowerCase()] = { nom: String(r.nom || ''), photo: String(r.photo || '') };
  });
  return out;
}

// --- Jours en plus --------------------------------------------------------------------------

function bonus_(ss) {
  ensureTabs_(ss, BONUS_TAB_);
  return readTable_(ss.getSheetByName('Bonus'))
    .filter((r) => r.id)
    .map((r) => ({ id: String(r.id), email: String(r.email).toLowerCase(), jours: Number(r.jours) || 0, motif: String(r.motif || ''), par: String(r.par || ''), date: r.date instanceof Date ? r.date.toISOString() : '' }));
}

/**
 * Compteurs de congés du projet : renvoie une fonction email → compteur (ou null sans quota).
 * Compteur : {quota, bonus, pris, restant, restantBase, restantBonus, bonusDetails}.
 */
function compteurs_(ss) {
  const quota = numOpt_(options_(ss).quota_conges);
  if (quota === null) return () => null;
  const pris = {};
  demandes_(ss)
    .filter((d) => d.type === 'conge' && (d.statut === 'deposee' || d.statut === 'acceptee'))
    .forEach((d) => (pris[d.email] = (pris[d.email] || 0) + d.jours));
  const bonus = bonus_(ss);
  return (email) => {
    const details = bonus.filter((b) => b.email === '*' || b.email === email).map((b) => ({ jours: b.jours, motif: b.motif, groupe: b.email === '*', date: b.date }));
    const total = details.reduce((s, b) => s + b.jours, 0);
    const p = pris[email] || 0;
    const restantBonus = Math.max(0, total - p);
    const restantBase = quota - Math.max(0, p - total);
    return { quota: quota, bonus: total, pris: p, restant: restantBase + restantBonus, restantBase: restantBase, restantBonus: restantBonus, bonusDetails: details };
  };
}

/** data : {id, email (ou « * »), jours, motif}. */
function addBonus_(user, data) {
  const p = requireRight_(user, data.id, 'gerer_options');
  const email = String(data.email || '').trim().toLowerCase();
  if (email !== '*' && !projectRole_(String(p.id), email)) throw new AppError_('invalide', email + ' ne fait pas partie du projet.');
  const jours = Number(data.jours);
  if (!(jours > 0) || jours > 365 || Math.round(jours * 2) !== jours * 2) throw new AppError_('invalide', 'Jours en plus : nombre positif, par demi-journée (0,5), 365 maximum.');
  const motif = String(data.motif || '').trim().slice(0, 300);
  if (!motif) throw new AppError_('invalide', 'Le motif est obligatoire.');
  const ss = projectSs_(p);
  ensureTabs_(ss, BONUS_TAB_);
  ss.getSheetByName('Bonus').appendRow([Utilities.getUuid().slice(0, 8), email, jours, motif, user.email, new Date()]);
  journal_(user.email, 'addBonus', p.id, (email === '*' ? 'tout le groupe' : email) + ' +' + jours + ' j · ' + motif);
  return { ok: true };
}

/** data : {id, bonus}. */
function removeBonus_(user, data) {
  const p = requireRight_(user, data.id, 'gerer_options');
  const ss = projectSs_(p);
  ensureTabs_(ss, BONUS_TAB_);
  const sh = ss.getSheetByName('Bonus');
  const values = sh.getDataRange().getValues();
  const i = values.findIndex((r, n) => n > 0 && String(r[0]) === String(data.bonus));
  if (i < 1) throw new AppError_('introuvable', 'Jours en plus introuvables.');
  sh.deleteRow(i + 1);
  journal_(user.email, 'removeBonus', p.id, String(values[i][1]) + ' −' + values[i][2] + ' j · ' + values[i][3]);
  return { ok: true };
}

// --- Planning -------------------------------------------------------------------------------

/** data : {id, du, au} (« AAAA-MM-JJ », 62 jours maximum). */
function planning_(user, data) {
  const p = projets_().find((x) => String(x.id) === String(data.id));
  if (!p) throw new AppError_('introuvable', 'Projet introuvable.');
  if (!projectRole_(String(p.id), user.email) && globalRole_(user.email) === null) throw new AppError_('interdit', 'Tu ne fais pas partie de ce projet.');
  const du = dayKey_(parseDay_(data.du, 'Début'));
  const au = dayKey_(parseDay_(data.au, 'Fin'));
  if (au < du || parseDay_(au) - parseDay_(du) > 62 * 86400000) throw new AppError_('invalide', 'Période invalide (62 jours maximum).');

  const ss = projectSs_(p);
  const comptes = comptes_();
  const nameOf = (email) => (comptes[email] && comptes[email].nom) || '';
  const members = membres_()
    .filter((m) => m.projet === String(p.id))
    .map((m) => ({ email: m.email, nom: nameOf(m.email), photo: (comptes[m.email] && comptes[m.email].photo) || '', role: m.role }));

  const today = Utilities.formatDate(new Date(), 'Europe/Paris', 'yyyy-MM-dd');
  const all = demandes_(ss).filter((d) => d.statut !== 'refusee');
  const strip = (d) => ({ email: d.email, type: d.type, debut: d.debut, fin: d.fin, demi: d.demi, statut: d.statut });
  const events = all.filter((d) => d.fin >= du && d.debut <= au).map(strip);
  const present = { connue: 1, a_justifier: 1, justifiee: 1 };
  const absents = all
    .filter((d) => d.debut <= today && d.fin >= today && ((d.type === 'absence' && present[d.statut]) || (d.type === 'conge' && d.statut === 'acceptee')))
    .map((d) => Object.assign(strip(d), { nom: nameOf(d.email), photo: (comptes[d.email] && comptes[d.email].photo) || '' }));

  const feries = [];
  for (let y = Number(du.slice(0, 4)); y <= Number(au.slice(0, 4)); y++) feries_(y).forEach((k) => k >= du && k <= au && feries.push(k));
  return { projet: String(p.id), du: du, au: au, today: today, members: members, events: events, absents: absents, feries: feries, followups: followUps_(ss, du, au) };
}
