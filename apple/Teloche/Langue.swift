// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

// Les textes de l'app sont dans `Localizable.xcstrings`, avec le texte français pour clé. Ceux qui viennent
// du cœur ou des dictionnaires restent en français dans les données (filtres, base, comparaisons) et ne sont
// traduits qu'à l'affichage, avec `Coeur.xcstrings`.

/// Texte français du cœur, dans la langue de l'app ; tel quel s'il n'est pas au catalogue.
/// « échec : réseau : serveur injoignable » se traduit morceau par morceau.
nonisolated func traduit(_ texte: String) -> String {
    let absent = "\u{1}"
    let trouve = Bundle.main.localizedString(forKey: texte, value: absent, table: "Coeur")
    if trouve != absent { return trouve }
    guard let coupe = texte.range(of: " : ") else { return texte }
    return String(localized: "\(traduit(String(texte[..<coupe.lowerBound]))) : \(traduit(String(texte[coupe.upperBound...])))")
}

/// Catégorie de chaînes : « États-Unis › Sport », « Autre BE ».
nonisolated func traduitCategorie(_ categorie: String) -> String {
    guard Bundle.main.preferredLocalizations.first != "fr" else { return categorie }
    return categorie.components(separatedBy: " › ").map { partie in
        if let code = codesPays[partie], let nom = Locale.current.localizedString(forRegionCode: code) { return nom }
        if partie.hasPrefix("Autre ") { return String(localized: "Autre \(String(partie.dropFirst(6)))") }
        return traduit(partie)
    }.joined(separator: " › ")
}

/// Nom français d'un pays ou d'une région du monde → son code. En tête, ceux qu'Apple écrit autrement que les dictionnaires.
private nonisolated let codesPays: [String: String] = {
    var codes = ["Chine": "CN", "Émirats": "AE", "Kirghizistan": "KG", "Vietnam": "VN"]
    let francais = Locale(identifier: "fr")
    for region in Locale.Region.isoRegions {
        if let nom = francais.localizedString(forRegionCode: region.identifier) { codes[nom] = region.identifier }
    }
    return codes
}()

/// Réglages > Langue : celle de l'appareil, ou une autre pour Téloche seulement.
struct ReglagesLangue: View {
    /// Chaque langue porte son propre nom : on la retrouve même dans une app réglée par erreur en chinois.
    private static let langues = [("en", "English"), ("fr", "Français"), ("de", "Deutsch"), ("es", "Español"), ("zh-Hans", "简体中文")]
    /// Réglage du système pour une seule app, le même que Réglages de l'iPhone › Téloche › Langue.
    private static let cle = "AppleLanguages"

    @State private var langue = Self.choisie

    private static var choisie: String {
        let propre = Bundle.main.bundleIdentifier.flatMap { UserDefaults.standard.persistentDomain(forName: $0) }
        guard let preferee = (propre?[cle] as? [String])?.first else { return "" }
        return Bundle.preferredLocalizations(from: langues.map(\.0), forPreferences: [preferee]).first ?? ""
    }

    var body: some View {
        Form {
            Section {
                Picker("Langue de l’app", selection: $langue) {
                    Text("Celle de l’appareil").tag("")
                    ForEach(Self.langues, id: \.0) { Text(verbatim: $0.1).tag($0.0) }
                }
            } footer: {
                VStack(alignment: .leading, spacing: Jetons.Espace.s) {
                    if langue != Self.auLancement {
                        Text("Quittez puis rouvrez Téloche pour changer de langue.").foregroundStyle(Jetons.Couleur.alerte)
                    }
                    Text("Les noms des chaînes, les programmes et les résumés restent dans la langue de vos sources.")
                }
                .font(.footnote).foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .onChange(of: langue) { _, l in
            if l.isEmpty { UserDefaults.standard.removeObject(forKey: Self.cle) } else { UserDefaults.standard.set([l], forKey: Self.cle) }
        }
    }

    /// Choix en vigueur depuis l'ouverture de l'app.
    private static let auLancement = choisie
}
