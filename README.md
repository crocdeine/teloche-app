<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/logo-sombre.svg">
    <img src="images/logo-clair.svg" alt="Téloche" width="420">
  </picture>
</p>

<p align="center">
  An IPTV player for Mac and iPhone. Téloche merges the streams from your sources so each channel appears only once, measures their real quality, and switches to another stream when the picture fails. There is no Téloche server: everything happens on your device.
</p>

<p align="center">
  <a href="https://github.com/crocdeine/teloche-app/releases/latest"><img src="https://img.shields.io/badge/version-0.3-FF9F0A" alt="version 0.3"></a>
  <img src="https://img.shields.io/badge/macOS-14%2B-0A84FF?logo=apple" alt="macOS 14+">
  <img src="https://img.shields.io/badge/iOS-17%2B-0A84FF?logo=apple" alt="iOS 17+">
  <img src="https://img.shields.io/badge/SwiftUI-F05138?logo=swift&amp;logoColor=white" alt="SwiftUI">
  <img src="https://img.shields.io/badge/Rust-B7410E?logo=rust&amp;logoColor=white" alt="Rust">
  <a href="LICENSE"><img src="https://img.shields.io/badge/MPL--2.0-30D158" alt="MPL-2.0"></a>
</p>

<p align="center"><b>English</b> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center">
  <a href="#how-it-works">How it works</a> •
  <a href="#features">Features</a> •
  <a href="#installation">Installation</a> •
  <a href="#first-setup">First setup</a> •
  <a href="#faq">FAQ</a>
</p>

<p align="center">
  <img src="images/apercu-en.svg" alt="Téloche on Mac and iPhone" width="100%">
  <br><sub>Illustration of the home screen. Channels and programs are made up.</sub>
</p>

> **Téloche does not provide any channels, movies or playlists.** You add your own sources, which you must be entitled to use.

> **Version 0.3.** Téloche is still young: some features have been tried on few devices so far, see [Project status](#project-status). The app is available in English, French, German, Spanish and Simplified Chinese.

## How it works

<p align="center"><img src="images/etapes-en.svg" alt="Add, recognize, measure, watch" width="100%"></p>

1. **Add**: enter an Xtream account or an M3U playlist (address or file). You can add several.
2. **Recognize**: Téloche cleans up the names and compares them with its dictionaries, one per country. "FR | Example 1 FHD" and "Example 1 HD" become a single channel, "Example 1". When in doubt, it asks you instead of guessing.
3. **Measure**: it opens streams one at a time, without picture or sound, to read their real resolution. A stream named "4K" but measured at 1080 is shown as FHD.
4. **Watch**: it plays the best stream. If the picture goes black or cuts out, it switches to another stream of the same channel. If it freezes, the “Another stream” button lights up and you decide.

## Features

<table>
<tr>
<td valign="top" width="50%">

### 📺 Television

- Choice of quality, provider, audio track and subtitles
- "Another stream" button for sound or buffering problems
- TV guide (XMLTV): current program, per-channel schedule, tonight's programs, reminders
- Catch-up on past programs, if your Xtream source archives them
- Recording of the channel you are watching, without re-encoding
- Channels sorted by category or by package, as cards or as a list
- Favorites, recent channels, and channels you can rename, hide or reorder
- Live events grouped by theme

</td>
<td valign="top" width="50%">

### 🎬 Movies and series (Xtream sources)

- All versions of a title on a single page, with a choice of language and quality
- Resume playback, watched titles, personal list
- Automatic next episode, a "where was I?" reminder, missing episodes flagged
- With your own free keys: details and ratings (TMDB), subtitles (OpenSubtitles)

</td>
</tr>
<tr>
<td valign="top" colspan="2">

### 💻 Mac and iPhone

- **Mac**: small always-visible window, quick search with ⌘K, channel list with ⌘L
- **iPhone**: remote control for the Mac over the local network, radio with the screen locked
- Favorite channels in Spotlight, automatic backup of your settings and corrections

</td>
</tr>
</table>

## Installation

Download the latest version from the [Releases page](https://github.com/crocdeine/teloche-app/releases/latest). Téloche is not on the App Store and is not signed with a paid Apple developer account, so your Mac and iPhone ask for one extra step.

### Mac (.dmg)

Requires a Mac with Apple silicon (Intel Macs are not supported) and macOS 14 or later.

1. Open the `.dmg` and drag **Téloche** into **Applications**.
2. Open Téloche. macOS says that it could not verify the app: click **Done**.
3. Go to **System Settings → Privacy & Security**, scroll down, then click **Open Anyway** next to Téloche. You only do this once per version.

After an update, macOS may ask for your Mac password so that Téloche can read your saved accounts: type it and click **Always Allow**.

### iPhone (.ipa)

Requires iOS 17 or later. Apple only lets an iPhone run signed apps, so the `.ipa` has to be signed with your own Apple account by a sideloading tool such as [AltStore](https://altstore.io), [SideStore](https://sidestore.io) or [Sideloadly](https://sideloadly.io). With a free Apple account, the app must be renewed every 7 days; these tools can do it for you.

You can also build it yourself with Xcode, as described below.

### Build from source

You need Xcode (developed with version 27.3), stable [Rust](https://rustup.rs) (developed with version 1.99) and an Apple account; a free one is enough.

```bash
git clone https://github.com/crocdeine/teloche-app.git
cd teloche-app
rustup target add aarch64-apple-darwin aarch64-apple-ios
bash outils/recuperer-vlckit.sh   # VLCKit, ~340 MB
open apple/Teloche.xcodeproj
```

In Xcode, select the **Teloche** target → **Signing & Capabilities**, choose your team and replace the bundle identifier with your own. Select your Mac or iPhone, then run with ⌘R. The Rust core builds automatically; the first build takes longer.

## First setup

On first launch, choose your country, then open **Settings → Sources → Add a source…** Channels from the countries you did not choose are grouped at the bottom, under “Other countries”. The app follows the language of your device; you can change it in **Settings → Language**.

| Type | What to enter |
|---|---|
| Xtream account | Server, username, password |
| Playlist (address) | Address of the M3U playlist |
| Playlist (file) | M3U file on the device |

Everything else is optional:

| Setting | What it does |
|---|---|
| TV guides | Add an external XMLTV guide or correct its time offset |
| Playback | Cap the quality to save data |
| Movies and series (TMDB) | [TMDB](https://www.themoviedb.org/settings/api) key: details, ratings and streaming services |
| Subtitles | [OpenSubtitles](https://www.opensubtitles.com/consumers) key and search language |
| Logos | Import your own channel logos; none are included with the app |

## ⚠️ Security and privacy

**Your credentials.** Usernames, passwords and keys are stored in the device's Keychain. They are not included in the backup or in the app's log.

**A limitation of the Xtream protocol.** It puts the username and password in the address of every stream. If your source uses `http://` rather than `https://`, they travel unencrypted over the network. Use a password you use nowhere else, and **never post a stream address**, even to report a problem.

**What the app contacts.** Téloche has no accounts, no server and no tracking, but it connects to:

| Service | When |
|---|---|
| Your sources and guides | Playlists, playback, TV guide, images |
| TMDB | If you entered a key: looks up the titles of your movies and series, images |
| IMDb | Downloads the public ratings file, once a week at most |
| TheIntroDB | During a recognized episode, to offer to skip the intro (can be turned off in settings) |
| OpenSubtitles | When you search for subtitles, with your key |

## FAQ

<details>
<summary><b>Why does a message say the connection is busy?</b></summary>

Many sources allow only one connection at a time. Téloche respects that limit, which you can adjust in **Settings → Sources**.

</details>

<details>
<summary><b>Why is a channel listed under "Other"?</b></summary>

Its name was not recognized. You can match it yourself with the source's **Matching** button; your correction is kept.

</details>

<details>
<summary><b>What about Android, Windows or TVs?</b></summary>

Not for now. TV versions are being considered, with no date.

</details>

<details>
<summary><b>How do I report a problem?</b></summary>

Open an [issue](https://github.com/crocdeine/teloche-app/issues), in English or French, with your macOS or iOS version and what you did. Never include a stream address, a username or a playlist.

</details>

## Architecture

```
coeur/      Rust core: sources, recognition, measurements, guide, SQLite database
apple/      SwiftUI app for Mac and iPhone, playback with VLCKit
donnees/    Channel dictionaries, one file per country
outils/     The two scripts needed to build the app
images/     Logo and illustrations used on this page
```

The core holds all the logic; the app handles display and playback. [UniFFI](https://github.com/mozilla/uniffi-rs) connects the two. Names and comments in the code are in French. To run the core tests: `cd coeur && cargo test`.

## Project status

Téloche is a personal project. Television is the most mature part. Movies and series are newer. Moving a channel from Mac to iPhone (Handoff) and OpenSubtitles subtitles are written but have not been tried in real conditions yet. The translations have not been reviewed by native speakers: corrections are welcome.

## License and credits

Code licensed under [MPL-2.0](LICENSE). Components used and their licenses: [THIRD-PARTY.md](THIRD-PARTY.md).

- Video playback: [VLCKit](https://code.videolan.org/videolan/VLCKit), by VideoLAN (LGPL-2.1)
- Channel data: [iptv-org](https://github.com/iptv-org/database)
- This product uses the TMDB API but is not endorsed or certified by TMDB.
- Streaming availability: JustWatch data.
- IMDb ratings: public [IMDb](https://developer.imdb.com/non-commercial-datasets/) files, for personal and non-commercial use only.

Channel and service names belong to their owners. Téloche is not affiliated with any of them.
