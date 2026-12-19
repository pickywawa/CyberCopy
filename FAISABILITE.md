# CyberCopy — Étude de faisabilité

18 décembre 2026 · Étude documentaire avant développement

**Décision proposée — Lancer un prototype Rust.** L’historique local de textes et d’images, la recherche et une fenêtre commune au clic et au raccourci sont réalisables. La question qui détermine le périmètre de la première version est la prise en charge de GNOME sous Wayland. La capture automatique n’y est pas garantie avec une application Rust autonome.

Le dossier de départ est vide. Rust et Cargo sont installés sur le Mac de développement (Apple Silicon). Les conclusions ci-dessous reposent sur les API documentées. Aucun test de capture ni essai sur les trois systèmes n’a encore eu lieu.

## 1. Expérience proposée

Le premier lancement explique ce qui sera conservé, où, pendant combien de temps et comment suspendre l’enregistrement. Une fois la capture activée, CyberCopy démarre à l’ouverture de la session de l’utilisateur, sans fenêtre principale visible. Une seule instance tourne par session. Relancer l’application affiche l’historique, ce qui donne aussi un accès de secours si l’icône est absente.

**Une seule petite fenêtre sans bordure** permet de saisir une recherche, d’afficher des miniatures et de naviguer au clavier. Un menu système classique se prête mal à ces trois usages simultanés.

- **Clic sur l’icône** — ouverture au bord de la barre système, près de l’icône si sa position est connue.
- **Raccourci global** — ouverture sur l’écran actif si le système le permet. Essayer Ctrl + Alt + Maj + V sur Windows/Linux et ⌃ + ⇧ + ⌘ + V sur Mac. Les combinaisons sont modifiables, avec détection des conflits à l’enregistrement lorsque le système le permet.
- **À l’ouverture** — champ de recherche actif, six à huit éléments récents, aperçus sur deux lignes pour le texte, miniature et dimensions pour les images. Les réglages, la pause et l’état de la capture restent visibles.
- **Flèches puis Entrée, ou clic** — replacer l’élément sélectionné dans le presse-papiers, fermer la fenêtre et rendre la main à l’application précédente. L’utilisateur colle avec Ctrl + V ou ⌘ + V. Si la restauration échoue, garder la fenêtre ouverte et expliquer pourquoi.
- **Échap ou clic extérieur** — fermer sans modifier le presse-papiers. L’action « Quitter » arrête réellement la capture.
- **Accès secondaire** — lorsque le bureau impose un menu, proposer « Ouvrir l’historique », « Suspendre », « Réglages » et « Quitter ».

### Que capture-t-on exactement ?

CyberCopy observe les nouvelles données du presse-papiers de la session. Une copie depuis un menu, une capture d’écran envoyée au presse-papiers ou un bouton « Copier » dans une application sont donc couverts, même sans frappe au clavier. Coller un texte déjà présent ne modifie généralement rien. Cet usage ne crée pas une nouvelle entrée. CyberCopy n’a pas à enregistrer les frappes ni à suivre les destinations de collage.

La première version conserve le **texte Unicode brut** et les **images dont les pixels sont disponibles**. Copier un fichier image dans le Finder ou l’Explorateur fournit souvent une référence au fichier. Ne pas ouvrir automatiquement ce fichier. Si plusieurs représentations sont proposées pour la même copie, conserver une entrée avec les variantes prises en charge et permettre de choisir la représentation à restaurer. Le texte enrichi, les listes de fichiers et la reconnaissance de texte dans les images (OCR) peuvent attendre.

## 2. Couverture par environnement

| Environnement | Capture automatique | Icône et fenêtre | Raccourci | Cible proposée |
|---|---|---|---|---|
| Windows 11 | Événements système | Zone de notification, fenêtre hors barre des tâches | Global | V1 |
| macOS 13 et ultérieur | Compteur de changements, selon autorisation | Barre des menus, sans Dock | Global | V1, versions à tester |
| Linux X11 | Événements XFixes | Selon le panneau du bureau | Global X11 | V1 |
| KDE Plasma sous Wayland | Oui si le protocole est exposé au client | Position et activation à tester | Portail si disponible | V1 sur versions validées |
| Sway, Hyprland | Protocole disponible sur certaines versions | Dépend du panneau installé | Portail ou raccourci du bureau | Selon essais |
| GNOME sous Wayland | Pas de garantie pour une application autonome | Extension souvent nécessaire pour l’icône | Selon le portail | Mode limité ou extension à étudier |

### Windows

Une fenêtre technique invisible reçoit [WM_CLIPBOARDUPDATE](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-addclipboardformatlistener). Prévoir quelques tentatives espacées si l’application source verrouille encore le presse-papiers. Utiliser une fenêtre utilitaire pour éviter un bouton dans la [barre des tâches](https://learn.microsoft.com/en-us/windows/desktop/shell/taskbar). Windows peut ranger l’icône dans le [volet des icônes masquées](https://learn.microsoft.com/en-us/windows/desktop/shell/notification-area). Pour une installation classique, le lancement à la connexion passe par la [clé Run de l’utilisateur](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys).

### macOS

Surveiller [NSPasteboard.changeCount](https://developer.apple.com/documentation/appkit/nspasteboard/changecount) à intervalle court, par exemple 200 ms pour le prototype. Lire les données uniquement si le compteur change. Des copies très rapprochées peuvent se remplacer avant lecture. Respecter les [réglages d’accès au presse-papiers](https://developer.apple.com/documentation/appkit/nspasteboard/) et afficher « Accès refusé » si nécessaire, sans répéter les demandes à chaque contrôle.

L’icône utilise [NSStatusItem](https://developer.apple.com/documentation/appkit/nsstatusitem), le mode agent [LSUIElement](https://developer.apple.com/library/archive/documentation/General/Reference/InfoPlistKeyReference/Articles/LaunchServicesKeys.html) retire l’application du Dock et [SMAppService](https://developer.apple.com/documentation/servicemanagement/smappservice) gère le démarrage à la connexion dès macOS 13. Tester la saisie dans la recherche et le retour à l’application précédente dans plusieurs bureaux et en plein écran.

### Linux

Sous X11, écouter les changements de la sélection CLIPBOARD via [XFixes](https://docs.rs/x11rb/latest/x11rb/protocol/xfixes/trait.ConnectionExt.html). Laisser PRIMARY, le texte simplement sélectionné à la souris, désactivé par défaut. Garder le fournisseur des données actif après restauration pour qu’un collage ultérieur fonctionne, comme le précise [arboard](https://docs.rs/arboard/latest/arboard/struct.Clipboard.html). Utiliser le [démarrage automatique XDG](https://specifications.freedesktop.org/autostart/latest/) sur les bureaux qui le prennent en charge.

Sous Wayland, détecter les interfaces réellement disponibles au lancement. Les matrices de compatibilité de [ext-data-control](https://wayland.app/protocols/ext-data-control-v1) et [wlr-data-control](https://wayland.app/protocols/wlr-data-control-unstable-v1) indiquent par exemple que KWin 6.7, Sway 1.11 et Hyprland 0.57.2 proposent au moins l’une des deux. Mutter 51, utilisé par GNOME, n’en propose aucune. Le [portail Clipboard](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Clipboard.html) dépend d’une autre session, comme le bureau à distance. Il ne garantit pas un accès autonome à l’historique.

Sur GNOME, proposer un mode manuel avec ajout explicite depuis la fenêtre active lorsque possible. Pour une capture automatique complète, il faudrait évaluer une [extension GNOME Shell en JavaScript](https://gjs.guide/extensions/overview/anatomy.html) reliée au cœur Rust. Cette option sort du périmètre strictement Rust et demande une maintenance par version de GNOME. L’[extension AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/) ne traite que l’affichage de l’icône.

Traiter séparément trois points qui varient selon le bureau.

1. Essayer [GlobalShortcuts](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html). À défaut, permettre d’associer la commande locale `cybercopy --show` à un raccourci du bureau.
2. Privilégier le moteur KSNI de [tray-icon](https://docs.rs/tray-icon/latest/tray_icon/enum.TrayIconEvent.html) pour recevoir le clic gauche. Il ne fournit pas le rectangle de l’icône. Avec AppIndicator, passer par le menu.
3. Accepter le placement décidé par le bureau. Le compositeur peut [refuser l’activation](https://wayland.app/protocols/xdg-activation-v1). Vérifier que la recherche reçoit le clavier, et si la fenêtre apparaît dans le sélecteur d’applications pendant son ouverture.

Aucun système ne permet de promettre une apparition au-dessus de tous les écrans sécurisés, d’une session verrouillée ou de certaines applications exclusives plein écran.

## 3. Architecture Rust proposée

| Composant | Choix à valider | Rôle |
|---|---|---|
| Interface | [egui et eframe](https://github.com/emilk/egui/blob/main/crates/eframe/README.md) | Fenêtre compacte et réglages en Rust, sans interface web |
| Intégration du bureau | [tray-icon](https://docs.rs/tray-icon/latest/tray_icon/), [global-hotkey](https://docs.rs/global-hotkey/latest/global_hotkey/) et portail Wayland | Icône, commandes, raccourci et activation |
| Presse-papiers | [arboard](https://docs.rs/crate/arboard/latest) et adaptateurs Win32, AppKit, X11, [Wayland](https://docs.rs/crate/wl-clipboard-rs/latest) | Lire, écrire, surveiller et reconnaître les formats réservés |
| Historique | [rusqlite](https://docs.rs/crate/rusqlite/latest) avec [SQLCipher](https://www.zetetic.net/sqlcipher/design/) | Conserver textes, images, miniatures et métadonnées dans la base chiffrée |
| Secrets | [keyring](https://docs.rs/keyring/latest/keyring/v1/index.html) | Protéger la clé via le coffre du système |

Le code applicatif et l’interface sont écrits en Rust. Les API natives et SQLCipher restent des dépendances systèmes ou compilées. La première validation doit porter sur l’intégration des boucles d’événements, la fermeture sans quitter le processus et la réactivation au clavier.

**Traitement d’une copie.** Vérifier l’état de pause et les marqueurs d’exclusion avant de charger le contenu. Lire rapidement les formats utiles, contrôler les tailles et vérifier que la copie n’a pas changé pendant la lecture. Utiliser une file bornée pour déporter l’encodage PNG, la création des miniatures et les écritures hors du fil de l’interface. Ignorer les écritures de CyberCopy lui-même. Pour une nouvelle copie identique, remonter la fiche existante en tête et actualiser sa date.

**Recherche.** Pour un historique court, commencer par une recherche de sous-chaîne insensible à la casse et aux accents sur les textes et libellés, avec filtres par type, date et favoris. Tester aussi les fragments de code et les URL. Les images sont accessibles par miniature, date et étiquette. Ne décoder les originaux que pour l’aperçu détaillé ou la restauration.

**Limites.** La source peut remplacer ou retirer une donnée avant sa lecture. Même avec des événements natifs, un historique exhaustif de toutes les écritures ne peut pas être garanti. Une image 4K décompressée en RGBA occupe environ 32 Mio. Limiter les dimensions avant décodage, la mémoire en attente et la place sur disque.

## 4. Confidentialité et réglages

Un historique peut conserver un mot de passe longtemps après qu’un gestionnaire de mots de passe l’a retiré du presse-papiers. **Aucun filtre ne détecte tous les secrets.** Proposer des protections dès la première version.

- Stockage local uniquement, sans synchronisation propre à CyberCopy. Ne jamais journaliser de texte, d’image ou de recherche. Les fonctions de synchronisation du système restent indépendantes.
- Ignorer les [formats d’exclusion Windows](https://learn.microsoft.com/en-us/windows/desktop/dataxchg/clipboard-formats) et les marqueurs macOS de contenu confidentiel ou temporaire, selon les [conventions utilisées par Maccy](https://github.com/p0deje/Maccy). Les applications sources ne les renseignent pas toujours.
- Chiffrer également les aperçus et éviter les fichiers temporaires en clair. Si aucun coffre n’est accessible, signaler un mode mémoire seule. Le chiffrement au repos ne protège pas contre un logiciel ayant déjà accès à la session déverrouillée.
- Prévoir une pause immédiate. À la reprise, ignorer le contenu déjà présent pour éviter d’enregistrer rétroactivement une copie privée. Distinguer « Effacer l’historique » et « Vider le presse-papiers système ».
- Exclure des applications seulement si la source peut être identifiée avec suffisamment de fiabilité. L’application au premier plan n’est pas toujours celle qui a écrit le contenu.

### Réglages proposés

Les valeurs ci-dessous sont des hypothèses de départ modifiables.

| Rubrique | Options |
|---|---|
| Général | Lancement à la connexion, langue, thème système ou clair/sombre, notifications d’erreur |
| Capture | Texte, images, taille maximale par élément, dédoublonnage, pause de 5, 15 ou 60 minutes ou jusqu’à réactivation |
| Conservation | 500 entrées, 7 jours, 250 Mio de contenu stocké, purge dès qu’une limite est atteinte, compteur d’espace utilisé |
| Favoris | Épinglage, ordre, conservation prolongée sur demande, avertissement si les favoris saturent le quota |
| Recherche | Filtres texte/images/favoris, sensibilité à la casse et aux accents, réinitialisation de la requête à la fermeture |
| Apparence | Densité, taille du texte et des miniatures, nombre de lignes, position selon les possibilités du bureau, masquage des aperçus |
| Clavier | Raccourcis d’ouverture et de pause, navigation, action d’Entrée, restauration d’un texte brut |
| Confidentialité | Mode mémoire seule, exclusions, suspension au verrouillage, effacement à la fermeture, suppression individuelle ou totale |
| Diagnostic | État du démarrage, accès au presse-papiers, raccourci actif, icône disponible, dernière erreur sans contenu copié |

**Collage direct facultatif.** Simuler un collage dans la fenêtre précédente ajoute un risque de coller dans le mauvais champ. Sur macOS, le contrôle d’autres applications peut nécessiter l’[autorisation Accessibilité](https://support.apple.com/fr-fr/guide/mac-help/mh43185/mac). Sous Windows, [SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput) est limité par les niveaux de privilèges. Sous Wayland, cette capacité dépend du bureau et des permissions. Garder la restauration simple comme comportement universel et évaluer le collage direct séparément.

## 5. Validation et effort

### Prototype décisif

Avant de développer tous les réglages, tester sur Windows 11, macOS Apple Silicon, Linux X11, Plasma Wayland et GNOME Wayland.

1. Démarrer sans fenêtre principale, ouvrir par l’icône et au clavier, saisir immédiatement une recherche, fermer sans quitter, recommencer après mise en veille. Tester deux écrans à échelles différentes.
2. Copier depuis un navigateur, un éditeur et un outil de capture. Vérifier les accents, emoji, retours à la ligne, transparence, images volumineuses et copies répétées ou très rapprochées. Mesurer les pertes éventuelles.
3. Restaurer un texte et une image dans une autre application, sans doublon ni boucle. Vérifier le retour du clavier et la disponibilité de l’image après fermeture de la fenêtre.
4. Essayer un contenu factice marqué confidentiel, une pause, une session verrouillée, un coffre indisponible et un refus d’autorisation. Contrôler base, miniatures, fichiers temporaires et journaux.
5. Vérifier les limites de rétention, la récupération après arrêt brutal, la persistance après redémarrage, la désactivation du démarrage automatique et l’absence de deuxième instance.
6. Mesurer le délai d’ouverture et la consommation au repos. Viser une ouverture à chaud en moins de 150 ms et une recherche en moins de 50 ms pour 500 éléments sur les machines de référence. Ce sont des objectifs à mesurer.

### Estimation indicative pour une personne expérimentée

| Étape | Charge additionnelle | Résultat |
|---|---:|---|
| Prototype sur les environnements cibles | 3 à 5 jours | Décision sur le périmètre Linux, le clic et le focus |
| Historique, stockage et interface | 6 à 10 jours | Textes, images, recherche, restauration, réglages essentiels et confidentialité |
| Intégrations et fiabilisation | 5 à 9 jours | Démarrage, raccourcis, prise en charge des bureaux retenus, cas limites |
| Distribution et recette | 4 à 7 jours | Installateurs, tests de régression et documentation |

**Total estimatif de 18 à 31 jours de développement**, avec accès aux machines de test, hors extension GNOME, OCR, collage simulé, synchronisation et délais administratifs de signature. Les lots sont additionnels. L’incertitude principale concerne la gestion des fenêtres et les différences entre bureaux Linux.

Pour la distribution, prévoir un installateur Windows signé, une application macOS signée et [notariée](https://developer.apple.com/macos/distribution) pour diffusion hors App Store et un premier paquet Linux testé sur les distributions retenues. Vérifier séparément les permissions avant d’annoncer un paquet en environnement isolé.

**Critère de décision.** Retenir une plateforme en prise en charge complète uniquement après avoir validé la capture en arrière-plan, les deux accès à l’historique, la saisie immédiate, la restauration et le lancement à la connexion. Afficher les capacités manquantes sur les autres bureaux. Si GNOME Wayland est indispensable avec toutes les fonctions et sans composant supplémentaire, résoudre ce point avant d’engager le reste du développement.
