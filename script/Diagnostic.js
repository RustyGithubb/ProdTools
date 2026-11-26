/**
 * Diagnostic (à lancer à la main dans l'éditeur) : HyperPlanning est-il joignable depuis Google ?
 * Aucun identifiant envoyé : une réponse 401 / 302 / 200 prouve que le serveur est joignable.
 */
function testHyperPlanning() {
  [
    'http://hyperplanning.artfx.fr:8086/hpsw/Admin', // service web SOAP (celui de WorkTable)
    'https://hpp.artfx.fr/enseignant', // espace web HyperPlanning.net
  ].forEach((url) => {
    try {
      const r = UrlFetchApp.fetch(url, { muteHttpExceptions: true, followRedirects: false });
      Logger.log('JOIGNABLE  ' + url + ' → HTTP ' + r.getResponseCode());
    } catch (err) {
      Logger.log('INJOIGNABLE ' + url + ' → ' + err.message);
    }
  });
}
