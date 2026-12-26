// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

extension View {
    /// Clic droit ou appui long sur une chaîne : programmes, favori, corrections.
    func menuChaine(_ chaine: ChaineListe, ouvrirGrille: @escaping (ChaineListe) -> Void) -> some View {
        modifier(MenuChaine(chaine: chaine, ouvrirGrille: ouvrirGrille))
    }
}

private struct MenuChaine: ViewModifier {
    @Environment(Modele.self) private var modele
    let chaine: ChaineListe
    let ouvrirGrille: (ChaineListe) -> Void
    @State private var fiche = false
    @State private var organiser = false

    func body(content: Content) -> some View {
        content
            .contextMenu {
                Button("Programmes…") { ouvrirGrille(chaine) }
                Button(chaine.favori ? "Retirer des favoris" : "Ajouter aux favoris",
                       systemImage: chaine.favori ? "star.slash" : "star") { modele.basculerFavori(chaine.id) }
                Divider()
                Button("Modifier la chaîne…", systemImage: "pencil") { fiche = true }
                if chaine.parent == nil, let categorie = chaine.categorie {
                    Button("Organiser « \(traduitCategorie(categorie)) »…", systemImage: "arrow.up.arrow.down") { organiser = true }
                }
                Button("Masquer la chaîne", systemImage: "eye.slash") {
                    modele.faire { try modele.coeur.masquerChaine(chaine: chaine.id, masquee: true) }
                    modele.recharger()
                }
            }
            .sheet(isPresented: $fiche) { FicheChaine(chaine: chaine) }
            .sheet(isPresented: $organiser) { OrganiserCategorie(categorie: chaine.categorie ?? "") }
    }
}
