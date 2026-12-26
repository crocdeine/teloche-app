import SwiftUI

enum RayonFilms: Hashable, Sendable {
    case reprise, favoris, nouveautes, genre(String), plateforme(String), recherche(String)
    /// Grille filtrée d'une plateforme (page de la plateforme).
    case filtres(FiltresPlateforme)

    /// Cartes larges avec la progression de lecture.
    var reprise: Bool {
        switch self {
        case .reprise: true
        case .filtres(let f): f.statut == .enCours
        default: false
        }
    }

    var recherche: Bool {
        if case .recherche = self { true } else { false }
    }

    var titre: String {
        switch self {
        case .reprise: String(localized: "Reprendre")
        case .favoris: String(localized: "Ma liste")
        case .nouveautes: String(localized: "Nouveautés")
        case .genre(let nom): traduit(nom)
        case .plateforme(let nom): nom
        case .filtres(let f): f.genre.map(traduit) ?? f.plateforme
        case .recherche: String(localized: "Films")
        }
    }

    func charger(_ coeur: Coeur, limite: UInt32) throws -> [Film] {
        switch self {
        case .reprise: try coeur.filmsAReprendre(limite: limite)
        case .favoris: try coeur.filmsFavoris(limite: limite)
        case .nouveautes: try coeur.films(filtre: .nouveautes, limite: limite)
        case .genre(let nom): try coeur.films(filtre: .genre(nom: nom), limite: limite)
        case .plateforme(let nom): try coeur.films(filtre: .plateforme(nom: nom), limite: limite)
        case .filtres(let f): try coeur.filmsPlateforme(filtres: f, limite: limite)
        case .recherche(let texte): try coeur.chercherFilms(texte: texte, limite: limite)
        }
    }
}

/// Ce qui oblige à relire un catalogue : sources, actualisation en cours, films ou séries changés.
struct RevisionCatalogue: Equatable {
    let sources: [Source]
    let actualisation: Set<Int64>
    let revision: Int
    let limite: UInt32

    @MainActor init(_ modele: Modele, series: Bool = false, limite: UInt32 = 0) {
        self.limite = limite
        sources = modele.sources
        actualisation = modele.enActualisation
        revision = series ? modele.revisionSeries : modele.revisionFilms
    }
}

struct SalonFilms: View {
    var body: some View {
        RangeeAffiches(rayon: .reprise)
        RangeeAffiches(rayon: .nouveautes, titre: String(localized: "Nouveaux films"))
    }
}

struct VitrineFilms: View {
    @Environment(Modele.self) private var modele
    @State private var vedettes: [Film] = []
    @State private var genres: [RangeeFilms] = []
    @State private var plateformes: [RangeeFilms] = []
    @State private var recherche = ""
    /// Plateforme ouverte en pleine page (clic sur sa tuile), à la place de la vitrine.
    @State private var ouverte: RangeeFilms?
    @State private var charge = false
    /// Erreur de lecture, ou raison donnée par la dernière actualisation.
    @State private var raison: String?
    @State private var catalogue = false

    var body: some View {
        if let ouverte {
            EcranPlateforme(plateforme: ouverte) { self.ouverte = nil }
        } else {
            vitrine
        }
    }

    private var vitrine: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: Jetons.Espace.l) {
                Text("Films").font(.largeTitle.bold())
                #if os(iOS)
                SelecteurCatalogue()
                #endif
                if !recherche.isEmpty {
                    CollectionFilms(rayon: .recherche(recherche)).id(recherche)
                } else if !vedettes.isEmpty {
                    CarrouselFilms(vedettes: vedettes)
                    RangeeAffiches(rayon: .reprise)
                    RappelCleTmdb()
                    if !plateformes.isEmpty { TuilesPlateformes(plateformes: plateformes) { ouverte = $0 } }
                    RangeeAffiches(rayon: .favoris)
                    RangeeAffiches(rayon: .nouveautes)
                    ForEach(genres, id: \.nom) { genre in
                        RangeeAffiches(rayon: .genre(genre.nom), nombre: genre.nombre)
                    }
                    Button("Parcourir tout le catalogue", systemImage: "square.grid.2x2") { catalogue = true }
                        .boutonPrincipal()
                }
            }.padding()
        }
        .overlay {
            if recherche.isEmpty, vedettes.isEmpty {
                if charge { CatalogueVide(unite: .film, raison: raison) } else { ProgressView() }
            }
        }
        #if os(iOS)
        .searchable(text: $recherche, prompt: "Rechercher un film")
        #endif
        .sheet(isPresented: $catalogue) { CatalogueFilms(rayon: .nouveautes, titre: String(localized: "Tous les films")) }
        .task(id: RevisionCatalogue(modele)) {
            let coeur = modele.coeur
            do {
                let valeurs = try await Task.detached {
                    try (coeur.films(filtre: .nouveautes, limite: 5), coeur.genresFilms(), coeur.plateformesFilms(), coeur.echecsCatalogue(series: false))
                }.value
                guard !Task.isCancelled else { return }
                (vedettes, genres, plateformes) = (valeurs.0, valeurs.1, valeurs.2)
                raison = valeurs.3.isEmpty ? nil : String(localized: "Films non reçus. ") + valeurs.3.map(traduit).joined(separator: "\n")
                modele.reconnaitre(vedettes)
            } catch { raison = Modele.texte(error) }
            charge = true
        }
    }
}

enum LogoPlateforme {
    static func identifiant(_ nom: String) -> String? {
        switch nom.lowercased() {
        case "netflix": "plateforme-netflix"
        case "disney+": "plateforme-disneyplus"
        case "canal+": "plateforme-canalplus"
        case "ocs", "ciné+ ocs": "plateforme-cineplusocs"
        case "apple tv", "apple tv+": "plateforme-appletv"
        case "hbo max", "max": "plateforme-hbomax"
        case "prime video": "plateforme-primevideo"
        case "paramount+": "plateforme-paramountplus"
        case "hulu": "plateforme-hulu"
        case "peacock": "plateforme-peacock"
        case "starz": "plateforme-starz"
        case "videoland": "plateforme-videoland"
        case "showmax": "plateforme-showmax"
        case "viaplay": "plateforme-viaplay"
        case "skyshowtime": "plateforme-skyshowtime"
        case "crunchyroll": "plateforme-crunchyroll"
        case "mubi": "plateforme-mubi"
        default: nil
        }
    }

    /// Plateformes connues du cœur (`genres_films.rs`), dans l'ordre de complément.
    static let connues = ["Netflix", "Disney+", "Prime Video", "Apple TV", "HBO Max", "Paramount+", "Canal+", "CINÉ+ OCS",
                          "Hulu", "Peacock", "Starz", "Videoland", "Showmax", "Viaplay", "SkyShowtime", "Crunchyroll", "MUBI"]

    /// Complète la dernière rangée de la grille avec des plateformes sans film, prises parmi celles
    /// présentes dans le pays selon TMDB (`pays`, toutes les connues tant que la liste manque).
    static func completer(_ l: [RangeeFilms], colonnes: Int, pays: [String] = []) -> [RangeeFilms] {
        let manque = (colonnes - l.count % colonnes) % colonnes
        let candidates = pays.isEmpty ? connues : connues.filter(pays.contains)
        let absentes = candidates.filter { nom in !l.contains { $0.nom == nom } }.prefix(manque)
        return l + absentes.map { RangeeFilms(nom: $0, nombre: 0) }
    }

    /// Logo d'une tuile : vectoriel (SVG) sur le Mac, net à toute taille de fenêtre ; sinon le PNG
    /// en pleine définition (la vignette des logos de chaînes, 192 pixels, serait floue).
    @MainActor static func image(_ url: URL?, version: Int) -> Image? {
        guard let url else { return nil }
        #if os(macOS)
        if url.pathExtension == "svg" { return NSImage(contentsOf: url).map { Image(nsImage: $0) } }
        #endif
        return LogoChaine.cgImage(url, version: version, pixels: 1024).map { Image(decorative: $0, scale: 1) }
    }
}

struct TuilesPlateformes: View {
    @Environment(Modele.self) private var modele
    @Environment(\.horizontalSizeClass) private var taille
    let plateformes: [RangeeFilms]
    var unite = UniteCatalogue.film
    let ouvrir: (RangeeFilms) -> Void
    /// Colonnes : 3 sur iPhone, 6 ailleurs ; les tuiles suivent la largeur de la fenêtre.
    private var colonnes: Int { taille == .compact ? 3 : 6 }

    var body: some View {
        VStack(alignment: .leading) {
            Text("Plateformes").font(.title2.bold())
            // Toutes visibles, sans défilement ; la dernière rangée est complétée par des
            // plateformes connues sans film dans les sources (estompées, inactives).
            let tuiles = LogoPlateforme.completer(plateformes, colonnes: colonnes, pays: modele.plateformesDuPays)
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Jetons.Espace.m), count: colonnes),
                      spacing: Jetons.Espace.m) {
                ForEach(tuiles, id: \.nom) { plateforme in
                    Button { ouvrir(plateforme) } label: {
                        LogoPlateformeVue(nom: plateforme.nom)
                        .foregroundStyle(Jetons.Couleur.texte)
                        .padding(Jetons.Espace.m)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .aspectRatio(148.0 / 84.0, contentMode: .fit)
                        .background(Jetons.Couleur.surface, in: .rect(cornerRadius: Jetons.Rayon.carte))
                        .contentShape(Rectangle())
                    }.buttonStyle(.plain)
                    .disabled(plateforme.nombre == 0)
                    .opacity(plateforme.nombre == 0 ? 0.4 : 1)
                    .accessibilityLabel(plateforme.nom)
                    .accessibilityValue(plateforme.nombre == 0 ? unite.aucun : unite.compte(plateforme.nombre))
                    .help("\(plateforme.nom) · \(plateforme.nombre == 0 ? unite.aucunDansSources : unite.compte(plateforme.nombre))")
                }
            }
        }
    }
}

extension RangeeFilms: Identifiable {
    public var id: String { nom }
}

struct RangeeAffiches: View {
    let rayon: RayonFilms
    var titre: String?
    var nombre: UInt32?
    @State private var tout = false

    var body: some View {
        CollectionFilms(rayon: rayon, horizontal: true) {
            HStack {
                Text(titre ?? rayon.titre).font(.title2.bold())
                Spacer()
                Button(nombre.map { "\(UniteCatalogue.film.compte($0)) ›" } ?? "Voir tout ›") { tout = true }
                    .buttonStyle(.borderless)
            }
        }
        .sheet(isPresented: $tout) { CatalogueFilms(rayon: rayon, titre: titre) }
    }
}

struct CatalogueFilms: View {
    let rayon: RayonFilms
    var titre: String?
    @Environment(\.dismiss) private var fermer

    var body: some View {
        NavigationStack {
            ScrollView { CollectionFilms(rayon: rayon).padding() }
                .background(Jetons.Couleur.fond)
                .navigationTitle(titre ?? rayon.titre)
                .toolbar { Button("Fermer") { fermer() } }
        }
        #if os(macOS)
        .frame(minWidth: 650, minHeight: 520)
        #endif
    }
}

struct CollectionFilms<Entete: View>: View {
    let rayon: RayonFilms
    var horizontal = false
    var exclure: Film?
    /// Films déjà choisis (rangées de la page d'une plateforme) : rien à charger.
    var fournis: [Film]?
    @ViewBuilder var entete: () -> Entete
    @Environment(Modele.self) private var modele

    var body: some View {
        CollectionAffiches(unite: .film, horizontal: horizontal, fournis: fournis, attendre: rayon.recherche) { [rayon, coeur = modele.coeur] in
            try rayon.charger(coeur, limite: $0)
        } garder: { autre in
            guard let exclure else { return true }
            return autre.id != exclure.id && (exclure.tmdb == nil || autre.tmdb != exclure.tmdb)
        } reconnaitre: {
            modele.reconnaitre($0)
        } entete: {
            entete()
        } carte: { film in
            CarteFilm(film: film, reprise: rayon.reprise)
                .frame(width: horizontal ? (rayon.reprise ? 218 : 128) : nil)
        } menu: { film in
            if rayon.reprise {
                Button("Marquer vu", systemImage: "checkmark.circle") { modele.marquer(film, vu: true) }
                Button("Retirer de Reprendre", systemImage: "minus.circle") { modele.marquer(film, vu: false) }
            }
        } fiche: { film in
            FicheFilmVue(film: film)
        }
    }
}

extension CollectionFilms where Entete == EmptyView {
    init(rayon: RayonFilms) { self.init(rayon: rayon) { EmptyView() } }
}

/// Note du fournisseur, dans le coin d'une affiche.
struct NoteAffiche: View {
    let note: Double

    var body: some View {
        Text("★ \(note.formatted(.number.precision(.fractionLength(1))))")
            .font(.caption.bold()).padding(Jetons.Espace.xs)
            .background(Jetons.Couleur.fond.opacity(0.8), in: Capsule()).padding(Jetons.Espace.xs)
    }
}

private struct CarteFilm: View {
    let film: Film
    let reprise: Bool
    @Environment(Modele.self) private var modele
    @State private var suivi: SuiviFilm?
    /// Affiche TMDB quand celle du fournisseur manque ou ne se charge pas.
    @State private var secours: String?

    private func chercherAffiche() {
        guard secours == nil, let tmdb = film.tmdb, let cle = Trousseau.cleTmdb else { return }
        Task { [coeur = modele.coeur] in
            secours = try? await coeur.afficheFilm(tmdb: tmdb, cleTmdb: cle, langue: Modele.langueTmdb)
        }
    }

    var body: some View {
        VStack(alignment: .leading) {
            AfficheFilm(adresse: secours ?? film.affiche, echec: chercherAffiche)
                .aspectRatio(reprise ? 16.0 / 9 : 2.0 / 3, contentMode: .fit)
                .overlay(alignment: .topTrailing) {
                    if let note = film.note { NoteAffiche(note: note) }
                }
                .overlay(alignment: .bottom) {
                    if let suivi, suivi.dureeS > 0 {
                        ProgressView(value: Double(suivi.positionS), total: Double(suivi.dureeS)).padding()
                    }
                }
                .foregroundStyle(Jetons.Couleur.texte)
                .clipShape(.rect(cornerRadius: Jetons.Rayon.moyen))
            Text(film.titre).font(.headline).lineLimit(2, reservesSpace: true)
            if let suivi { Text("Reprendre à \(TempsFilm.libelle(suivi.positionS))").font(.caption) }
        }
        .task(id: modele.revisionFilms) {
            if reprise { suivi = try? modele.coeur.suiviFilm(source: film.source, vodId: film.vodId) }
        }
    }
}

extension Modele {
    /// Dans les deux cas la position repart à zéro : le film quitte « Reprendre ».
    func marquer(_ film: Film, vu: Bool) {
        faire { try coeur.marquerFilmVu(source: film.source, vodId: film.vodId, vu: vu) }
        revisionFilms += 1
    }
}

struct FilmsProches: View {
    let film: Film

    var body: some View {
        if let genre = film.genre, !genre.isEmpty {
            CollectionFilms(rayon: .genre(genre), horizontal: true, exclure: film) {
                Text("Dans le même genre").font(.title2.bold())
            }
        }
    }
}
