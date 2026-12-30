// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(macOS)
import SwiftUI

/// Page Chaînes du Mac : un rayon à la fois, en cartes ou en lignes.
struct PageChainesMac: View {
    /// `nil` : aucune chaîne, ou rayons en cours de calcul.
    let rayon: RayonChaines?
    let visible: Bool
    /// `false` pendant une recherche.
    let actif: Bool

    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @AppStorage("chaines.lignes") private var lignes = false

    var body: some View {
        GrilleChainesMac(titre: rayon?.titre ?? String(localized: "Chaînes"),
                         rayons: (rayon?.blocs ?? []).map { .init(id: .bloc($0.id), titre: $0.titre, noeuds: $0.noeuds) },
                         visible: visible, lignes: $lignes, vide: vide)
            .id(rayon?.id) // chaque rayon s'ouvre en haut de sa page
            .onChange(of: actif ? rayon : nil, initial: true) { _, rayon in
                if let rayon { seance.ordreZapping = rayon.chaines }
            }
    }

    private var vide: (titre: String, icone: String, aide: String)? {
        if modele.chaines.isEmpty {
            return (String(localized: "Aucune chaîne"), "tv", modele.sources.isEmpty
                ? String(localized: "Ajoutez une source pour voir ses chaînes.")
                : String(localized: "Actualisez vos sources dans Réglages › Sources."))
        }
        guard rayon?.nombre == 0 else { return nil }
        return rayon?.id == RayonChaines.recentes
            ? (String(localized: "Aucune chaîne récente"), "clock", String(localized: "Les chaînes que vous regardez apparaîtront ici."))
            : (String(localized: "Aucun favori"), "star", String(localized: "Clic droit sur une chaîne, puis « Ajouter aux favoris »."))
    }
}
#endif
