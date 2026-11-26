# ProdTools

App de bureau (Rust, egui 0.37) pour suivre le côté **humain** de la production des projets de jeux étudiants : congés, absences, justificatifs, follow ups (HyperPlanning) et documents. Même direction artistique que WorkTable.

## Lancer

```
cargo run
```

- Le premier lancement compile les dépendances en mode optimisé. C'est plus long une fois, puis l'interface est fluide même en debug (voir « Profils de compilation »).
- Il faut un identifiant OAuth Google de bureau dans `data/google_oauth.json`. Ce fichier n'est pas versionné.

Version à distribuer :

```
cargo build --profile dist
```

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

## Sécurité

- Chaque appel au script porte le jeton d'identité Google. Le script le vérifie (`tokeninfo` : signature, expiration, application d'origine, e-mail vérifié), puis vérifie le rôle et les droits de l'appelant.
- Les droits sont recalculés à chaque requête. Aucune donnée n'est mise en cache d'un utilisateur à l'autre, ni d'une requête à l'autre.
- Le jeton de rafraîchissement est rangé dans le Gestionnaire d'identification Windows. Le jeton d'identité reste en mémoire et n'est jamais écrit sur disque.
- Le compte HyperPlanning est géré par les Masters (Administration). Les apps le reçoivent en mémoire seulement, et le client SOAP refuse toute opération d'écriture.
- Ne jamais versionner `data/` (identifiants, cache).

## Tests

```
cargo test                            # tests unitaires
cargo test live_m4_ga -- --ignored    # test réel HyperPlanning (réseau de l'école, data/hpp.json)
```
