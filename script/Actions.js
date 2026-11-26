/**
 * Actions appelables par l'app : nom → fonction(user, data).
 * `user` = identité vérifiée (voir Auth.js).
 */

// Fonction (et non constante) : les fichiers sont évalués un par un, les actions d'un fichier
// suivant (Projets.js…) n'existent pas encore au chargement de celui-ci.
function actions_() {
  return {
    whoami: whoami_,
    listProjects: listProjects_,
    createProject: createProject_,
    getProject: getProject_,
    ouvrirProjet: ouvrirProjet_,
    updateMembers: updateMembers_,
    updateOptions: updateOptions_,
    setOverride: setOverride_,
    resetOverride: resetOverride_,
    adminOverview: adminOverview_,
    grantMaster: grantMaster_,
    revokeMaster: revokeMaster_,
    renounceMaster: renounceMaster_,
    setDefaultRight: setDefaultRight_,
    getJournal: getJournal_,
    deposer: deposer_,
    saisirAbsence: saisirAbsence_,
    deposerJustificatif: deposerJustificatif_,
    mesDemandes: mesDemandes_,
    listDemandes: listDemandes_,
    traiter: traiter_,
    getJustificatif: getJustificatif_,
    getMailSettings: getMailSettings_,
    setMailSettings: setMailSettings_,
    addBonus: addBonus_,
    removeBonus: removeBonus_,
    planning: planning_,
    getHppSettings: getHppSettings_,
    setHppSettings: setHppSettings_,
    getHppAccess: getHppAccess_,
    getFollowConfig: getFollowConfig_,
    setFollowConfig: setFollowConfig_,
    pushFollowUps: pushFollowUps_,
    listDocuments: listDocuments_,
    getThumbnails: getThumbnails_,
    getDocument: getDocument_,
    uploadDocument: uploadDocument_,
    deleteDocument: deleteDocument_,
    createList: createList_,
    renameList: renameList_,
    deleteList: deleteList_,
    moveList: moveList_,
  };
}

/** Qui suis-je ? E-mail, nom, photo, rôle global, heure du serveur. */
function whoami_(user) {
  upsertCompte_(user);
  return {
    email: user.email,
    name: user.name,
    picture: user.picture,
    role: globalRole_(user.email),
    serverTime: new Date().toISOString(),
    version: VERSION,
  };
}

/** Test dans l'éditeur (sans jeton) : whoami pour le compte propriétaire. */
function testWhoami() {
  const email = Session.getEffectiveUser().getEmail();
  Logger.log(JSON.stringify(whoami_({ email: email.toLowerCase(), name: '', picture: '' }), null, 2));
}
