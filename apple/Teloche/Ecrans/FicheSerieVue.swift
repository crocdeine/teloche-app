// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Fiche d'une série : le bouton principal va droit à
/// l'épisode à voir, puis une saison à la fois, épisodes en liste.
struct FicheSerieVue: View {
    let serie: Serie
    @Environment(Modele.self) private var modele
    @Environment(\.dismiss) private var fermer
    @Environment(\.horizontalSizeClass) private var taille
    /// Entrée du fournisseur affichée : celle choisie dans Audio ou Qualité, sinon `serie`.
    @State private var entree: Serie?
    @State private var fiche: FicheSerie?
    @State private var medias: MediasFilm?
    @State private var notes: NotesFilm?
    @State private var versions: [VersionSerie] = []
    /// Saison choisie ; `nil` : celle de l'épisode à voir.
    @State private var saison: UInt32?
    @State private var episodes: [Episode] = []
    /// Numéros de cette saison que le fournisseur n'a pas.
    @State private var manquants: [UInt32] = []
    @State private var actualite: ActualiteSerie?
    @State private var rappel: Rappel?
    @State private var montreRappel = false
    @State private var cacher = false
    @State private var lecture: Episode?
    /// Raison donnée par le cœur quand la fiche n'arrive pas (masquée, sans identifiant).
    @State private var raison: String?
    @State private var pret = false

    private var actuelle: Serie { entree ?? serie }
    private var saisonVue: Saison? {
        guard let fiche else { return nil }
        let numero = saison ?? fiche.suivant?.saison
        return fiche.saisons.first { $0.numero == numero } ?? fiche.saisons.first
    }

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: Jetons.Espace.m) {
                entete
                if let fiche, let saisonVue {
                    EnteteSaison(saisons: fiche.saisons, saison: saisonVue, choisir: { saison = $0 },
                                 marquer: { marquer(saison: saisonVue.numero, vu: $0) })
                        .padding(.horizontal)
                    ManquesVue(episodes: manquants, saisons: actualite?.saisonsManquantes ?? []).padding(.horizontal)
                    if episodes.isEmpty {
                        ProgressView().frame(maxWidth: .infinity)
                    }
                    ForEach(episodes) { episode in
                        LigneEpisode(episode: episode, enAvant: episode.id == fiche.suivant?.id, cacher: cacher,
                                     lire: { lecture = episode },
                                     marquer: { marquer(saison: episode.saison, numero: episode.numero, vu: !episode.vu) })
                            .padding(.horizontal, Jetons.Espace.s)
                    }
                } else if let raison {
                    Text("Épisodes indisponibles : \(raison)").foregroundStyle(.secondary).padding(.horizontal)
                } else if fiche != nil {
                    Text("Aucun épisode dans cette source.").foregroundStyle(.secondary).padding(.horizontal)
                } else if pret {
                    ProgressView().frame(maxWidth: .infinity) // autre version choisie, fiche en route
                }
                if let artistes = medias?.acteurs, !artistes.isEmpty {
                    CastingVue(artistes: artistes).padding(.horizontal)
                } else if let noms = fiche?.acteurs, !noms.isEmpty {
                    Text("Avec \(noms)").padding(.horizontal)
                }
                if pret { SeriesProches(serie: fiche?.serie ?? serie).padding(.horizontal) }
            }.padding(.bottom)
        }
        .background(Jetons.Couleur.fond)
        .foregroundStyle(Jetons.Couleur.texte)
        .toolbar { Button("Fermer") { fermer() } }
        #if os(macOS)
        .frame(minWidth: 760, idealWidth: 900, minHeight: 600, idealHeight: 760)
        #endif
        .task(id: actuelle.id) { await charger() }
        .task(id: CleSaison(fiche: fiche, saison: saisonVue?.numero)) { await chargerSaison() }
        .task(id: CleComplements(serie: fiche?.serie.id, revision: modele.revisionSeries)) { await chargerComplements() }
        .onChange(of: modele.revisionSeries, relire)
        .sheet(isPresented: $montreRappel) {
            if let rappel {
                NavigationStack { RappelVue(titre: medias?.titre ?? serie.titre, rappel: rappel, suivant: fiche?.suivant) { lecture = $0 } }
            }
        }
        .lecteurVideo(Binding(get: { lecture.map { .episode(fiche?.serie ?? actuelle, $0) } }, set: { if $0 == nil { lecture = nil } }),
                      tmdb: serie.tmdb, fin: relire)
    }

    private var entete: some View {
        VStack(alignment: .leading, spacing: Jetons.Espace.s) {
            Spacer(minLength: Jetons.Espace.xxl)
            if pret {
                AfficheFilm(adresse: medias?.logo, titreDeRepli: medias?.titre ?? serie.titre)
                    .accessibilityAddTraits(.isHeader)
                Text(description).font(.subheadline)
                if let date = actualite?.prochainLe.flatMap(Episode.dateLongue) {
                    Label("Prochain épisode diffusé le \(date)", systemImage: "calendar").font(.subheadline)
                }
                if let notes { NotesVue(notes: notes).font(.subheadline) }
                if taille != .compact { resume }
                if let fiche {
                    ActionsSerie(fiche: fiche, versions: versions, lire: { lecture = $0 }, choisir: choisir,
                                 marquer: { marquer(vu: $0) })
                }
                if rappel != nil {
                    Button("Où en étais-je ?", systemImage: "clock.arrow.circlepath") { montreRappel = true }.buttonStyle(.bordered)
                }
                if taille == .compact { resume } // iPhone : le bouton de lecture d'abord
                if let cle = medias?.bandesAnnonces.first?.youtube, let url = FicheFilmVue.youtube(cle) {
                    Link(destination: url) { Label("Bande-annonce", systemImage: "play.rectangle") }
                        .buttonStyle(.bordered)
                }
            } else {
                ProgressView().frame(maxWidth: .infinity, minHeight: 200)
            }
        }
        .padding()
        .frame(maxWidth: .infinity, minHeight: 420, alignment: .bottomLeading)
        .background { FondFiche(adresse: pret ? medias?.fonds.first ?? medias?.affiche ?? serie.affiche : nil) }
    }

    @ViewBuilder private var resume: some View {
        if let texte = medias?.resume ?? fiche?.resume, !texte.isEmpty {
            Text(texte).frame(maxWidth: 530, alignment: .leading)
        }
    }

    /// « 2023 · 3 saisons · 22 épisodes · Policier » (les spéciaux ne comptent pas).
    private var description: String {
        let saisons = (fiche?.saisons ?? []).filter { $0.numero > 0 }
        let nombre = saisons.reduce(0) { $0 + $1.episodes.count }
        return [(fiche?.serie.annee ?? serie.annee).map(String.init),
                saisons.isEmpty ? nil : String(localized: "\(saisons.count) saisons"),
                nombre == 0 ? nil : String(localized: "\(nombre) épisodes"),
                (fiche?.serie.genre ?? serie.genre).map(traduit)].compactMap { $0 }.joined(separator: " · ")
    }

    private func charger() async {
        let e = actuelle
        relire()
        relireVersions()
        await chargerMedias()
        // La copie gardée s'affiche sans attendre le fournisseur, qui peut être lent.
        if fiche != nil { pret = true }
        do {
            let (_, acces) = try modele.acces(e.source)
            let lue = try await modele.coeur.ficheSerie(source: e.source, seriesId: e.seriesId, identifiants: acces)
            guard !Task.isCancelled else { return }
            (fiche, raison) = (lue, nil)
        } catch {
            guard !Task.isCancelled else { return }
            raison = Modele.texte(error)
            JournalDebug.noter("Fiche série \(e.seriesId) : \(error.localizedDescription)")
        }
        relireVersions()
        await chargerMedias()
        if !Task.isCancelled { pret = true }
    }

    private func relireVersions() {
        versions = (try? modele.coeur.versionsSerie(source: actuelle.source, seriesId: actuelle.seriesId)) ?? []
    }

    /// Images, casting et notes TMDB, dès que le numéro est connu ; une seule fois.
    private func chargerMedias() async {
        guard medias == nil, let tmdb = fiche?.serie.tmdb ?? serie.tmdb, let cle = Trousseau.cleTmdb else { return }
        async let images = try? modele.coeur.mediasSerie(tmdb: tmdb, cleTmdb: cle, langue: Modele.langueTmdb)
        async let valeurs = try? modele.coeur.notesFilm(tmdb: tmdb, serie: true, cleTmdb: cle)
        let (m, n) = await (images, valeurs)
        guard !Task.isCancelled else { return }
        (medias, notes) = (m, n)
    }

    /// Prochaine diffusion, saisons absentes et rappel ; tout est facultatif, une panne ne se voit pas.
    private func chargerComplements() async {
        guard let s = fiche?.serie else { return }
        let tmdb = s.tmdb ?? serie.tmdb, cle = Trousseau.cleTmdb
        let r = try? await modele.coeur.rappelSerie(source: s.source, seriesId: s.seriesId, tmdb: tmdb, cleTmdb: cle, langue: Modele.langueTmdb)
        guard !Task.isCancelled else { return }
        rappel = r ?? nil
        guard let tmdb, let cle else { return }
        let a = try? await modele.coeur.actualiteSerie(source: s.source, seriesId: s.seriesId, tmdb: tmdb, cleTmdb: cle, langue: Modele.langueTmdb)
        if !Task.isCancelled { actualite = a }
    }

    /// Relit la copie de l'appareil : vu, positions, favori, épisode suivant.
    private func relire() {
        let e = actuelle
        if let gardee = try? modele.coeur.ficheSerieGardee(source: e.source, seriesId: e.seriesId) { fiche = gardee }
        cacher = (try? modele.coeur.antiDivulgachage()) ?? false
    }

    /// Épisodes de la saison, avec titres et images TMDB quand la saison est découpée pareil.
    private func chargerSaison() async {
        guard let saisonVue else { return }
        // Changement de saison : ne pas laisser les épisodes de l'autre à l'écran.
        if episodes.first?.saison != saisonVue.numero { (episodes, manquants) = ([], []) }
        var l = saisonVue.episodes, absents: [UInt32] = []
        if let tmdb = fiche?.serie.tmdb ?? serie.tmdb, let cle = Trousseau.cleTmdb {
            let e = actuelle
            let complets = try? await modele.coeur.saisonCompletee(source: e.source, seriesId: e.seriesId, saison: saisonVue.numero,
                                                                   tmdb: tmdb, cleTmdb: cle, langue: Modele.langueTmdb)
            if let complets, !complets.episodes.isEmpty { (l, absents) = (complets.episodes, complets.manquants) }
        }
        guard !Task.isCancelled else { return }
        (episodes, manquants) = (l, absents)
    }

    private func choisir(_ v: VersionSerie) {
        var autre = serie
        (autre.source, autre.seriesId) = (v.source, v.seriesId)
        (entree, fiche, episodes, raison) = (autre, nil, [], nil)
        (manquants, actualite, rappel) = ([], nil, nil)
    }

    private func marquer(saison: UInt32? = nil, numero: UInt32? = nil, vu: Bool) {
        let e = actuelle
        modele.suivre { try $0.marquerEpisodesVus(source: e.source, seriesId: e.seriesId, saison: saison, numero: numero, vu: vu) }
    }

    private struct CleComplements: Equatable {
        let serie: String?
        let revision: Int
    }

    private struct CleSaison: Equatable {
        let fiche: FicheSerie?
        let saison: UInt32?
    }
}
