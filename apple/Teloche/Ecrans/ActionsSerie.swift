// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Boutons de la fiche d'une série : lire, ma liste, vu, audio et qualité. Sur iPhone, le bouton
/// principal prend la largeur et les autres deviennent des icônes légendées.
struct ActionsSerie: View {
    let fiche: FicheSerie
    let versions: [VersionSerie]
    let lire: (Episode) -> Void
    let choisir: (VersionSerie) -> Void
    let marquer: (Bool) -> Void
    @Environment(\.horizontalSizeClass) private var taille
    @State private var confirmer = false

    /// Tout vu : le bouton propose de revoir depuis le début, sans rien effacer.
    private var principal: (titre: String, episode: Episode)? {
        if let e = fiche.suivant { return (e.action, e) }
        return fiche.saisons.first?.episodes.first.map { (String(localized: "Revoir \($0.code)"), $0) }
    }
    private var toutVu: Bool { fiche.suivant == nil && !fiche.saisons.isEmpty }
    private var version: VersionSerie? {
        versions.first { $0.source == fiche.serie.source && $0.seriesId == fiche.serie.seriesId }
    }

    var body: some View {
        Group {
            if taille == .compact {
                boutonPrincipal.frame(maxWidth: .infinity)
                HStack(alignment: .top) { autres }
                    .labelStyle(LegendeSousIcone())
                    .buttonStyle(.plain)
                    .menuStyle(.button)
                    .frame(maxWidth: .infinity)
            } else {
                HStack {
                    boutonPrincipal
                    autres.buttonStyle(.bordered)
                }
            }
        }
        .confirmationDialog("Oublier toute la progression de cette série ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Marquer non vue", role: .destructive) { marquer(false) }
        }
    }

    @ViewBuilder private var boutonPrincipal: some View {
        if let principal {
            Button { lire(principal.episode) } label: {
                Label(principal.titre, systemImage: "play.fill").frame(maxWidth: taille == .compact ? .infinity : nil)
            }
            .boutonPrincipal()
            .controlSize(taille == .compact ? .large : .regular)
        }
    }

    @ViewBuilder private var autres: some View {
        BoutonMaListe(fiche: fiche)
        Button(toutVu ? "Marquer non vue" : "Marquer vue", systemImage: toutVu ? "eye.slash" : "eye") {
            if toutVu { confirmer = true } else { marquer(true) }
        }
        if let version {
            let langues = versions.reduce(into: [String?]()) { if !$0.contains($1.langue) { $0.append($1.langue) } }
            if langues.count > 1 {
                Menu(FicheFilmVue.langue(version.langue), systemImage: "speaker.wave.2") {
                    ForEach(langues, id: \.self) { l in
                        Button(FicheFilmVue.langue(l)) { if let v = versions.first(where: { $0.langue == l }) { choisir(v) } }
                    }
                }
            }
            let memes = versions.filter { $0.langue == version.langue }
            if memes.count > 1 {
                Menu(version.libelleQualite, systemImage: "tv") {
                    ForEach(memes, id: \.self) { v in Button(v.libelleQualite) { choisir(v) } }
                }
            }
        }
    }
}

struct BoutonMaListe: View {
    let fiche: FicheSerie
    @Environment(Modele.self) private var modele

    var body: some View {
        Button(fiche.favori ? "Dans ma liste" : "Ma liste", systemImage: fiche.favori ? "checkmark" : "plus", action: basculer)
            .accessibilityHint(fiche.favori ? "Retire la série de ma liste" : "Ajoute la série à ma liste")
    }

    private func basculer() {
        let s = fiche.serie, favorite = !fiche.favori
        modele.suivre { try $0.definirSerieFavorite(source: s.source, seriesId: s.seriesId, favorite: favorite) }
    }
}

extension VersionSerie {
    /// « 1080p », « 4K annoncée », avec le nombre d'épisodes pour distinguer deux entrées pareilles.
    var libelleQualite: String {
        let qualite = qualite.map { hauteur == nil ? String(localized: "\($0) annoncée") : $0 } ?? String(localized: "Qualité inconnue")
        return qualite + (episodes.map { " · " + String(localized: "\(Int($0)) épisodes") } ?? "")
    }
}

/// Icône au-dessus de son nom (boutons de la fiche sur iPhone).
struct LegendeSousIcone: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        VStack(spacing: Jetons.Espace.xs) {
            configuration.icon.font(.title3).frame(height: Jetons.Espace.l)
            configuration.title.font(.caption).lineLimit(2).multilineTextAlignment(.center)
        }
        .frame(maxWidth: .infinity)
        .contentShape(.rect)
    }
}
