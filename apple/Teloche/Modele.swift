// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Darwin
import Foundation
import Observation

/// État de l'application : le cœur Rust, la liste des sources et des chaînes, le dernier message.
@MainActor @Observable
final class Modele {
    let coeur: Coeur
    let trousseau: Trousseau
    /// Dossier de l'application (base, copies des playlists locales).
    let dossier: URL
    private(set) var sources: [Source] = []
    var revisionFilms = 0
    /// Change quand une série, son suivi ou sa reconnaissance change.
    var revisionSeries = 0
    /// Avancement de l'analyse TMDB (Réglages › Films et séries), et message si elle est arrêtée.
    var etatFilms: EtatReconnaissance?
    var etatSeries: EtatReconnaissance?
    var erreurAnalyse: String?
    /// Plateformes présentes dans le pays selon TMDB (tuiles qui complètent la grille).
    var plateformesDuPays: [String] = []
    /// Logo officiel de chaque plateforme selon TMDB (adresse), par défaut sur les tuiles.
    var logosPlateformes: [String: String] = [:]
    private(set) var chaines: [ChaineListe] = []
    /// Éditions de chaque chaîne parente, calculées une fois par rechargement : avec 70 000 lignes,
    /// refiltrer toute la liste pour chaque chaîne figeait l'application (bogue du 2026-12-10).
    private(set) var editions: [String: [ChaineListe]] = [:]
    /// Message à montrer (erreur ou bilan), jamais d'adresse ni d'identifiant.
    var message: String? {
        didSet { if let message { JournalDebug.noter("message", ["texte": message]) } }
    }
    /// Réglages > Sources est à l'écran : ses messages s'y affichent, pas en alerte.
    var sourcesOuvertes = false
    /// Pays dont la liste montre les chaînes ; `nil` tant que l'utilisateur n'a pas choisi (premier lancement).
    private(set) var paysAffiches: [String]?
    /// Thèmes des événements en direct ; `nil` : jamais choisis (proposés au lancement).
    private(set) var themesEvenements: [String]?
    /// Sources en cours d'actualisation (bandeau sous la liste, bouton grisé dans Réglages > Sources).
    private(set) var enActualisation: Set<Int64> = []
    /// Étape en cours de chaque actualisation (relue deux fois par seconde dans le cœur).
    private(set) var avancements: [Int64: Avancement] = [:]
    /// Bilan de chaque source (Réglages > Sources), relu à l'ouverture de l'écran.
    private(set) var bilans: [Int64: BilanSource] = [:]
    /// Fichier du logo importé de chaque chaîne (`TF1.fr` → `TF1.fr.png`) ; `versionLogos` change à chaque import.
    private(set) var logos: [String: String] = [:]
    private var packsIllisibles: Set<String> = []
    private(set) var versionLogos = 0
    private(set) var revisionLogos = 0
    private(set) var choixLogos: [String: String] = [:]
    private(set) var fournisseurs: [String: LogosDisponibles] = [:]
    let prechargement = PrechargementLogos()
    private let cacheLogos: CacheLogos
    @ObservationIgnored private var controlesLogos: [Int64: Task<Void, Never>] = [:]
    @ObservationIgnored var etatLectureLogos: EtatLecture = .arrete
    @ObservationIgnored private var charges: [String: Int] = [:]
    /// Fiches de films déjà chargées (fournisseur + TMDB), en mémoire seulement : la fiche et le
    /// carrousel s'affichent d'un coup, sans texte étranger ni langue qui change sous les yeux.
    @ObservationIgnored var fichesFilms: [String: FicheChargee] = [:]
    /// Films dont toutes les versions ont été demandées au fournisseur depuis le lancement.
    @ObservationIgnored var versionsRelevees: Set<String> = []
    /// Sauvegarde automatique de ce qui a été fait à la main (Réglages › Sauvegarde).
    let sauvegardes: Sauvegardes

    init(dossier: URL, trousseau: Trousseau = Trousseau()) throws {
        try FileManager.default.createDirectory(at: dossier, withIntermediateDirectories: true)
        self.dossier = dossier
        cacheLogos = CacheLogos(dossier: dossier)
        self.trousseau = trousseau
        coeur = try Coeur(cheminBase: dossier.appending(path: "teloche.sqlite").path)
        sauvegardes = Sauvegardes(coeur: coeur, dossierApp: dossier)
        try preparerListesLocales()
        recharger()
        lireLogos()
    }

    // MARK: Logos

    var dossierLogos: URL { dossier.appending(path: "logos") }

    func logo(de chaine: String) -> URL? {
        (fournisseurs[chaine] ?? LogosDisponibles()).resoudre(choixLogos[chaine], pack: fichierPack(chaine))
    }

    func chargerLogos(_ id: String, tous: Bool = false, anticiper: Bool = false) async {
        let revision = revisionLogos
        guard !Task.isCancelled, tous || charges[id] != revision else { return }
        if anticiper, fichierPack(id) != nil, choixLogos[id] == nil || choixLogos[id] == "pack" { return }
        if let pack = fichierPack(id) {
            let lisible = await Task.detached { ImageLogo.empreinte(fichier: pack) != nil }.value
            guard !Task.isCancelled, revisionLogos == revision else { return }
            if !lisible { packsIllisibles.insert(id) }
            else if !tous && (choixLogos[id] == nil || choixLogos[id] == "pack") { return }
        }
        let automatiqueSeul = !tous && (choixLogos[id] == nil || choixLogos[id] == "pack")
        guard let resultat = try? await cacheLogos.charger(id, coeur: coeur, anticiper: anticiper, automatiqueSeul: automatiqueSeul),
              !Task.isCancelled, revision == revisionLogos, tous || charges[id] != revision else { return }
        charges[id] = revision
        if !resultat.images.isEmpty || fournisseurs[id] != nil { fournisseurs[id] = resultat }
    }

    /// Ne pas prolonger le bandeau d’actualisation ni retarder la prochaine source.
    private func verifierLogos(source: Int64) {
        controlesLogos[source]?.cancel()
        controlesLogos[source] = Task(priority: .background) { [weak self, cacheLogos, coeur] in
            guard let adresses = try? await cacheLogos.aControler(source: source, coeur: coeur) else { return }
            var changement = false
            defer { if changement { self?.revisionLogos += 1 } }
            for adresse in adresses {
                while self?.etatLectureLogos == .chargement || self?.enActualisation.isEmpty == false {
                    guard !Task.isCancelled else { return }
                    try? await Task.sleep(for: .milliseconds(500))
                }
                guard self != nil, !Task.isCancelled else { return }
                let modifie = await cacheLogos.verifier(adresse) { etiquette, modification in
                    await coeur.imageLogo(adresse: adresse, etiquette: etiquette, modification: modification)
                }
                changement = changement || modifie
                try? await Task.sleep(for: .milliseconds(self?.etatLectureLogos == .lecture ? 500 : 100))
            }
        }
    }

    func fichierPack(_ chaine: String) -> URL? {
        guard !packsIllisibles.contains(chaine) else { return nil }
        return logos[chaine].map { dossierLogos.appending(path: $0) }
    }

    func lireLogos() {
        let fichiers = (try? FileManager.default.contentsOfDirectory(atPath: dossierLogos.path)) ?? []
        logos = [:]
        packsIllisibles = []
        for f in fichiers where !f.hasPrefix(".") {
            let url = URL(filePath: f)
            let nom = url.deletingPathExtension().lastPathComponent
            #if os(macOS)
            // Logos des plateformes en SVG : préférés au PNG sur le Mac (fenêtre redimensionnable).
            if url.pathExtension == "svg", nom.hasPrefix("plateforme-") { logos[nom] = f; continue }
            #endif
            if ["png", "jpg", "webp"].contains(url.pathExtension), logos[nom]?.hasSuffix(".svg") != true { logos[nom] = f }
        }
        versionLogos += 1
        revisionLogos += 1
    }

    /// Copie les PNG `<identifiant>.png` du dossier choisi dans celui de l'application.
    /// Copie plutôt que lien : rien à réautoriser après relance, même chose sur iPhone. Renvoie le nombre copié.
    @discardableResult
    func importerLogos(depuis choisi: URL) -> Int {
        let acces = choisi.startAccessingSecurityScopedResource()
        defer { if acces { choisi.stopAccessingSecurityScopedResource() } }
        let fm = FileManager.default
        let n = faire {
            try fm.createDirectory(at: dossierLogos, withIntermediateDirectories: true)
            var n = 0
            // Le sous-dossier `plateformes` (logos des tuiles Films) vient avec le dossier des logos.
            let plateformes = choisi.appending(path: "plateformes")
            let fichiers = try fm.contentsOfDirectory(at: choisi, includingPropertiesForKeys: nil)
                + ((try? fm.contentsOfDirectory(at: plateformes, includingPropertiesForKeys: nil)) ?? [])
            for f in fichiers where f.pathExtension == "png" || (f.pathExtension == "svg" && f.lastPathComponent.hasPrefix("plateforme-")) {
                let cible = dossierLogos.appending(path: f.lastPathComponent)
                try? fm.removeItem(at: cible)
                try fm.copyItem(at: f, to: cible)
                n += 1
            }
            return n
        } ?? 0
        lireLogos()
        return n
    }

    /// Dossier « Application Support » de l'application (dans son bac à sable).
    static func dossierParDefaut() -> URL {
        URL.applicationSupportDirectory.appending(path: "Teloche")
    }

    /// Ajoute ou retire un favori ; la chaîne est relue dans la liste (une copie tenue ailleurs peut être ancienne).
    func basculerFavori(_ id: String) {
        let favori = estFavori(id)
        guard faire({ try coeur.marquerFavori(chaine: id, favori: !favori) }) != nil else { return }
        // Seule l'étoile change : inutile de relire toute la liste (l'écran accrochait).
        guard let i = chaines.firstIndex(where: { $0.id == id }) else { return recharger() }
        chaines[i].favori = !favori
        if let parent = chaines[i].parent, let j = editions[parent]?.firstIndex(where: { $0.id == id }) {
            editions[parent]?[j].favori = !favori
        }
    }

    func estFavori(_ id: String?) -> Bool { chaines.contains { $0.id == id && $0.favori } }

    func recharger() {
        revisionLogos += 1
        faire { choixLogos = try coeur.choixLogos(); sources = try coeur.sources(); paysAffiches = try coeur.paysAffiches(); themesEvenements = try coeur.themesEvenementsChoisis(); chaines = try coeur.chaines() }
        editions = Dictionary(grouping: chaines.filter { $0.parent != nil }, by: { $0.parent! })
    }

    /// Exécute une action du cœur et transforme une erreur en message lisible.
    @discardableResult
    /// Toute action peut changer ce qui est sauvegardé : une sauvegarde est planifiée (écrite
    /// seulement si elle diffère de la dernière).
    /// `discret` : écriture automatique (mesure pendant la lecture), que l'utilisateur n'a pas
    /// demandée. En échec, elle est notée au journal sans alerte ; la mesure suivante la remplace.
    func faire<T>(discret: Bool = false, _ action: () throws -> T) -> T? {
        sauvegardes.planifier()
        do { return try action() } catch {
            if discret { JournalDebug.noter("Écriture automatique : \(Modele.texte(error))") } else { message = Modele.texte(error) }
            return nil
        }
    }

    /// Restaure une sauvegarde (ajoute ce qui manque), puis actualise les sources jamais téléchargées.
    func restaurer(_ json: String) async -> String {
        let coeur = coeur
        do {
            let r = try await Task.detached { try coeur.restaurerSauvegarde(json: json) }.value
            try preparerListesLocales()
            recharger()
            Task { await actualiserAnciennes() }
            return String(localized: "Restauré : \(Modele.texte(r))")
        } catch {
            return Modele.texte(error)
        }
    }

    /// « 2 sources, 42 corrections, 12 favoris » (les rubriques vides sont omises).
    nonisolated static func texte(_ r: ResumeSauvegarde) -> String {
        let parties = [(r.sources, String(localized: "\(Int(r.sources)) sources")), (r.corrections, String(localized: "\(Int(r.corrections)) corrections")),
                       (r.chaines, String(localized: "\(Int(r.chaines)) chaînes modifiées")), (r.favoris, String(localized: "\(Int(r.favoris)) favoris")),
                       (r.masquees, String(localized: "\(Int(r.masquees)) chaînes masquées")), (r.preferences, String(localized: "\(Int(r.preferences)) choix de qualité")),
                       (r.guides, String(localized: "\(Int(r.guides)) choix de guide")), (r.reglages, String(localized: "\(Int(r.reglages)) réglages")),
                       (r.films, String(localized: "\(Int(r.films)) films")), (r.series, String(localized: "\(Int(r.series)) séries"))]
            .filter { $0.0 > 0 }.map(\.1)
        return parties.isEmpty ? String(localized: "rien de nouveau.") : parties.joined(separator: ", ") + "."
    }

    static func texte(_ erreur: Error) -> String {
        guard let e = erreur as? Erreur else { return erreur.localizedDescription }
        switch e {
        case .IdentifiantsRefuses: return String(localized: "Identifiants refusés par la source.")
        case .ReponseInvalide(let m): return enClair(m) ?? String(localized: "La source a envoyé une réponse que Téloche ne comprend pas. Réessayez plus tard.")
        case .Base(let m): return enClair(m) ?? String(localized: "Téloche n’a pas pu lire ou enregistrer ses données. Vérifiez l’espace libre, puis relancez l’app.")
        case .Reseau(let m):
            guard let code = m.firstMatch(of: /HTTP (\d{3})/)?.1 else { return String(localized: "Connexion impossible : \(traduit(m)).") }
            return code.hasPrefix("5") ? String(localized: "Le serveur est en panne ou surchargé. Réessayez plus tard.")
                : String(localized: "Le serveur a refusé la demande (erreur \(code)).")
        case .LimiteAtteinte: return String(localized: "Les connexions de cette source sont déjà utilisées par des flux ouverts.")
        case .ConnexionPriseParListe: return String(localized: "Le téléchargement de la liste des chaînes utilise la connexion de cette source. Réessayez dans un instant.")
        case .ConnexionPriseParGuide: return String(localized: "Le guide TV utilise la connexion de cette source. Réessayez dans un instant.")
        case .Dictionnaire(let m): return traduit(m)
        case .HoteDifferent: return String(localized: "Flux refusé : il pointe vers un autre serveur que celui de la source.")
        case .IdentifiantsManquants: return String(localized: "Identifiants à ressaisir pour cette source (Réglages > Sources).")
        }
    }

    /// Messages du cœur déjà écrits pour l'utilisateur ; les autres, techniques, vont au journal.
    private nonisolated static func enClair(_ m: String) -> String? {
        let lisibles = ["aucun flux TV", "sauvegarde illisible", "pack de logos", "liste locale", "identifiant de lecteur", "intervalle de",
                        "décalage de", "Choix de logo", "adresse de guide", "fichier de sous-titres", "occupée par", "une source a besoin"]
        guard let debut = lisibles.first(where: m.hasPrefix) else {
            JournalDebug.noter("Erreur : \(m)")
            return nil
        }
        if debut == "occupée par" { return String(localized: "Une actualisation est en cours. Réessayez dans un instant.") }
        let t = traduit(m), phrase = t.prefix(1).uppercased() + t.dropFirst()
        return phrase.hasSuffix(".") ? phrase : phrase + "."
    }

    // MARK: Pays (choisis au premier lancement, modifiables dans Réglages > Pays)

    func choisirThemes(_ themes: Set<String>) {
        faire { try coeur.choisirThemesEvenements(themes: themes.sorted()) }
        themesEvenements = faire { try coeur.themesEvenementsChoisis() } ?? nil
    }

    func choisirPays(_ pays: [String]) {
        faire { try coeur.choisirPaysAffiches(pays: pays) }
        recharger()
    }

    /// Nom à montrer pour un code de catégorie (« UK » → Royaume-Uni, « ? » → Pays inconnu).
    nonisolated static func nomPays(_ code: String) -> String {
        switch code {
        case "?": return String(localized: "Pays inconnu")
        case "QC": return String(localized: "Québec")
        case "EXYU": return "Ex-Yougoslavie"
        case "EN": return String(localized: "Anglais (pays non précisé)")
        // Codes des listes qui ne suivent pas la norme ISO (« AR » y désigne le monde arabe, « AF » l'Afrique).
        case "THEMES": return String(localized: "Thématiques et PPV")
        case "ADULTES": return String(localized: "Adultes")
        case "AR": return String(localized: "Monde arabe")
        case "AF": return String(localized: "Afrique")
        case "AFG": return String(localized: "Afghanistan")
        case "ARG": return String(localized: "Argentine")
        case "KU": return String(localized: "Kurdistan")
        case "CAR": return String(localized: "Caraïbes")
        case "LAT": return String(localized: "Amérique latine")
        default: return Locale.current.localizedString(forRegionCode: code == "UK" ? "GB" : code) ?? code
        }
    }

    /// Pays de l'appareil, au format des catégories (proposé par défaut au premier lancement).
    nonisolated static var paysAppareil: String {
        let code = Locale.current.region?.identifier ?? "FR"
        return code == "GB" ? "UK" : code
    }

    // MARK: Sources

    func ajouterXtream(nom: String, serveur: String, identifiants: Identifiants) {
        let reference = UUID().uuidString
        faire {
            try trousseau.enregistrer(identifiants, reference: reference)
            _ = try coeur.ajouterSource(nom: nom, typeSource: .xtream, adresse: serveur, referenceTrousseau: reference)
        }
        recharger()
        actualiserNouvelle()
    }

    /// Adresse de playlist : entière au Trousseau, car le mot de passe peut être n'importe où dedans.
    /// La base n'en garde que le serveur.
    func ajouterM3u(nom: String, adresse: String) {
        let reference = Self.prefixeWeb + UUID().uuidString
        faire {
            try trousseau.enregistrer(texte: adresse, reference: reference)
            do {
                let id = try coeur.ajouterSource(nom: nom, typeSource: .m3u, adresse: adressePublique(adresse: adresse), referenceTrousseau: reference)
                try coeur.ouvrirM3uWeb(source: id, reference: reference, adresse: adresse)
            } catch {
                trousseau.supprimer(reference: reference)
                throw error
            }
        }
        recharger()
        actualiserNouvelle()
    }

    // Seules les copies créées par Téloche peuvent être modifiées ou supprimées.
    private var listes: URL { dossier.appending(path: "listes", directoryHint: .isDirectory) }

    private func copieLocale(_ source: Source) -> URL? {
        guard source.typeSource == .m3u, source.adresse.hasPrefix("/") else { return nil }
        let url = URL(fileURLWithPath: source.adresse)
        guard url.pathExtension == "m3u", UUID(uuidString: url.deletingPathExtension().lastPathComponent) != nil,
              url.deletingLastPathComponent().lastPathComponent == "listes" else { return nil }
        return listes.appending(path: url.lastPathComponent)
    }

    private func referenceLocale(_ url: URL) -> String {
        "m3u-local:" + url.deletingPathExtension().lastPathComponent
    }

    nonisolated static let prefixeWeb = "m3u-web:"

    /// Donne au cœur l'adresse gardée au Trousseau. Une source d'avant, adresse en clair dans la base,
    /// y passe d'abord ; rien n'est effacé de la base si le Trousseau refuse.
    private func preparerListeWeb(_ source: Source) {
        guard source.typeSource == .m3u, source.adresse.hasPrefix("http") else { return }
        do {
            if let reference = source.referenceTrousseau {
                // Adresse absente (autre appareil) : à ressaisir dans Réglages > Sources.
                guard reference.hasPrefix(Self.prefixeWeb), let adresse = trousseau.lireTexte(reference: reference) else { return }
                try coeur.ouvrirM3uWeb(source: source.id, reference: reference, adresse: adresse)
            } else if separerIdentifiants(adresse: source.adresse).identifiants == nil {
                let reference = Self.prefixeWeb + UUID().uuidString
                try trousseau.enregistrer(texte: source.adresse, reference: reference)
                try coeur.ouvrirM3uWeb(source: source.id, reference: reference, adresse: source.adresse)
            }
        } catch {
            message = String(localized: "Une playlist est inaccessible. Vérifiez le Trousseau et l’espace libre, puis relancez Téloche.")
        }
    }

    /// L'accès de cette source manque-t-il au Trousseau (sauvegarde restaurée sur un autre appareil) ?
    func accesPerdu(_ source: Source) async -> Bool {
        guard let reference = source.referenceTrousseau, copieLocale(source) == nil else { return false }
        return await Task.detached { [trousseau] in trousseau.lire(reference: reference) == nil }.value
    }

    /// Nouvel accès pour une source déjà là : ses chaînes, corrections et mesures restent.
    /// `adresse` : playlist web entière ; sinon utilisateur et mot de passe.
    func ressaisir(_ source: Source, identifiants: Identifiants? = nil, adresse: String? = nil) {
        guard let reference = source.referenceTrousseau else { return }
        let fait: Void? = faire {
            if let adresse {
                try coeur.ouvrirM3uWeb(source: source.id, reference: reference, adresse: adresse)
                try trousseau.enregistrer(texte: adresse, reference: reference)
            } else if let identifiants {
                try trousseau.enregistrer(identifiants, reference: reference)
            }
        }
        guard fait != nil else { return }
        recharger()
        Task { await actualiser(source) }
    }

    /// Une ancienne copie peut déjà être chiffrée si la transaction a été interrompue.
    private func preparerListesLocales() throws {
        for source in try coeur.sources() {
            preparerListeWeb(source)
            guard let copie = copieLocale(source) else { continue }
            let reference = referenceLocale(copie)
            let ancienne = source.referenceTrousseau == nil
            guard ancienne || source.referenceTrousseau == reference else { continue }
            do {
                let cle: Data
                if let existante = try trousseau.lireDonnees(reference: reference) {
                    cle = existante
                } else {
                    guard ancienne else { throw Erreur.IdentifiantsManquants }
                    cle = try nouvelleCleM3u()
                    try trousseau.enregistrer(cle, reference: reference)
                }
                if ancienne && FileManager.default.fileExists(atPath: copie.path) {
                    let nature = try copie.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
                    guard nature.isRegularFile == true, nature.isSymbolicLink != true else { throw Erreur.IdentifiantsManquants }
                    let contenu = try Data(contentsOf: copie)
                    try chiffrerM3u(cle: cle, contenu: contenu).write(to: copie, options: .atomic)
                }
                try coeur.ouvrirM3uLocal(source: source.id, reference: reference, cle: cle)
            } catch {
                message = String(localized: "Une liste locale est inaccessible. Vérifiez le Trousseau et l’espace libre, puis relancez Téloche.")
            }
        }
    }

    /// L'original reste chez l'utilisateur. Seule la copie chiffrée est écrite par Téloche.
    func ajouterM3u(nom: String, fichier: URL) {
        let acces = fichier.startAccessingSecurityScopedResource()
        defer { if acces { fichier.stopAccessingSecurityScopedResource() } }
        let copie = listes.appending(path: UUID().uuidString + ".m3u")
        let reference = referenceLocale(copie)
        guard faire({ () throws -> Void in
            let cle = try nouvelleCleM3u()
            let code = try chiffrerM3u(cle: cle, contenu: Data(contentsOf: fichier))
            try FileManager.default.createDirectory(at: listes, withIntermediateDirectories: true)
            try trousseau.enregistrer(cle, reference: reference)
            do {
                try code.write(to: copie, options: .atomic)
                let id = try coeur.ajouterSource(nom: nom, typeSource: .m3u, adresse: copie.path, referenceTrousseau: reference)
                do { try coeur.ouvrirM3uLocal(source: id, reference: reference, cle: cle) }
                catch {
                    try coeur.supprimerSource(source: id)
                    throw error
                }
            } catch {
                try? FileManager.default.removeItem(at: copie)
                trousseau.supprimer(reference: reference)
                throw error
            }
        }) != nil else { return }
        recharger()
        actualiserNouvelle()
    }

    /// Une source tout juste ajoutée se charge aussitôt, avec son avancement affiché.
    private func actualiserNouvelle() {
        guard let nouvelle = sources.max(by: { $0.id < $1.id }), nouvelle.derniereActualisation == nil else { return }
        Task { await actualiser(nouvelle) }
    }

    /// « Téléchargement des chaînes · 9 Mo » ; l'étape seule quand rien n'est encore reçu.
    nonisolated static func texte(_ a: Avancement) -> String {
        a.octets == 0 ? traduit(a.etape) : "\(traduit(a.etape)) · \(Int64(a.octets).formatted(.byteCount(style: .file)))"
    }

    /// Identifiants d'une source ; `nil` si elle n'en a pas.
    /// Lève `IdentifiantsManquants` si la source en attend mais que le Trousseau ne les a plus.
    func identifiants(de source: Source) throws -> Identifiants? {
        if let copie = copieLocale(source) {
            guard source.referenceTrousseau == referenceLocale(copie) else { throw Erreur.IdentifiantsManquants }
            return nil // La clé de cette liste est déjà chargée dans le cœur.
        }
        guard let reference = source.referenceTrousseau else {
            if source.typeSource == .xtream { throw Erreur.IdentifiantsManquants }
            return nil
        }
        guard let id = trousseau.lire(reference: reference) else { throw Erreur.IdentifiantsManquants }
        return reference.hasPrefix(Self.prefixeWeb) ? nil : id // adresse web : déjà donnée au cœur
    }

    func source(_ id: Int64) -> Source? { sources.first { $0.id == id } }

    /// Intervalles d'actualisation automatique (Réglages › Liste), en heures ; 0 : à la main seulement.
    var intervalles: IntervallesActualisation {
        faire { try coeur.intervallesActualisation() } ?? IntervallesActualisation(listesHeures: 24, guidesHeures: 24)
    }

    func reglerIntervalles(_ i: IntervallesActualisation) {
        faire { try coeur.reglerIntervallesActualisation(intervalles: i) }
    }

    /// `derniere` : « AAAA-MM-JJ HH:MM:SS » en UTC, comme l'écrit le cœur ; `nil` = jamais actualisée
    /// (toujours à faire, même « à la main seulement » : une source neuve ou restaurée doit se remplir).
    /// `heures` : intervalle choisi ; 0 : jamais d'actualisation automatique.
    nonisolated static func perimee(_ derniere: String?, maintenant: Date, heures: UInt32 = 24) -> Bool {
        guard let derniere else { return true }
        guard heures > 0 else { return false }
        guard let date = date(utc: derniere) else { return true }
        return maintenant.timeIntervalSince(date) > Double(heures) * 3600
    }

    /// Date écrite par le cœur (« AAAA-MM-JJ HH:MM:SS », UTC).
    nonisolated static func date(utc: String?) -> Date? {
        guard let utc else { return nil }
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "UTC")
        f.dateFormat = "yyyy-MM-dd HH:mm:ss"
        return f.date(from: utc)
    }

    /// La même, à l'heure de l'appareil : « 25 déc. 2026 à 19:38 ».
    nonisolated static func dateLocale(_ utc: String?) -> String? {
        date(utc: utc)?.formatted(date: .abbreviated, time: .shortened)
    }

    /// Vrai si une source est à actualiser (au lancement, puis toutes les 15 minutes).
    var listesAActualiser: Bool {
        let h = intervalles.listesHeures
        return sources.contains { $0.active && Modele.perimee($0.derniereActualisation, maintenant: Date(), heures: h) }
    }

    /// Au lancement, puis toutes les 15 minutes : actualise, l'une après l'autre, les sources dont la liste est trop ancienne.
    /// La liste enregistrée reste affichée et utilisable pendant ce temps.
    func actualiserAnciennes() async {
        let h = intervalles.listesHeures
        for s in sources where s.active && Modele.perimee(s.derniereActualisation, maintenant: Date(), heures: h) {
            await actualiser(s, discret: true)
        }
    }

    /// Télécharge la source puis renvoie le bilan à afficher. `discret` : actualisation automatique,
    /// sans alerte (le bilan reste lisible dans Réglages > Sources), sauf si les identifiants manquent.
    func actualiser(_ source: Source, discret: Bool = false) async {
        guard !enActualisation.contains(source.id) else { return }
        enActualisation.insert(source.id)
        let coeur = coeur, id = source.id
        let suivi = Task { [weak self] in
            while !Task.isCancelled {
                self?.avancements[id] = coeur.avancementSource(source: id)
                try? await Task.sleep(for: .milliseconds(500))
            }
        }
        defer {
            suivi.cancel()
            avancements[id] = nil
            enActualisation.remove(id)
        }
        // Le bilan n'est posé qu'à la fin : posé puis retiré, il faisait clignoter une alerte
        // qui empêchait d'ouvrir le lecteur (constaté sur iPhone le 2026-12-12).
        let texte: String?
        var reussite = false, accesRefuse = false
        do {
            let id = try identifiants(de: source)
            let bilan = try await coeur.actualiserSource(source: source.id, identifiants: id)
            verifierLogos(source: source.id)
            if source.typeSource == .xtream, let id { relireSeriesSuivies(source.id, id) }
            let r = try coeur.rapport(source: source.id)
            texte = String(localized: "\(source.nom) : \(bilan.ajoutees) ajoutées, \(bilan.conservees) conservées, \(bilan.retirees) retirées. \(r.auto + r.manuelles) associées, \(r.aVerifier) à vérifier, \(r.nonAssociees) non associées.")
            reussite = true
        } catch Erreur.LimiteAtteinte {
            texte = String(localized: "\(source.nom) : un flux utilise la connexion de cette source. Arrêtez la lecture ou réessayez plus tard.")
        } catch {
            texte = Modele.texte(error)
            switch error { case Erreur.IdentifiantsRefuses, Erreur.IdentifiantsManquants: accesRefuse = true; default: break }
        }
        await rechargerHorsEcran()
        // Un bilan de réussite ne doit pas remplacer une alerte de lecture encore affichée.
        if reussite && !sourcesOuvertes && message != nil { return }
        if !discret || sourcesOuvertes || accesRefuse { message = texte }
    }

    /// Comme `recharger`, mais la lecture de la liste (≈ 0,4 s pour 72 000 lignes) se fait hors du fil de l'écran.
    func rechargerHorsEcran() async {
        let coeur = coeur
        do {
            let (s, c) = try await Task.detached { (try coeur.sources(), try coeur.chaines()) }.value
            sources = s
            revisionLogos += 1
            chaines = c
            editions = Dictionary(grouping: chaines.filter { $0.parent != nil }, by: { $0.parent! })
        } catch {
            message = Modele.texte(error)
        }
    }

    // MARK: Abonnement (Xtream)

    /// Une fin d'abonnement plus proche que ça est signalée (ligne en rouge, alerte au lancement).
    nonisolated static let preavisFin: TimeInterval = 7 * 24 * 3600

    /// « Abonnement jusqu'au 1 janv. 2027 · 1 connexion ouverte sur 2 · essai » ; `nil` sans information.
    nonisolated static func etatAbonnement(_ s: Source, maintenant: Date) -> String? {
        guard s.expiration != nil || s.statutCompte != nil else { return nil }
        var morceaux: [String] = []
        if let statut = s.statutCompte, statut.lowercased() != "active" { morceaux.append(String(localized: "Compte « \(statut) »")) }
        if let e = s.expiration {
            let fin = Date(timeIntervalSince1970: TimeInterval(e))
            // Certains fournisseurs écrivent une fin en 2099 pour « sans limite ».
            morceaux.append(fin.timeIntervalSince(maintenant) > 20 * 365 * 24 * 3600 ? String(localized: "Abonnement sans date de fin")
                            : fin < maintenant ? String(localized: "Abonnement terminé le \(fin.formatted(date: .abbreviated, time: .omitted))")
                            : String(localized: "Abonnement jusqu'au \(fin.formatted(date: .abbreviated, time: .omitted))"))
        }
        if let n = s.connexionsActives {
            let limite = s.limiteConnexions
            morceaux.append(String(localized: "\(Int(n)) connexions ouvertes sur \(limite.formatted())"))
        }
        if s.essai { morceaux.append(String(localized: "essai")) }
        return morceaux.joined(separator: " · ")
    }

    /// Abonnement terminé, refusé par le fournisseur, ou qui finit dans moins de 7 jours.
    nonisolated static func finProche(_ s: Source, maintenant: Date) -> Bool {
        if let statut = s.statutCompte, statut.lowercased() != "active" { return true }
        guard let e = s.expiration else { return false }
        return Date(timeIntervalSince1970: TimeInterval(e)).timeIntervalSince(maintenant) < preavisFin
    }

    /// Relit le bilan des sources hors du fil de l'écran (≈ 0,4 s sur une vraie base).
    func relireBilans() async {
        let coeur = coeur
        guard let liste = try? await Task.detached(operation: { try coeur.bilanSources() }).value else { return }
        bilans = Dictionary(uniqueKeysWithValues: liste.map { ($0.source, $0) })
    }

    /// Bilan d'une source en quelques lignes : ce qu'elle apporte, puis comment elle se comporte.
    nonisolated static func texte(_ b: BilanSource) -> String {
        var lignes = [String(localized: "\(Int(b.chaines)) chaînes") + (b.exclusives > 0 ? String(localized: ", dont \(Int(b.exclusives)) seulement ici") : "")]
        if b.fluxMesures == 0 {
            lignes.append(String(localized: "Aucun flux mesuré pour l'instant"))
        } else {
            var etat = String(localized: "Flux en ligne : \(b.fluxEnLigne) sur \(b.fluxMesures) mesurés")
            if b.fluxSignales > 0 { etat += " · " + String(localized: "\(Int(b.fluxSignales)) signalés") }
            lignes.append(etat)
            let qualites = [(b.uhd, "UHD"), (b.fhd, "FHD"), (b.hd, "HD"), (b.sd, "SD")].filter { $0.0 > 0 }.map { "\($0.0) \($0.1)" }
            var q = qualites.isEmpty ? "" : String(localized: "Meilleure qualité : \(qualites.joined(separator: ", "))")
            if let ms = b.demarrageMs {
                let s = (Double(ms) / 1000).formatted(.number.precision(.fractionLength(1)))
                q += q.isEmpty ? String(localized: "Démarrage en \(s) s") : " · " + String(localized: "démarrage en \(s) s")
            }
            if !q.isEmpty { lignes.append(q) }
        }
        if b.minutesRegardees > 0 { lignes.append(String(localized: "Regardée \(Int(b.minutesRegardees)) min ces 7 derniers jours")) }
        return lignes.joined(separator: "\n")
    }

    /// Relit l'état des comptes Xtream (sans télécharger les listes). Silencieux en cas d'échec réseau.
    func verifierComptes() async {
        for s in sources where s.typeSource == .xtream {
            guard let id = try? identifiants(de: s) else { continue }
            _ = try? await coeur.verifierCompte(source: s.id, identifiants: id)
        }
        faire { sources = try coeur.sources() }
    }

    /// Sources activées dont l'abonnement finit bientôt.
    nonisolated static func aPrevenir(_ sources: [Source], maintenant: Date) -> [Source] {
        sources.filter { $0.active && finProche($0, maintenant: maintenant) }
    }

    /// Au lancement, une fois par jour au plus : prévient qu'un abonnement finit bientôt.
    func alerterFinAbonnement(maintenant: Date = .now, reglages: UserDefaults = .standard) {
        let proches = Modele.aPrevenir(sources, maintenant: maintenant)
        let jour = maintenant.formatted(.iso8601.year().month().day())
        guard !proches.isEmpty, reglages.string(forKey: "alerteAbonnement") != jour else { return }
        reglages.set(jour, forKey: "alerteAbonnement")
        message = proches.map { String(localized: "« \($0.nom) » : \(Modele.etatAbonnement($0, maintenant: maintenant) ?? "")") }.joined(separator: "\n")
            + "\n" + String(localized: "Pensez à renouveler l'abonnement auprès du fournisseur.")
    }

    func supprimer(_ source: Source) {
        controlesLogos.removeValue(forKey: source.id)?.cancel()
        guard faire({ try coeur.supprimerSource(source: source.id) }) != nil else { return }
        if let copie = copieLocale(source) {
            // Ne jamais supprimer récursivement un répertoire à la place du fichier attendu.
            if unlink(copie.path) != 0 && errno != ENOENT {
                message = String(localized: "La copie privée de la liste n’a pas pu être supprimée.")
            }
            do { try trousseau.effacer(reference: referenceLocale(copie)) }
            catch { message = String(localized: "La clé de cette liste n’a pas pu être supprimée du Trousseau.") }
        } else if let reference = source.referenceTrousseau {
            trousseau.supprimer(reference: reference)
        }
        recharger()
    }

    func renommer(_ source: Source, en nom: String) {
        faire { try coeur.renommerSource(source: source.id, nom: nom) }
        recharger()
    }

    func definirAgent(_ source: Source, _ agent: String) {
        faire { try coeur.definirAgent(source: source.id, agent: agent) }
        recharger()
    }

    func forcerLimite(_ source: Source, _ limite: UInt32?) {
        faire { try coeur.forcerLimite(source: source.id, limite: limite) }
        recharger()
    }

    /// Couper une source retire ses flux de la liste, des menus et du secours ; la rallumer les rend.
    func activer(_ source: Source, _ active: Bool) {
        faire { try coeur.activerSource(source: source.id, active: active) }
        recharger()
    }

    func definirGuideParallele(_ source: Source, _ parallele: Bool) {
        faire { try coeur.definirGuideParallele(source: source.id, parallele: parallele) }
        sources = faire { try coeur.sources() } ?? sources
    }
}
