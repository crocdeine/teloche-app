// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Morceaux de la page d'une plateforme, communs aux films et aux séries.

extension FiltresPlateforme {
    /// Aucun filtre, les plus populaires d'abord.
    static func depart(_ plateforme: String) -> FiltresPlateforme {
        FiltresPlateforme(plateforme: plateforme, genre: nil, decennie: nil, noteMin: nil, statut: .tous, tri: .populaires)
    }
}

/// Carrousel « à la une » : `vue` reçoit de quoi passer à la suivante quand le défilement est permis,
/// `preparer` charge l'élément suivant à l'avance pour qu'il s'affiche d'un coup.
struct Carrousel<Element: Identifiable, Vue: View>: View {
    let vedettes: [Element]
    let preparer: (Element) async -> Void
    @ViewBuilder let vue: (Element, (() -> Void)?) -> Vue
    @Environment(\.accessibilityReduceMotion) private var reduire
    @Environment(\.accessibilityVoiceOverEnabled) private var vocal
    @State private var pause = false
    @State private var index = 0

    var body: some View {
        let i = vedettes.indices.contains(index) ? index : 0
        vue(vedettes[i], avanceAutomatique)
            .id(vedettes[i].id)
            .transition(.opacity)
            .task(id: i) {
                guard vedettes.count > 1 else { return }
                await preparer(vedettes[(i + 1) % vedettes.count])
            }
            .overlay(alignment: .topTrailing) {
                if vedettes.count > 1 {
                    HStack {
                        Button("Précédent", systemImage: "chevron.left") {
                            index = (i + vedettes.count - 1) % vedettes.count
                        }
                        Text("\(i + 1) / \(vedettes.count)")
                        Button("Suivant", systemImage: "chevron.right", action: suivant)
                        if !reduire && !vocal {
                            Button(pause ? "Relancer le défilement" : "Suspendre le défilement",
                                   systemImage: pause ? "play.fill" : "pause.fill") { pause.toggle() }
                        }
                    }.labelStyle(.iconOnly).padding(Jetons.Espace.s)
                        .background(.regularMaterial, in: Capsule()).padding()
                }
            }
    }

    private var avanceAutomatique: (() -> Void)? {
        guard vedettes.count > 1, !pause, !reduire, !vocal else { return nil }
        return { suivant() }
    }

    private func suivant() {
        guard vedettes.count > 1 else { return }
        withAnimation(reduire ? nil : .easeInOut(duration: Jetons.Animation.lente)) {
            index = (index + 1) % vedettes.count
        }
    }
}

struct EntetePlateforme: View {
    let nom: String
    let nombre: UInt32
    let unite: UniteCatalogue
    let retour: () -> Void

    var body: some View {
        // Une ligne si la place suffit, sinon (iPhone) le retour passe au-dessus du nom.
        ViewThatFits(in: .horizontal) {
            HStack(spacing: Jetons.Espace.m) { boutonRetour; identite }
            VStack(alignment: .leading, spacing: Jetons.Espace.s) { boutonRetour; identite }
        }
    }

    private var boutonRetour: some View {
        Button(unite == .film ? "Films" : "Séries", systemImage: "chevron.left", action: retour)
            .keyboardShortcut(.cancelAction)
    }

    private var identite: some View {
        HStack(spacing: Jetons.Espace.m) {
            LogoPlateformeVue(nom: nom)
                .frame(width: 96, height: 54)
                .accessibilityHidden(true)
            VStack(alignment: .leading) {
                Text(nom).font(.largeTitle.bold()).accessibilityAddTraits(.isHeader)
                Text(unite.compte(nombre)).foregroundStyle(.secondary)
            }
        }
    }
}

/// Filtres et tri : n'apparaissent que ceux qui ont de quoi filtrer.
struct BarreFiltresPlateforme: View {
    @Binding var filtres: FiltresPlateforme
    let genres: [RangeeFilms]
    let decennies: [RangeeFilms]
    let unite: UniteCatalogue
    /// Retour à l'aperçu ; absent quand on y est déjà.
    let apercu: (() -> Void)?

    var body: some View {
        ScrollView(.horizontal) {
            HStack {
                if genres.count > 1 {
                    Picker("Genre", selection: $filtres.genre) {
                        Text("Tous les genres").tag(String?.none)
                        ForEach(genres, id: \.nom) { Text(traduit($0.nom)).tag(Optional($0.nom)) }
                    }
                }
                if !decennies.isEmpty {
                    Picker("Décennie", selection: $filtres.decennie) {
                        Text("Toutes les années").tag(UInt32?.none)
                        ForEach(decennies, id: \.nom) { Text("Années \($0.nom)").tag(UInt32($0.nom)) }
                    }
                }
                Picker("Note", selection: $filtres.noteMin) {
                    Text("Toutes les notes").tag(Double?.none)
                    ForEach([6.0, 7, 8], id: \.self) { Text("★ \(Int($0)) et plus").tag(Optional($0)) }
                }
                Picker("Statut", selection: $filtres.statut) {
                    Text(unite == .film ? "Tous les films" : "Toutes les séries").tag(StatutFilm.tous)
                    Text(unite == .film ? "Non vus" : "Non vues").tag(StatutFilm.nonVus)
                    Text("En cours").tag(StatutFilm.enCours)
                    Text("Ma liste").tag(StatutFilm.favoris)
                }
                Picker("Trier", selection: $filtres.tri) {
                    Text("Populaires").tag(TriPlateforme.populaires)
                    Text(unite == .film ? "Ajoutés récemment" : "Ajoutées récemment").tag(TriPlateforme.ajoutes)
                    Text(unite == .film ? "Mieux notés" : "Mieux notées").tag(TriPlateforme.mieuxNotes)
                    Text("Année").tag(TriPlateforme.annee)
                    Text("Titre").tag(TriPlateforme.titre)
                }
                if let apercu { Button("Aperçu", systemImage: "rectangle.grid.1x2", action: apercu) }
            }
            .pickerStyle(.menu).fixedSize()
        }.scrollIndicators(.hidden)
    }
}

/// Bas de l'aperçu : tuiles par décennie, puis tout le catalogue de la plateforme.
struct PiedPlateforme: View {
    let decennies: [RangeeFilms]
    let nombre: UInt32
    let unite: UniteCatalogue
    let choisir: (UInt32?) -> Void
    let tout: () -> Void

    var body: some View {
        if !decennies.isEmpty {
            Text("Par décennie").font(.title2.bold())
            ScrollView(.horizontal) {
                HStack(spacing: Jetons.Espace.m) {
                    ForEach(decennies, id: \.nom) { d in
                        Button { choisir(UInt32(d.nom)) } label: {
                            VStack(alignment: .leading) {
                                Text("Années \(d.nom)").font(.headline)
                                Text(unite.compte(d.nombre)).font(.caption).foregroundStyle(.secondary)
                            }
                            .padding(Jetons.Espace.m)
                            .background(Jetons.Couleur.surface, in: .rect(cornerRadius: Jetons.Rayon.carte))
                        }.buttonStyle(.plain)
                    }
                }
            }.scrollIndicators(.hidden)
        }
        Button("Tout le catalogue (\(unite.compte(nombre)))", systemImage: "square.grid.2x2", action: tout)
            .boutonPrincipal()
    }
}
