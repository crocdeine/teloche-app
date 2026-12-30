// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(iOS)
import SwiftUI

/// Chaînes en lignes, éditions régionales repliées sous la leur : rayon en lignes et résultats de la recherche.
struct ListeNoeudsIPhone: View {
    let blocs: [RayonChaines.Bloc]
    /// Texte cherché : les programmes du guide qui le contiennent passent en tête.
    var recherche = ""
    /// Recherche sans chaîne trouvée.
    var aucune = false
    let retour: RetourCarteIPhone?
    let lire: (ChaineListe, RetourCarteIPhone) -> Void

    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @AccessibilityFocusState(for: .voiceOver) private var carteVoiceOver: String?
    @State private var grille: ChaineListe?

    var body: some View {
        ScrollViewReader { defilement in
            List {
                if recherche.count >= 3 {
                    ProgrammesTrouves(recherche: recherche, grille: { grille = $0 }, lancer: seance.ouvrirLecteurIPhone)
                }
                if aucune {
                    Text("Aucune chaîne correspondante").foregroundStyle(Jetons.Couleur.texteSecondaire)
                }
                ForEach(blocs) { bloc in
                    if bloc.titre.isEmpty {
                        OutlineGroup(bloc.noeuds, children: \.enfants, content: ligne)
                    } else {
                        Section(bloc.titre) { OutlineGroup(bloc.noeuds, children: \.enfants, content: ligne) }
                    }
                }
            }
            .listStyle(.plain)
            .task(id: retour?.id) {
                guard let retour, blocs.contains(where: { $0.noeuds.contains { [retour.carte, retour.parente].contains($0.id) } }) else { return }
                await Task.yield()
                guard !Task.isCancelled else { return }
                if let parente = retour.parente { defilement.scrollTo(parente) }
                defilement.scrollTo(retour.carte)
                carteVoiceOver = retour.carte
            }
        }
        .sheet(item: $grille) { GrilleChaine(chaine: $0) }
    }

    private func ligne(_ noeud: Noeud) -> some View {
        let chaine = noeud.chaine
        return Button {
            lire(chaine, RetourCarteIPhone(carte: chaine.id, parente: chaine.parent))
        } label: {
            LigneChaine(chaine: chaine, sousTitre: noeud.enfants.map { LigneChaine.editions($0.count) }) { grille = $0 }
        }
        .tint(.primary)
        .swipeActions {
            Button(chaine.favori ? "Retirer" : "Favori", systemImage: chaine.favori ? "star.slash" : "star") {
                modele.basculerFavori(chaine.id)
            }
            .tint(.yellow)
        }
        .id(chaine.id)
        .listRowBackground(chaine.id == seance.chaine?.id ? Jetons.Couleur.separateur : nil)
        .accessibilityFocused($carteVoiceOver, equals: chaine.id)
    }
}
#endif
