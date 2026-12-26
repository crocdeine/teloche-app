// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(macOS)
import SwiftUI

struct MosaiqueMac: View {
    let filtres: FiltresChaines
    let resultats: ResultatsChaines
    let visible: Bool
    /// `false` pendant une recherche.
    let actif: Bool

    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance

    var body: some View {
        let cartes = resultats.parentes.map { resultats.chaineALire(pour: $0) ?? $0 }
        let rayon = GrilleChainesMac.Rayon(id: .catalogue, titre: filtres.favoris ? String(localized: "Favoris") : String(localized: "Toutes les chaînes"),
                                          chaines: cartes)
        GrilleChainesMac(titre: String(localized: "Chaînes"), rayons: [rayon], visible: visible,
                         parCategorie: !filtres.favoris, vide: cartes.isEmpty ? messageVide : nil)
            .onChange(of: actif ? cartes.map(\.id) : nil, initial: true) {
                if actif { seance.ordreZapping = cartes }
            }
    }

    private var messageVide: (titre: String, icone: String, aide: String) {
        if modele.chaines.isEmpty { return (String(localized: "Aucune chaîne"), "tv", modele.sources.isEmpty ? String(localized: "Ajoutez une source pour voir ses chaînes.") : String(localized: "Actualisez vos sources dans Réglages › Sources.")) }
        if filtres.favoris { return (String(localized: "Aucun favori"), "star", String(localized: "Clic droit sur une chaîne, puis « Ajouter aux favoris ».")) }
        return (String(localized: "Aucune chaîne"), "tv", String(localized: "Essayez une autre catégorie."))
    }
}
#endif
