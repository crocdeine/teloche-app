// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

/// Une piste audio ou de sous-titres proposée par le flux (identifiant VLC, -1 = désactivé).
struct ChoixPiste: Equatable, Identifiable {
    let id: Int
    let libelle: String
    let audiodescription: Bool
}

/// Met en forme les pistes que VLC donne en deux tableaux parallèles (noms, identifiants).
enum ListePistes {
    /// Repères d'audiodescription : mots courants et code `qad` (piste audio pour malvoyants).
    private static let reperesAD = ["audiodescription", "audio description", "audio-description",
                                    "[qad]", "malvoyant", "visual impaired", "visually impaired"]

    /// `descriptions` : description de chaque piste par identifiant (`VLCMedia.tracksInformation`),
    /// car VLC ne met que la langue dans le nom ; l'audiodescription se lit souvent là.
    static func choix(noms: [Any], ids: [Any], sousTitres: Bool, descriptions: [Int: String] = [:]) -> [ChoixPiste] {
        zip(noms, ids).compactMap { nom, id in
            guard let id = (id as? NSNumber)?.intValue ?? (id as? Int) else { return nil }
            let nom = (nom as? String) ?? String(localized: "Piste \(id)")
            if id < 0 { return ChoixPiste(id: id, libelle: sousTitres ? String(localized: "Désactivés") : String(localized: "Désactivé"), audiodescription: false) }
            let bas = nom.lowercased()
            let detail = (descriptions[id] ?? "").lowercased()
            let ad = !sousTitres && reperesAD.contains { bas.contains($0) || detail.contains($0) }
            let libelle = ad && !bas.contains("audiodescription") && !bas.contains("audio description")
                ? String(localized: "Audiodescription (\(nom))") : nom
            return ChoixPiste(id: id, libelle: libelle, audiodescription: ad)
        }
    }

    /// Le menu sert s'il y a plus d'une vraie piste audio ou au moins un sous-titre.
    static func utile(audio: [ChoixPiste], sousTitres: [ChoixPiste]) -> Bool {
        audio.filter { $0.id >= 0 }.count > 1 || sousTitres.contains { $0.id >= 0 }
    }
}
