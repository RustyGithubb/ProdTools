# ProdTools (nom provisoire)

App desktop Rust (egui 0.37) de suivi **humain** de la production des projets de jeux étudiants : congés, absences, justificatifs, follow ups, documents. Même DA que WorkTable (thème repris de `WorkTable/src/theme.rs`).

## Règles
- Réponds en français, concis, sans récapitulatif.
- Fais UNIQUEMENT ce qui est demandé : aucune fonctionnalité, refacto ou amélioration non demandée.
- Fonctionnalité sur plus d'un fichier : plan court d'abord, j'attends ta validation. On avance étape par étape (voir « Plan »).
- Git : ne jamais commit/branch/tag/push. Donne-moi les commandes à lancer moi-même.
- Vérifie avec `cargo check`, jamais `cargo build --release`. Ne lis jamais `target/`.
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
- Script versionné dans `script/`, déployé avec `clasp`.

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
- Récupérés par le script (service web SOAP, adresse + identifiant + mot de passe en propriétés du script), toutes les heures → onglet `FollowUps`.
- Matières choisies par Prod et plus, chacune rattachée à un corps de métier (Prog, Art, Design).
- Référence : `WorkTable/src/hyperplanning/sync.rs` (`DetailDesSeancesPlaceesTableauDeCours`).

**Documents**
- Bandes horizontales empilées, défilement horizontal : « Commun », listes communes, « Projet en cours », listes de projet.
- Commun et listes communes : Master uniquement. Listes de projet : créées par un Admin, contenu géré par Prod et plus.
- Chaque liste = sous-dossier Drive ; ordre et noms dans l'onglet `Listes`.
- PDF → liseuse magazine (double page, fond flou, animation de page tournée). Images → aperçu intégré. Autres → appli Windows par défaut.

## Plan
1. ✅ Socle : dépôt, fenêtre vide avec la DA, ce fichier.
2. Backend : Registre, `MASTER_EMAIL`, routeur `doPost`, vérification du jeton, journal, `whoami`.
3. Connexion : OAuth Google, avatar/initiales, badge Master.
4. Projets : sélecteur, création (Sheet, dossiers, 2 Forms, options, membres et rôles). Synchro + cache.
5. Droits : matrice, surcharges, partage Master, panneau Administration.
6. Dépôts : congé, absence, justificatif (app + Forms).
7. Validation : onglet admin, commentaire, e-mail.
8. Tableau de bord : absents du jour, planning 2 semaines, compteur.
9. Follow ups HPP.
10. Documents : bandes, listes, miniatures, cache.
11. Liseuse PDF magazine.

## Carte du code (src/)
- main.rs : démarrage (fenêtre)
- app.rs : boucle principale
- theme.rs : DA (couleurs, polices), reprise de WorkTable
