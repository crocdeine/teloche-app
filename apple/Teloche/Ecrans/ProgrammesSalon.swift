// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

enum ProgrammesSalon {
    static func enCeMoment(dans chaines: [ChaineListe], favoris: [ChaineListe], guide: [String: EnCoursEtSuivant]) -> [ChaineListe] {
        let dejaAffichees = Set(favoris.map { $0.parent ?? $0.id })
        return Array(chaines.lazy.filter { chaine in
            chaine.parent == nil && !chaine.favori && !dejaAffichees.contains(chaine.id)
                && chaine.nbVariantes > 0 && guide[chaine.id]?.enCours != nil
        }.prefix(4))
    }
}
