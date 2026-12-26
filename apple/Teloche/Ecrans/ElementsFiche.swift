// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Morceaux communs aux fiches de film et de série.

/// Fond d'une fiche, assombri en bas et à gauche pour que le texte se lise.
struct FondFiche: View {
    let adresse: String?

    var body: some View {
        AfficheFilm(adresse: adresse, fondu: true)
            .overlay(LinearGradient(colors: [.clear, Jetons.Couleur.fond.opacity(0.75), Jetons.Couleur.fond],
                                    startPoint: .top, endPoint: .bottom))
            .overlay(LinearGradient(colors: [Jetons.Couleur.fond.opacity(0.55), .clear],
                                    startPoint: .leading, endPoint: .trailing))
    }
}

struct CastingVue: View {
    let artistes: [Acteur]

    var body: some View {
        VStack(alignment: .leading) {
            Text("Casting").font(.title2.bold())
            ScrollView(.horizontal) {
                LazyHStack(alignment: .top, spacing: Jetons.Espace.m) {
                    ForEach(artistes.indices, id: \.self) { i in
                        let artiste = artistes[i]
                        VStack {
                            if let photo = artiste.photo {
                                AfficheFilm(adresse: photo)
                                    .frame(width: Jetons.Espace.xxl, height: Jetons.Espace.xxl)
                                    .clipShape(Circle())
                            }
                            Text(artiste.nom).font(.headline)
                            if let role = artiste.role { Text(role).font(.caption).foregroundStyle(.secondary) }
                        }.frame(width: 120)
                    }
                }
            }.scrollIndicators(.hidden)
        }
    }
}

struct NotesVue: View {
    let notes: NotesFilm

    var body: some View {
        HStack {
            if let n = notes.tmdb, (notes.tmdbVotes ?? 0) > 0 {
                Text("TMDB \(n, format: .number.precision(.fractionLength(1)))")
            }
            if let n = notes.imdb { Text("IMDb \(n, format: .number.precision(.fractionLength(1)))") }
            if let id = notes.imdbId, let lien = URL(string: "https://www.imdb.com/title/\(id)/") {
                Link("Voir sur IMDb", destination: lien)
            }
        }
    }
}
