import SwiftUI

struct FicheFilmVue: View {
    let film: Film
    var vedette = false
    var avancer: (() -> Void)?
    @State private var medias: MediasFilm?
    @Environment(\.accessibilityVoiceOverEnabled) private var vocal
    @State private var pauseFond = false
    private var fonds: [String] { medias?.fonds ?? [] }
    @Environment(\.scenePhase) private var phase
    @Environment(\.accessibilityReduceMotion) private var reduire
    @State private var indexFond = 0
    @Environment(Modele.self) private var modele
    @Environment(\.dismiss) private var fermer
    @State private var suivi: SuiviFilm?
    @State private var fiche: FicheFilm?
    /// Figé au clic : la fiche peut finir de charger pendant la lecture sans changer la version lue.
    @State private var lecture: ContenuVideo?
    @State private var details = false
    @State private var erreur = false
    @State private var indisponible = false
    /// Raison donnée par le cœur quand la fiche du fournisseur n'arrive pas (masquée, sans identifiant).
    @State private var raison: String?
    @State private var versions: [VersionFilm] = []
    @State private var choix: VersionFilm?
    @State private var notes: NotesFilm?
    /// Tout est chargé (fournisseur, TMDB, images) : on affiche d'un coup.
    @State private var pret = false

    var body: some View {
        Group {
            if vedette {
                visuel
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: Jetons.Espace.m) {
                        visuel
                        VStack(alignment: .leading, spacing: Jetons.Espace.m) {
                            if let nom = fiche?.realisateur { Text("Réalisation · \(nom)") }
                            if let sortie = fiche?.sortie { Text("Sortie · \(sortie)") }
                            if let artistes = medias?.acteurs, !artistes.isEmpty {
                                CastingVue(artistes: artistes)
                            } else if let noms = fiche?.acteurs, !noms.isEmpty {
                                Text("Avec \(noms)")
                            }
                            if indisponible && medias == nil {
                                Text(raison.map { "Détails indisponibles : \($0)" } ?? "Détails indisponibles.")
                                    .foregroundStyle(.secondary)
                            }
                            FilmsProches(film: film)
                        }.padding(.horizontal).padding(.bottom)
                    }
                }
                .background(Jetons.Couleur.fond)
                .foregroundStyle(Jetons.Couleur.texte)
                .toolbar { Button("Fermer") { fermer() } }
                #if os(macOS)
                .frame(minWidth: 620, minHeight: 540)
                #endif
            }
        }
        .task(id: defilement) {
            guard defilement else { return }
            while !Task.isCancelled {
                do { try await Task.sleep(for: .seconds(7)) } catch { return }
                if vedette { avancer?(); return }
                guard fonds.count > 1 else { return }
                withAnimation(.easeInOut(duration: Jetons.Animation.lente)) {
                    indexFond = (indexFond + 1) % fonds.count
                }
            }
        }
        .task(id: modele.revisionFilms) {
            suivi = try? modele.coeur.suiviFilm(source: film.source, vodId: film.vodId)
        }
        .task(id: film.id) {
            if !pret { versions = modele.versionsConnues(film, nil) }
            let c = await modele.chargerFiche(film)
            guard !Task.isCancelled else { return }
            (fiche, versions, medias, notes) = (c.fiche, c.versions, c.medias, c.notes)
            (indisponible, raison) = (c.raison != nil, c.raison)
            pret = true
        }
        // Suspendu pendant la lecture : la source garde sa connexion pour le film.
        .task(id: pret && lecture == nil) {
            guard pret, lecture == nil, let neuves = await modele.releverVersions(film, medias) else { return }
            // La version proposée ne change pas sous les yeux ; seuls les menus se complètent.
            choix = choix ?? versions.first
            versions = neuves
        }
        .sheet(isPresented: $details) { NavigationStack { FicheFilmVue(film: film) } }
        .lecteurVideo($lecture, tmdb: fiche?.tmdb ?? film.tmdb, fin: actualiser)
        .alert("Modification impossible", isPresented: $erreur) { Button("OK") {} }
    }

    /// Après une lecture : langue et qualité peuvent avoir été mesurées, la fiche gardée est relue.
    private func actualiser() {
        modele.fichesFilms[film.id] = nil
        let relues = modele.versionsConnues(film, medias)
        if !relues.isEmpty { versions = relues }
        if let c = choix { choix = versions.first { $0.source == c.source && $0.vodId == c.vodId } ?? c }
        modele.revisionFilms += 1
    }

    @ViewBuilder private var contenu: some View {
        AfficheFilm(adresse: medias?.logo, titreDeRepli: medias?.titre ?? film.titre)
            .accessibilityAddTraits(.isHeader)
        Text(film.descriptionCourte).font(.subheadline)
        if film.genre == nil, let genre = fiche?.genre { Text(traduit(genre)) }
        if suivi?.vu == true { Label("Vu", systemImage: "checkmark.circle") }
        if let duree = fiche?.dureeS { Text("\(duree / 60) min") }
        if let notes { NotesVue(notes: notes).font(.subheadline) }
        if let resume = medias?.resume ?? fiche?.resume, !resume.isEmpty {
            Text(resume).lineLimit(vedette ? 3 : nil).frame(maxWidth: 530, alignment: .leading)
        }
        ViewThatFits(in: .horizontal) {
            actions
            VStack(alignment: .leading) {
                if let position = suivi?.positionS, position > 0 {
                    Text("Reprendre à \(TempsFilm.libelle(position))")
                }
                actions.labelStyle(.iconOnly)
            }
        }
        if !vedette, let cle = medias?.bandesAnnonces.first?.youtube, let url = Self.youtube(cle) {
            Link(destination: url) { Label("Bande-annonce", systemImage: "play.rectangle") }
                .buttonStyle(.bordered)
        }
    }

    private var visuel: some View {
        VStack(alignment: .leading, spacing: Jetons.Espace.s) {
            Spacer(minLength: Jetons.Espace.xxl)
            if pret { contenu } else {
                ProgressView().frame(maxWidth: .infinity, minHeight: 200)
                // « Lire » n'attend ni le fournisseur, ni TMDB, ni les images.
                Text(film.titre).font(.title2.bold()).accessibilityAddTraits(.isHeader)
                actions
            }
        }
        .foregroundStyle(Jetons.Couleur.texte)
        .padding()
        .frame(maxWidth: .infinity, minHeight: vedette ? 420 : 460, alignment: .bottomLeading)
        .background {
            let fond = fonds.indices.contains(indexFond) ? fonds[indexFond] : fiche?.fond
            FondFiche(adresse: pret ? fond ?? medias?.affiche ?? film.affiche : nil)
        }
        .overlay(alignment: .topTrailing) {
            if !vedette && fonds.count > 1 {
                HStack {
                    Button("Fond précédent", systemImage: "chevron.left") {
                        indexFond = (indexFond + fonds.count - 1) % fonds.count
                    }
                    Text("\(indexFond + 1) / \(fonds.count)").monospacedDigit()
                    Button("Fond suivant", systemImage: "chevron.right") {
                        indexFond = (indexFond + 1) % fonds.count
                    }
                    if !reduire && !vocal {
                        Button(pauseFond ? "Relancer le défilement" : "Suspendre le défilement",
                               systemImage: pauseFond ? "play.fill" : "pause.fill") { pauseFond.toggle() }
                    }
                }.labelStyle(.iconOnly).padding(Jetons.Espace.s)
                    .background(.regularMaterial, in: Capsule()).padding()
            }
        }
        .clipShape(.rect(cornerRadius: vedette ? Jetons.Rayon.carte : 0))
    }

    private var defilement: Bool {
        phase == .active && lecture == nil && !details && !erreur && !reduire && !vocal && !pauseFond &&
            (vedette ? avancer != nil && choix == nil : fonds.count > 1)
    }

    static func youtube(_ cle: String) -> URL? {
        guard cle.count == 11, cle.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") }) else { return nil }
        return URL(string: "https://www.youtube.com/watch?v=\(cle)")
    }

    private var actions: some View {
        HStack {
            let position = suivi?.positionS ?? 0
            Button(position > 0 ? "Reprendre à \(TempsFilm.libelle(position))" : "Lire", systemImage: "play.fill") {
                lecture = .film(film, actuelle)
            }.boutonPrincipal()
            choixVersion
            if let suivi {
                Button(suivi.favori ? "Retirer de ma liste" : "Ma liste", systemImage: suivi.favori ? "checkmark" : "plus") {
                    do {
                        try modele.coeur.definirFavoriFilm(source: film.source, vodId: film.vodId, favori: !suivi.favori)
                        actualiser()
                    } catch { erreur = true }
                }
                if !vedette {
                    Button(suivi.vu ? "Marquer non vu" : "Marquer vu", systemImage: suivi.vu ? "eye.slash" : "eye") {
                        do {
                            try modele.coeur.marquerFilmVu(source: film.source, vodId: film.vodId, vu: !suivi.vu)
                            actualiser()
                        } catch { erreur = true }
                    }
                }
            }
            if vedette { Button("Infos", systemImage: "info.circle") { details = true } }
        }.buttonStyle(.bordered)
    }

    /// Version lue : celle choisie, sinon la première (français d'abord, meilleure qualité ensuite).
    private var actuelle: VersionFilm? { choix ?? versions.first }

    /// Listes « Audio » et « Qualité » à côté de « Lire », seulement s'il y a un choix.
    @ViewBuilder private var choixVersion: some View {
        if let actuelle {
            let langues = versions.reduce(into: [String?]()) { if !$0.contains($1.langue) { $0.append($1.langue) } }
            if langues.count > 1 {
                Menu(Self.langue(actuelle.langue), systemImage: "speaker.wave.2") {
                    ForEach(langues, id: \.self) { l in
                        Button(Self.langue(l)) { choix = versions.first { $0.langue == l } }
                    }
                }
            }
            let memes = versions.filter { $0.langue == actuelle.langue }
            if memes.count > 1 {
                Menu(Self.qualite(actuelle), systemImage: "tv") {
                    ForEach(memes, id: \.self) { v in Button(Self.qualite(v)) { choix = v } }
                }
            }
        }
    }

    /// Code du cœur (« FR », « FR-CA », « ES-419 », « VOSTFR », « MULTI ») en clair.
    static func langue(_ code: String?) -> String {
        switch code {
        case nil: String(localized: "Langue inconnue")
        case "VOSTFR": String(localized: "VO sous-titrée français")
        case "MULTI": String(localized: "Plusieurs langues")
        case let code? where code.contains("+"): code.split(separator: "+").map { langue(String($0)) }.joined(separator: ", ")
        case let code?:
            // Sans fermeture : appelé hors de l'acteur principal (tests), une fermeture isolée plante.
            if let nom = Locale.current.localizedString(forIdentifier: code.lowercased().replacing("-", with: "_")) {
                nom.prefix(1).uppercased() + nom.dropFirst()
            } else {
                code
            }
        }
    }

    static func qualite(_ v: VersionFilm) -> String {
        let qualite = v.qualite ?? String(localized: "Qualité inconnue")
        return v.qualiteMesuree ? qualite : String(localized: "\(qualite) annoncée")
    }
}

/// Tout ce que montre la fiche d'un film, chargé d'un bloc (en mémoire seulement).
struct FicheChargee {
    var fiche: FicheFilm?
    var versions: [VersionFilm] = []
    var medias: MediasFilm?
    var notes: NotesFilm?
    /// Raison quand la fiche du fournisseur n'arrive pas.
    var raison: String?
}

extension Modele {
    /// Fiche du fournisseur, versions connues, médias et notes TMDB, puis les premières images : la vue
    /// n'affiche rien avant, donc aucun texte ni langue ne change sous les yeux. Gardée en mémoire
    /// (30 fiches au plus) pour un retour ou le carrousel, qui prépare la fiche suivante à l'avance.
    func chargerFiche(_ film: Film) async -> FicheChargee {
        if let c = fichesFilms[film.id] { return c }
        var c = FicheChargee()
        var complete = true
        do {
            let (_, acces) = try accesFilm(film)
            c.fiche = try await coeur.ficheFilm(source: film.source, vodId: film.vodId, identifiants: acces)
        } catch {
            c.raison = Modele.texte(error)
            complete = false
            JournalDebug.noter("Fiche film \(film.vodId) : \(error.localizedDescription)")
        }
        if let tmdb = c.fiche?.tmdb ?? film.tmdb, let cle = Trousseau.cleTmdb {
            async let images = try? coeur.mediasFilm(tmdb: tmdb, cleTmdb: cle, langue: Modele.langueTmdb)
            c.notes = try? await coeur.notesFilm(tmdb: tmdb, serie: false, cleTmdb: cle)
            c.medias = await images
            if c.medias == nil { complete = false }
        }
        c.versions = versionsConnues(film, c.medias)
        await AfficheFilm.precharger([c.medias?.fonds.first ?? c.fiche?.fond ?? c.medias?.affiche ?? film.affiche, c.medias?.logo])
        guard complete else { return c } // échec passager : redemandé à la prochaine ouverture
        if fichesFilms.count >= 30 { fichesFilms.removeAll() }
        fichesFilms[film.id] = c
        return c
    }

    func versionsConnues(_ film: Film, _ medias: MediasFilm?) -> [VersionFilm] {
        (try? coeur.versionsFilm(source: film.source, vodId: film.vodId,
                                 langueOriginale: medias?.langueOriginale, pays: medias?.pays ?? [])) ?? []
    }

    /// Qualité des autres versions relevée par le fournisseur sur chaque fichier (une requête par version,
    /// l'une après l'autre), sauf celles déjà mesurées à la lecture. Une fois la fiche affichée, et une
    /// seule fois par film ; `nil` : rien de neuf.
    func releverVersions(_ film: Film, _ medias: MediasFilm?) async -> [VersionFilm]? {
        guard !versionsRelevees.contains(film.id) else { return nil }
        let autres = versionsConnues(film, medias).filter { !$0.qualiteMesuree && !($0.source == film.source && $0.vodId == film.vodId) }
        for v in autres {
            guard !Task.isCancelled else { return nil }
            var autre = film
            (autre.source, autre.vodId) = (v.source, v.vodId)
            guard let acces = try? accesFilm(autre) else { continue }
            _ = try? await coeur.ficheFilm(source: v.source, vodId: v.vodId, identifiants: acces.1)
        }
        guard !Task.isCancelled else { return nil }
        versionsRelevees.insert(film.id)
        guard !autres.isEmpty else { return nil }
        let versions = versionsConnues(film, medias)
        fichesFilms[film.id]?.versions = versions
        return versions
    }
}
