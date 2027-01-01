<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/logo-sombre.svg">
    <img src="images/logo-clair.svg" alt="Téloche" width="420">
  </picture>
</p>

<p align="center">
  Lecteur IPTV pour Mac et iPhone. Téloche réunit les flux de vos sources pour n'afficher chaque chaîne qu'une fois, mesure leur vraie qualité et passe à un autre flux quand l'image tombe en panne. Il n'y a pas de serveur Téloche : tout se passe sur votre appareil.
</p>

<p align="center">
  <a href="https://github.com/crocdeine/teloche-app/releases/latest"><img src="https://img.shields.io/badge/version-0.3-FF9F0A" alt="version 0.3"></a>
  <img src="https://img.shields.io/badge/macOS-14%2B-0A84FF?logo=apple" alt="macOS 14+">
  <img src="https://img.shields.io/badge/iOS-17%2B-0A84FF?logo=apple" alt="iOS 17+">
  <img src="https://img.shields.io/badge/SwiftUI-F05138?logo=swift&amp;logoColor=white" alt="SwiftUI">
  <img src="https://img.shields.io/badge/Rust-B7410E?logo=rust&amp;logoColor=white" alt="Rust">
  <a href="LICENSE"><img src="https://img.shields.io/badge/MPL--2.0-30D158" alt="MPL-2.0"></a>
</p>

<p align="center"><a href="README.md">English</a> · <b>Français</b> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center">
  <a href="#comment-ça-marche">Comment ça marche</a> •
  <a href="#fonctions">Fonctions</a> •
  <a href="#installation">Installation</a> •
  <a href="#premiers-réglages">Premiers réglages</a> •
  <a href="#questions-fréquentes">Questions fréquentes</a>
</p>

<p align="center">
  <img src="images/apercu-fr.svg" alt="Aperçu de Téloche sur Mac et iPhone" width="100%">
  <br><sub>Illustration de l'écran d'accueil. Les chaînes et les programmes sont inventés.</sub>
</p>

> **Téloche ne fournit aucune chaîne, aucun film et aucune liste.** Vous ajoutez vos propres sources, que vous devez avoir le droit d'utiliser.

> **Version 0.3.** Téloche est encore jeune : certaines fonctions ont été essayées sur peu d'appareils, voir [État du projet](#état-du-projet). L'app existe en français, anglais, allemand, espagnol et chinois simplifié.

## Comment ça marche

<p align="center"><img src="images/etapes-fr.svg" alt="Ajouter, reconnaître, mesurer, regarder" width="100%"></p>

1. **Ajouter** : vous entrez un compte Xtream ou une liste M3U (adresse ou fichier). Vous pouvez en ajouter plusieurs.
2. **Reconnaître** : Téloche nettoie les noms et les compare à ses dictionnaires, un par pays. « FR | Exemple 1 FHD » et « Exemple 1 HD » deviennent une seule chaîne, « Exemple 1 ». En cas de doute, il vous demande au lieu de deviner.
3. **Mesurer** : il ouvre les flux un par un, sans image ni son, pour relever leur vraie définition. Un flux nommé « 4K » mais mesuré en 1080 est affiché FHD.
4. **Regarder** : il lance le meilleur flux. Si l'image devient noire ou se coupe, il passe à un autre flux de la même chaîne. Si elle se fige, le bouton « Autre flux » s'allume et vous décidez.

## Fonctions

<table>
<tr>
<td valign="top" width="50%">

### 📺 Télévision

- Choix de la qualité, du fournisseur, de la piste audio et des sous-titres
- Bouton « Autre flux » quand le son ou le chargement pose problème
- Guide TV (XMLTV) : programme en cours, grille par chaîne, « Ce soir », rappels
- « Revoir » un programme passé, si votre source Xtream l'archive
- Enregistrement de la chaîne regardée, sans réencodage
- Chaînes rangées par catégorie ou par bouquet, en cartes ou en lignes
- Favoris, chaînes récentes, chaînes à renommer, masquer ou réordonner
- Événements en direct regroupés par thème

</td>
<td valign="top" width="50%">

### 🎬 Films et séries (sources Xtream)

- Les versions d'un même titre réunies dans une seule fiche, avec choix de la langue et de la qualité
- Reprise de la lecture, titres vus, liste personnelle
- Épisode suivant automatique, rappel « Où en étais-je ? », épisodes manquants signalés
- Avec vos propres clés gratuites : fiches et notes (TMDB), sous-titres (OpenSubtitles)

</td>
</tr>
<tr>
<td valign="top" colspan="2">

### 💻 Mac et iPhone

- **Mac** : petite fenêtre toujours visible, recherche rapide avec ⌘K, liste des chaînes avec ⌘L
- **iPhone** : télécommande du Mac par le réseau local, radio écran verrouillé
- Chaînes favorites dans Spotlight, sauvegarde automatique de vos réglages et corrections

</td>
</tr>
</table>

## Installation

Téléchargez la dernière version depuis la [page des versions](https://github.com/crocdeine/teloche-app/releases/latest). Téloche n'est pas sur l'App Store et n'est pas signée avec un compte développeur Apple payant : votre Mac et votre iPhone demandent donc une étape de plus.

### Mac (.dmg)

Il faut un Mac à puce Apple (les Mac Intel ne sont pas pris en charge) et macOS 14 ou plus récent.

1. Ouvrez le fichier `.dmg` et glissez **Téloche** dans **Applications**.
2. Ouvrez Téloche. macOS indique qu'il n'a pas pu vérifier l'app : cliquez sur **Terminé**.
3. Allez dans **Réglages Système → Confidentialité et sécurité**, descendez, puis cliquez sur **Ouvrir quand même** à côté de Téloche. C'est à faire une seule fois par version.

Après une mise à jour, macOS peut demander le mot de passe de votre Mac pour que Téloche relise vos comptes enregistrés : tapez-le, puis cliquez sur **Toujours autoriser**.

### iPhone (.ipa)

Il faut iOS 17 ou plus récent. Un iPhone n'accepte que les apps signées : le fichier `.ipa` doit donc être signé avec votre propre compte Apple par un outil comme [AltStore](https://altstore.io), [SideStore](https://sidestore.io) ou [Sideloadly](https://sideloadly.io). Avec un compte Apple gratuit, l'app est à renouveler tous les 7 jours ; ces outils peuvent s'en charger.

Vous pouvez aussi la compiler vous-même avec Xcode, comme expliqué ci-dessous.

### Compiler depuis le code

Il faut Xcode (développé avec la version 27.3), [Rust](https://rustup.rs) stable (développé avec la version 1.99) et un compte Apple ; un compte gratuit suffit.

```bash
git clone https://github.com/crocdeine/teloche-app.git
cd teloche-app
rustup target add aarch64-apple-darwin aarch64-apple-ios
bash outils/recuperer-vlckit.sh   # VLCKit, ~340 MB
open apple/Teloche.xcodeproj
```

Dans Xcode, cible **Teloche** → **Signing & Capabilities**, choisissez votre équipe et remplacez l'identifiant de l'app par le vôtre. Choisissez votre Mac ou votre iPhone, puis lancez avec ⌘R. Le cœur en Rust se compile tout seul ; la première fois est plus longue.

## Premiers réglages

Au premier lancement, choisissez votre pays, puis ouvrez **Réglages → Sources → Ajouter une source…** Les chaînes des pays que vous n'avez pas choisis sont réunies tout en bas, dans « Autres pays ». L'app suit la langue de votre appareil ; vous pouvez la changer dans **Réglages → Langue**.

| Type | À renseigner |
|---|---|
| Compte Xtream | Serveur, utilisateur, mot de passe |
| Playlist (adresse) | Adresse de la liste M3U |
| Playlist (fichier) | Fichier M3U sur l'appareil |

Tout le reste est facultatif :

| Réglage | À quoi ça sert |
|---|---|
| Guides TV | Ajouter un guide XMLTV externe ou corriger son décalage horaire |
| Lecture | Limiter la qualité pour économiser des données |
| Films et séries (TMDB) | Clé [TMDB](https://www.themoviedb.org/settings/api) : fiches, notes et plateformes |
| Sous-titres | Clé [OpenSubtitles](https://www.opensubtitles.com/consumers) et langue recherchée |
| Logos | Importer vos propres logos de chaînes ; aucun n'est fourni avec l'app |

## ⚠️ Sécurité et vie privée

**Vos identifiants.** Noms d'utilisateur, mots de passe et clés sont rangés dans le Trousseau de l'appareil. Ils n'entrent ni dans la sauvegarde ni dans le journal de l'app.

**Une limite du protocole Xtream.** Il met le nom d'utilisateur et le mot de passe dans l'adresse de chaque flux. Si votre source utilise `http://` et non `https://`, ils circulent en clair sur le réseau. Prenez un mot de passe qui ne sert nulle part ailleurs et **ne publiez jamais une adresse de flux**, même pour signaler un problème.

**Ce que l'app contacte.** Téloche n'a ni compte, ni serveur, ni suivi, mais elle se connecte à :

| Service | Quand |
|---|---|
| Vos sources et vos guides | Listes, lecture, guide TV, images |
| TMDB | Si vous avez entré une clé : recherche des titres de vos films et séries, images |
| IMDb | Télécharge le fichier public des notes, une fois par semaine au plus |
| TheIntroDB | Pendant un épisode reconnu, pour proposer de passer l'intro (désactivable dans les réglages) |
| OpenSubtitles | Quand vous cherchez des sous-titres, avec votre clé |

## Questions fréquentes

<details>
<summary><b>Pourquoi un message dit-il que la connexion est occupée ?</b></summary>

Beaucoup de sources n'autorisent qu'une connexion à la fois. Téloche respecte cette limite, réglable dans **Réglages → Sources**.

</details>

<details>
<summary><b>Pourquoi une chaîne est-elle rangée dans « Autre » ?</b></summary>

Son nom n'a pas été reconnu. Vous pouvez la rattacher vous-même avec le bouton **Édition** de la source ; votre correction est gardée.

</details>

<details>
<summary><b>Et Android, Windows ou les téléviseurs ?</b></summary>

Pas pour le moment. Des versions pour téléviseur sont envisagées, sans date.

</details>

<details>
<summary><b>Comment signaler un problème ?</b></summary>

Ouvrez une [issue](https://github.com/crocdeine/teloche-app/issues), en français ou en anglais, avec votre version de macOS ou d'iOS et ce que vous avez fait. N'y mettez jamais d'adresse de flux, d'identifiant ni de liste.

</details>

## Architecture

```
coeur/      Cœur Rust : sources, reconnaissance, mesures, guide, base SQLite
apple/      App SwiftUI pour Mac et iPhone, lecture avec VLCKit
donnees/    Dictionnaires de chaînes, un fichier par pays
outils/     Les deux scripts nécessaires à la compilation
images/     Logo et illustrations de cette page
```

Le cœur contient toute la logique ; l'app s'occupe de l'affichage et de la lecture. [UniFFI](https://github.com/mozilla/uniffi-rs) relie les deux. Pour lancer les tests du cœur : `cd coeur && cargo test`.

## État du projet

Téloche est un projet personnel. La télévision est la partie la plus aboutie. Les films et les séries sont plus récents. Le passage d'une chaîne du Mac à l'iPhone (Handoff) et les sous-titres OpenSubtitles sont écrits mais n'ont pas encore été essayés en conditions réelles. Les traductions n'ont pas été relues par des personnes dont c'est la langue : les corrections sont bienvenues.

## Licence et crédits

Code sous licence [MPL-2.0](LICENSE). Composants utilisés et leurs licences : [THIRD-PARTY.md](THIRD-PARTY.md) (en anglais).

- Lecture vidéo : [VLCKit](https://code.videolan.org/videolan/VLCKit), par VideoLAN (LGPL-2.1)
- Données des chaînes : [iptv-org](https://github.com/iptv-org/database)
- Ce produit utilise l'API TMDB mais n'est ni approuvé ni certifié par TMDB.
- Plateformes de diffusion : données JustWatch.
- Notes IMDb : fichiers publics d'[IMDb](https://developer.imdb.com/non-commercial-datasets/), pour un usage personnel et non commercial uniquement.

Les noms des chaînes et des services appartiennent à leurs propriétaires. Téloche n'est affiliée à aucun d'eux.
