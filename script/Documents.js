/**
 * Documents (étape 10) : bandes de fichiers Drive, affichées dans l'onglet Documents de l'app.
 *
 * Bandes, dans l'ordre d'affichage :
 *  - `commun`       : dossier « Commun » (sous le dossier ProdTools), visible dans tous les projets ;
 *  - `c:<id>`       : listes communes (Registre › Listes), sous-dossiers de « Commun » ;
 *  - `projet`       : « Projet en cours » = dossier Documents du projet (Options › dossier_documents) ;
 *  - `p:<id>`       : listes du projet (Sheet du projet › Listes), sous-dossiers de Documents.
 *
 * Droits :
 *  - voir : membre du projet ou Master ;
 *  - Commun et listes communes : contenu et listes gérés par les Masters seulement ;
 *  - Projet en cours et listes du projet : contenu = droit `gerer_documents` (Prod et plus),
 *    création / renommage / suppression / ordre des listes = droit `creer_listes` (Admin, verrouillé).
 *
 * Sécurité : un fichier n'est lu ou supprimé que s'il est DANS le dossier de la bande demandée,
 * et seulement si l'appelant a accès à cette bande (jamais un identifiant de fichier quelconque).
 * Toute écriture est inscrite au journal.
 */

const LISTES_TAB_ = { Listes: ['id', 'nom', 'ordre', 'dossier_id'] };
const DOC_MAX_ = 20 * 1024 * 1024;
const REGLEMENT_RE_ = /^r[èe]glement/i;

// --- Bandes et droits ------------------------------------------------------------------------

/** Dossier « Commun » (créé au premier accès dans le dossier ProdTools). */
function communFolder_() {
  return memo_get_('commun', () => {
    const props = PropertiesService.getScriptProperties();
    const id = props.getProperty('COMMUN_ID');
    if (id) return DriveApp.getFolderById(id);
    const folder = DriveApp.getFolderById(props.getProperty('DOSSIER_ID')).createFolder('Commun');
    props.setProperty('COMMUN_ID', folder.getId());
    return folder;
  });
}

/** Onglet Listes (Registre pour les listes communes, Sheet du projet pour les autres). */
function listesSheet_(ss) {
  ensureTabs_(ss, LISTES_TAB_);
  return ss.getSheetByName('Listes');
}

function listes_(ss) {
  return readTable_(listesSheet_(ss))
    .filter((r) => r.id)
    .map((r) => ({ id: String(r.id), nom: String(r.nom), ordre: Number(r.ordre) || 0, dossier_id: String(r.dossier_id) }))
    .sort((a, b) => a.ordre - b.ordre);
}

/** Dossier Documents du projet `p` (ligne du Registre). */
function projetFolder_(p) {
  const opts = {};
  readTable_(projectSs_(p).getSheetByName('Options')).forEach((r) => (opts[r.cle] = r.valeur));
  if (!opts.dossier_documents) throw new AppError_('introuvable', 'Dossier Documents du projet introuvable.');
  return DriveApp.getFolderById(String(opts.dossier_documents));
}

/**
 * Contexte documents de `user` dans le projet `id` : projet, Master ?, droits effectifs.
 * Refus si l'appelant n'est ni membre ni Master.
 */
function docCtx_(user, id) {
  const p = projets_().find((x) => String(x.id) === String(id));
  if (!p) throw new AppError_('introuvable', 'Projet introuvable.');
  const master = globalRole_(user.email) !== null;
  if (!master && !projectRole_(String(p.id), user.email)) throw new AppError_('interdit', 'Tu ne fais pas partie de ce projet.');
  return { p: p, master: master, rights: effectiveRights_(p, user.email) };
}

/** Toutes les bandes visibles, avec ce que l'appelant peut y faire. */
function bands_(ctx) {
  const editProjet = ctx.rights.indexOf('gerer_documents') >= 0;
  const listesProjet = ctx.rights.indexOf('creer_listes') >= 0;
  const out = [{ key: 'commun', nom: 'Commun', kind: 'commun', folder: () => communFolder_(), canEdit: ctx.master, canManage: false }];
  listes_(registre_()).forEach((l) =>
    out.push({ key: 'c:' + l.id, nom: l.nom, kind: 'liste_commune', folder: () => DriveApp.getFolderById(l.dossier_id), canEdit: ctx.master, canManage: ctx.master }),
  );
  out.push({ key: 'projet', nom: 'Projet en cours', kind: 'projet', folder: () => projetFolder_(ctx.p), canEdit: editProjet, canManage: false });
  listes_(projectSs_(ctx.p)).forEach((l) =>
    out.push({ key: 'p:' + l.id, nom: l.nom, kind: 'liste_projet', folder: () => DriveApp.getFolderById(l.dossier_id), canEdit: editProjet, canManage: listesProjet }),
  );
  return out;
}

/** Bande `key` ; `need` = 'voir' | 'editer' | 'gerer'. */
function band_(ctx, key, need) {
  const b = bands_(ctx).find((x) => x.key === String(key));
  if (!b) throw new AppError_('introuvable', 'Liste introuvable.');
  if (need === 'editer' && !b.canEdit) throw new AppError_('interdit', 'Tu ne peux pas modifier cette liste.');
  if (need === 'gerer' && !b.canManage) throw new AppError_('interdit', 'Tu ne peux pas gérer cette liste.');
  return b;
}

/** Fichier `fileId`, seulement s'il est directement dans le dossier `folder`. */
function fileIn_(folder, fileId) {
  let file;
  try {
    file = DriveApp.getFileById(String(fileId));
  } catch (_) {
    throw new AppError_('introuvable', 'Fichier introuvable.');
  }
  const parents = file.getParents();
  while (parents.hasNext()) if (parents.next().getId() === folder.getId()) return file;
  throw new AppError_('interdit', 'Ce fichier ne fait pas partie de cette liste.');
}

function fileInfo_(f) {
  return { id: f.getId(), nom: f.getName(), mime: f.getMimeType(), taille: f.getSize(), modifie: f.getLastUpdated().toISOString() };
}

// --- Lecture ---------------------------------------------------------------------------------

/** data : {id} → {bands: [{key, nom, kind, canEdit, canManage, files}], canCreateCommune, canCreateProjet}. */
function listDocuments_(user, data) {
  const ctx = docCtx_(user, data.id);
  const bands = bands_(ctx).map((b) => {
    const files = [];
    let erreur = null;
    // Dossier supprimé à la main ou introuvable : seule cette bande est en erreur, pas l'onglet.
    try {
      const it = b.folder().getFiles();
      while (it.hasNext()) {
        const f = it.next();
        // Raccourcis Drive : non téléchargeables, donc pas affichés.
        if (f.getMimeType() !== 'application/vnd.google-apps.shortcut') files.push(fileInfo_(f));
      }
    } catch (e) {
      erreur = 'Dossier Drive introuvable.';
    }
    files.sort((a, c) => a.nom.localeCompare(c.nom, 'fr'));
    return { key: b.key, nom: b.nom, kind: b.kind, canEdit: b.canEdit, canManage: b.canManage, files: files, erreur: erreur };
  });
  return { projet: String(ctx.p.id), bands: bands, canCreateCommune: ctx.master, canCreateProjet: ctx.rights.indexOf('creer_listes') >= 0 };
}

/**
 * data : {id, band, fileIds: [≤ 12]} → {thumbs: {fileId: base64 | null}} : miniatures PNG de Drive.
 * Performance : plusieurs miniatures par appel (un aller-retour par paquet, pas par fichier).
 */
function getThumbnails_(user, data) {
  const folder = band_(docCtx_(user, data.id), data.band, 'voir').folder();
  const thumbs = {};
  (data.fileIds || []).slice(0, 12).forEach((fid) => {
    try {
      const blob = fileIn_(folder, fid).getThumbnail();
      thumbs[fid] = blob ? Utilities.base64Encode(blob.getBytes()) : null;
    } catch (_) {
      thumbs[fid] = null;
    }
  });
  return { thumbs: thumbs };
}

/**
 * data : {id, band, fileId} → {nom, mime, contenu (base64)}.
 * Fichiers Google (Docs, Slides…) : exportés en PDF (ouverts dans la liseuse).
 */
function getDocument_(user, data) {
  const file = fileIn_(band_(docCtx_(user, data.id), data.band, 'voir').folder(), data.fileId);
  let blob, nom = file.getName(), mime = file.getMimeType();
  if (mime.indexOf('application/vnd.google-apps.') === 0) {
    blob = file.getAs(MimeType.PDF);
    nom += '.pdf';
    mime = MimeType.PDF;
  } else {
    if (file.getSize() > DOC_MAX_) throw new AppError_('trop_gros', 'Fichier trop volumineux (20 Mo maximum).');
    blob = file.getBlob();
  }
  const bytes = blob.getBytes();
  // Export PDF d'un document Google : sa taille n'est connue qu'ici.
  if (bytes.length > DOC_MAX_) throw new AppError_('trop_gros', 'Document trop volumineux (20 Mo maximum).');
  return { nom: nom, mime: mime, contenu: Utilities.base64Encode(bytes) };
}

// --- Contenu ---------------------------------------------------------------------------------

/** data : {id, band, nom, mime, contenu (base64)} ; 20 Mo maximum. */
function uploadDocument_(user, data) {
  const ctx = docCtx_(user, data.id);
  const b = band_(ctx, data.band, 'editer');
  const nom = String(data.nom || '').trim().replace(/[\\/:*?"<>|]/g, '_').slice(0, 200);
  if (!nom) throw new AppError_('invalide', 'Nom de fichier manquant.');
  const bytes = Utilities.base64Decode(String(data.contenu || ''));
  if (bytes.length === 0) throw new AppError_('invalide', 'Fichier vide.');
  if (bytes.length > DOC_MAX_) throw new AppError_('trop_gros', 'Fichier trop volumineux (20 Mo maximum).');
  const file = b.folder().createFile(Utilities.newBlob(bytes, String(data.mime || 'application/octet-stream'), nom));
  journal_(user.email, 'uploadDocument', String(ctx.p.id), b.nom + ' › ' + nom);
  if (b.key === 'commun' && REGLEMENT_RE_.test(nom)) majReglement_();
  return fileInfo_(file);
}

/** data : {id, band, fileId} : fichier mis à la corbeille Drive (récupérable 30 jours). */
function deleteDocument_(user, data) {
  const ctx = docCtx_(user, data.id);
  const b = band_(ctx, data.band, 'editer');
  const file = fileIn_(b.folder(), data.fileId);
  const nom = file.getName();
  file.setTrashed(true);
  journal_(user.email, 'deleteDocument', String(ctx.p.id), b.nom + ' › ' + nom);
  if (b.key === 'commun' && REGLEMENT_RE_.test(nom)) majReglement_();
  return { ok: true };
}

// --- Listes ----------------------------------------------------------------------------------

/** Onglet Listes et dossier parent d'une portée ('commune' | 'projet'). */
function listesOf_(ctx, portee) {
  return portee === 'commune' ? { ss: registre_(), parent: communFolder_() } : { ss: projectSs_(ctx.p), parent: projetFolder_(ctx.p) };
}

/** data : {id, portee: 'commune' | 'projet', nom}. */
function createList_(user, data) {
  const ctx = docCtx_(user, data.id);
  const portee = data.portee === 'commune' ? 'commune' : 'projet';
  if (portee === 'commune' ? !ctx.master : ctx.rights.indexOf('creer_listes') < 0) throw new AppError_('interdit', 'Tu ne peux pas créer de liste ici.');
  const nom = String(data.nom || '').trim().slice(0, 80);
  if (!nom) throw new AppError_('invalide', 'Nom de liste manquant.');
  const o = listesOf_(ctx, portee);
  const lock = LockService.getScriptLock();
  lock.waitLock(30000);
  try {
    const existing = listes_(o.ss);
    if (existing.some((l) => l.nom.toLowerCase() === nom.toLowerCase())) throw new AppError_('invalide', 'Une liste porte déjà ce nom.');
    const folder = o.parent.createFolder(nom);
    const id = Utilities.getUuid().slice(0, 8);
    const ordre = existing.reduce((m, l) => Math.max(m, l.ordre), 0) + 1;
    listesSheet_(o.ss).appendRow([id, nom, ordre, folder.getId()]);
    journal_(user.email, 'createList', String(ctx.p.id), portee + ' › ' + nom);
    return { key: (portee === 'commune' ? 'c:' : 'p:') + id };
  } finally {
    lock.releaseLock();
  }
}

/** Ligne (index dans l'onglet) et portée de la bande `key` (liste seulement). */
function listRow_(ctx, key) {
  const portee = String(key).indexOf('c:') === 0 ? 'commune' : 'projet';
  const id = String(key).slice(2);
  const o = listesOf_(ctx, portee);
  const sh = listesSheet_(o.ss);
  const values = sh.getDataRange().getValues();
  const i = values.findIndex((r, n) => n > 0 && String(r[0]) === id);
  if (i < 0) throw new AppError_('introuvable', 'Liste introuvable.');
  return { sh: sh, values: values, i: i, portee: portee };
}

/** Exécute `fn` sous le verrou du script (l'index de ligne ne bouge pas entre lecture et écriture). */
function withLock_(fn) {
  const lock = LockService.getScriptLock();
  lock.waitLock(30000);
  try {
    return fn();
  } finally {
    lock.releaseLock();
  }
}

/** data : {id, band, nom}. */
function renameList_(user, data) {
  const ctx = docCtx_(user, data.id);
  const b = band_(ctx, data.band, 'gerer');
  const nom = String(data.nom || '').trim().slice(0, 80);
  if (!nom) throw new AppError_('invalide', 'Nom de liste manquant.');
  return withLock_(() => {
    const r = listRow_(ctx, b.key);
    const id = String(b.key).slice(2);
    if (r.values.some((v, n) => n > 0 && String(v[0]) !== id && String(v[1]).toLowerCase() === nom.toLowerCase())) {
      throw new AppError_('invalide', 'Une liste porte déjà ce nom.');
    }
    r.sh.getRange(r.i + 1, 2).setValue(nom);
    b.folder().setName(nom);
    journal_(user.email, 'renameList', String(ctx.p.id), b.nom + ' → ' + nom);
    return { ok: true };
  });
}

/** data : {id, band} : liste retirée, son dossier mis à la corbeille Drive. */
function deleteList_(user, data) {
  const ctx = docCtx_(user, data.id);
  const b = band_(ctx, data.band, 'gerer');
  return withLock_(() => {
    const r = listRow_(ctx, b.key);
    try {
      b.folder().setTrashed(true);
    } catch (_) {
      // Dossier déjà supprimé à la main : on retire quand même la liste.
    }
    r.sh.deleteRow(r.i + 1);
    journal_(user.email, 'deleteList', String(ctx.p.id), b.nom);
    return { ok: true };
  });
}

/** data : {id, band, sens: -1 | 1} : échange l'ordre avec la liste voisine. */
function moveList_(user, data) {
  const ctx = docCtx_(user, data.id);
  const b = band_(ctx, data.band, 'gerer');
  return withLock_(() => moveListLocked_(ctx, b, data));
}

function moveListLocked_(ctx, b, data) {
  const r = listRow_(ctx, b.key);
  const rows = r.values
    .map((v, n) => ({ n: n, id: String(v[0]), ordre: Number(v[2]) || 0 }))
    .filter((x) => x.n > 0 && x.id)
    .sort((a, c) => a.ordre - c.ordre);
  const pos = rows.findIndex((x) => x.n === r.i);
  const other = rows[pos + (Number(data.sens) < 0 ? -1 : 1)];
  if (!other) return { ok: true };
  // Ordres renumérotés 1..n puis échangés : robuste même si deux listes avaient le même ordre.
  rows.forEach((x, k) => (x.ordre = k + 1));
  const a = rows[pos];
  const t = a.ordre;
  a.ordre = other.ordre;
  other.ordre = t;
  rows.forEach((x) => r.sh.getRange(x.n + 1, 3).setValue(x.ordre));
  return { ok: true };
}

// --- Règlement dans les Forms -----------------------------------------------------------------

/**
 * Met à jour la description des Forms de tous les projets avec le lien du document « Règlement… »
 * de Commun (ou retire le lien s'il n'y en a plus). Le règlement est partagé en lecture avec
 * l'organisation (lien), pour être lisible depuis les Forms.
 */
function majReglement_() {
  let url = '';
  const it = communFolder_().getFiles();
  while (it.hasNext()) {
    const f = it.next();
    if (REGLEMENT_RE_.test(f.getName())) {
      try {
        f.setSharing(DriveApp.Access.DOMAIN_WITH_LINK, DriveApp.Permission.VIEW);
      } catch (_) {
        // Compte hors Workspace : le partage par domaine n'existe pas, le lien reste privé.
      }
      url = f.getUrl();
      break;
    }
  }
  // Ancien lien retiré même si la description finit par des espaces ou des retours à la ligne.
  const suffix = /\s*Règlement : \S+\s*$/;
  projets_().forEach((p) => {
    const opts = {};
    readTable_(projectSs_(p).getSheetByName('Options')).forEach((r) => (opts[r.cle] = r.valeur));
    [opts.form_conge_id, opts.form_absence_id].filter(Boolean).forEach((fid) => {
      try {
        const form = FormApp.openById(String(fid));
        const base = form.getDescription().replace(suffix, '').trim();
        form.setDescription(url ? base + '\n\nRèglement : ' + url : base);
      } catch (e) {
        console.error('Form ' + fid + ' : ' + e);
      }
    });
  });
}
