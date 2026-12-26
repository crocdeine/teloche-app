// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(iOS)
import SwiftUI

struct SalonIPhone: View {
    let actif: Bool
    let retour: RetourCarteIPhone?
    let ouvrirChaines: () -> Void
    let ouvrirTousLesFavoris: () -> Void
    let lire: (ChaineListe) -> Void

    @Environment(Modele.self) private var modele
    @Environment(GuideTV.self) private var guide
    @Environment(SeanceLecture.self) private var seance
    @AccessibilityFocusState(for: .voiceOver) private var carteVoiceOver: String?
    @State private var ajout = false
    @State private var grille: ChaineListe?

    var body: some View {
        let favoris = modele.chaines.filter(FavoriSpotlight.estDisponible)
        let directs = ProgrammesSalon.enCeMoment(dans: modele.chaines, favoris: favoris, guide: guide.enCours)
        let cartes = favoris + directs
        Group {
            if modele.sources.isEmpty {
                BienvenueIPhone(ajouter: { ajout = true })
            } else {
                ScrollViewReader { defilement in
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: Jetons.Espace.s) {
                            titreFavoris(favoris)
                            if favoris.isEmpty {
                                Text("Ajoutez une chaîne aux favoris depuis l’onglet Chaînes.")
                                    .foregroundStyle(.secondary)
                            }
                            ForEach(favoris, id: \.id, content: ligne)
                            SalonFilms()
                            SalonSeries()
                            if !directs.isEmpty {
                                Text("En ce moment")
                                    .font(.title2.bold())
                                    .accessibilityAddTraits(.isHeader)
                                    .padding(.top, Jetons.Espace.m)
                                ForEach(directs, id: \.id, content: ligne)
                            }
                        }
                        .padding(.horizontal, Jetons.Espace.m)
                        .padding(.bottom, Jetons.Espace.m)
                    }
                    .task(id: retour?.id) {
                        guard let retour, cartes.contains(where: { $0.id == retour.carte }) else { return }
                        await Task.yield()
                        guard !Task.isCancelled else { return }
                        defilement.scrollTo(retour.carte)
                        carteVoiceOver = retour.carte
                    }
                }
            }
        }
        .navigationTitle("Salon")
        .sheet(isPresented: $ajout) { AjoutSource() }
        .sheet(item: $grille) { GrilleChaine(chaine: $0) }
        .onChange(of: actif ? cartes.map(\.id) : nil, initial: true) {
            if actif { seance.ordreZapping = cartes.isEmpty ? nil : cartes }
        }
    }

    private func titreFavoris(_ favoris: [ChaineListe]) -> some View {
        ViewThatFits(in: .horizontal) {
            HStack {
                Text("Favoris").font(.title2.bold()).accessibilityAddTraits(.isHeader)
                Spacer()
                boutonFavoris(estVide: favoris.isEmpty).fixedSize(horizontal: true, vertical: false)
            }
            VStack(alignment: .leading) {
                Text("Favoris").font(.title2.bold()).accessibilityAddTraits(.isHeader)
                boutonFavoris(estVide: favoris.isEmpty)
            }
        }
    }

    private func boutonFavoris(estVide: Bool) -> some View {
        Button(action: estVide ? ouvrirChaines : ouvrirTousLesFavoris) {
            Label(estVide ? "Ouvrir Chaînes" : "Tous les favoris", systemImage: "chevron.right")
                .labelStyle(.titleOnly)
                .frame(minWidth: 44, minHeight: 44)
                .contentShape(.rect)
        }
    }

    private func ligne(_ chaine: ChaineListe) -> some View {
        CarteChaineIPhone(chaine: chaine, dansGrille: false) { lire(chaine) }
            .menuChaine(chaine) { grille = $0 }
            .id(chaine.id)
            .accessibilityFocused($carteVoiceOver, equals: chaine.id)
    }
}

struct BienvenueIPhone: View {
    let ajouter: () -> Void

    var body: some View {
        ContentUnavailableView {
            Label("Bienvenue dans Téloche", systemImage: "tv")
        } description: {
            Text("Ajoutez un compte Xtream ou une playlist M3U pour voir vos chaînes.")
        } actions: {
            Button(action: ajouter) {
                Text("Ajouter une source").frame(minWidth: 44, minHeight: 44)
            }
            .boutonPrincipal()
        }
    }
}
#endif
