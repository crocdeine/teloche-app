// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

struct ParcoursChaines {
    enum Presentation: String, Hashable { case liste, mosaique }

    var presentation: Presentation = .liste
    var filtres = FiltresChaines()

    mutating func ouvrirTousLesFavoris() {
        presentation = .mosaique
        filtres = FiltresChaines(favoris: true)
    }

    /// Nouveau clic sur « Chaînes » : la liste complète revient dans la barre latérale.
    mutating func revenirALaListe() {
        self = ParcoursChaines()
    }
}

struct FiltresChaines {
    var recherche = ""
    var favoris = false
    var categorie: String?

    func appliquer(a chaines: [ChaineListe], editions: [String: [ChaineListe]]) -> ResultatsChaines {
        var parentes: [ChaineListe] = []
        var editionsTrouvees: [String: [ChaineListe]] = [:]
        var lectureParente: Set<String> = []
        for parente in chaines where parente.parent == nil {
            let correspond = correspond(parente)
            let enfants = (editions[parente.id] ?? []).filter { self.correspond($0, herite: parente.favori) }
            guard correspond || !enfants.isEmpty else { continue }
            parentes.append(parente)
            if !enfants.isEmpty { editionsTrouvees[parente.id] = enfants }
            if correspond, parente.nbVariantes > 0 { lectureParente.insert(parente.id) }
        }
        return ResultatsChaines(parentes: parentes, editionsTrouvees: editionsTrouvees, lectureParente: lectureParente)
    }

    /// Une édition hérite du statut favori de sa parente.
    private func correspond(_ chaine: ChaineListe, herite: Bool = false) -> Bool {
        (!favoris || chaine.favori || herite)
            && (categorie == nil || chaine.categorie == categorie)
            && (recherche.isEmpty || chaine.nom.localizedStandardContains(recherche))
    }
}

struct ResultatsChaines {
    let parentes: [ChaineListe]
    fileprivate let editionsTrouvees: [String: [ChaineListe]]
    fileprivate let lectureParente: Set<String>

    func editions(de chaine: ChaineListe) -> [ChaineListe] {
        editionsTrouvees[chaine.id] ?? []
    }

    func chaineALire(pour chaine: ChaineListe) -> ChaineListe? {
        if lectureParente.contains(chaine.id) { return chaine }
        return editions(de: chaine).first { $0.nbVariantes > 0 }
    }

    func recentes() -> [ChaineListe] {
        parentes.compactMap { chaine -> (ChaineListe, Int64)? in
            let derniere = ([chaine] + editions(de: chaine)).compactMap(\.vueLe).max()
            return derniere.map { (chaine, $0) }
        }
        .sorted { $0.1 > $1.1 }
        .prefix(10)
        .map(\.0)
    }
}
