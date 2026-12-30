// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(iOS)
import SwiftUI

/// Chaînes d'un rayon, en cartes ou en lignes.
struct PageRayonIPhone: View {
    /// `nil` : le rayon a disparu avec ses dernières chaînes.
    let rayon: RayonChaines?
    let logosActifs: Bool
    let retour: RetourCarteIPhone?
    let lire: (ChaineListe, RetourCarteIPhone) -> Void

    @AppStorage("chaines.lignes") private var lignes = false

    var body: some View {
        let blocs = rayon?.blocs ?? []
        Group {
            if lignes {
                ListeNoeudsIPhone(blocs: blocs, retour: retour, lire: lire)
            } else {
                MosaiqueIPhone(blocs: blocs, retour: retour, lire: lire)
            }
        }
        .environment(\.pagesLogos, PagesLogos(rayon?.chaines ?? [], actif: logosActifs))
        .overlay { if rayon?.nombre ?? 0 == 0 { vide } }
        .navigationTitle(rayon?.titre ?? "")
        .toolbar {
            Button(lignes ? "Cartes" : "Lignes", systemImage: lignes ? "square.grid.2x2" : "list.bullet") { lignes.toggle() }
        }
    }

    @ViewBuilder private var vide: some View {
        switch rayon?.id {
        case RayonChaines.favoris:
            ContentUnavailableView("Aucun favori", systemImage: "star",
                                   description: Text("Appui long sur une chaîne, puis « Ajouter aux favoris »."))
        case RayonChaines.recentes:
            ContentUnavailableView("Aucune chaîne récente", systemImage: "clock",
                                   description: Text("Les chaînes que vous regardez apparaîtront ici."))
        default:
            ContentUnavailableView("Aucune chaîne", systemImage: "tv")
        }
    }
}
#endif
