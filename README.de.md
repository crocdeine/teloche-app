<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/logo-sombre.svg">
    <img src="images/logo-clair.svg" alt="Téloche" width="420">
  </picture>
</p>

<p align="center">
  Ein IPTV-Player für Mac und iPhone. Téloche fasst die Streams deiner Quellen zusammen, sodass jeder Sender nur einmal erscheint, misst ihre tatsächliche Qualität und wechselt zu einem anderen Stream, wenn das Bild ausfällt. Es gibt keinen Téloche-Server: Alles passiert auf deinem Gerät.
</p>

<p align="center">
  <a href="https://github.com/crocdeine/teloche-app/releases/latest"><img src="https://img.shields.io/badge/Version-0.3-FF9F0A" alt="Version 0.3"></a>
  <img src="https://img.shields.io/badge/macOS-14%2B-0A84FF?logo=apple" alt="macOS 14+">
  <img src="https://img.shields.io/badge/iOS-17%2B-0A84FF?logo=apple" alt="iOS 17+">
  <img src="https://img.shields.io/badge/SwiftUI-F05138?logo=swift&amp;logoColor=white" alt="SwiftUI">
  <img src="https://img.shields.io/badge/Rust-B7410E?logo=rust&amp;logoColor=white" alt="Rust">
  <a href="LICENSE"><img src="https://img.shields.io/badge/MPL--2.0-30D158" alt="MPL-2.0"></a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.fr.md">Français</a> · <b>Deutsch</b> · <a href="README.es.md">Español</a> · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center">
  <a href="#so-funktioniert-es">So funktioniert es</a> •
  <a href="#funktionen">Funktionen</a> •
  <a href="#installation">Installation</a> •
  <a href="#erste-einrichtung">Erste Einrichtung</a> •
  <a href="#häufige-fragen">Häufige Fragen</a>
</p>

<p align="center">
  <img src="images/apercu-de.svg" alt="Téloche auf Mac und iPhone" width="100%">
  <br><sub>Illustration des Startbildschirms. Sender und Sendungen sind erfunden.</sub>
</p>

> **Téloche stellt keine Sender, Filme oder Playlists bereit.** Du fügst deine eigenen Quellen hinzu, zu deren Nutzung du berechtigt sein musst.

> **Version 0.3.** Téloche ist noch jung: Einige Funktionen wurden bisher nur auf wenigen Geräten ausprobiert, siehe [Projektstand](#projektstand). Die App gibt es auf Deutsch, Englisch, Französisch, Spanisch und vereinfachtem Chinesisch.

## So funktioniert es

<p align="center"><img src="images/etapes-de.svg" alt="Hinzufügen, erkennen, messen, ansehen" width="100%"></p>

1. **Hinzufügen**: Du gibst ein Xtream-Konto oder eine M3U-Playlist (Adresse oder Datei) ein. Mehrere sind möglich.
2. **Erkennen**: Téloche bereinigt die Namen und vergleicht sie mit seinen Wörterbüchern, eines pro Land. „FR | Beispiel 1 FHD“ und „Beispiel 1 HD“ werden zu einem einzigen Sender, „Beispiel 1“. Im Zweifel fragt es dich, statt zu raten.
3. **Messen**: Es öffnet die Streams nacheinander, ohne Bild und Ton, um ihre tatsächliche Auflösung zu lesen. Ein Stream namens „4K“, der mit 1080 gemessen wird, erscheint als FHD.
4. **Ansehen**: Es spielt den besten Stream. Wird das Bild schwarz oder bricht es ab, wechselt es zu einem anderen Stream desselben Senders. Friert es ein, leuchtet die Taste „Anderer Stream“ auf und du entscheidest.

## Funktionen

<table>
<tr>
<td valign="top" width="50%">

### 📺 Fernsehen

- Auswahl von Qualität, Anbieter, Tonspur und Untertiteln
- Taste „Anderer Stream“ bei Ton- oder Ladeproblemen
- Programmführer (XMLTV): laufende Sendung, Programm pro Sender, „Heute Abend“, Erinnerungen
- Vergangene Sendungen nachholen, wenn deine Xtream-Quelle sie archiviert
- Aufnahme des laufenden Senders ohne Neukodierung
- Sender nach Kategorie oder nach Paket sortiert, als Karten oder als Liste
- Favoriten, zuletzt gesehene Sender; Sender lassen sich umbenennen, ausblenden und ordnen
- Live-Events nach Themen sortiert

</td>
<td valign="top" width="50%">

### 🎬 Filme und Serien (Xtream-Quellen)

- Alle Versionen eines Titels auf einer Seite, mit Auswahl von Sprache und Qualität
- Wiedergabe fortsetzen, gesehene Titel, eigene Liste
- Automatische nächste Folge, Rückblick „Wo war ich?“, Hinweis auf fehlende Folgen
- Mit deinen eigenen kostenlosen Schlüsseln: Details und Bewertungen (TMDB), Untertitel (OpenSubtitles)

</td>
</tr>
<tr>
<td valign="top" colspan="2">

### 💻 Mac und iPhone

- **Mac**: kleines, immer sichtbares Fenster, Schnellsuche mit ⌘K, Senderliste mit ⌘L
- **iPhone**: Fernbedienung für den Mac über das lokale Netzwerk, Radio bei gesperrtem Bildschirm
- Lieblingssender in Spotlight, automatische Sicherung deiner Einstellungen und Korrekturen

</td>
</tr>
</table>

## Installation

Lade die neueste Version von der [Release-Seite](https://github.com/crocdeine/teloche-app/releases/latest). Téloche ist nicht im App Store und nicht mit einem kostenpflichtigen Apple-Entwicklerkonto signiert. Mac und iPhone verlangen daher einen zusätzlichen Schritt.

### Mac (.dmg)

Voraussetzung: ein Mac mit Apple-Chip (Intel-Macs werden nicht unterstützt) und macOS 14 oder neuer.

1. Öffne die `.dmg`-Datei und ziehe **Téloche** in den Ordner **Programme**.
2. Öffne Téloche. macOS meldet, dass die App nicht überprüft werden konnte: Klicke auf **Fertig**.
3. Gehe zu **Systemeinstellungen → Datenschutz & Sicherheit**, scrolle nach unten und klicke neben Téloche auf **Dennoch öffnen**. Das ist nur einmal pro Version nötig.

Nach einem Update fragt macOS eventuell nach dem Passwort deines Macs, damit Téloche deine gespeicherten Konten lesen kann: Gib es ein und klicke auf **Immer erlauben**.

### iPhone (.ipa)

Voraussetzung: iOS 17 oder neuer. Ein iPhone startet nur signierte Apps. Die `.ipa`-Datei muss deshalb mit deinem eigenen Apple-Konto signiert werden, mit einem Werkzeug wie [AltStore](https://altstore.io), [SideStore](https://sidestore.io) oder [Sideloadly](https://sideloadly.io). Mit einem kostenlosen Apple-Konto muss die App alle 7 Tage erneuert werden; diese Werkzeuge können das übernehmen.

Du kannst die App auch selbst mit Xcode erstellen, wie unten beschrieben.

### Aus dem Quellcode erstellen

Du brauchst Xcode (entwickelt mit Version 27.3), stabiles [Rust](https://rustup.rs) (entwickelt mit Version 1.99) und ein Apple-Konto; ein kostenloses genügt.

```bash
git clone https://github.com/crocdeine/teloche-app.git
cd teloche-app
rustup target add aarch64-apple-darwin aarch64-apple-ios
bash outils/recuperer-vlckit.sh   # VLCKit, ~340 MB
open apple/Teloche.xcodeproj
```

Wähle in Xcode das Target **Teloche** → **Signing & Capabilities**, dann dein Team, und ersetze die Bundle-ID durch deine eigene. Wähle deinen Mac oder dein iPhone und starte mit ⌘R. Der Rust-Kern wird automatisch erstellt; beim ersten Mal dauert es länger.

## Erste Einrichtung

Wähle beim ersten Start dein Land und öffne dann **Einstellungen → Quellen → Quelle hinzufügen …** Sender aus Ländern, die du nicht ausgewählt hast, stehen ganz unten unter „Andere Länder“. Die App folgt der Sprache deines Geräts; ändern kannst du sie unter **Einstellungen → Sprache**.

| Typ | Was einzugeben ist |
|---|---|
| Xtream-Konto | Server, Benutzername, Passwort |
| Playlist (Adresse) | Adresse der M3U-Playlist |
| Playlist (Datei) | M3U-Datei auf dem Gerät |

Alles andere ist optional:

| Einstellung | Wozu sie dient |
|---|---|
| Programmführer | Externen XMLTV-Programmführer hinzufügen oder dessen Zeitversatz korrigieren |
| Wiedergabe | Qualität begrenzen, um Daten zu sparen |
| Filme und Serien (TMDB) | [TMDB](https://www.themoviedb.org/settings/api)-Schlüssel: Details, Bewertungen und Streaming-Dienste |
| Untertitel | [OpenSubtitles](https://www.opensubtitles.com/consumers)-Schlüssel und gesuchte Sprache |
| Logos | Eigene Senderlogos importieren; die App enthält keine |

## ⚠️ Sicherheit und Datenschutz

**Deine Zugangsdaten.** Benutzernamen, Passwörter und Schlüssel liegen im Schlüsselbund des Geräts. Sie sind weder in der Sicherung noch im Protokoll der App enthalten.

**Eine Schwäche des Xtream-Protokolls.** Es schreibt Benutzername und Passwort in die Adresse jedes Streams. Nutzt deine Quelle `http://` statt `https://`, werden sie unverschlüsselt übertragen. Verwende ein Passwort, das du sonst nirgends nutzt, und **veröffentliche nie eine Stream-Adresse**, auch nicht, um ein Problem zu melden.

**Womit sich die App verbindet.** Téloche hat keine Konten, keinen Server und kein Tracking, verbindet sich aber mit:

| Dienst | Wann |
|---|---|
| Deine Quellen und Programmführer | Playlists, Wiedergabe, Programm, Bilder |
| TMDB | Wenn du einen Schlüssel eingegeben hast: Suche nach den Titeln deiner Filme und Serien, Bilder |
| IMDb | Lädt die öffentliche Bewertungsdatei, höchstens einmal pro Woche |
| TheIntroDB | Während einer erkannten Folge, um das Überspringen des Intros anzubieten (in den Einstellungen abschaltbar) |
| OpenSubtitles | Wenn du Untertitel suchst, mit deinem Schlüssel |

## Häufige Fragen

<details>
<summary><b>Warum heißt es, die Verbindung sei belegt?</b></summary>

Viele Quellen erlauben nur eine Verbindung gleichzeitig. Téloche hält dieses Limit ein; du kannst es unter **Einstellungen → Quellen** anpassen.

</details>

<details>
<summary><b>Warum steht ein Sender unter „Andere“?</b></summary>

Sein Name wurde nicht erkannt. Mit der Taste **Zuordnung** der Quelle kannst du ihn selbst zuordnen; deine Korrektur bleibt erhalten.

</details>

<details>
<summary><b>Was ist mit Android, Windows oder Fernsehern?</b></summary>

Vorerst nicht. TV-Versionen sind angedacht, ohne Termin.

</details>

<details>
<summary><b>Wie melde ich ein Problem?</b></summary>

Eröffne ein [Issue](https://github.com/crocdeine/teloche-app/issues), auf Englisch oder Französisch, mit deiner macOS- oder iOS-Version und dem, was du getan hast. Füge nie eine Stream-Adresse, Zugangsdaten oder eine Playlist ein.

</details>

## Architektur

```
coeur/      Rust-Kern: Quellen, Erkennung, Messungen, Programm, SQLite-Datenbank
apple/      SwiftUI-App für Mac und iPhone, Wiedergabe mit VLCKit
donnees/    Sender-Wörterbücher, eine Datei pro Land
outils/     Die zwei Skripte, die zum Erstellen der App nötig sind
images/     Logo und Illustrationen dieser Seite
```

Der Kern enthält die gesamte Logik; die App kümmert sich um Anzeige und Wiedergabe. [UniFFI](https://github.com/mozilla/uniffi-rs) verbindet beide. Namen und Kommentare im Code sind auf Französisch. Tests des Kerns: `cd coeur && cargo test`.

## Projektstand

Téloche ist ein persönliches Projekt. Das Fernsehen ist der ausgereifteste Teil. Filme und Serien sind neuer. Die Übergabe eines Senders vom Mac an das iPhone (Handoff) und OpenSubtitles-Untertitel sind geschrieben, aber noch nicht unter realen Bedingungen ausprobiert. Die Übersetzungen wurden nicht von Muttersprachlern geprüft: Korrekturen sind willkommen.

## Lizenz und Danksagungen

Code unter [MPL-2.0](LICENSE). Verwendete Komponenten und ihre Lizenzen: [THIRD-PARTY.md](THIRD-PARTY.md) (auf Englisch).

- Videowiedergabe: [VLCKit](https://code.videolan.org/videolan/VLCKit) von VideoLAN (LGPL-2.1)
- Senderdaten: [iptv-org](https://github.com/iptv-org/database)
- This product uses the TMDB API but is not endorsed or certified by TMDB.
- Streaming-Verfügbarkeit: Daten von JustWatch.
- IMDb-Bewertungen: öffentliche Dateien von [IMDb](https://developer.imdb.com/non-commercial-datasets/), nur für den persönlichen, nicht kommerziellen Gebrauch.

Sender- und Dienstnamen gehören ihren Eigentümern. Téloche steht mit keinem von ihnen in Verbindung.
