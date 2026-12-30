// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(iOS)
import SwiftUI

/// Chaînes d'un rayon en cartes, deux par rangée (une seule en très grand texte).
struct MosaiqueIPhone: View {
    let blocs: [RayonChaines.Bloc]
    let retour: RetourCarteIPhone?
    let lire: (ChaineListe, RetourCarteIPhone) -> Void

    @Environment(\.dynamicTypeSize) private var tailleTexte
    @AccessibilityFocusState(for: .voiceOver) private var carteVoiceOver: String?
    @State private var grille: ChaineListe?

    var body: some View {
        GeometryReader { cadre in
            let largeurMinimale = 2 * 150 + 3 * Jetons.Espace.m
            let nombre = cadre.size.width >= largeurMinimale && !tailleTexte.isAccessibilitySize ? 2 : 1
            let colonnes = Array(repeating: GridItem(.flexible(), spacing: Jetons.Espace.m, alignment: .top), count: nombre)
            ScrollViewReader { defilement in
                ScrollView {
                    LazyVGrid(columns: colonnes, alignment: .leading, spacing: Jetons.Espace.m) {
                        ForEach(blocs) { bloc in
                            Section {
                                ForEach(bloc.noeuds) { noeud in
                                    CarteChaineIPhone(chaine: noeud.chaine, dansGrille: true) {
                                        lire(noeud.chaine, RetourCarteIPhone(carte: noeud.id))
                                    }
                                    .menuChaine(noeud.chaine) { grille = $0 }
                                    .id(noeud.id)
                                    .accessibilityFocused($carteVoiceOver, equals: noeud.id)
                                }
                            } header: {
                                if !bloc.titre.isEmpty {
                                    Text(bloc.titre).font(.title3.bold()).accessibilityAddTraits(.isHeader)
                                }
                            }
                        }
                    }
                    .padding(Jetons.Espace.m)
                }
                .sheet(item: $grille) { GrilleChaine(chaine: $0) }
                .task(id: retour?.id) {
                    guard let retour, blocs.contains(where: { $0.noeuds.contains { $0.id == retour.carte } }) else { return }
                    await Task.yield()
                    guard !Task.isCancelled else { return }
                    defilement.scrollTo(retour.carte)
                    carteVoiceOver = retour.carte
                }
            }
        }
    }
}
#endif
