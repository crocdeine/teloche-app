// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Mots qui changent entre les films et les séries dans les écrans communs.
enum UniteCatalogue {
    case film, serie

    var aucun: String { self == .film ? String(localized: "Aucun film") : String(localized: "Aucune série") }
    var aucunDansSources: String {
        self == .film ? String(localized: "aucun film dans vos sources") : String(localized: "aucune série dans vos sources")
    }

    func compte(_ nombre: UInt32) -> String {
        self == .film ? String(localized: "\(Int(nombre)) films") : String(localized: "\(Int(nombre)) séries")
    }
}

/// Rangée ou grille d'affiches, commune aux films et aux séries : chargement par paquets de 60,
/// fiche ouverte au clic. Une rangée vide ne montre rien, même pas son titre.
struct CollectionAffiches<Element: Identifiable & Sendable, Entete: View, Carte: View, Menu: View, Fiche: View>: View {
    let unite: UniteCatalogue
    let horizontal: Bool
    /// Éléments déjà choisis : rien à charger.
    let fournis: [Element]?
    /// Recherche : laisse finir la frappe avant de lire.
    let attendre: Bool
    let lire: @Sendable (UInt32) throws -> [Element]
    let garder: (Element) -> Bool
    let reconnaitre: ([Element]) -> Void
    @ViewBuilder let entete: () -> Entete
    @ViewBuilder let carte: (Element) -> Carte
    /// Clic droit ou appui long ; vide : pas de menu.
    @ViewBuilder let menu: (Element) -> Menu
    @ViewBuilder let fiche: (Element) -> Fiche
    @Environment(Modele.self) private var modele
    @Namespace private var transition
    @Environment(\.accessibilityReduceMotion) private var reduire
    @State private var elements: [Element] = []
    @State private var selection: Element?
    @State private var limite: UInt32 = 60
    @State private var charge = false
    @State private var suite = false
    @State private var erreur = false

    /// Les éléments fournis suivent leur source (la recherche les change sans recréer la rangée).
    private var affiches: [Element] { fournis ?? elements }

    var body: some View {
        VStack(alignment: .leading) {
            if !affiches.isEmpty {
                entete()
                if horizontal {
                    ScrollView(.horizontal) {
                        LazyHStack(alignment: .top, spacing: Jetons.Espace.m) { cartes }
                    }.scrollIndicators(.hidden)
                } else {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 110), alignment: .top)]) { cartes }
                    if suite { Button("Afficher plus") { limite += 60 } }
                }
            } else if !horizontal {
                Group {
                    if charge {
                        ContentUnavailableView(erreur ? String(localized: "Catalogue indisponible") : unite.aucun,
                                               systemImage: unite == .film ? "film" : "play.square.stack")
                    } else { ProgressView() }
                }
                .frame(maxWidth: .infinity)
                .containerRelativeFrame(.vertical) { hauteur, _ in hauteur * 0.6 } // sous un titre ou des filtres
            }
        }
        .sheet(item: $selection) { element in
            let vue = NavigationStack { fiche(element) }
            #if os(iOS)
            if #available(iOS 18, *), !reduire {
                vue.navigationTransition(.zoom(sourceID: element.id, in: transition))
            } else { vue }
            #else
            vue
            #endif
        }
        .task(id: RevisionCatalogue(modele, series: unite == .serie, limite: limite)) { await charger() }
        .onChange(of: fournis?.map(\.id), initial: true) {
            if let fournis { reconnaitre(fournis) }
        }
    }

    private func charger() async {
        guard fournis == nil else {
            charge = true
            return
        }
        let maximum = horizontal ? 12 : limite
        do {
            if attendre { try await Task.sleep(for: .milliseconds(250)) }
            let resultat = try await Task.detached { [lire] in try lire(maximum + 1) }.value
            guard !Task.isCancelled else { return }
            let visibles = resultat.filter(garder)
            suite = visibles.count > Int(maximum)
            elements = Array(visibles.prefix(Int(maximum)))
            reconnaitre(elements)
            erreur = false
        } catch { erreur = true }
        charge = true
    }

    private var cartes: some View {
        ForEach(affiches) { element in
            let bouton = Button { selection = element } label: { carte(element) }.buttonStyle(.plain).contextMenu { menu(element) }
            #if os(iOS)
            if #available(iOS 18, *), !reduire {
                bouton.matchedTransitionSource(id: element.id, in: transition)
            } else { bouton }
            #else
            bouton
            #endif
        }
    }
}
