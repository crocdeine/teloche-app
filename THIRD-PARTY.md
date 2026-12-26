# Third-party components, data and services

Téloche itself is released under the [Mozilla Public License 2.0](LICENSE). It relies on the work below.
The full license texts ship inside the app, in Settings › About and licenses.

## Libraries

| Component | Version | License | Used for |
|---|---|---|---|
| [VLCKit](https://code.videolan.org/videolan/VLCKit) (Mac) and MobileVLCKit (iPhone), © VideoLAN and the VLC authors | 3.7.3 | LGPL-2.1 | Video playback |
| [UniFFI](https://github.com/mozilla/uniffi-rs) | 0.33.0 | MPL-2.0 | Bridge between Rust and Swift |
| [rusqlite](https://github.com/rusqlite/rusqlite), with [SQLite](https://sqlite.org) built in | 0.43.0 | MIT (SQLite: public domain) | Local database |
| [reqwest](https://github.com/seanmonstar/reqwest), with rustls | 0.13.5 | MIT or Apache-2.0 | Network |
| [aws-lc-rs](https://github.com/aws/aws-lc-rs) | 1.19.0 | ISC and (Apache-2.0 or ISC) | Encryption |
| [tokio](https://github.com/tokio-rs/tokio) | 1.54.1 | MIT | Asynchronous tasks |
| [serde_json](https://github.com/serde-rs/json) | 1.0.157 | MIT or Apache-2.0 | JSON |
| [quick-xml](https://github.com/tafia/quick-xml) | 0.42.0 | MIT | TV guides (XMLTV) |
| [flate2](https://github.com/rust-lang/flate2-rs) | 1.1.11 | MIT or Apache-2.0 | Compressed TV guides |
| [base64](https://github.com/marshallpierce/rust-base64) | 0.23.1 | MIT or Apache-2.0 | Text encoding of encrypted fields |
| [unicode-normalization](https://github.com/unicode-rs/unicode-normalization) | 0.1.26 | (MIT or Apache-2.0) and Unicode-3.0 | Channel name cleaning |

`coeur/Cargo.lock` lists every indirect Rust dependency. None of them is under the GPL, the AGPL or a
non-commercial license.

### VLCKit and the LGPL

Téloche uses the official VideoLAN binaries, unmodified and dynamically linked. They are not stored in this
repository: `outils/recuperer-vlckit.sh` downloads a fixed version and checks its SHA-256 fingerprint.
You can replace the framework inside the app with your own build of the same version, then sign the app again.
The source code is available from [VideoLAN](https://code.videolan.org/videolan/VLCKit).

## Data

| Source | License | Used for |
|---|---|---|
| [iptv-org/database](https://github.com/iptv-org/database), December 2026 extract | Unlicense (public domain) | Channel identifiers, names, countries and genres in `donnees/dictionnaires/` |
| Arcom, French digital terrestrial TV numbering | Public information | Channel order in France |

Channel names and trademarks belong to their owners. This repository contains no channel logo, no stream address
and no playlist.

## Online services

The app contacts these services only for the features that need them. Téloche is not affiliated with any of them.

| Service | Used for | Terms |
|---|---|---|
| [TMDB](https://www.themoviedb.org) | Film and series details, with your own free key | This product uses the TMDB API but is not endorsed or certified by TMDB |
| [JustWatch](https://www.justwatch.com), through TMDB | Where a film or a series is available | JustWatch attribution, shown in the app |
| [IMDb](https://datasets.imdbws.com) | Ratings, from a public file downloaded by the app | Personal and non-commercial use only. Information courtesy of IMDb (https://www.imdb.com). Used with permission |
| [OpenSubtitles](https://www.opensubtitles.com) | Subtitles, with your own free key | OpenSubtitles terms of use |
| [TheIntroDB](https://theintrodb.org) | Intro, recap and credits markers | Free, rate-limited access |

## Thanks

The order used to recognise films (provider number first, then title and year) was inspired by
[tuliprox](https://github.com/euzu/tuliprox) (MIT). No code was copied.

SF Pro and SF Symbols are used only through Apple's system frameworks and are not redistributed.
