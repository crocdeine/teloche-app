<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/logo-sombre.svg">
    <img src="images/logo-clair.svg" alt="Téloche, lecteur TV" width="420">
  </picture>
</p>

<p align="center">
  Lecteur IPTV pour Mac et iPhone. Téloche réunit les flux de vos sources pour n'afficher chaque chaîne qu'une fois, mesure leur vraie qualité et passe à un autre flux quand l'image tombe en panne. Il n'y a pas de serveur Téloche : tout se passe sur votre appareil.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-0.1%20en%20d%C3%A9veloppement-FF9F0A" alt="Version 0.1, en développement">
  <img src="https://img.shields.io/badge/macOS-14%2B-0A84FF?logo=apple" alt="macOS 14 ou plus récent">
  <img src="https://img.shields.io/badge/iOS-17%2B-0A84FF?logo=apple" alt="iOS 17 ou plus récent">
  <img src="https://img.shields.io/badge/app-SwiftUI-F05138?logo=swift&amp;logoColor=white" alt="SwiftUI">
  <img src="https://img.shields.io/badge/c%C5%93ur-Rust-B7410E?logo=rust&amp;logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/licence-MPL--2.0-30D158" alt="Licence MPL-2.0">
</p>

<p align="center"><b>Français</b> · <a href="README.en.md">English</a></p>

<p align="center">
  <a href="#comment-ça-marche">Comment ça marche</a> •
  <a href="#fonctions">Fonctions</a> •
  <a href="#installation">Installation</a> •
  <a href="#premiers-réglages">Premiers réglages</a> •
  <a href="#questions-fréquentes">Questions fréquentes</a>
</p>

<p align="center">
  <img src="images/apercu.svg" alt="Aperçu de Téloche sur Mac et iPhone" width="100%">
  <br><sub>Illustration de l'écran d'accueil. Les chaînes et les programmes sont inventés.</sub>
</p>

> **Téloche ne fournit aucune chaîne, aucun film et aucune liste.** Vous ajoutez vos propres sources, que vous devez avoir le droit d'utiliser.

> **Version 0.1, en développement.** Certaines fonctions n'ont pas encore été essayées sur de vrais appareils, voir [État du projet](#état-du-projet). L'interface est en français uniquement.

## Comment ça marche

<p align="center"><img src="images/etapes-fr.svg" alt="Ajouter, reconnaître, mesurer, regarder" width="100%"></p>

1. **Ajouter** : vous entrez un compte Xtream ou une liste M3U (adresse ou fichier). Vous pouvez en ajouter plusieurs.
2. **Reconnaître** : Téloche nettoie les noms et les compare à ses dictionnaires, un par pays. « FR | Exemple 1 FHD » et « Exemple 1 HD » deviennent une seule chaîne, « Exemple 1 ». En cas de doute, il vous demande au lieu de deviner.
3. **Mesurer** : il ouvre les flux un par un, sans image ni son, pour relever leur vraie définition. Un flux nommé « 4K » mais mesuré en 1080 est affiché FHD.
4. **Regarder** : il lance le meilleur flux. Si l'image devient noire, se fige ou se coupe, il passe à un autre flux de la même chaîne.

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
- Favoris, chaînes récentes, chaînes à renommer, masquer ou réordonner
- Événements en direct regroupés par thème

</td>
<td valign="top" width="50%">

### 🎬 Films et séries (sources Xtream)

- Les versions d'un même titre réunies dans une seule fiche, avec choix de la langue et de la qualité
- Reprise de la lecture, titres vus, liste personnelle
- Épisode suivant automatique, « Où en étais-je ? », épisodes manquants signalés
- Avec vos propres clés gratuites : fiches et notes (TMDB), sous-titres (OpenSubtitles)

</td>
</tr>
<tr>
<td valign="top" colspan="2">

### 💻 Mac et iPhone

- **Mac** : petite fenêtre toujours visible, recherche rapide avec ⌘K, liste des chaînes avec ⌘L
- **iPhone** : télécommande du Mac sur le réseau local, radio écran verrouillé
- Chaînes favorites dans Spotlight, sauvegarde automatique de vos réglages et corrections

</td>
</tr>
</table>

## Installation

Il n'y a pas encore d'application prête à télécharger : il faut la compiler avec Xcode.

**Il vous faut :**

| | |
|---|---|
| Mac | Puce Apple (les Mac Intel ne sont pas pris en charge), macOS 14 ou plus récent |
| iPhone | iOS 17 ou plus récent |
| Outils | Xcode (développé avec la version 27.3) et [Rust](https://rustup.rs) stable (développé avec la version 1.99) |
| Compte Apple | Un compte gratuit suffit ; sur iPhone, l'app doit alors être réinstallée tous les 7 jours |

**1. Récupérer le code et le moteur vidéo** (environ 340 Mo à télécharger) :

```bash
git clone https://github.com/crocdeine/teloche-app.git
cd teloche-app
rustup target add aarch64-apple-darwin aarch64-apple-ios
bash outils/recuperer-vlckit.sh
open apple/Teloche.xcodeproj
```

**2. Dans Xcode** : cible **Teloche** → **Signing & Capabilities**, choisissez votre équipe et remplacez l'identifiant de l'app par le vôtre.

**3.** Choisissez votre Mac ou votre iPhone, puis lancez avec ⌘R. Le cœur en Rust se compile tout seul ; la première fois est plus longue.

## Premiers réglages

Au premier lancement, choisissez votre pays, puis ouvrez **Réglages → Sources → Ajouter une source…**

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
| Notes des films | Clé [TMDB](https://www.themoviedb.org/settings/api) : fiches, notes et plateformes |
| Sous-titres | Clé [OpenSubtitles](https://www.opensubtitles.com/consumers) et langue recherchée |
| Logos | Importer vos propres logos de chaînes ; aucun n'est fourni avec l'app |

## ⚠️ Sécurité et vie privée

**Vos identifiants.** Les noms d'utilisateur, mots de passe et clés sont rangés dans le Trousseau de l'appareil. Ils ne figurent ni dans la sauvegarde, ni dans le journal de l'app.

**Une limite du protocole Xtream.** Il place le nom d'utilisateur et le mot de passe dans l'adresse de chaque flux. Si votre source utilise `http://` et non `https://`, ils circulent en clair sur le réseau. Prenez un mot de passe qui ne sert nulle part ailleurs, et ne publiez jamais une adresse de flux, même pour signaler un problème.

**Ce que l'app contacte.** Téloche n'a ni compte ni serveur, mais il se connecte à :

| Service | Quand |
|---|---|
| Vos sources et vos guides | Listes, lecture, guide TV, images |
| TMDB | Si vous avez entré une clé : recherche des titres de vos films et séries, images |
| IMDb | Téléchargement du fichier public des notes, une fois par semaine au plus |
| TheIntroDB | Pendant un épisode reconnu, pour proposer de passer l'intro (se coupe dans les réglages) |
| OpenSubtitles | Quand vous cherchez des sous-titres, avec votre clé |

## Questions fréquentes

<details>
<summary><b>Pourquoi un message dit-il que la connexion est occupée ?</b></summary>

Beaucoup de sources n'autorisent qu'une connexion à la fois. Téloche respecte cette limite, qui se règle dans **Réglages → Sources**.

</details>

<details>
<summary><b>Pourquoi une chaîne est-elle rangée dans « Autre » ?</b></summary>

Son nom n'a pas été reconnu. Vous pouvez l'associer vous-même avec le bouton **Édition** de la source ; votre correction est gardée.

</details>

<details>
<summary><b>Et sur Android ou sur un téléviseur ?</b></summary>

Pas pour l'instant. Des versions TV sont envisagées, sans date.

</details>

## Architecture

```
coeur/      Cœur en Rust : sources, reconnaissance, mesures, guide, base SQLite
apple/      App SwiftUI pour Mac et iPhone, lecture avec VLCKit
donnees/    Dictionnaires de chaînes, un fichier par pays
outils/     Les deux scripts nécessaires à la compilation
images/     Logo et illustrations de cette page
```

Le cœur contient toute la logique ; l'app s'occupe de l'affichage et de la lecture. [UniFFI](https://github.com/mozilla/uniffi-rs) relie les deux.

Pour lancer les tests du cœur :

```bash
cd coeur && cargo test
```

## État du projet

Téloche est un projet personnel. La télévision est la partie la plus aboutie. Les films et les séries sont plus récents. Le passage d'une chaîne du Mac à l'iPhone (Handoff) et les sous-titres OpenSubtitles sont écrits, mais pas encore essayés en conditions réelles.

## Licence et crédits

Code sous licence [MPL-2.0](LICENSE). Composants utilisés et licences : [COMPOSANTS.md](COMPOSANTS.md).

- Lecture vidéo : [VLCKit](https://code.videolan.org/videolan/VLCKit), de VideoLAN (LGPL-2.1)
- Données de chaînes : [iptv-org](https://github.com/iptv-org/database)
- Ce produit utilise l'API TMDB mais n'est ni approuvé ni certifié par TMDB.
- Plateformes de diffusion : données JustWatch.
- Notes IMDb : fichiers publics d'[IMDb](https://developer.imdb.com/non-commercial-datasets/), réservés à un usage personnel et non commercial.

Les noms de chaînes et de services appartiennent à leurs propriétaires. Téloche n'est affilié à aucun d'eux.
