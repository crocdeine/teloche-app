// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

/// Mode debug (Réglages > Avancé) : journal des lectures, mesures, gênes,
/// bascules et erreurs. Une ligne JSON par événement, lisible par une personne comme par un outil
/// (futur serveur MCP). Jamais d'adresse ni d'identifiant : noms, numéros de variante et raisons
/// seulement, et chaque texte passe quand même par `masquer`.
nonisolated enum JournalDebug {
    static let cle = "modeDebug"
    /// Au-delà, le journal repart de zéro (on garde la seconde moitié).
    static let tailleMax = 2_000_000

    static var actif: Bool { UserDefaults.standard.bool(forKey: cle) }
    static var fichier: URL { URL.applicationSupportDirectory.appending(path: "Teloche/journal-debug.jsonl") }

    static func noter(_ evenement: String, _ details: [String: String] = [:], dans url: URL = fichier,
                      actif: Bool = JournalDebug.actif) {
        guard actif else { return }
        var champs = details.mapValues(masquer)
        champs["evenement"] = evenement
        champs["quand"] = Date.now.ISO8601Format() // heure UTC
        guard var ligne = try? JSONSerialization.data(withJSONObject: champs, options: [.sortedKeys, .withoutEscapingSlashes])
        else { return }
        ligne.append(0x0A)
        try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        guard let f = try? FileHandle(forWritingTo: url) else { try? ligne.write(to: url); return }
        defer { try? f.close() }
        if let taille = try? f.seekToEnd(), taille > tailleMax, let tout = try? Data(contentsOf: url) {
            // Limite : coupe au milieu d'une ligne possible ; la première ligne du reste est alors à ignorer.
            try? (tout.suffix(tailleMax / 2) + ligne).write(to: url)
            return
        }
        try? f.write(contentsOf: ligne)
    }

    static func vider(_ url: URL = fichier) { try? FileManager.default.removeItem(at: url) }
}
