// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
import CryptoKit
import ImageIO

struct LogosDisponibles: Sendable {
    var images: [String: URL] = [:]
    var automatique: String?

    func resoudre(_ choix: String?, pack: URL?) -> URL? {
        choix.flatMap { images[$0] } ?? pack ?? automatique.flatMap { images[$0] }
    }

    static func elire(_ priorites: [String: Int64], precedent: String?) -> String? {
        if let precedent, priorites[precedent] != nil { return precedent }
        return priorites.min { ($0.value, $0.key) < ($1.value, $1.key) }?.key
    }
}

enum ImageLogo {
    static func cle(_ donnees: Data) -> String {
        let chiffres = Array("0123456789abcdef".utf8)
        var texte = [UInt8]()
        texte.reserveCapacity(64)
        for octet in SHA256.hash(data: donnees) {
            texte.append(chiffres[Int(octet >> 4)])
            texte.append(chiffres[Int(octet & 15)])
        }
        return String(decoding: texte, as: UTF8.self)
    }

    // Décoder avant installation. Deux fichiers aux mêmes pixels partagent une vignette.
    static func empreinte(_ donnees: Data) -> String? {
        guard donnees.count <= 4 * 1024 * 1024,
              let source = CGImageSourceCreateWithData(donnees as CFData, nil),
              let type = CGImageSourceGetType(source) as String?,
              ["public.png", "public.jpeg", "org.webmproject.webp"].contains(type),
              let proprietes = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let w = proprietes[kCGImagePropertyPixelWidth] as? Int,
              let h = proprietes[kCGImagePropertyPixelHeight] as? Int,
              (1...4096).contains(w), (1...4096).contains(h), w * h <= 8_388_608,
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil),
              let contexte = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8,
                                       bytesPerRow: w * 4, space: CGColorSpaceCreateDeviceRGB(),
                                       bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue),
              let pixels = contexte.data else { return nil }
        contexte.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
        guard CGImageSourceGetStatusAtIndex(source, 0) == .statusComplete else { return nil }
        var hash = SHA256()
        hash.update(data: Data("\(w)x\(h):".utf8))
        hash.update(data: UnsafeRawBufferPointer(start: pixels, count: w * h * 4))
        return hash.finalize().map { String(format: "%02x", $0) }.joined()
    }

    static func empreinte(fichier: URL) -> String? {
        // Image rendue aussitôt : un pack en contient des milliers, la mémoire de l'iPhone n'y suffirait pas.
        autoreleasepool {
            guard let data = try? Data(contentsOf: fichier, options: .mappedIfSafe) else { return nil }
            return empreinte(data)
        }
    }
}

/// Cache privé. Les adresses des images ne servent qu'à calculer les clés du cache.
actor CacheLogos {
    private struct Entree: Codable {
        let image: String
        var etiquette: String?
        var modification: String?
        var controle: Date?
    }
    private let dossier: URL
    private var occupe = false
    private var visibles: [CheckedContinuation<Void, Never>] = []
    private var enAvance: [CheckedContinuation<Void, Never>] = []
    private var echecs: [URL: Date] = [:]

    init(dossier: URL) {
        self.dossier = dossier.appending(path: "cache-logos")
        try? FileManager.default.createDirectory(at: self.dossier, withIntermediateDirectories: true)
    }

    func charger(_ chaine: String, coeur: Coeur, anticiper: Bool, automatiqueSeul: Bool) async throws -> LogosDisponibles {
        try await charger(chaine, pistes: coeur.pistesLogo(chaine: chaine), anticiper: anticiper, automatiqueSeul: automatiqueSeul) { adresse in
            await coeur.imageLogo(adresse: adresse, etiquette: nil, modification: nil)
        }
    }

    func charger(_ chaine: String, pistes: [PisteLogo], anticiper: Bool = false, automatiqueSeul: Bool = false,
                 maintenant: Date = .now, lire: @Sendable (String) async -> ReponseLogo?) async throws -> LogosDisponibles {
        let choix = dossier.appending(path: "choix-" + ImageLogo.cle(Data(chaine.utf8)))
        let precedent = try? String(contentsOf: choix, encoding: .utf8)
        var images: [String: URL] = [:], priorites: [String: Int64] = [:]
        let references = pistes.map { ($0, dossier.appending(path: "url-" + ImageLogo.cle(Data($0.adresse.utf8)))) }
        // Un logo déjà élu suffit à l’affichage. La fiche demande, elle, toutes les variantes.
        if automatiqueSeul, let precedent, references.contains(where: { enCache($0.1) == precedent }) {
            return LogosDisponibles(images: [precedent: dossier.appending(path: precedent)], automatique: precedent)
        }
        for (piste, index) in references {
            try Task.checkCancellation()
            if automatiqueSeul, let meilleure = priorites.values.min(), piste.priorite > meilleure { break }
            if let id = try await image(piste, index: index, anticiper: anticiper, maintenant: maintenant, lire: lire) {
                images[id] = dossier.appending(path: id)
                priorites[id] = min(priorites[id] ?? .max, piste.priorite)
            }
        }
        try Task.checkCancellation()
        let elu = LogosDisponibles.elire(priorites, precedent: precedent)
        if let elu, elu != precedent { try? elu.write(to: choix, atomically: true, encoding: .utf8) }
        return LogosDisponibles(images: images, automatique: elu)
    }

    private func entree(_ index: URL) -> Entree? {
        guard let data = try? Data(contentsOf: index),
              let entree = try? JSONDecoder().decode(Entree.self, from: data),
              FileManager.default.fileExists(atPath: dossier.appending(path: entree.image).path) else { return nil }
        return entree
    }

    private func enCache(_ index: URL) -> String? { entree(index)?.image }

    private func prendre(anticiper: Bool) async {
        if occupe {
            await withCheckedContinuation { suite in
                if anticiper { enAvance.append(suite) } else { visibles.append(suite) }
            }
        } else {
            occupe = true
        }
    }

    private func rendre() {
        if !visibles.isEmpty { visibles.removeFirst().resume() }
        else if !enAvance.isEmpty { enAvance.removeFirst().resume() }
        else { occupe = false }
    }

    private func enregistrer(_ reponse: ReponseLogo, index: URL, maintenant: Date) throws -> String? {
        guard let data = reponse.image, let id = ImageLogo.empreinte(data) else { return nil }
        let fichier = dossier.appending(path: id)
        if !FileManager.default.fileExists(atPath: fichier.path) {
            try data.write(to: fichier, options: .atomic)
        }
        let nouvelle = Entree(image: id, etiquette: reponse.etiquette, modification: reponse.modification, controle: maintenant)
        try JSONEncoder().encode(nouvelle).write(to: index, options: .atomic)
        return id
    }

    private func image(_ piste: PisteLogo, index: URL, anticiper: Bool, maintenant: Date,
                       lire: @Sendable (String) async -> ReponseLogo?) async throws -> String? {
        if let id = enCache(index) { return id }
        await prendre(anticiper: anticiper)
        defer { rendre() }
        try Task.checkCancellation()
        if let id = enCache(index) { return id }
        if let echec = echecs[index], maintenant.timeIntervalSince(echec) < 60 { return nil }
        guard let reponse = await lire(piste.adresse),
              let id = try enregistrer(reponse, index: index, maintenant: maintenant) else {
            if !Task.isCancelled { echecs[index] = maintenant }
            return nil
        }
        echecs[index] = nil
        return id
    }

    private func aVerifier(_ index: URL, maintenant: Date) -> Entree? {
        guard let ancienne = entree(index) else { return nil }
        // Les anciens index ne contiennent ni date de contrôle ni version HTTP.
        let date = ancienne.controle ?? (try? index.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate)
        let jours = ancienne.etiquette == nil && ancienne.modification == nil ? 30 : 1
        guard maintenant.timeIntervalSince(date ?? .distantPast) >= Double(jours * 86_400) else { return nil }
        return ancienne
    }

    func aControler(source: Int64, coeur: Coeur) async throws -> [String] {
        let noms = Set(try FileManager.default.contentsOfDirectory(atPath: dossier.path).filter { $0.hasPrefix("url-") })
        guard !noms.isEmpty else { return [] }
        let maintenant = Date.now
        var adresses: [String] = []
        for (i, adresse) in try coeur.adressesLogos(source: source).enumerated() {
            if i.isMultiple(of: 128) { await Task.yield() }
            try Task.checkCancellation()
            let nom = "url-" + ImageLogo.cle(Data(adresse.utf8))
            if noms.contains(nom), aVerifier(dossier.appending(path: nom), maintenant: maintenant) != nil {
                adresses.append(adresse)
            }
        }
        return adresses
    }

    /// Même file que les chargements visibles. Deux sources peuvent partager une URL.
    func verifier(_ adresse: String, maintenant: Date = .now,
                  lire: @Sendable (String?, String?) async -> ReponseLogo?) async -> Bool {
        let index = dossier.appending(path: "url-" + ImageLogo.cle(Data(adresse.utf8)))
        await prendre(anticiper: true)
        defer { rendre() }
        guard !Task.isCancelled, var ancienne = aVerifier(index, maintenant: maintenant) else { return false }
        let reponse = await lire(ancienne.etiquette, ancienne.modification)
        if let reponse {
            if reponse.image == nil {
                ancienne.etiquette = reponse.etiquette ?? ancienne.etiquette
                ancienne.modification = reponse.modification ?? ancienne.modification
            } else if let id = try? enregistrer(reponse, index: index, maintenant: maintenant) {
                return id != ancienne.image
            }
        }
        // Un échec ou une image abîmée ne doit ni effacer le logo ni relancer une rafale.
        ancienne.controle = maintenant
        try? JSONEncoder().encode(ancienne).write(to: index, options: .atomic)
        return false
    }
}
