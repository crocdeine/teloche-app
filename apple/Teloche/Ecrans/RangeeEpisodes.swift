// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Rangée Reprendre (`enCours`) ou À suivre : un épisode par série, la dernière regardée d'abord.
struct RangeeEpisodes: View {
    let enCours: Bool
    var titre: String?
    /// Page « Voir tout » : une grille de toutes les séries, sans titre.
    var entiere = false
    @Environment(Modele.self) private var modele
    @State private var episodes: [EpisodePropose] = []
    @State private var selection: Serie?
    @State private var cacher = false
    @State private var tout = false
    private static let apercu = 12

    private var nom: String { titre ?? (enCours ? String(localized: "Reprendre") : String(localized: "À suivre")) }

    var body: some View {
        VStack(alignment: .leading) {
            if entiere {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 160), spacing: Jetons.Espace.m, alignment: .top)], spacing: Jetons.Espace.m) {
                    cartes(episodes)
                }
            } else if !episodes.isEmpty {
                HStack {
                    Text(nom).font(.title2.bold())
                    Spacer()
                    if episodes.count > Self.apercu {
                        Button("Voir tout ›") { tout = true }.buttonStyle(.borderless)
                    }
                }
                ScrollView(.horizontal) {
                    LazyHStack(alignment: .top, spacing: Jetons.Espace.m) { cartes(episodes.prefix(Self.apercu)) }
                }.scrollIndicators(.hidden)
            }
        }
        .sheet(isPresented: $tout) {
            NavigationStack {
                ScrollView { RangeeEpisodes(enCours: enCours, entiere: true).padding() }
                    .navigationTitle(nom)
                    .toolbar { Button("Fermer") { tout = false } }
            }
            #if os(macOS)
            .frame(minWidth: 650, minHeight: 520)
            #endif
        }
        .sheet(item: $selection) { serie in NavigationStack { FicheSerieVue(serie: serie) } }
        .task(id: RevisionCatalogue(modele, series: true)) { await charger() }
    }

    private func cartes(_ l: some RandomAccessCollection<EpisodePropose>) -> some View {
        ForEach(l) { propose in
            Button { selection = propose.serie } label: {
                CarteEpisode(propose: propose, cacher: cacher).frame(width: entiere ? nil : 218)
            }
            .buttonStyle(.plain)
            .contextMenu {
                Button("Marquer vu", systemImage: "checkmark.circle") { marquerVu(propose) }
                Button(enCours ? "Retirer de Reprendre" : "Retirer d’À suivre", systemImage: "minus.circle") { retirer(propose.serie) }
            }
        }
    }

    private func charger() async {
        // Un de plus que l'aperçu : il y a une suite à montrer.
        let limite: UInt32 = entiere ? 1000 : UInt32(Self.apercu + 1)
        let l = try? await Task.detached { [coeur = modele.coeur, enCours] in
            (try enCours ? coeur.episodesAReprendre(limite: limite) : coeur.episodesASuivre(limite: limite), try coeur.antiDivulgachage())
        }.value
        guard let l, !Task.isCancelled else { return }
        (episodes, cacher) = l
    }

    private func marquerVu(_ p: EpisodePropose) {
        modele.suivre {
            try $0.marquerEpisodesVus(source: p.serie.source, seriesId: p.serie.seriesId, saison: p.episode.saison, numero: p.episode.numero, vu: true)
        }
    }

    private func retirer(_ serie: Serie) {
        modele.suivre { try $0.retirerSerieASuivre(source: serie.source, seriesId: serie.seriesId) }
    }
}

private struct CarteEpisode: View {
    let propose: EpisodePropose
    /// Anti-divulgâchage : l'affiche de la série remplace l'image de l'épisode.
    let cacher: Bool

    var body: some View {
        let e = propose.episode
        VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
            AfficheFilm(adresse: cacher ? propose.serie.affiche : e.image ?? propose.serie.affiche)
                .aspectRatio(16.0 / 9, contentMode: .fit)
                .overlay(alignment: .topLeading) {
                    if let annonce = e.annonce { EtiquetteNouveau(texte: annonce).padding(Jetons.Espace.s) }
                }
                .overlay(alignment: .bottom) { ProgressionEpisode(episode: e).padding(Jetons.Espace.s) }
                .clipShape(.rect(cornerRadius: Jetons.Rayon.moyen))
            Text(propose.serie.titre).font(.headline).lineLimit(1)
            // « reste 32 min » suffit quand l'épisode est commencé.
            Text([e.code, e.durees.last].compactMap { $0 }.joined(separator: " · "))
                .font(.caption).foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .combine)
    }
}

/// « Nouvel épisode », « Nouvelle saison ».
struct EtiquetteNouveau: View {
    let texte: String

    var body: some View {
        Text(texte)
            .font(.caption.bold()).padding(.horizontal, Jetons.Espace.s).padding(.vertical, Jetons.Espace.xs)
            .foregroundStyle(Jetons.Couleur.texteSurAccent)
            .background(Jetons.Couleur.accentBouton, in: .rect(cornerRadius: Jetons.Rayon.petit))
    }
}

/// Barre d'avancement d'un épisode commencé.
struct ProgressionEpisode: View {
    let episode: Episode

    var body: some View {
        if episode.positionS > 0, let duree = episode.dureeS, duree > 0 {
            ProgressView(value: min(Double(episode.positionS), Double(duree)), total: Double(duree))
                .tint(Jetons.Couleur.texte)
        }
    }
}
