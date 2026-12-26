// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

struct ApercuPack: Identifiable, Sendable {
    enum Etat: String, CaseIterable {
        case ajout = "Ajouts", remplacement = "Remplacements", identique = "Identiques"
        case conflit = "Conflits", inconnu = "Inconnus", invalide = "Illisibles"
    }
    struct Ligne: Identifiable {
        let id: String
        let etat: Etat
        let avant: URL?
        let apres: URL?
        var aCopier: Bool { etat == .ajout || etat == .remplacement }
    }

    let id: URL
    let bilan: BilanPack
    let lignes: [Ligne]

    init(dossier: URL, bilan: BilanPack, installes: [String: URL]) {
        self.id = dossier
        self.bilan = bilan
        let groupes = Dictionary(grouping: bilan.fichiers, by: \.chaine)
        var resultat: [Ligne] = []
        var empreintes: [String: String] = [:]
        for chaine in groupes.keys.sorted() {
            let avant = installes[chaine]
            var images: [String: URL] = [:]
            for entree in groupes[chaine] ?? [] {
                let url = dossier.appending(path: entree.fichier)
                if let cle = empreintes[entree.fichier] ?? ImageLogo.empreinte(fichier: url) {
                    empreintes[entree.fichier] = cle
                    images[cle] = url
                }
            }
            let etat: Etat
            if images.isEmpty { etat = .invalide }
            else if images.count > 1 { etat = .conflit }
            // Plateforme déjà en SVG (dossier importé sur Mac) : plus net que l'image d'un pack, on la garde.
            else if avant?.pathExtension == "svg" { etat = .identique }
            else if let avant { etat = ImageLogo.empreinte(fichier: avant) == images.keys.first ? .identique : .remplacement }
            else { etat = .ajout }
            resultat.append(Ligne(id: chaine, etat: etat, avant: avant, apres: images.count == 1 ? images.values.first : nil))
        }
        for chaine in Set(bilan.inconnus).sorted() {
            resultat.append(Ligne(id: chaine, etat: .inconnu, avant: nil, apres: nil))
        }
        lignes = resultat
    }

    func installer(dans destination: URL) throws -> Int {
        let fm = FileManager.default
        try fm.createDirectory(at: destination, withIntermediateDirectories: true)
        var nombre = 0
        for ligne in lignes where ligne.aCopier {
            guard let apres = ligne.apres else { continue }
            let cible = destination.appending(path: ligne.id + "." + apres.pathExtension)
            try Data(contentsOf: apres).write(to: cible, options: .atomic)
            if let avant = ligne.avant, avant != cible { try fm.removeItem(at: avant) }
            nombre += 1
        }
        return nombre
    }
}

extension Modele {
    func preparerPack(_ zip: URL) async throws -> ApercuPack {
        let acces = zip.startAccessingSecurityScopedResource()
        defer { if acces { zip.stopAccessingSecurityScopedResource() } }
        let temporaire = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        do {
            let bilan = try await coeur.preparerPackLogos(zip: zip.path, dossierLogos: temporaire.path,
                                                           plateformes: LogoPlateforme.connues.compactMap(LogoPlateforme.identifiant))
            let installes = logos.mapValues { dossierLogos.appending(path: $0) }
            return await Task.detached { ApercuPack(dossier: temporaire, bilan: bilan, installes: installes) }.value
        } catch {
            try? FileManager.default.removeItem(at: temporaire)
            throw error
        }
    }

    func installerPack(_ pack: ApercuPack) async -> String {
        let destination = dossierLogos
        defer { lireLogos() }
        do {
            let n = try await Task.detached { try pack.installer(dans: destination) }.value
            return String(localized: "\(n) logos installés.")
        } catch {
            return String(localized: "Import interrompu. Certains logos ont pu être copiés. Vérifiez la place libre sur l’appareil.")
        }
    }
}
