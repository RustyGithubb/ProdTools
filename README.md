# ProdTools

App de bureau (Rust, egui 0.37) pour suivre le côté **humain** de la production des projets de jeux étudiants : congés, absences, justificatifs, follow ups (HyperPlanning) et documents. Même direction artistique que WorkTable.

## Lancer

```
cargo run
```

- Le premier lancement compile les dépendances en mode optimisé. C'est plus long une fois, puis l'interface est fluide même en debug (voir « Profils de compilation »).
- **Pour compiler**, il faut l'identifiant OAuth Google (client « Application de bureau ») : soit dans `data/google_oauth.json` (JSON téléchargé de Google Cloud, jamais versionné), soit dans les variables d'environnement `PRODTOOLS_OAUTH_ID` et `PRODTOOLS_OAUTH_SECRET`. `build.rs` l'intègre à l'exécutable ; sans lui, la compilation s'arrête avec un message.

## Distribuer l'app

```
cargo build --profile dist
```

- Donne `target\dist\prodtools.exe`. La personne n'a besoin d'aucun fichier : elle lance l'app et se connecte avec son compte Google.
- Côté Google Cloud, l'écran de consentement OAuth doit être **« En production »** (Google Auth Platform › Audience). En mode « Test », seuls les comptes déclarés comme testeurs peuvent se connecter.
- Les autorisations demandées (`openid email profile`) ne nécessitent pas de vérification par Google.
- Un compte Google qui ne fait partie d'aucun projet peut se connecter, mais ne voit rien : l'accès aux données est contrôlé par le script.

## Profils de compilation

| Profil | Notre code | Dépendances | Usage |
|---|---|---|---|
| `dev` (`cargo run`) | `opt-level = 1` | `opt-level = 3` | développement : recompilation rapide, animations fluides |
| `release` | optimisé, symboles retirés | optimisées | tests de performance |
| `dist` | `release` + LTO « thin » | optimisées | version distribuée |

## Architecture

```
Forms (Congé / Absence) ─┐
HyperPlanning (SOAP) ────┼─► Apps Script (Web App) ─► Drive : Registre + 1 Sheet / projet + dossiers
App ProdTools (Rust) ────┘   jeton → e-mail → rôle → droits
```

- **L'app** (`src/`) ne demande que l'identité Google (`openid email profile`). Toutes les données passent par le script ; les membres n'ont aucun accès direct aux Sheets.
- **Le script** (`script/`) est déployé avec `clasp` (voir `CLAUDE.md` pour les commandes).
- La carte détaillée des fichiers est dans `CLAUDE.md` (« Carte du code »).

## Performances

- **Réseau** (`src/net.rs`) : 3 appels au script en parallèle, sur deux files.
  - Les actions de l'utilisateur passent avant les relectures automatiques.
  - Une relecture déjà en attente est remplacée, pas empilée.
  - Deux appels de même clé ne tournent jamais en même temps : une réponse ancienne n'écrase pas une récente.
- **Ouverture d'un projet** : un seul aller-retour (`ouvrirProjet`), qui renvoie le détail, mes demandes et le planning.
- **Script** : les lectures du Registre et l'ouverture du Sheet du projet sont gardées le temps d'une seule requête (`memo_get_`, `projectSs_`). La mémoire est vidée après chaque écriture (`oublier_`).
- **Panneaux** (`src/overlay.rs`) : le fond flouté est calculé dans un fil d'arrière-plan, puis apparaît en fondu.
- **Planning** : les séances et les événements sont indexés une fois, à la réception des données. L'affichage ne fait que lire cet index.
- **Interface** : le détail du projet et les demandes sont lus par référence, sans copie à chaque image.

## Documents et liseuse

- **Onglet Documents** : bandes « Commun » et listes communes (gérées par les Masters), « Projet en cours » et listes du projet (contenu : droit `gerer_documents` ; listes : droit `creer_listes`, Admin). Chaque liste est un dossier Drive.
- **Liseuse** : les PDF (et les documents Google, exportés en PDF) s'ouvrent en doubles pages façon magazine, avec une page qui tourne. Le rendu utilise le moteur PDF intégré à Windows (`Windows.Data.Pdf`) : rien à installer. Les images s'ouvrent en aperçu, les autres fichiers dans leur application Windows.
- Un document « Règlement… » déposé dans Commun est automatiquement lié dans la description des Forms de tous les projets.

## Sécurité

- Chaque appel au script porte le jeton d'identité Google. Le script le vérifie (`tokeninfo` : signature, expiration, application d'origine, e-mail vérifié), puis vérifie le rôle et les droits de l'appelant.
- Les droits sont recalculés à chaque requête. Aucune donnée n'est mise en cache d'un utilisateur à l'autre, ni d'une requête à l'autre.
- L'identifiant OAuth est intégré à l'exécutable. Pour une application de bureau, Google ne le considère pas comme confidentiel : la protection repose sur PKCE et sur la vérification du jeton par le script. Il n'est simplement pas publié dans le dépôt.
- Le jeton de rafraîchissement est rangé dans le Gestionnaire d'identification Windows. Le jeton d'identité reste en mémoire et n'est jamais écrit sur disque.
- Le compte HyperPlanning est géré par les Masters (Administration). Les apps le reçoivent en mémoire seulement, et le client SOAP refuse toute opération d'écriture.
- Documents : le script ne sert un fichier que s'il se trouve dans le dossier d'une liste à laquelle l'appelant a accès. Les suppressions passent par la corbeille Drive (récupérables 30 jours) et sont journalisées.
- Ne jamais versionner `data/` (identifiants, cache).

## Tests

```
cargo test                            # tests unitaires (dont le rendu réel d'un PDF par Windows)
cargo test live_m4_ga -- --ignored    # test réel HyperPlanning (réseau de l'école, data/hpp.json)
```
