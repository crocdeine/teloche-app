// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(macOS)
import SwiftUI

/// Page de recherche du Mac : tous les résultats dans la
/// grande zone, avec un filtre par catégorie. Le champ reste en haut de la barre latérale.
struct PageRechercheMac: View {
    let texte: String
    let visible: Bool

    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @FocusState private var focus: String?
    @State private var resultats: ResultatsRecherche?
    /// `nil` : tout.
    @State private var choix: ResultatsRecherche.Categorie?
    @State private var grille: ChaineListe?

    private static let haut = "haut"
    /// Éléments montrés par catégorie dans « Tout ».
    private static let apercuChaines = 8
    private static let apercuProgrammes = 6
    private static let apercuAffiches = 12

    /// Ce qui oblige à chercher de nouveau.
    private struct Demande: Equatable {
        let texte: String
        let chaines: [ChaineListe]
        let films: RevisionCatalogue
        let series: RevisionCatalogue
    }

    var body: some View {
        ScrollViewReader { defilement in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: Jetons.Espace.l) {
                    if let resultats {
                        page(resultats, filtre: resultats.filtre(choix))
                    }
                }
                .padding(Jetons.Espace.l)
            }
            .overlay {
                if resultats == nil {
                    ProgressView()
                } else if resultats?.vide == true {
                    ContentUnavailableView("Aucun résultat", systemImage: "magnifyingglass",
                                           description: Text("Essayez avec un seul mot, ou une autre orthographe."))
                }
            }
            .onChange(of: choix) { defilement.scrollTo(Self.haut, anchor: .top) }
            .onChange(of: resultats?.texte) { defilement.scrollTo(Self.haut, anchor: .top) }
        }
        .background(Jetons.Couleur.fond)
        .sheet(item: $grille) { GrilleChaine(chaine: $0) }
        .task(id: Demande(texte: texte, chaines: modele.chaines, films: RevisionCatalogue(modele),
                          series: RevisionCatalogue(modele, series: true))) { await chercher() }
    }

    /// Attend la fin de la frappe ; les résultats précédents restent affichés jusqu'aux nouveaux.
    private func chercher() async {
        try? await Task.sleep(for: .milliseconds(250))
        guard !Task.isCancelled else { return }
        let (texte, chaines, coeur, maintenant) = (texte, modele.chaines, modele.coeur, GuideTV.maintenant())
        let trouves = await Task.detached { ResultatsRecherche.chercher(texte, chaines: chaines, coeur: coeur) }.value
        guard !Task.isCancelled else { return }
        // Sans attendre le guide ; les programmes s'ajoutent ensuite. Même texte : rien ne disparaît en attendant.
        if !trouves.vide, resultats?.texte != texte { resultats = trouves }
        let complets = await Task.detached { trouves.avecProgrammes(dans: chaines, coeur: coeur, maintenant: maintenant) }.value
        guard !Task.isCancelled else { return }
        resultats = complets
    }

    @ViewBuilder private func page(_ r: ResultatsRecherche, filtre: ResultatsRecherche.Categorie?) -> some View {
        Text("Résultats pour « \(r.texte) »").font(.largeTitle.bold())
            .accessibilityAddTraits(.isHeader)
            .id(Self.haut)
        if r.incomplet {
            Label("Une partie des résultats n’a pas pu être lue.", systemImage: "exclamationmark.triangle")
                .foregroundStyle(Jetons.Couleur.alerte)
        }
        if !r.vide {
            ScrollView(.horizontal) { // Fenêtre étroite : les pastilles défilent au lieu de se tasser.
                HStack(spacing: Jetons.Espace.s) {
                    pastille(String(localized: "Tout"), nil, choisie: filtre == nil)
                    ForEach(r.presentes, id: \.self) { pastille("\($0.titre) \(r.compte($0))", $0, choisie: filtre == $0) }
                }
            }
            .scrollIndicators(.hidden)
            ForEach(r.presentes.filter { filtre == nil || filtre == $0 }, id: \.self) { categorie in
                VStack(alignment: .leading, spacing: Jetons.Espace.m) {
                    section(categorie, r, entiere: filtre != nil)
                }
            }
        }
    }

    private func pastille(_ titre: String, _ valeur: ResultatsRecherche.Categorie?, choisie: Bool) -> some View {
        Button { choix = valeur } label: {
            Text(titre)
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(choisie ? Jetons.Couleur.fond : Jetons.Couleur.texte)
                .padding(.horizontal, Jetons.Espace.m)
                .frame(minHeight: 32)
                .background(choisie ? Jetons.Couleur.texte : Jetons.Couleur.surfaceElevee, in: .capsule)
                .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(choisie ? .isSelected : [])
    }

    @ViewBuilder private func section(_ categorie: ResultatsRecherche.Categorie, _ r: ResultatsRecherche, entiere: Bool) -> some View {
        switch categorie {
        case .chaines:
            let chaines = entiere ? r.chaines : Array(r.chaines.prefix(Self.apercuChaines))
            entete(categorie, r, lien: chaines.count < r.chaines.count)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 220), spacing: Jetons.Espace.m)], spacing: Jetons.Espace.m) {
                ForEach(chaines) { chaine in
                    CarteChaineMac(chaine: chaine, visible: visible, focus: $focus) { lire(chaine, parmi: r.chaines) }
                        .menuChaine(chaine) { grille = $0 }
                }
            }
            .environment(\.pagesLogos, PagesLogos(chaines, actif: visible))
        case .programmes:
            let programmes = entiere ? r.programmes : Array(r.programmes.prefix(Self.apercuProgrammes))
            entete(categorie, r, lien: programmes.count < r.programmes.count)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 260), spacing: Jetons.Espace.m)], spacing: Jetons.Espace.m) {
                ForEach(programmes, id: \.self) { trouve in
                    CarteProgrammeTrouve(trouve: trouve) { ouvrir(trouve) }
                }
            }
        case .series:
            if entiere {
                entete(categorie, r, lien: false)
                CollectionSeries(rayon: .recherche(r.texte)).id(r.texte)
            } else {
                CollectionSeries(rayon: .recherche(r.texte), horizontal: true, fournies: Array(r.series.prefix(Self.apercuAffiches))) {
                    entete(categorie, r, lien: r.series.count > 1)
                }
            }
        case .films:
            if entiere {
                entete(categorie, r, lien: false)
                CollectionFilms(rayon: .recherche(r.texte)).id(r.texte)
            } else {
                CollectionFilms(rayon: .recherche(r.texte), horizontal: true, fournis: Array(r.films.prefix(Self.apercuAffiches))) {
                    entete(categorie, r, lien: r.films.count > 1)
                }
            }
        }
    }

    private func entete(_ categorie: ResultatsRecherche.Categorie, _ r: ResultatsRecherche, lien: Bool) -> some View {
        HStack {
            Text(categorie.titre).font(.title2.bold()).accessibilityAddTraits(.isHeader)
            Spacer()
            if lien {
                Button("Voir les \(r.compte(categorie)) ›") { choix = categorie }
                    .buttonStyle(.borderless)
                    .accessibilityLabel("Voir les \(r.compte(categorie)) résultats, \(categorie.titre)")
            }
        }
    }

    /// Les flèches du lecteur (⌘↑, ⌘↓) passent d'une chaîne trouvée à l'autre.
    private func lire(_ chaine: ChaineListe, parmi chaines: [ChaineListe]) {
        seance.ordreZapping = chaines
        seance.lireDepuisGrilleMac(chaine)
    }

    /// Commencé : la chaîne se lance. À venir : la grille de la chaîne s'ouvre.
    private func ouvrir(_ trouve: ResultatsRecherche.ProgrammeDeChaine) {
        guard trouve.programme.debut <= GuideTV.maintenant() else {
            grille = trouve.chaine
            return
        }
        seance.ordreZapping = nil
        seance.lireDepuisGrilleMac(trouve.chaine)
    }
}
#endif
