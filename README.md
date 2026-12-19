# CyberCopy

[![Build](https://github.com/pickywawa/CyberCopy/actions/workflows/build.yml/badge.svg)](https://github.com/pickywawa/CyberCopy/actions/workflows/build.yml)

CyberCopy réunit un historique chiffré du presse-papiers, un éditeur de captures, un enregistreur GIF et MP4 et la reconnaissance de texte. Écrit en Rust pour macOS 13 et ultérieur, Windows 10 et 11, et Linux (X11, Wayland avec limites).

**[Télécharger CyberCopy](https://github.com/pickywawa/CyberCopy/releases/latest)** · DMG universel pour Mac, installeur `.exe` ou `.msi` pour Windows, `.deb` ou AppImage pour Linux

Sur Mac, ouvrir le DMG, glisser CyberCopy dans Applications puis lancer l’app : son icône apparaît dans la barre des menus. Sous Windows et Linux, l’icône s’installe dans la zone de notification. Un clic gauche ouvre l’historique, un clic droit le menu **Presse-papiers** avec les dix derniers textes, la capture d’écran et **Quitter**.

| Mac | Windows et Linux | Action |
| --- | --- | --- |
| Ctrl + Maj + Cmd + V | Ctrl + Alt + Maj + V | Ouvrir les copies récentes |
| Ctrl + Maj + Cmd + S | Ctrl + Alt + Maj + S | Cadrer une capture ou arrêter un enregistrement |
| Entrée | Entrée | Copier une entrée, valider une capture ou copier tout le texte reconnu |
| Cmd + F | Ctrl + F | Sélectionner la recherche dans l’historique |
| Cmd + C | Ctrl + C | Copier une sélection de texte OCR |
| Échap | Échap | Revenir ou annuler |

<p align="center">
  <img src="docs/historique.png" alt="Historique en mode nuit avec des données de démonstration" width="31%">
  <img src="docs/apercu.png" alt="Aperçu d’une image" width="31%">
  <img src="docs/reglages.png" alt="Réglages généraux avec le thème Clair" width="31%">
</p>

## Essayer sur Mac

En développement, ouvrir `dist/CyberCopy.app`. Les compilations locales et les artefacts de CI utilisent une signature ad hoc. Pour installer CyberCopy, privilégier les versions signées publiées dans Releases.

1. Au premier lancement, vérifier l’option **Lancer CyberCopy à l’ouverture de session**, puis choisir **Activer la capture**. L’enregistrement commence avec les nouvelles copies. Selon la configuration du Mac, macOS peut demander une autorisation.
2. Copier du texte ou une image, par exemple une capture directement envoyée au presse-papiers avec **Ctrl + Maj + Cmd + 4**. Un fichier copié dans le Finder n’est pas lu.
3. Placer le curseur dans le champ de destination. Cliquer sur les deux feuilles de la barre des menus ou presser **Ctrl + Maj + Cmd + V**. La fenêtre s’ouvre près de l’icône au clic et au centre de l’écran du pointeur au clavier.
4. Saisir une recherche, choisir un filtre ou utiliser les flèches. Cliquer sur une ligne ou appuyer sur **Entrée** pour coller le texte ou l’image dans l’application précédente. **Échap** ferme la fenêtre sans modifier la copie.
5. Pour regarder une image sans la coller, cliquer sur l’**œil** à droite de la ligne. Utiliser les loupes, la molette ou un double-clic pour zoomer, puis faire glisser l’image pour l’explorer. **Échap** ou la flèche de retour ramène aux résultats de recherche. Dans l’aperçu, **Entrée** ou **Copier** place le PNG original dans le presse-papiers sans le coller. Le bouton de téléchargement enregistre une copie non chiffrée dans **Téléchargements**. macOS peut demander l’accès à ce dossier.
6. Survoler une entrée pour l’épingler ou la supprimer. La pause suspend la surveillance. La roue dentée donne accès aux réglages et à **Quitter CyberCopy**.

Le collage direct est activé par défaut sur Mac. Tant que l’autorisation manque, un bandeau propose **Autoriser** : CyberCopy se masque et ouvre **Réglages Système → Confidentialité et sécurité → Accessibilité**. Une fois [l’autorisation accordée](https://support.apple.com/fr-fr/guide/mac-help/mh43185/mac), sélectionner de nouveau la copie. Si nécessaire, relancer CyberCopy.

CyberCopy ne transmet la commande **Cmd + V** qu’à l’application qui était active avant l’ouverture de la popup, une fois que celle-ci a repris le focus. Si l’autorisation manque, si la cible change ou si la destination ne prend pas en charge le contenu, le collage peut être effectué manuellement avec **Cmd + V** tant que la copie est toujours disponible. Pour conserver le fonctionnement manuel, décocher **Coller au clic ou avec Entrée** dans les réglages.

La fermeture de la popup laisse l’application active en arrière-plan. Si l’ouverture à la connexion reste désactivée, vérifier les éléments d’ouverture dans Réglages Système → Général. Le réglage utilise `SMAppService` et apparaît uniquement dans la version empaquetée.

## Capture d’écran sur Mac

**Ctrl + Maj + Cmd + S** ou l’icône appareil photo de l’historique lance la sélection. CyberCopy fige tous les écrans en même temps. Le cadre suit le pointeur d’un écran à l’autre, et les autres écrans restent assombris. Sans l’autorisation **Enregistrement de l’écran**, un bandeau s’affiche dans l’historique : **Autoriser** ouvre le bon panneau des Réglages Système, puis **Relancer** redémarre CyberCopy pour que macOS applique le changement. Après une capture, l’historique se rouvre à sa place précédente.

1. Glisser pour cadrer, ou cliquer sur une forme détectée : bouton, champ, carte, panneau ou fenêtre. La **molette** passe à la forme englobante, jusqu’à la fenêtre puis l’écran entier. La loupe agrandit chaque pixel dix fois et indique sa couleur. Les bords des fenêtres et des formes attirent la sélection à six points de distance. Maintenir **Option** pour ignorer cette aide. Utiliser la flèche de sélection pour déplacer le cadre ou tirer un coin pour le redimensionner. Le bouton de recadrage recommence la sélection et efface les annotations.
2. Choisir **Image**, **GIF**, **Vidéo** ou **Texte**. CyberCopy mémorise le dernier mode. Le stylo, les flèches, les traits, les ellipses, les rectangles, le flou et le texte proposent leurs réglages sous la barre. Maintenir **Maj** pour tracer un cercle ou un carré. Avec l’outil texte, cliquer à l’emplacement voulu puis écrire. Cliquer ailleurs pour ajouter un autre texte. **Cmd + Z** ou la flèche de retour annule le dernier tracé.
3. **Entrée** ou le bouton à droite valide. L’image PNG reprend la zone figée. Le GIF et la vidéo enregistrent les changements à l’écran à partir de la validation, avec le pointeur et les annotations. La région reste fixe même si la fenêtre se déplace. Utiliser **Stop** ou de nouveau **Ctrl + Maj + Cmd + S** pour terminer. **Annuler** abandonne l’enregistrement. Dans l’éditeur, **Échap** quitte la saisie de texte puis ferme la sélection.
4. Le résultat est copié et l’historique s’ouvre. L’œil ouvre la visionneuse d’images. Le bouton de lecture des GIF et MP4 passe par Coup d’œil de macOS. Les applications de destination doivent accepter le format ou les fichiers collés. Lors d’une pause, si la capture des images est désactivée ou si CyberCopy figure dans les exclusions, la copie manuelle fonctionne sans ajout à l’historique.

| Mode | Dimensions et durée |
| --- | --- |
| Image PNG | Résolution native de la sélection, 24 mégapixels et 32 Mio au maximum |
| GIF animé | Jusqu’à 960 pixels sur le grand côté, 10 images/s et 60 secondes |
| Vidéo MP4 H.264 | Jusqu’à 1 920 pixels sur le grand côté, 24 images/s et 5 minutes, sans audio |

### Extraire du texte

Choisir **Texte** pour lire la zone avec Apple Vision en français et anglais. Le traitement se fait sur le Mac. Dans le panneau de texte reconnu, sélectionner les caractères souhaités puis utiliser **Cmd + C** ou **Copier la sélection**. **Entrée** copie la totalité, même si une partie est sélectionnée. L’historique reçoit le texte extrait selon les réglages de capture de texte et de détection des secrets. Ce mode est distinct de l’outil T qui ajoute une annotation. Vérifier les résultats importants, notamment les chiffres.

Le flux [ScreenCaptureKit](https://developer.apple.com/documentation/screencapturekit/capturing-screen-content-in-macos) s’arrête après la prise de l’image initiale. Un second flux démarre uniquement pour un enregistrement confirmé. Deux images en attente au maximum, fusion des images GIF identiques et encodage vidéo par [AVFoundation](https://developer.apple.com/documentation/avfoundation/avassetwriter) limitent les ressources utilisées. Un enregistrement s’arrête également à l’approche du quota configuré ou de 96 Mio. Le traitement peut perdre des images si l’encodeur prend du retard. Le débit réel dépend de la zone sélectionnée, du flou et de l’activité à l’écran.

**Confidentialité des captures.** La sélection prend les pixels visibles, y compris les fenêtres superposées, les notifications, les applications exclues de la surveillance et les mots de passe affichés. L’analyse des secrets concerne les textes, notamment ceux extraits volontairement en mode Texte. Le flou est un effet visuel, sans garantie de rendre des données irrécupérables. Vérifier la zone avant de valider. Les GIF et vidéos sont conservés dans la même base que les images. Pour l’encodage vidéo, le collage de fichiers et Coup d’œil, CyberCopy utilise aussi des fichiers temporaires locaux en clair. Ils sont supprimés à la fin de l’encodage, à la fermeture du lecteur ou quand le changement de presse-papiers est constaté. Un arrêt brutal peut en laisser dans le répertoire temporaire.

## Autorisations et confidentialité sur Mac

- **[Presse-papiers](https://developer.apple.com/documentation/appkit/nspasteboard/)**. Après activation, la lecture des nouvelles copies alimente l’historique. macOS peut demander de l’autoriser. CyberCopy n’enregistre pas les frappes clavier.
- **[Enregistrement de l’écran](https://support.apple.com/fr-fr/guide/mac-help/mchld6aa7d23/mac)**. Cette autorisation concerne la capture d’écran déclenchée à la demande. Elle se gère dans Réglages Système → Confidentialité et sécurité → Enregistrement de l’écran et de l’audio du système. Relancer CyberCopy si macOS le demande. Le gestionnaire de presse-papiers fonctionne sans cette autorisation. Aucun accès au microphone n’est demandé.
- **[Trousseau](https://support.apple.com/fr-fr/guide/keychain-access/kyca1243/mac)**. L’application demande sa propre clé de base de données. Le refus empêche d’ouvrir l’historique chiffré. Le mode « Mémoire seule » garde les nouvelles copies uniquement jusqu’à la fermeture du processus.
- **Accessibilité**. Cette autorisation système est étendue. CyberCopy l’utilise pour simuler Cmd + V après sélection. La désactivation du collage direct dans l’application ne révoque pas l’autorisation déjà accordée dans macOS. La consultation, la recherche et la copie manuelle fonctionnent sans elle.
- **Ouverture à la connexion**. L’inscription est facultative et peut être modifiée dans les réglages de CyberCopy ou les éléments d’ouverture de macOS.
- **Aperçu**. Le bouton œil lit l’image enregistrée et la décode en mémoire, avec un maximum de 2 048 pixels sur le plus grand côté pour l’affichage. Il ne touche pas au presse-papiers, ne crée aucun fichier d’aperçu et n’exige aucune autorisation supplémentaire. La restauration continue d’utiliser l’image enregistrée dans sa résolution d’origine.

## Copies protégées sur Mac

Depuis la version 0.2.0, les secrets détectés figurent dans **Tout** et **Secrets** avec un cadenas, `***`, un type et la source disponible. La recherche porte sur le type et la source, sans indexer le contenu protégé.

- L’**œil** demande une authentification système pour afficher une seule entrée pendant 15 secondes. Échap, le bouton de masquage ou la fermeture de la fenêtre interrompent l’affichage. Cette consultation laisse le presse-papiers intact.
- Un **clic sur la ligne** ou **Entrée** demande une nouvelle authentification pour restaurer le texte et, si activé, le coller. Après restauration, le texte reste dans le presse-papiers système jusqu’à son remplacement. CyberCopy le marque confidentiel, mais d’autres logiciels peuvent le lire.
- CyberCopy demande le mot de passe de session via [LocalAuthentication](https://developer.apple.com/documentation/localauthentication/lacontext) avec une politique `DevicePasscode`. macOS gère la saisie. L’application reçoit le résultat de la vérification. Un refus, une annulation ou une indisponibilité laisse l’entrée verrouillée.
- Le Trousseau contient la clé de la base SQLCipher. Le contrôle par entrée est appliqué par CyberCopy. Une personne ou un processus ayant déjà accès à la base déchiffrée pourrait lire ces valeurs. Les autres copies restent consultables depuis la session ouverte.

**Réglages → Confidentialité** propose trois options indépendantes, activées par défaut.

| Option | Effet |
| --- | --- |
| Protéger les copies marquées confidentielles | Traite les textes marqués `org.nspasteboard.ConcealedType` ou `com.agilebits.onepassword` comme sensibles. |
| Reconnaître les secrets connus ou probables | Analyse localement les formats de clés privées, jetons JWT, clés API, codes numériques, affectations de mots de passe et combinaisons de caractères. Les indices comme `storePassword` ou `-storepass` suggèrent un mot de passe JKS. Une valeur isolée ne permet pas de confirmer son usage. |
| Afficher les secrets sous forme de *** | Conserve les secrets détectés sous forme protégée dans l’historique. Décocher ignore les prochains et cache ceux déjà enregistrés sans les supprimer. Les limites de conservation continuent de s’appliquer. |

Les deux détecteurs fonctionnent séparément. Les désactiver tous les deux peut laisser les nouvelles copies en clair dans la liste. Une entrée protégée le reste, même en cas de doublon. Au démarrage et à la réactivation de la reconnaissance locale, CyberCopy vérifie les anciens textes. Aucun dictionnaire distant, accès aux mots de passe du Trousseau ou traitement des images par OCR n’est utilisé. La détection peut manquer un secret ou masquer un texte banal. Suspendre la capture pour éviter tout enregistrement.

## Provenance et applications exclues

CyberCopy utilise l’application déclarée dans [les métadonnées du presse-papiers](https://github.com/NSPasteboard/NSPasteboard.org/blob/main/index.md) quand elle est disponible. **≈** indique une estimation selon la fenêtre active à la lecture. Un changement rapide de fenêtre peut fausser cette indication. La mention **Source inconnue** s’applique notamment aux anciennes copies. Une nouvelle copie identique actualise la provenance.

Pour un site web, CyberCopy extrait uniquement le nom d’hôte HTTP ou HTTPS fourni par [Chromium](https://chromium.googlesource.com/chromium/src/%2B/refs/heads/main/ui/base/clipboard/clipboard_constants_mac.mm) ou un en-tête HTML `SourceURL`. Il ne consulte pas l’historique de navigation. Un lien copié reste du texte et ne sert pas à déterminer sa propre provenance.

Dans **Réglages → Confidentialité → Applications exclues**, choisir **Ouvertes** ou ajouter le nom exact de l’application ou son identifiant, par exemple `com.apple.Safari`. La comparaison ignore la casse et les accents. Une correspondance sur la source déclarée ou sur l’application active exclut les prochaines copies, textes et images. Les anciennes restent dans la liste. L’exclusion dépend des informations disponibles et peut échouer si la source manque ou est erronée.

## Thèmes

Réglages › Général › Apparence propose « Système » (Nuit ou Clair selon macOS) et huit thèmes : Nuit, Graphite, Océan, Forêt, Braise, Clair, Papier et Contraste. « Nouveau thème… » ouvre un éditeur avec aperçu en direct. Un thème s’exporte et s’importe en `.json` :

```json
{
  "name": "Forêt",
  "dark": true,
  "background": "#121a16",
  "surface": "#22342a",
  "accent": "#15803d"
}
```

Les autres couleurs de l’interface sont dérivées de ces trois valeurs. Les thèmes personnels sont enregistrés dans `settings.json`.

## Données et limites

- Sur Mac, `~/Library/Application Support/CyberCopy/history.db` contient les copies et leurs miniatures dans une base SQLCipher. La clé aléatoire est stockée dans le Trousseau, service `app.cybercopy.history`, compte `local`. Une nouvelle compilation signée localement peut demander de nouveau l’accès. Si le coffre ou la base est indisponible, la session reste en mémoire et un avertissement apparaît.
- `settings.json` conserve les préférences, dont la liste des applications exclues, en clair. CyberCopy n’envoie pas l’historique à un serveur. Le presse-papiers universel de macOS conserve ses propres réglages.
- Par défaut, 7 jours, 500 éléments et 250 Mio de contenu. Les épingles sont protégées de l’expiration mais restent soumises aux quotas. Le fichier SQLite peut conserver de l’espace libre après une purge. **Vider l’historique** ne vide pas le presse-papiers système.
- Les copies temporaires, générées automatiquement ou signalées comme références de fichiers sont toujours ignorées. Les images marquées confidentielles sont ignorées également.
- Le compteur de changements macOS est vérifié toutes les 180 ms environ. Une copie remplacée rapidement ou pendant un traitement d’image peut être manquée. Coller sans changer le contenu ne crée aucune entrée.
- Texte brut jusqu’à 1 Mio, images PNG, JPEG ou TIFF jusqu’à 32 Mio et 24 mégapixels, enregistrées en PNG. Si une copie propose une image et du texte, l’image est prioritaire lorsque sa capture est activée. La recherche ignore la casse et les accents, sans reconnaissance du texte dans les images.
- Voir [Windows et Linux](#windows-et-linux) pour l’emplacement des données et les limites propres à ces systèmes.

## Windows et Linux

- **Historique chiffré** : la même base SQLCipher, dans `%LOCALAPPDATA%\CyberCopy` sous Windows et `~/.local/share/CyberCopy` sous Linux. La clé est rangée dans le Gestionnaire d’identifiants de Windows ou dans le Secret Service (GNOME Keyring, KWallet). Sans coffre disponible, l’historique reste en mémoire et un avertissement s’affiche.
- **Copies protégées** : Windows Hello (code PIN, visage ou empreinte) autorise l’affichage ou la copie d’un secret. Sous Linux, polkit demande le mot de passe de session ; la règle `app.cybercopy.reveal` est installée par le paquet `.deb`. Avec l’AppImage, les secrets restent verrouillés. Un secret replacé dans le presse-papiers est exclu de l’historique de Windows, de sa synchronisation et des gestionnaires de presse-papiers Linux qui respectent cette indication.
- **Capture d’écran** : Image, GIF et Vidéo sur les deux systèmes, Texte (OCR) sous Windows avec les langues installées. La barre d’enregistrement n’apparaît pas dans la vidéo sous Windows ; sous Linux, éviter de la placer dans le cadre. Le pointeur n’est pas enregistré hors Mac.
- **Lancement à l’ouverture de session** : clé `Run` de l’utilisateur sous Windows, fichier `~/.config/autostart/CyberCopy.desktop` sous Linux.
- **Wayland** : la surveillance du presse-papiers demande un compositeur qui expose `wlr-data-control` ou `ext-data-control` (KDE Plasma, Sway, Hyprland). GNOME n’en propose pas : utiliser une session X11. Le raccourci global n’est pas garanti ; associer `cybercopy --show` à un raccourci du bureau. La capture passe par le portail du bureau, qui peut demander une confirmation. Sous GNOME, l’icône demande l’extension AppIndicator ; sans elle, CyberCopy l’indique et reste accessible au clavier.
- **Non disponibles hors Mac** : le collage direct, la provenance des copies et les applications exclues.

## Construire et vérifier

Utiliser Rust stable récent et les outils de développement Xcode sur macOS. Sous Linux, installer d’abord `libxkbcommon-dev libdbus-1-dev libwayland-dev libxcb1-dev libpipewire-0.3-dev libgbm-dev libegl-dev libclang-dev`. Les paquets Windows et Linux se construisent avec [cargo-packager](https://github.com/crabnebula-dev/cargo-packager) : `cargo packager --release` produit dans `dist/packages/` un `.exe` et un `.msi`, ou un `.deb` et une AppImage. Quitter une instance ouverte avant de tester le raccourci ou de remplacer le paquet.

```sh
./scripts/package-macos.sh
open dist/CyberCopy.app
```

Le mode démo utilise un jeu de données synthétiques, un presse-papiers privé sur Mac et une base en mémoire. Il ne modifie ni les réglages de démarrage ni l’historique de l’utilisateur. Le mode de prévisualisation contrôle aussi la réouverture puis écrit les rendus de l’interface et de l’icône dans `target/previews/` et quitte.

```sh
cargo run --locked --release -- --demo
cargo run --locked --release -- --demo --previews
# Vérification facultative sur macOS 14.4+, limitée à la fenêtre de démonstration
cargo run --locked --release -- --demo --verify-stream
cargo test --locked --release
cargo clippy --locked --release --all-targets -- -D warnings
cargo fmt --check
```

## Publication

GitHub Actions compile et teste sur macOS, Windows et Linux, lance l’app Linux en mode démo sous X11, puis produit un DMG de développement, les installeurs Windows et les paquets Linux. Pousser une étiquette `v*` crée en plus un brouillon de release avec ces fichiers, `SHA256SUMS` et les notes de `.github/release-notes/<étiquette>.md`. Les paquets Windows ne sont pas signés : SmartScreen peut afficher un avertissement.

Sur Mac, le DMG produit par la CI n’a qu’une signature ad hoc. La signature de distribution reste locale. Le script de notarisation attend un répertoire privé `CERT_DIR` avec `developer-id.p12`, `p12.pass` et le certificat intermédiaire `g2.pem`, ainsi que les variables `SIGNING_IDENTITY`, `APPLE_API_KEY` (chemin du fichier AuthKey) et `APPLE_API_ISSUER`. Les clés ne sont pas incluses dans le dépôt. Le script signe l’app, la place dans un DMG avec un lien vers Applications, puis signe, notarise et agrafe le DMG publié dans Releases.

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
UNIVERSAL=1 OUTPUT_DIR=dist/release ./scripts/package-macos.sh
source ~/.config/cybercopy/env   # exporte CERT_DIR, SIGNING_IDENTITY, APPLE_API_KEY, APPLE_API_ISSUER
./scripts/notarize-macos.sh
```

## Organisation

| Fichier | Responsabilité |
| --- | --- |
| `src/main.rs` | Boucle d’événements, icône de statut, raccourcis et cycle de vie |
| `src/render.rs`, `src/ui.rs` | Fenêtre winit, rendu egui, accueil, recherche et réglages |
| `src/privacy.rs`, `src/ui_privacy.rs` | Détection locale, provenance, exclusions et affichage temporaire |
| `src/auth.rs` | Authentification système par entrée et par opération |
| `src/screen/mod.rs`, `src/screen/native.rs` | Sessions de capture, fenêtre et flux ScreenCaptureKit (Mac) |
| `src/screen/editor.rs`, `src/screen/ink.rs` | Sélection, loupe et rendu des annotations |
| `src/screen/record.rs`, `src/screen/video.rs` | Encodage GIF et MP4 |
| `src/preview.rs` | Aperçu des images, zoom et déplacement |
| `src/worker.rs` | Surveillance, traitement des copies et commandes hors du fil graphique |
| `src/history.rs` | Recherche normalisée, miniatures, SQLCipher, dédoublonnage et quotas |
| `src/platform/macos.rs` | AppKit, Trousseau, placement et ouverture à la connexion |
| `src/platform/paste.rs` | Collage ciblé sur macOS et contrôle de l’autorisation |
| `src/icon.rs` | Icône de la barre système |
| `src/platform/desktop.rs` | Windows et Linux : presse-papiers, coffre de clés, connexion et placement |
| `src/screen/native_desktop.rs`, `src/screen/video_desktop.rs` | Capture xcap et MP4 OpenH264 hors Mac |
| `src/menu.rs` | Menu du clic droit de l’icône |
| `packaging/`, `scripts/`, `examples/icon.rs` | Paquet macOS, icône et signature locale |

L’[étude de faisabilité](FAISABILITE.md) décrit également les fonctionnalités envisagées pour la suite.
