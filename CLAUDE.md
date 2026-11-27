# ProdTools (nom provisoire)

App desktop Rust (egui 0.37) de suivi **humain** de la production des projets de jeux étudiants : congés, absences, justificatifs, follow ups, documents. Même DA que WorkTable (thème repris de `WorkTable/src/theme.rs`).

## Règles
- Réponds en français, concis, sans récapitulatif.
- Fais UNIQUEMENT ce qui est demandé : aucune fonctionnalité, refacto ou amélioration non demandée.
- Fonctionnalité sur plus d'un fichier : plan court d'abord, j'attends ta validation. On avance étape par étape (voir « Plan »).
- Git : ne jamais commit/branch/tag/push. Donne-moi les commandes à lancer moi-même.
- Vérifie avec `cargo check`, jamais `cargo build --release`. Ne lis jamais `target/`.
- Profils : `cargo run` compile les dépendances optimisées (`[profile.dev.package."*"]`) ; version distribuée : `cargo build --profile dist`. Voir README.md.
- DA : reprendre les codes de WorkTable (panneaux superposés, pastille Compte…) ; contrôle avec l'agent `gardien-da`.

## Architecture
```
Forms (Congé / Absence) ─┐
HyperPlanning (SOAP) ────┼─► Apps Script (Web App, exécuté avec le compte propriétaire) ─► Drive : Registre + 1 Sheet / projet + dossiers
App ProdTools (Rust) ────┘        vérifie jeton → e-mail → rôle → droits
```
- Propriétaire (tests) : compte Google de Dorian. Passage éventuel sur un compte d'école plus tard.
- L'app ne demande que l'identité Google (`openid email profile`) ; toutes les données passent par le script. Les membres n'ont aucun accès direct au Sheet.
- Synchro : chaque client interroge le script toutes les 30 à 60 s, cache local.
- Script versionné dans `script/`, déployé avec `clasp` (PowerShell : `clasp.cmd`).
  - Mettre à jour : `clasp.cmd push --force` puis `clasp.cmd update-deployment AKfycbyMOJ6Yfa6vpzbRKUCry5AvJrzkXX3EGrI4lk-0L-6UrZuweppbxnQS4I8z32Bmg6mY` (garde la même URL).
  - URL : `https://script.google.com/macros/s/AKfycbyMOJ6Yfa6vpzbRKUCry5AvJrzkXX3EGrI4lk-0L-6UrZuweppbxnQS4I8z32Bmg6mY/exec`
  - Piège : la Web App répond 302 ; suivre la redirection en **GET** (refaire un POST → erreur 411).
  - `clasp create` écrase `appsscript.json` : toujours vérifier le manifeste après.

## Cahier des charges (décisions validées)
**Comptes et rôles**
- Connexion Google → choix d'un projet (« Mes projets », + « Tous les projets » pour un Master) → onglets. Avatar Google ou initiales en haut à gauche.
- **Master** (global) : fondateur = `MASTER_EMAIL` (propriétés du script), non révocable, badge ★. Partageable : tout Master peut donner le rôle ; seul le fondateur le retire et règle les paramètres sensibles (modèle d'e-mail, expéditeur). Un Master peut renoncer. Droits jamais réduits par une surcharge ; voit tous les projets ; panneau Administration (Masters, matrice par défaut, paramètres, journal).
- Rôles par projet (Admin, Lead/Prod, Membre… à préciser) : matrice de droits par défaut, surchargeable par projet par un Admin. L'admin attribue les rôles à la création du projet.
- Toute action d'un Master/Admin est inscrite au journal.

**Demandes**
- Congé : `Déposée` → `Acceptée` / `Refusée`.
- Absence : `Signalée` → `Connue` (≤ seuil, sans justificatif) / `À justifier` (> seuil) → `Justifiée` / `Refusée`. Un admin peut saisir une absence pour un étudiant (directement `Connue` ou `À justifier`).
- Seuil de justificatif : option du projet (nombre de jours sans justificatif exigé).
- Justificatifs : PDF, JPG, PNG, 20 Mo max (base64 via le script).
- Validation : commentaire + e-mail au demandeur + statut visible dans l'app.

**Compteur de congés (option du projet)**
- Désactivé → aucun compteur ni pastille nulle part.
- Quota de base identique pour tous. Jours en plus (groupe entier ou une personne, avec motif) affichés `+N` en couleur d'accent, détail au survol ; consommés en premier.

**Google Forms (2 par projet, créés par le script)**
- Congé : e-mail vérifié, début, fin, demi-journée, motif (optionnel), case obligatoire « Je prends bien en compte le règlement ».
- Absence : idem + motif + justificatif (fichier optionnel).
- Lien du document « Règlement » de Commun dans la description s'il existe. E-mail hors projet → ignoré + journal. Icône « Form » dans la validation.

**Tableau de bord**
- Bande horizontale « Absents aujourd'hui » (absences Connue / À justifier / Justifiée + congés acceptés).
- Planning des 2 prochaines semaines : follow ups (Prog / Art / Design, une couleur chacun), congés, absences.
- Boutons : déposer un congé, une absence, un justificatif. Compteur de congés si activé.

**Follow ups (HyperPlanning)**
- Récupérés par les apps (sur le réseau de l'école, où le serveur HPP est joignable), avec le compte ProdTools géré par les Masters (Administration › HyperPlanning), puis envoyés au script → onglet `FollowUps` (visible hors réseau).
- Matières choisies par Prod et plus, chacune rattachée à un corps de métier (Prog, Art, Design).
- Référence : `WorkTable/src/hyperplanning/sync.rs` (`DetailDesSeancesPlaceesTableauDeCours`).

**Documents**
- Bandes horizontales empilées, défilement horizontal : « Commun », listes communes, « Projet en cours », listes de projet.
- Commun et listes communes : Master uniquement. Listes de projet : créées par un Admin, contenu géré par Prod et plus.
- Chaque liste = sous-dossier Drive ; ordre et noms dans l'onglet `Listes`.
- PDF → liseuse magazine (double page, fond flou, animation de page tournée). Images → aperçu intégré. Autres → appli Windows par défaut.

## Plan
1. ✅ Socle : dépôt, fenêtre vide avec la DA, ce fichier.
2. ✅ Backend : Registre, `MASTER_EMAIL`, routeur `doPost`, vérification du jeton, journal, `whoami`.
3. ✅ Connexion : OAuth Google, avatar/initiales, badge Master.
4. ✅ Projets : sélecteur, création (Sheet, dossiers, 2 Forms, options, membres et rôles). Synchro + cache.
5. ✅ Droits : matrice, surcharges, partage Master, panneau Administration.
6. ✅ Dépôts : congé, absence, justificatif (app + Forms).
7. ✅ Validation : onglet admin, commentaire, e-mail.
8. ✅ Tableau de bord : absents du jour, planning 2 semaines, compteur.
9. (en test) Follow ups HPP : service web (compte ProdTools), classes + matières → Prog/Art/Design, récupéré par les apps sur le réseau de l'école.
10. (en test) Documents : bandes, listes, miniatures, cache.
11. (en test) Liseuse PDF magazine (moteur PDF de Windows, `Windows.Data.Pdf`), aperçu d'image.

## Carte du code (src/)
- ../build.rs : intègre l'identifiant OAuth à l'exécutable (variables `PRODTOOLS_OAUTH_ID` / `PRODTOOLS_OAUTH_SECRET`, sinon `data/google_oauth.json` ; compilation arrêtée s'il manque)
- main.rs : démarrage (fenêtre sans cadre Windows)
- app.rs : boucle principale structurée comme WorkTable : contenu (marge gauche `CONTENT_LEFT_INSET`), barre verticale, pilule du bas, pilule Compte, panneaux, barre de titre ; en-tête de projet (sur-titre = nom du projet, titre = onglet) ; `Tab` (Tableau de bord, Documents, Validation)
- sidebar.rs : barre verticale en pilule (logo « PT » tournant = choix du projet, onglets, pastille « à traiter » sur Validation), pilule du bas (⚙ Réglages pour tous, 🛡 Administration selon les droits), pilule Compte ; icônes vectorielles animées (repris de WorkTable)
- titlebar.rs : barre de titre intégrée (déplacement, réduire / agrandir / fermer, redimensionnement), reprise de WorkTable
- liquid.rs : surlignage « liquide » de la sélection (repris de WorkTable, réglages fixes)
- hyperplanning.rs : client SOAP HyperPlanning LECTURE SEULE (repris de WorkTable), fil d'arrière-plan `Hpp` (classes, matières, séances via `CoursPromotionEntre2Dates`), accès reçu du script (mémoire seulement), récupération au plus 1×/h par période, test réel `cargo test live_m4_ga -- --ignored`
- google_auth.rs : OAuth de bureau (loopback + PKCE, `openid email profile`), identifiant intégré à la compilation (`Config::embedded`, voir build.rs), jeton de rafraîchissement dans le Gestionnaire d'identification Windows (`ProdTools`)
- backend.rs : client de la Web App (`call`, `whoami`), redirection 302 suivie en GET
- session.rs : état de connexion (reconnexion silencieuse au lancement, connexion navigateur), en arrière-plan
- avatar.rs : pastille du compte (photo Google en cache `data/cache/` ou initiales) ; `Photos` (photos des autres comptes) ; `name_from_email`
- net.rs : appels au script en arrière-plan : 3 fils, file prioritaire (`request`, actions de l'utilisateur) et file de fond (`background`, relectures remplacées si déjà en attente), un seul appel à la fois par clé, jeton partagé sous verrou et renouvelé une seule fois ; résultats via `poll`
- projects.rs : liste et détail des projets, ouverture en un appel (`open` → `ouvrirProjet` → `handle_open`), interrogation toutes les 60 s (file de fond), cache `data/cache/projects_<compte>.json`
- screens/picker.rs : choix du projet (Mes projets, Tous les projets pour un Master, Nouveau projet)
- screens/new_project.rs : page de création (nom, quota, seuil, membres et rôles)
- overlay.rs : panneaux superposés (fond flouté `Backdrop` : flou calculé en arrière-plan puis fondu ; `overlay_frame`, `panel`, `rule`, `section`, `blur` en entiers), repris de WorkTable
- panels/project_settings.rs : bloc « Projet » de l'Administration (Membres, Options et jours en plus, Droits, Follow ups ; chaque section selon mes droits sur le projet ouvert)
- panels/settings.rs : panneau « Réglages » (pilule du bas ⚙, pour tous, dès la connexion) : Apparence (panels/appearance.rs : thème, polices, animations ; prefs.rs → data/prefs.json)
- panels/account.rs : panneau Compte (pilule Compte) : image, nom, e-mail, badge Master, Changer de projet, Se déconnecter
- panels/admin.rs : panneau « Administration » (pilule du bas 🛡, visible pour un Master ou avec un droit de gestion sur le projet ouvert) : bloc Projet, puis partie Masters seulement : Masters (donner, retirer = fondateur, renoncer), matrice par défaut, e-mails, HyperPlanning, journal filtrable
- panels/request_form.rs : dépôt congé / absence / absence pour un étudiant (calendrier intégré, demi-journée, règlement)
- panels/justificatif.rs : dépôt d'un justificatif (absence concernée, fichier PDF/JPG/PNG ≤ 20 Mo, base64)
- screens/dashboard.rs : tableau de bord (en haut : absents du jour + boutons de dépôt à gauche, carte du compteur « N +B » à droite ; en bas : grand planning d'une semaine qui remplit la hauteur visible, légende congés / absences / corps ; Mes demandes repliable)
- planning.rs : données du planning (10 jours ouvrés, décalage en semaines, relu toutes les 60 s ou après un changement ; index calculé à la réception : séances par corps et par jour, événements par jour ; `expect` à l'ouverture d'un projet)
- widgets/chrome.rs : composants DA de WorkTable (`page_header_with`, `header_badge`, `section_title`, `card`, `empty_state`, `segmented` avec pastille liquide)
- widgets/planning.rs : grille horaire d'une semaine façon HyperPlanning (08h–19h, une colonne par jour ; bande « Absents » avec pastilles congé / absence pleines ou hachurées ; séances en blocs à l'heure exacte, couleur du corps, chevauchements côte à côte ; fériés, colonne du jour, trait « maintenant »)
- documents.rs : données de l'onglet Documents (bandes, droits par bande, miniatures par paquets + cache `data/cache/thumbs/`, téléchargement + cache `data/cache/docs/`, ajout / suppression, listes) ; `Opened` (PDF / image) vers la liseuse, autres fichiers → appli Windows
- screens/documents.rs : onglet Documents (une carte par bande, vignettes qui défilent horizontalement, création / renommage / ordre / suppression de listes, confirmations)
- reader/mod.rs : liseuse plein écran sur fond flouté (PDF en doubles pages façon magazine, couverture seule, clavier / clic / ‹ ›, pages chargées autour de la double page affichée ; aperçu d'image)
- reader/pdf.rs : rendu des pages PDF dans un fil dédié (Windows.Data.Pdf → PNG temporaire → texture) ; test réel `windows_renders_a_page`
- reader/flip.rs : dessin des pages (page qui tourne en maillage texturé avec perspective et ombrage, ombres de reliure et portées)
- screens/validation.rs : onglet Validation (à traiter / toutes, décisions + commentaire, ouverture des justificatifs via `open`)
- calendar.rs : champ de date avec calendrier intégré (pas de popup)
- requests.rs : demandes (`Request`, `Mine`), libellés de statut, période, jours
- theme.rs : DA (couleurs, polices), reprise de WorkTable

## Carte du code (script/, Apps Script, `clasp push` depuis la racine)
- appsscript.json : manifeste (Web App : exécutée en tant que propriétaire, accès anonyme ; autorisations)
- Main.js : `doPost` (JSON `{action, idToken, data}` → `{ok, data}` / `{ok:false, error:{code, message}}`), `AppError_`
- Auth.js : vérification du jeton d'identité Google (`tokeninfo`, `aud` ∈ OAUTH_CLIENT_IDS), cache
- Registre.js : `setup()` (à lancer une fois), Sheet Registre (Masters, Projets, Journal), `globalRole_`, `journal_` ; mémoire d'une seule exécution (`memo_get_`, `projectSs_`, `oublier_` après toute écriture du Registre)
- Actions.js : table des actions `actions_()` (fonction, pas constante : fichiers évalués un par un), `whoami`, `testWhoami()` pour l'éditeur
- Projets.js : `ouvrirProjet` (détail + mes demandes + planning en un appel, mêmes contrôles d'accès), `listProjects`, `createProject` (dossier, Sheet + onglet Options, Forms Congé/Absence), `getProject` ; rôles `admin` / `lead` / `membre` dans Registre › Membres. Création : Masters + Admins d'au moins un projet
- Droits.js : catalogue `DROITS_` (verrouillés Admin : gerer_membres, gerer_droits, creer_listes), matrice par défaut (Registre › Droits), surcharges (Sheet projet › Droits), `effectiveRights_`, `requireRight_`, `setOverride`/`resetOverride`. Projets.js : `updateMembers` (garde au moins un Admin), `updateOptions`
- Admin.js : `adminOverview`, `grantMaster`, `revokeMaster` (fondateur), `renounceMaster`, `setDefaultRight`, `getJournal`
- Demandes.js : onglet Demandes du projet ; jours ouvrés hors fériés français (`countDays_`, `feries_`) ; `deposer` (quota vérifié), `saisirAbsence`, `deposerJustificatif`, `mesDemandes` ; Forms : déclencheur `onProdToolsForm`, `installerDeclencheurs()` (à lancer à la main)
- Validation.js : `listDemandes`, `traiter` (TRANSITIONS : `decisionsFor_`, refus = commentaire obligatoire, e-mail `MailApp`), `getJustificatif`, modèle d'e-mail `getMailSettings`/`setMailSettings` (fondateur)
- Planning.js : Registre › Comptes (nom, photo, via `whoami`), jours en plus (Sheet projet › Bonus, `addBonus`/`removeBonus`), `compteurs_` (bonus consommés en premier), `planning` (membres, événements sans motif, absents du jour, fériés)
- Documents.js : bandes (`commun` = dossier Commun, `c:<id>` = listes communes Registre › Listes, `projet` = dossier Documents du projet, `p:<id>` = listes du projet Sheet › Listes) ; `listDocuments`, `getThumbnails` (paquets de 12), `getDocument` (fichiers Google exportés en PDF), `uploadDocument` / `deleteDocument` (corbeille), `createList` / `renameList` / `deleteList` / `moveList` ; un fichier n'est servi que s'il est dans le dossier de la bande ; lien du « Règlement… » de Commun ajouté aux Forms (`majReglement_`)
- HyperPlanning.js : accès HPP (propriétés HPP_URL/LOGIN/PASSWORD, Masters ; `getHppAccess` pour les membres), config Follow ups (onglet FollowUps_config, droit `choisir_matieres`), `pushFollowUps` (onglet FollowUps, envoyé par les apps), `followUps_` pour `planning`
