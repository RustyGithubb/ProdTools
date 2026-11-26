/**
 * Point d'entrée de la Web App ProdTools.
 *
 * Requête  : POST, corps JSON {action, idToken, data}.
 * Réponse  : {ok: true, data} ou {ok: false, error: {code, message}}.
 * Ordre    : identité (jeton) → action. Une requête sans jeton valide n'atteint jamais une action.
 */

const VERSION = '0.1.0';

/** Erreur « attendue », renvoyée telle quelle à l'app (code stable + message lisible). */
class AppError_ extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}

function doPost(e) {
  try {
    let req;
    try {
      req = JSON.parse((e && e.postData && e.postData.contents) || '{}');
    } catch (_) {
      throw new AppError_('requete_invalide', 'Corps de requête illisible (JSON attendu).');
    }
    const user = verifyIdToken_(req.idToken);
    const action = actions_()[req.action];
    if (!action) throw new AppError_('action_inconnue', 'Action inconnue : ' + req.action);
    return json_({ ok: true, data: action(user, req.data || {}) });
  } catch (err) {
    if (err instanceof AppError_) return json_({ ok: false, error: { code: err.code, message: err.message } });
    console.error(err && err.stack ? err.stack : err);
    return json_({ ok: false, error: { code: 'erreur_interne', message: String(err && err.message ? err.message : err) } });
  }
}

function json_(obj) {
  return ContentService.createTextOutput(JSON.stringify(obj)).setMimeType(ContentService.MimeType.JSON);
}
