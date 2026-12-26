// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// « Saison 2 ⌄ · 8 épisodes · 3 vus » et le geste pour toute la saison.
struct EnteteSaison: View {
    let saisons: [Saison]
    let saison: Saison
    let choisir: (UInt32) -> Void
    let marquer: (Bool) -> Void

    private var toutVu: Bool { Int(saison.vus) == saison.episodes.count }

    var body: some View {
        HStack(alignment: .firstTextBaseline) {
            if saisons.count > 1 {
                Menu(Self.nom(saison.numero)) {
                    ForEach(saisons, id: \.numero) { s in
                        Button { choisir(s.numero) } label: {
                            if Int(s.vus) == s.episodes.count {
                                Label("\(Self.nom(s.numero)), vue", systemImage: "checkmark")
                            } else {
                                Text(Self.nom(s.numero))
                            }
                        }
                    }
                }
                .font(.title2.bold()).fixedSize()
                .accessibilityHint("Choisir la saison")
            } else {
                Text(Self.nom(saison.numero)).font(.title2.bold()).accessibilityAddTraits(.isHeader)
            }
            Text(String(localized: "\(saison.episodes.count) épisodes") + " · " + String(localized: "\(Int(saison.vus)) vus"))
                .font(.subheadline).foregroundStyle(.secondary)
            Spacer()
            ViewThatFits(in: .horizontal) {
                boutonSaison
                boutonSaison.labelStyle(.iconOnly)
            }
        }
    }

    private var boutonSaison: some View {
        Button(toutVu ? "Marquer la saison non vue" : "Marquer la saison vue", systemImage: toutVu ? "eye.slash" : "eye") { marquer(!toutVu) }
            .buttonStyle(.borderless)
    }

    static func nom(_ numero: UInt32) -> String { numero == 0 ? String(localized: "Épisodes spéciaux") : String(localized: "Saison \(numero)") }
}

/// Ce que le fournisseur n'a pas, d'après TMDB : rien au moindre doute sur les numéros.
struct ManquesVue: View {
    let episodes: [UInt32]
    let saisons: [UInt32]

    var body: some View {
        if !episodes.isEmpty || !saisons.isEmpty {
            Label {
                VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
                    if !episodes.isEmpty {
                        let liste = Self.liste(episodes)
                        Text(episodes.count == 1 ? "Il manque chez votre fournisseur l’épisode \(liste) de cette saison." : "Il manque chez votre fournisseur les épisodes \(liste) de cette saison.")
                    }
                    if !saisons.isEmpty {
                        let liste = Self.liste(saisons)
                        Text(saisons.count == 1 ? "Il manque chez votre fournisseur la saison \(liste)." : "Il manque chez votre fournisseur les saisons \(liste).")
                    }
                }
            } icon: {
                Image(systemName: "info.circle")
            }
            .font(.footnote).foregroundStyle(.secondary)
        }
    }

    /// « 3, 5 à 7 et 12 ».
    nonisolated static func liste(_ numeros: [UInt32]) -> String {
        var suites: [ClosedRange<UInt32>] = []
        for n in numeros.sorted() {
            if let s = suites.last, n == s.upperBound + 1 { suites[suites.count - 1] = s.lowerBound...n } else { suites.append(n...n) }
        }
        let morceaux = suites.flatMap { s in
            s.count < 3 ? s.map(String.init) : [String(localized: "\(s.lowerBound) à \(s.upperBound)")]
        }
        return morceaux.formatted(.list(type: .and))
    }
}

/// Un épisode dans la liste : image, titre, durée, date et résumé. Si le réglage est activé, l'image d'un
/// épisode non vu est floutée et son résumé caché, jusqu'à « Révéler ».
struct LigneEpisode: View {
    let episode: Episode
    /// L'épisode du bouton principal.
    let enAvant: Bool
    let cacher: Bool
    let lire: () -> Void
    let marquer: () -> Void
    @Environment(\.horizontalSizeClass) private var taille
    @State private var revele = false

    private var cache: Bool { cacher && !episode.vu && !revele }

    var body: some View {
        HStack(alignment: .top, spacing: Jetons.Espace.m) {
            Button(action: lire) { image }
                .buttonStyle(.plain)
                .accessibilityLabel("Lire \(episode.code)")
                .accessibilityValue(episode.vu ? "Vu" : episode.positionS > 0 ? "Commencé" : "")
            VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
                Button(action: lire) {
                    VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
                        Text(episode.titreNumerote).font(.headline).lineLimit(2)
                        Text(details).font(.caption).foregroundStyle(.secondary)
                        if let annonce = episode.annonce { EtiquetteNouveau(texte: annonce) }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                if let resume = episode.resume, !resume.isEmpty {
                    if cache {
                        HStack(spacing: Jetons.Espace.xs) {
                            Text("Résumé caché ·")
                            Button("Révéler") { revele = true }.buttonStyle(.borderless)
                        }.font(.subheadline)
                    } else {
                        Text(resume).font(.subheadline).lineLimit(3)
                    }
                }
            }
            Menu { actions } label: {
                Label("Plus d’actions", systemImage: "ellipsis").labelStyle(.iconOnly)
                    .frame(minWidth: 44, minHeight: 44).contentShape(.rect)
            }
            .menuIndicator(.hidden).fixedSize().buttonStyle(.borderless)
        }
        .padding(Jetons.Espace.s)
        .background(enAvant ? Jetons.Couleur.surface : .clear, in: .rect(cornerRadius: Jetons.Rayon.moyen))
        .contextMenu { actions }
    }

    private var image: some View {
        AfficheFilm(adresse: episode.image)
            .blur(radius: cache && episode.image != nil ? 14 : 0, opaque: true)
            .aspectRatio(16.0 / 9, contentMode: .fit)
            .frame(width: taille == .compact ? 124 : 200)
            .overlay(alignment: .topTrailing) {
                if episode.vu {
                    Image(systemName: "checkmark.circle.fill")
                        .symbolRenderingMode(.palette)
                        .foregroundStyle(Jetons.Couleur.fond, Jetons.Couleur.succes)
                        .font(.title3).padding(Jetons.Espace.xs)
                }
            }
            .overlay(alignment: .bottom) { ProgressionEpisode(episode: episode).padding(Jetons.Espace.s) }
            .clipShape(.rect(cornerRadius: Jetons.Rayon.petit))
    }

    private var details: String {
        let date = taille == .compact ? nil : episode.diffusion
        return (episode.durees.prefix(1) + [date].compactMap { $0 } + episode.durees.dropFirst()).joined(separator: " · ")
    }

    @ViewBuilder private var actions: some View {
        Button(episode.positionS > 0 ? String(localized: "episode.reprendre", defaultValue: "Reprendre") : String(localized: "Lire"), systemImage: "play", action: lire)
        Button(episode.vu ? "Marquer non vu" : "Marquer vu", systemImage: episode.vu ? "eye.slash" : "eye", action: marquer)
        if cache { Button("Révéler", systemImage: "text.viewfinder") { revele = true } }
    }
}
