// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Page d'une plateforme côté séries : même construction que pour les films (`EcranPlateforme`).
struct EcranPlateformeSeries: View {
    let plateforme: RangeeFilms
    let retour: () -> Void
    @Environment(Modele.self) private var modele
    @State private var page: PagePlateformeSeries?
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
                EntetePlateforme(nom: plateforme.nom, nombre: page?.nombre ?? plateforme.nombre, unite: .serie, retour: retour)
                BarreFiltresPlateforme(filtres: $filtres, genres: genres, decennies: page?.decennies ?? [], unite: .serie,
                                       apercu: apercuPossible)
                if let page {
                    if enGrille {
                        CollectionSeries(rayon: .filtres(filtres)).id(filtres)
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
        .task(id: [modele.revisionSeries, essai]) { await charger() }
    }

    private func charger() async {
        let coeur = modele.coeur, nom = plateforme.nom
        let valeurs = try? await Task.detached {
            try (coeur.pagePlateformeSeries(plateforme: nom), coeur.genresPlateformeSeries(plateforme: nom))
        }.value
        guard !Task.isCancelled else { return }
        guard let valeurs else { echec = page == nil; return }
        (page, genres) = valeurs
        modele.reconnaitre(valeurs.0.vedettes)
    }

    /// Retour à l'aperçu, depuis la grille d'une plateforme assez fournie pour en avoir un.
    private var apercuPossible: (() -> Void)? {
        guard enGrille, let page, page.nombre >= 12 else { return nil }
        return {
            filtres = .depart(plateforme.nom)
            grille = false
        }
    }

    @ViewBuilder private func apercu(_ page: PagePlateformeSeries) -> some View {
        if !page.vedettes.isEmpty { CarrouselSeries(vedettes: page.vedettes) }
        ForEach(page.rangees, id: \.titre) { r in
            CollectionSeries(rayon: .filtres(r.voirTout), horizontal: true, fournies: r.series) {
                HStack {
                    Text(traduit(r.titre)).font(.title2.bold())
                    Spacer()
                    Button("Voir tout ›") { filtres = r.voirTout; grille = true }.buttonStyle(.borderless)
                }
            }.id(r.series.map(\.id))
        }
        PiedPlateforme(decennies: page.decennies, nombre: page.nombre, unite: .serie,
                       choisir: { filtres.decennie = $0 }, tout: { grille = true })
    }
}

/// Carrousel des séries. Rien n'est demandé au fournisseur : images et résumé de TMDB, épisode à voir
/// si la fiche a déjà été lue.
struct CarrouselSeries: View {
    let vedettes: [Serie]
    @Environment(Modele.self) private var modele

    var body: some View {
        Carrousel(vedettes: vedettes) { serie in
            let m = await modele.medias(serie)
            await AfficheFilm.precharger([m?.fonds.first ?? serie.affiche, m?.logo])
        } vue: { serie, avancer in
            VedetteSerie(serie: serie, avancer: avancer)
        }
    }
}

private struct VedetteSerie: View {
    let serie: Serie
    let avancer: (() -> Void)?
    @Environment(Modele.self) private var modele
    @Environment(\.scenePhase) private var phase
    @State private var medias: MediasFilm?
    /// Copie de l'appareil, si la fiche a déjà été lue : permet de lire sans passer par la fiche.
    @State private var fiche: FicheSerie?
    @State private var lecture: Episode?
    @State private var pret = false
    @State private var details = false

    var body: some View {
        VStack(alignment: .leading, spacing: Jetons.Espace.s) {
            Spacer(minLength: Jetons.Espace.xxl)
            if pret {
                AfficheFilm(adresse: medias?.logo, titreDeRepli: medias?.titre ?? serie.titre)
                    .accessibilityAddTraits(.isHeader)
                Text(serie.descriptionCourte).font(.subheadline)
                if let resume = medias?.resume, !resume.isEmpty {
                    Text(resume).lineLimit(3).frame(maxWidth: 530, alignment: .leading)
                }
                HStack {
                    if let fiche, let suivant = fiche.suivant {
                        Button(suivant.action, systemImage: "play.fill") { lecture = suivant }
                            .boutonPrincipal()
                            .fixedSize()
                        // iPhone : ces deux boutons gardent seulement leur icône si les textes ne tiennent pas.
                        ViewThatFits(in: .horizontal) {
                            HStack { secondaires(fiche) }
                            HStack { secondaires(fiche) }.labelStyle(.iconOnly)
                        }
                    } else {
                        Button("Voir les épisodes", systemImage: "list.and.film") { details = true }
                            .boutonPrincipal()
                    }
                }.buttonStyle(.bordered)
            } else {
                ProgressView().frame(maxWidth: .infinity, minHeight: 200)
            }
        }
        .foregroundStyle(Jetons.Couleur.texte)
        .padding()
        .frame(maxWidth: .infinity, minHeight: 420, alignment: .bottomLeading)
        .background { FondFiche(adresse: pret ? medias?.fonds.first ?? medias?.affiche ?? serie.affiche : nil) }
        .clipShape(.rect(cornerRadius: Jetons.Rayon.carte))
        .task(id: serie.id) {
            medias = await modele.medias(serie)
            pret = !Task.isCancelled
        }
        .task(id: modele.revisionSeries) {
            fiche = try? modele.coeur.ficheSerieGardee(source: serie.source, seriesId: serie.seriesId)
        }
        .task(id: defile) {
            guard defile, let avancer else { return }
            do { try await Task.sleep(for: .seconds(7)) } catch { return }
            avancer()
        }
        .sheet(isPresented: $details) { NavigationStack { FicheSerieVue(serie: serie) } }
        .lecteurVideo(Binding(get: { lecture.map { .episode(fiche?.serie ?? serie, $0) } }, set: { if $0 == nil { lecture = nil } }),
                      tmdb: serie.tmdb)
    }

    @ViewBuilder private func secondaires(_ fiche: FicheSerie) -> some View {
        BoutonMaListe(fiche: fiche)
        Button("Infos", systemImage: "info.circle") { details = true }
    }

    private var defile: Bool { phase == .active && !details && lecture == nil && avancer != nil }
}

extension Modele {
    /// Images, résumé et casting TMDB d'une série reconnue ; `nil` sans clé ou sans numéro.
    func medias(_ serie: Serie) async -> MediasFilm? {
        guard let tmdb = serie.tmdb, let cle = Trousseau.cleTmdb else { return nil }
        return try? await coeur.mediasSerie(tmdb: tmdb, cleTmdb: cle, langue: Self.langueTmdb)
    }
}
