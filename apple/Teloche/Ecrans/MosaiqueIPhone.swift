// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(iOS)
import SwiftUI

struct MosaiqueIPhone<Entete: View>: View {
    let parentes: [ChaineListe]
    let resultats: ResultatsChaines
    let retour: RetourCarteIPhone?
    let lire: (ChaineListe, RetourCarteIPhone) -> Void
    let filtresDefilants: Bool
    @ViewBuilder let entete: () -> Entete

    @Environment(\.dynamicTypeSize) private var tailleTexte
    @Environment(\.accessibilityReduceMotion) private var reduireAnimations
    @AccessibilityFocusState(for: .voiceOver) private var carteVoiceOver: String?
    @Namespace private var debutFiltres
    @State private var grille: ChaineListe?

    var body: some View {
        GeometryReader { cadre in
            let largeurMinimale = 2 * 150 + 3 * Jetons.Espace.m
            let nombre = cadre.size.width >= largeurMinimale && !tailleTexte.isAccessibilitySize ? 2 : 1
            let colonnes = Array(repeating: GridItem(.flexible(), spacing: Jetons.Espace.m, alignment: .top), count: nombre)
            ScrollViewReader { defilement in
                ScrollView {
                    VStack(spacing: 0) {
                        VStack(spacing: 0, content: entete)
                            .id(debutFiltres)
                        LazyVGrid(columns: colonnes, alignment: .leading, spacing: Jetons.Espace.m) {
                            ForEach(parentes, id: \.id) { parente in
                                let chaine = resultats.chaineALire(pour: parente) ?? parente
                                CarteChaineIPhone(chaine: chaine, dansGrille: true) {
                                    lire(chaine, RetourCarteIPhone(carte: parente.id))
                                }
                                .menuChaine(chaine) { grille = $0 }
                                .id(parente.id)
                                .accessibilityFocused($carteVoiceOver, equals: parente.id)
                            }
                        }
                        .padding(Jetons.Espace.m)
                    }
                }
                .toolbar {
                    if filtresDefilants {
                        ToolbarItem(placement: .topBarTrailing) {
                            Button("Filtres", systemImage: "line.3.horizontal.decrease") {
                                withAnimation(reduireAnimations ? nil : .default) {
                                    defilement.scrollTo(debutFiltres, anchor: .top)
                                }
                            }
                            .accessibilityHint("Ramène au sélecteur et aux catégories")
                        }
                    }
                }
                .sheet(item: $grille) { GrilleChaine(chaine: $0) }
                .task(id: retour?.id) {
                    guard let retour, parentes.contains(where: { $0.id == retour.carte }) else { return }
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
