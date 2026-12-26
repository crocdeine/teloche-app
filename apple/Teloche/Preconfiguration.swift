// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.


import SwiftUI
import UniformTypeIdentifiers

/// Fichier JSON écrit par « Exporter mes corrections ».
nonisolated struct FichierJSON: FileDocument {
    static let readableContentTypes: [UTType] = [.json]
    let texte: String

    init(texte: String) { self.texte = texte }
    init(configuration: ReadConfiguration) throws {
        texte = String(decoding: configuration.file.regularFileContents ?? Data(), as: UTF8.self)
    }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper { FileWrapper(regularFileWithContents: Data(texte.utf8)) }
}

extension Modele {
    /// Ajoute (ou remplace, au même nom) une préconfiguration, puis range de nouveau toutes les listes.
    func importerPreconfiguration(_ url: URL) async -> String {
        let coeur = coeur, nom = url.deletingPathExtension().lastPathComponent
        do {
            try await Task.detached {
                let acces = url.startAccessingSecurityScopedResource()
                defer { if acces { url.stopAccessingSecurityScopedResource() } }
                try coeur.importerPreconfiguration(nom: nom, json: String(contentsOf: url, encoding: .utf8))
            }.value
            recharger()
            return String(localized: "« \(nom) » importée : vos listes ont été rangées de nouveau.")
        } catch let e as Erreur {
            return String(localized: "Import refusé. \(Modele.texte(e))")
        } catch {
            return String(localized: "Ce fichier n’a pas pu être lu.")
        }
    }
}
