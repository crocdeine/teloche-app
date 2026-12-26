// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.


import SwiftUI

/// Réglages › À propos et licences : version, licence de Téloche et des composants livrés avec l'app.
/// Liste à tenir à jour avec `THIRD-PARTY.md`.
struct APropos: View {
    private static let composants: [(nom: String, licence: String, lien: String)] = [
        ("UniFFI", "MPL 2.0", "https://github.com/mozilla/uniffi-rs"),
        ("SQLite", String(localized: "domaine public"), "https://sqlite.org"),
        ("rusqlite", "MIT", "https://github.com/rusqlite/rusqlite"),
        ("reqwest", "MIT / Apache 2.0", "https://github.com/seanmonstar/reqwest"),
        ("aws-lc-rs", "ISC + Apache 2.0", "https://github.com/aws/aws-lc-rs"),
        ("tokio", "MIT", "https://github.com/tokio-rs/tokio"),
        ("serde_json", "MIT / Apache 2.0", "https://github.com/serde-rs/json"),
        ("quick-xml", "MIT", "https://github.com/tafia/quick-xml"),
        ("flate2", "MIT / Apache 2.0", "https://github.com/rust-lang/flate2-rs"),
        ("base64", "MIT / Apache 2.0", "https://github.com/marshallpierce/rust-base64"),
        ("unicode-normalization", "MIT / Apache 2.0, Unicode 3.0", "https://github.com/unicode-rs/unicode-normalization"),
        ("iptv-org/database", String(localized: "domaine public"), "https://github.com/iptv-org/database"),
    ]
    /// Texte à montrer, fourni dans l'app.
    @State private var licence: Licence?

    var body: some View {
        Form {
            Section("Téloche") {
                LabeledContent("Version", value: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "?")
                LabeledContent("Licence", value: "Mozilla Public License 2.0")
                Link("Texte de la licence", destination: URL(string: "https://mozilla.org/MPL/2.0/")!)
            }
            Section {
                Text("La vidéo est lue par VLCKit 3.7.3, la bibliothèque du lecteur VLC, © VideoLAN et les auteurs de VLC. Elle est utilisée sans modification, sous licence GNU LGPL version 2.1.")
                Button("Lire la licence LGPL 2.1") { licence = .lgpl }
                Link("Code source de VLCKit", destination: URL(string: "https://code.videolan.org/videolan/VLCKit")!)
            } header: {
                Text("Lecteur vidéo")
            }
            Section("Autres composants") {
                ForEach(Self.composants, id: \.nom) { c in
                    LabeledContent { Text(c.licence) } label: { Link(c.nom, destination: URL(string: c.lien)!) }
                }
                Button("Lire toutes les licences") { licence = .composants }
            }
            Section("Services consultés") {
                Text("Ce produit utilise l’API TMDB mais n’est ni approuvé ni certifié par TMDB.")
                Text("Information courtesy of IMDb (https://www.imdb.com). Used with permission.")
                Text("Plateformes de diffusion : données JustWatch. Sous-titres : OpenSubtitles. Passages d’épisodes : TheIntroDB.")
            }
            .font(.footnote).foregroundStyle(.secondary)
        }
        .formStyle(.grouped)
        .sheet(item: $licence) { TexteLicence(licence: $0) }
    }
}

private enum Licence: String, Identifiable {
    case lgpl = "LGPL-2.1", composants = "Licences-composants"
    var id: String { rawValue }
    var titre: LocalizedStringKey { self == .lgpl ? "Licence LGPL 2.1" : "Autres composants" }
    /// Paragraphes : des centaines de pages d'un seul tenant figeraient l'affichage.
    var paragraphes: [String] {
        Bundle.main.url(forResource: rawValue, withExtension: "txt")
            .flatMap { try? String(contentsOf: $0, encoding: .utf8) }?.components(separatedBy: "\n\n") ?? []
    }
}

private struct TexteLicence: View {
    @Environment(\.dismiss) private var fermer
    let licence: Licence
    @State private var paragraphes: [String] = []

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 10) {
                    ForEach(paragraphes.indices, id: \.self) { Text(verbatim: paragraphes[$0]) }
                }
                .font(.footnote).textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading).padding()
            }
            .navigationTitle(licence.titre)
            .onAppear { paragraphes = licence.paragraphes }
            .toolbar { Button("Fermer") { fermer() } }
        }
        #if os(macOS)
        .frame(minWidth: 620, minHeight: 480)
        #endif
    }
}
