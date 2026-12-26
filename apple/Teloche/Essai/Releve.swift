// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

/// Propriétés relevées sur un flux. `nil` = non mesuré.
nonisolated struct Releve: Sendable, Equatable {
    var reussite: Bool
    var raisonEchec: String? = nil
    var largeur: Int? = nil
    var hauteur: Int? = nil
    var imagesParSeconde: Double? = nil
    var codecVideo: String? = nil
    var codecAudio: String? = nil
    var pistesAudio: Int? = nil
    var debitKbps: Int? = nil
    var demarrageMs: Int? = nil
    var canauxAudio: Int? = nil
    var frequenceAudio: Int? = nil
    /// Blocs audio perdus pendant la mesure (son haché).
    var pertesAudio: Int? = nil
    /// Langues des pistes audio (« fr », « en »), lues dans le fichier pendant la lecture.
    var languesAudio: [String] = []

    /// Texte affiché, une ligne par propriété ; « -- » quand la valeur manque.
    var lignes: [String] {
        func v(_ x: Any?) -> String { x.map { "\($0)" } ?? "--" }
        let resolution = largeur.flatMap { l in hauteur.map { "\(l) × \($0)" } }
        let ips = imagesParSeconde.map {
            $0.formatted(.number.precision(.fractionLength(0...2)).grouping(.never)
                .locale(Locale(identifier: "fr_FR")))
        }
        return [
            reussite ? "Résultat : réussite" : "Échec : \(raisonEchec ?? "inconnu")",
            "Résolution : \(v(resolution))",
            "Images/s : \(v(ips))",
            "Codec vidéo : \(v(codecVideo))",
            "Codec audio : \(v(codecAudio))",
            "Pistes audio : \(v(pistesAudio))",
            "Débit : \(debitKbps.map { "\($0) kb/s" } ?? "--")",
            "Démarrage : \(demarrageMs.map { "\($0) ms" } ?? "--")",
        ]
    }
}

extension Releve {
    /// Ce que le cœur enregistre comme mesure datée.
    var observation: ObservationLecture {
        let u = { (x: Int?) in x.map { UInt32(clamping: $0) } }
        return ObservationLecture(
            reussite: reussite, largeur: u(largeur), hauteur: u(hauteur), imagesS: imagesParSeconde,
            codecVideo: codecVideo, codecAudio: codecAudio, pistesAudio: u(pistesAudio), raisonEchec: raisonEchec,
            debitKbps: u(debitKbps), demarrageMs: u(demarrageMs), canauxAudio: u(canauxAudio),
            frequenceAudio: u(frequenceAudio), pertesAudio: u(pertesAudio))
    }
}
