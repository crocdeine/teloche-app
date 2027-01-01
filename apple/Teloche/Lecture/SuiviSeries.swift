// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

extension Serie: Identifiable {
    public var id: String { "\(source)-\(seriesId)" }

    var descriptionCourte: String {
        [annee.map(String.init), genre.map(traduit), note.map { "★ " + $0.formatted(.number.precision(.fractionLength(1))) }]
            .compactMap { $0 }.joined(separator: " · ")
    }
}

extension Episode: Identifiable {
    /// Unique dans une série.
    public var id: String { "\(saison)-\(numero)" }

    /// « S2 É4 », « Spécial 3 ».
    var code: String { saison == 0 ? String(localized: "Spécial \(numero)") : String(localized: "S\(saison) É\(numero)") }

    /// « Reprendre S2 É4 » s'il est commencé, « Lire S2 É4 » sinon.
    var action: String { positionS > 0 ? String(localized: "Reprendre \(code)") : String(localized: "Lire \(code)") }

    /// « 4. La Saône en crue », « Épisode 4 » quand le titre manque.
    var titreNumerote: String { titre.map { "\(numero). \($0)" } ?? String(localized: "Épisode \(numero)") }

    /// Arrivé chez le fournisseur il y a moins d'un mois, et pas commencé.
    var annonce: String? {
        guard nouveau else { return nil }
        return saison > 1 && numero == 1 ? String(localized: "Nouvelle saison") : String(localized: "Nouvel épisode")
    }

    /// « 52 min », et « reste 32 min » s'il est commencé.
    var durees: [String] {
        guard let dureeS, dureeS > 0 else { return [] }
        let reste = positionS > 0 && positionS < dureeS ? [String(localized: "reste \(max(1, (dureeS - positionS) / 60)) min")] : []
        return [String(localized: "\(max(1, dureeS / 60)) min")] + reste
    }

    /// Date de diffusion en toutes lettres ; absente si le fournisseur écrit autre chose qu'une date.
    var diffusion: String? {
        diffuseLe.flatMap(Self.dateLongue)
    }

    static func dateLongue(_ texte: String) -> String? {
        guard let date = try? Date(texte, strategy: .iso8601.year().month().day()) else { return nil }
        var format = Date.FormatStyle(date: .long, time: .omitted)
        format.timeZone = .gmt
        return date.formatted(format)
    }
}

extension EpisodePropose: Identifiable {
    public var id: String { "\(serie.id)-\(episode.id)" }
}

extension Modele {
    /// Reconnaît sur TMDB les séries affichées (titre dans la langue de l'app, doublons réunis).
    func reconnaitre(_ series: [Serie]) {
        guard let cle = Trousseau.cleTmdb, !series.isEmpty else { return }
        Task { [coeur] in
            let langue = Self.langueTmdb
            if let n = try? await horsEcran({ try await coeur.reconnaitreSeries(series: series, cleTmdb: cle, langue: langue) }), n > 0 {
                revisionSeries += 1
            }
        }
    }

    /// Après une actualisation : relit les fiches des séries suivies qui ont changé, pour que leurs
    /// nouveaux épisodes arrivent dans À suivre.
    func relireSeriesSuivies(_ source: Int64, _ identifiants: Identifiants) {
        Task { [coeur] in
            _ = try? await coeur.relireSeriesSuivies(source: source, identifiants: identifiants, limite: 20)
            revisionSeries += 1 // même interrompue, une partie des fiches a pu changer
        }
    }

    /// Geste sur le suivi d'une série : écrit, puis relit les listes. `false` : le cœur a refusé.
    @discardableResult
    func suivre(_ geste: (Coeur) throws -> Void) -> Bool {
        do {
            try geste(coeur)
            revisionSeries += 1
            return true
        } catch {
            message = Self.texte(error)
            return false
        }
    }
}
