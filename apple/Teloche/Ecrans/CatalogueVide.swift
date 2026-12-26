// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Page Films ou Séries sans rien à montrer : attente, raison de l'échec, ou source à ajouter.
struct CatalogueVide: View {
    let unite: UniteCatalogue
    let raison: String?
    @Environment(Modele.self) private var modele

    var body: some View {
        let attente = !modele.enActualisation.isEmpty
        ContentUnavailableView {
            Label(attente ? String(localized: "Actualisation en cours") : unite.aucun, systemImage: unite == .film ? "film" : "play.square.stack")
        } description: {
            if attente {
                Text(unite == .film ? "Les films arrivent juste après les chaînes." : "Les séries arrivent à la fin, après les chaînes et les films.")
            } else if modele.sources.isEmpty {
                Text(unite == .film ? "Ajoutez un compte Xtream pour voir ses films." : "Ajoutez un compte Xtream pour voir ses séries.")
            } else {
                Text(raison ?? String(localized: "Actualisez vos sources dans Réglages › Sources."))
            }
        } actions: {
            if modele.sources.isEmpty { BoutonAjoutSource() }
        }
    }
}

/// Ouvre l'ajout de source sur place, sans passer par les Réglages.
struct BoutonAjoutSource: View {
    @State private var ajout = false

    var body: some View {
        Button { ajout = true } label: { Text("Ajouter une source").frame(minWidth: 44, minHeight: Self.hauteur) }
            .boutonPrincipal()
            .sheet(isPresented: $ajout) { AjoutSource() }
    }

    #if os(iOS)
    private static let hauteur: CGFloat = 44
    #else
    private static let hauteur: CGFloat? = nil
    #endif
}

/// Une ligne tant qu'aucune clé TMDB n'est enregistrée : sinon, plateformes et notes manquent sans explication.
struct RappelCleTmdb: View {
    @Environment(Modele.self) private var modele
    @State private var absente = false
    @State private var saisie = false

    var body: some View {
        // Une pile, pas un `Group` : vide, il n'aurait ni tâche ni feuille.
        VStack(alignment: .leading) {
            if absente {
                HStack(spacing: Jetons.Espace.m) {
                    Label("Sans clé TMDB, des plateformes, des affiches et les notes manquent.", systemImage: "key")
                        .foregroundStyle(Jetons.Couleur.texteSecondaire)
                    Spacer(minLength: 0)
                    Button("Ajouter la clé") { saisie = true }.buttonStyle(.bordered)
                }
                .font(.subheadline)
            }
        }
        .task(id: Cle(films: modele.revisionFilms, ouverte: saisie)) { absente = Trousseau.cleTmdb == nil }
        .sheet(isPresented: $saisie) {
            NavigationStack {
                ReglagesNotes()
                    .navigationTitle(PageReglages.notes.titre)
                    .toolbar { Button("Fermer") { saisie = false } }
            }
            #if os(macOS)
            .frame(minWidth: 520, minHeight: 460)
            #endif
        }
    }

    private struct Cle: Equatable { let films: Int, ouverte: Bool }
}
