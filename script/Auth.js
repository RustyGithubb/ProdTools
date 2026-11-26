/**
 * Identité de l'appelant : jeton d'identité Google (ID token) vérifié auprès de Google.
 *
 * - `tokeninfo` contrôle la signature et l'expiration ; on vérifie en plus l'émetteur,
 *   l'application d'origine (`aud` ∈ propriété OAUTH_CLIENT_IDS) et l'e-mail vérifié.
 * - Résultat gardé en cache (clé = SHA-256 du jeton) jusqu'à l'expiration du jeton (6 h max).
 */

const ISSUERS_ = ['accounts.google.com', 'https://accounts.google.com'];

/** @return {{email: string, name: string, picture: string}} */
function verifyIdToken_(idToken) {
  if (!idToken) throw new AppError_('non_authentifie', 'Jeton d\'identité manquant.');

  const cache = CacheService.getScriptCache();
  const key = 'tok_' + Utilities.base64EncodeWebSafe(Utilities.computeDigest(Utilities.DigestAlgorithm.SHA_256, idToken));
  const hit = cache.get(key);
  if (hit) return JSON.parse(hit);

  const res = UrlFetchApp.fetch('https://oauth2.googleapis.com/tokeninfo?id_token=' + encodeURIComponent(idToken), { muteHttpExceptions: true });
  if (res.getResponseCode() !== 200) throw new AppError_('jeton_invalide', 'Jeton refusé par Google.');
  const info = JSON.parse(res.getContentText());

  const clientIds = (PropertiesService.getScriptProperties().getProperty('OAUTH_CLIENT_IDS') || '')
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean);
  if (clientIds.length === 0) throw new AppError_('non_configure', 'OAUTH_CLIENT_IDS absent des propriétés du script.');
  if (clientIds.indexOf(info.aud) < 0) throw new AppError_('jeton_invalide', 'Application d\'origine non reconnue.');
  if (ISSUERS_.indexOf(info.iss) < 0) throw new AppError_('jeton_invalide', 'Émetteur du jeton non reconnu.');
  if (String(info.email_verified) !== 'true') throw new AppError_('jeton_invalide', 'Adresse e-mail non vérifiée.');

  const remaining = Math.floor(Number(info.exp) - Date.now() / 1000);
  if (!(remaining > 0)) throw new AppError_('jeton_invalide', 'Jeton expiré.');

  const user = { email: String(info.email).toLowerCase(), name: info.name || '', picture: info.picture || '' };
  cache.put(key, JSON.stringify(user), Math.min(remaining, 21600));
  return user;
}
