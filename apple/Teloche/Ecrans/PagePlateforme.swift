// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Logo d'une plateforme : celui d'un pack importé (Réglages › Logos) d'abord, sinon celui de
/// TMDB, sinon son nom.
struct LogoPlateformeVue: View {
    let nom: String
    @Environment(Modele.self) private var modele

    var body: some View {
        if let id = LogoPlateforme.identifiant(nom),
           let logo = LogoPlateforme.image(modele.fichierPack(id), version: modele.versionLogos) {
            logo.resizable().scaledToFit()
        } else if let adresse = modele.logosPlateformes[nom].flatMap(URL.init(string:)) {
            AsyncImage(url: adresse) { image in
                image.resizable().scaledToFit().clipShape(.rect(cornerRadius: Jetons.Rayon.carte / 2))
            } placeholder: {
                ProgressView().controlSize(.small)
            }
        } else {
            Text(nom)
                .font(.system(.headline, design: .rounded, weight: .bold))
                .multilineTextAlignment(.center)
                .lineLimit(2)
                .minimumScaleFactor(0.7)
        }
    }
}

/// Carrousel « à la une » des films : une fiche après l'autre, la suivante préparée à l'avance.
struct CarrouselFilms: View {
    let vedettes: [Film]
    @Environment(Modele.self) private var modele

    var body: some View {
        Carrousel(vedettes: vedettes) { _ = await modele.chargerFiche($0) } vue: { film, avancer in
            FicheFilmVue(film: film, vedette: true, avancer: avancer)
        }
    }
}

/// Page d'une plateforme (variante « hybride »), ouverte en pleine page depuis sa tuile. Aperçu : carrousel
/// (50 films et plus), rangées sans doublons, décennies. Un filtre, « Voir tout » ou « Tout le
/// catalogue » passent à la grille filtrée ; moins de 12 films, grille seule.
struct EcranPlateforme: View {
    let plateforme: RangeeFilms
    let retour: () -> Void
    @Environment(Modele.self) private var modele
    @State private var page: PagePlateforme?
    @State private var genres: [RangeeFilms] = []
    @State private var filtres: FiltresPlateforme
    @State private var grille = false
    @State private var echec = false
    @State private var essai = 0

    init(plateforme: RangeeFilms, retour: @escaping () -> Void) {
        (self.plateforme, self.retour) = (plateforme, retour)
        _filtres = State(initialValue: .depart(plateforme.nom))
    }

    private var enGrille: Bool {
        grille || (page.map { $0.nombre < 12 } ?? false) || filtres != .depart(plateforme.nom)
    }

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: Jetons.Espace.l) {
                EntetePlateforme(nom: plateforme.nom, nombre: page?.nombre ?? plateforme.nombre, unite: .film, retour: retour)
                BarreFiltresPlateforme(filtres: $filtres, genres: genres, decennies: page?.decennies ?? [], unite: .film,
                                       apercu: apercuPossible)
                if let page {
                    if enGrille {
                        CollectionFilms(rayon: .filtres(filtres)).id(filtres)
                    } else {
                        apercu(page)
                    }
                }
                Text("Disponibilité : JustWatch via TMDB · lecture depuis votre source")
                    .font(.caption).foregroundStyle(.secondary)
            }.padding()
        }
        .overlay {
            if page == nil {
                if echec {
                    ContentUnavailableView {
                        Label("Page indisponible", systemImage: "exclamationmark.triangle")
                    } description: {
                        Text("Le catalogue n’a pas pu être lu.")
                    } actions: {
                        Button("Réessayer") { echec = false; essai += 1 }
                    }
                } else { ProgressView() }
            }
        }
        .task(id: [modele.revisionFilms, essai]) {
            let coeur = modele.coeur, nom = plateforme.nom
            let valeurs = try? await Task.detached {
                try (coeur.pagePlateforme(plateforme: nom), coeur.genresPlateforme(plateforme: nom))
            }.value
            guard !Task.isCancelled else { return }
            guard let valeurs else { echec = page == nil; return }
            (page, genres) = valeurs
            modele.reconnaitre(valeurs.0.vedettes)
        }
    }

    /// Retour à l'aperçu, depuis la grille d'une plateforme assez fournie pour en avoir un.
    private var apercuPossible: (() -> Void)? {
        guard enGrille, let page, page.nombre >= 12 else { return nil }
        return {
            filtres = .depart(plateforme.nom)
            grille = false
        }
    }

    @ViewBuilder private func apercu(_ page: PagePlateforme) -> some View {
        if !page.vedettes.isEmpty { CarrouselFilms(vedettes: page.vedettes) }
        ForEach(page.rangees, id: \.titre) { r in
            CollectionFilms(rayon: .filtres(r.voirTout), horizontal: true, fournis: r.films) {
                HStack {
                    Text(traduit(r.titre)).font(.title2.bold())
                    Spacer()
                    Button("Voir tout ›") { filtres = r.voirTout; grille = true }.buttonStyle(.borderless)
                }
            }.id(r.films.map(\.id))
        }
        PiedPlateforme(decennies: page.decennies, nombre: page.nombre, unite: .film,
                       choisir: { filtres.decennie = $0 }, tout: { grille = true })
    }
}
