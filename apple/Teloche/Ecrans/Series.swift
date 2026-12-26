// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

enum RayonSeries: Hashable, Sendable {
    case favoris, nouveautes, genre(String), recherche(String)
    /// Grille filtrée d'une plateforme.
    case filtres(FiltresPlateforme)

    var recherche: Bool {
        if case .recherche = self { true } else { false }
    }

    var titre: String {
        switch self {
        case .favoris: String(localized: "Ma liste")
        case .nouveautes: String(localized: "Nouveautés")
        case .genre(let nom): traduit(nom)
        case .filtres(let f): f.genre.map(traduit) ?? f.plateforme
        case .recherche: String(localized: "Séries")
        }
    }

    func charger(_ coeur: Coeur, limite: UInt32) throws -> [Serie] {
        switch self {
        case .favoris: try coeur.seriesFavorites(limite: limite)
        case .nouveautes: try coeur.series(filtre: .nouveautes, limite: limite)
        case .genre(let nom): try coeur.series(filtre: .genre(nom: nom), limite: limite)
        case .filtres(let f): try coeur.seriesPlateforme(filtres: f, limite: limite)
        case .recherche(let texte): try coeur.chercherSeries(texte: texte, limite: limite)
        }
    }
}

/// Page Séries : même construction que les Films, avec
/// « À suivre » en plus. Le carrousel n'est que sur le Mac ; l'iPhone va droit à Reprendre.
struct VitrineSeries: View {
    @Environment(Modele.self) private var modele
    @State private var vedettes: [Serie] = []
    @State private var genres: [RangeeFilms] = []
    @State private var plateformes: [RangeeFilms] = []
    @State private var recherche = ""
    /// Plateforme ouverte en pleine page, à la place de la vitrine.
    @State private var ouverte: RangeeFilms?
    @State private var charge = false
    /// Erreur de lecture, ou raison donnée par la dernière actualisation.
    @State private var raison: String?
    @State private var catalogue = false

    var body: some View {
        if let ouverte {
            EcranPlateformeSeries(plateforme: ouverte) { self.ouverte = nil }
        } else {
            vitrine
        }
    }

    private var vitrine: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: Jetons.Espace.l) {
                Text("Séries").font(.largeTitle.bold())
                #if os(iOS)
                SelecteurCatalogue()
                #endif
                if !recherche.isEmpty {
                    CollectionSeries(rayon: .recherche(recherche)).id(recherche)
                } else if !vedettes.isEmpty {
                    #if os(macOS)
                    CarrouselSeries(vedettes: vedettes)
                    #endif
                    RangeeEpisodes(enCours: true)
                    RangeeEpisodes(enCours: false)
                    RappelCleTmdb()
                    if !plateformes.isEmpty { TuilesPlateformes(plateformes: plateformes, unite: .serie) { ouverte = $0 } }
                    RangeeAffichesSeries(rayon: .favoris)
                    RangeeAffichesSeries(rayon: .nouveautes)
                    ForEach(genres, id: \.nom) { genre in
                        RangeeAffichesSeries(rayon: .genre(genre.nom), nombre: genre.nombre)
                    }
                    Button("Parcourir tout le catalogue", systemImage: "square.grid.2x2") { catalogue = true }
                        .boutonPrincipal()
                }
            }.padding()
        }
        .overlay {
            if recherche.isEmpty, vedettes.isEmpty {
                if charge { CatalogueVide(unite: .serie, raison: raison) } else { ProgressView() }
            }
        }
        #if os(iOS)
        .searchable(text: $recherche, prompt: "Rechercher une série")
        #endif
        .sheet(isPresented: $catalogue) { CatalogueSeries(rayon: .nouveautes, titre: String(localized: "Toutes les séries")) }
        .task(id: RevisionCatalogue(modele, series: true)) { await charger() }
    }

    private func charger() async {
        let coeur = modele.coeur
        do {
            let valeurs = try await Task.detached {
                try (coeur.series(filtre: .nouveautes, limite: 5), coeur.genresSeries(), coeur.plateformesSeries(), coeur.echecsCatalogue(series: true))
            }.value
            guard !Task.isCancelled else { return }
            (vedettes, genres, plateformes) = (valeurs.0, valeurs.1, valeurs.2)
            raison = valeurs.3.isEmpty ? nil : String(localized: "Séries non reçues. ") + valeurs.3.map(traduit).joined(separator: "\n")
            modele.reconnaitre(vedettes)
        } catch { raison = Modele.texte(error) }
        charge = true
    }
}

/// Séries du Salon : reprendre et à suivre, rien si aucune série n'est commencée.
struct SalonSeries: View {
    var body: some View {
        RangeeEpisodes(enCours: true, titre: String(localized: "Séries à reprendre"))
        RangeeEpisodes(enCours: false, titre: String(localized: "Séries à suivre"))
        RangeeAffichesSeries(rayon: .nouveautes, titre: String(localized: "Nouvelles séries"))
    }
}

struct RangeeAffichesSeries: View {
    let rayon: RayonSeries
    var titre: String?
    var nombre: UInt32?
    @State private var tout = false

    var body: some View {
        CollectionSeries(rayon: rayon, horizontal: true) {
            HStack {
                Text(titre ?? rayon.titre).font(.title2.bold())
                Spacer()
                Button(nombre.map { "\(UniteCatalogue.serie.compte($0)) ›" } ?? "Voir tout ›") { tout = true }
                    .buttonStyle(.borderless)
            }
        }
        .sheet(isPresented: $tout) { CatalogueSeries(rayon: rayon, titre: titre) }
    }
}

struct CatalogueSeries: View {
    let rayon: RayonSeries
    var titre: String?
    @Environment(\.dismiss) private var fermer

    var body: some View {
        NavigationStack {
            ScrollView { CollectionSeries(rayon: rayon).padding() }
                .background(Jetons.Couleur.fond)
                .navigationTitle(titre ?? rayon.titre)
                .toolbar { Button("Fermer") { fermer() } }
        }
        #if os(macOS)
        .frame(minWidth: 650, minHeight: 520)
        #endif
    }
}

struct CollectionSeries<Entete: View>: View {
    let rayon: RayonSeries
    var horizontal = false
    var exclure: Serie?
    /// Séries déjà choisies (rangées de la page d'une plateforme) : rien à charger.
    var fournies: [Serie]?
    @ViewBuilder var entete: () -> Entete
    @Environment(Modele.self) private var modele

    var body: some View {
        CollectionAffiches(unite: .serie, horizontal: horizontal, fournis: fournies, attendre: rayon.recherche) { [rayon, coeur = modele.coeur] in
            try rayon.charger(coeur, limite: $0)
        } garder: { autre in
            guard let exclure else { return true }
            return autre.id != exclure.id && (exclure.tmdb == nil || autre.tmdb != exclure.tmdb)
        } reconnaitre: {
            modele.reconnaitre($0)
        } entete: {
            entete()
        } carte: { serie in
            CarteSerie(serie: serie).frame(width: horizontal ? 128 : nil)
        } menu: { _ in
        } fiche: { serie in
            FicheSerieVue(serie: serie)
        }
    }
}

extension CollectionSeries where Entete == EmptyView {
    init(rayon: RayonSeries) { self.init(rayon: rayon) { EmptyView() } }
}

struct SeriesProches: View {
    let serie: Serie

    var body: some View {
        if let genre = serie.genre, !genre.isEmpty {
            CollectionSeries(rayon: .genre(genre), horizontal: true, exclure: serie) {
                Text("Dans le même genre").font(.title2.bold())
            }
        }
    }
}

private struct CarteSerie: View {
    let serie: Serie
    @Environment(Modele.self) private var modele
    /// Affiche TMDB quand celle du fournisseur manque ou ne se charge pas.
    @State private var secours: String?

    var body: some View {
        VStack(alignment: .leading) {
            AfficheFilm(adresse: secours ?? serie.affiche, echec: chercherAffiche)
                .aspectRatio(2.0 / 3, contentMode: .fit)
                .overlay(alignment: .topTrailing) {
                    if let note = serie.note, note > 0 { NoteAffiche(note: note) }
                }
                .foregroundStyle(Jetons.Couleur.texte)
                .clipShape(.rect(cornerRadius: Jetons.Rayon.moyen))
            Text(serie.titre).font(.headline).lineLimit(2, reservesSpace: true)
        }
    }

    private func chercherAffiche() {
        guard secours == nil, let tmdb = serie.tmdb, let cle = Trousseau.cleTmdb else { return }
        Task { [coeur = modele.coeur] in
            secours = try? await coeur.mediasSerie(tmdb: tmdb, cleTmdb: cle, langue: Modele.langueTmdb).affiche
        }
    }
}
