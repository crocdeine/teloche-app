import SwiftUI

enum TempsFilm {
    nonisolated static func libelle(_ secondes: UInt32) -> String {
        let fin = String(format: "%02u", secondes % 60)
        let minutes = secondes / 60
        if minutes < 60 { return "\(minutes):\(fin)" }
        return String(format: "%u:%02u:", minutes / 60, minutes % 60) + fin
    }
}

/// Appelée depuis le fil de l'écran, une fonction `async` du cœur y fait aussi ses calculs et ses
/// requêtes (83 % de ce fil mesurés pendant l'analyse des films) : ici, elle tourne à part.
@concurrent nonisolated func horsEcran<T: Sendable>(_ travail: @Sendable () async throws -> T) async rethrows -> T {
    try await travail()
}

extension Modele {
    /// Langue des titres demandés à TMDB : celle de l'appareil (« fr-FR »).
    static var langueTmdb: String {
        let langue = Locale.preferredLanguages.first ?? "en-US"
        // TMDB attend un pays (« zh-CN »), Apple donne une écriture (« zh-Hans-CN »).
        return langue.hasPrefix("zh-Hans") ? "zh-CN" : langue.hasPrefix("zh-Hant") ? "zh-TW" : langue
    }

    /// Reconnaît sur TMDB les films affichés (titre dans la langue de l'app, doublons réunis), puis relit les listes.
    func reconnaitre(_ films: [Film]) {
        guard let cle = Trousseau.cleTmdb, !films.isEmpty else { return }
        Task { [coeur] in
            let langue = Self.langueTmdb
            if let n = try? await horsEcran({ try await coeur.reconnaitreFilms(films: films, cleTmdb: cle, langue: langue) }), n > 0 {
                revisionFilms += 1
            }
        }
    }

    /// Cherche sur TMDB, tout seul et sans pause, les films puis les séries pas encore cherchés, les plus
    /// récents d'abord. Tout fait : attend les nouveautés des sources.
    func reconnaitreEnFond() async {
        plateformesDuPays = (try? coeur.plateformesDuPays()) ?? []
        logosPlateformes = (try? coeur.logosPlateformes()) ?? [:]
        let langue = Self.langueTmdb
        // La liste des plateformes (des milliers de pages TMDB) tourne à part : avant, l'analyse
        // attendait qu'elle finisse et restait à 0.
        async let plateformes: Void = actualiserPlateformesEnFond()
        while !Task.isCancelled {
            var pause = Duration.seconds(600)
            let actualisees = sources.map(\.derniereActualisation)
            // Avant le premier lot : dès la clé enregistrée, la page montre « 0 sur N ».
            await lireEtatsAnalyse()
            if let cle = Trousseau.cleTmdb {
                let avant = (etatFilms?.cherches ?? 0) + (etatSeries?.cherches ?? 0)
                var erreur: String?
                // Un lot de chaque à tour de rôle : une réponse illisible d'un côté n'arrête pas l'autre.
                do {
                    if try await horsEcran({ try await coeur.reconnaitreSuite(limite: 100, cleTmdb: cle, langue: langue) }) > 0 { revisionFilms += 1 }
                } catch { erreur = Self.panneAnalyse(error) }
                await lireEtatsAnalyse()
                do {
                    if try await horsEcran({ try await coeur.reconnaitreSuiteSeries(limite: 100, cleTmdb: cle, langue: langue) }) > 0 { revisionSeries += 1 }
                } catch { erreur = erreur ?? Self.panneAnalyse(error) }
                await lireEtatsAnalyse()
                erreurAnalyse = erreur
                let apres = (etatFilms?.cherches ?? 0) + (etatSeries?.cherches ?? 0)
                pause = Self.pauseAnalyse(finie: analyseFinie, avance: apres != avant, erreur: erreur != nil)
            }
            // Réveillé par une clé TMDB tout juste enregistrée ou une source qui vient d'être actualisée.
            let debut = ContinuousClock.now
            let avaitCle = Trousseau.cleTmdb != nil
            while !Task.isCancelled && ContinuousClock.now - debut < pause && (avaitCle || Trousseau.cleTmdb == nil)
                    && actualisees == sources.map(\.derniereActualisation) {
                try? await Task.sleep(for: .seconds(1))
            }
        }
        await plateformes
    }

    /// Tous les films et toutes les séries des sources actives ont été cherchés.
    var analyseFinie: Bool { [etatFilms, etatSeries].allSatisfy { e in e.map { $0.cherches >= $0.films } ?? true } }

    nonisolated static func pauseAnalyse(finie: Bool, avance: Bool, erreur: Bool) -> Duration {
        if erreur { .seconds(60) } else if finie { .seconds(600) } else { avance ? .zero : .seconds(60) }
    }

    /// Compte hors du fil de l'écran : ces requêtes parcourent tout le catalogue.
    private func lireEtatsAnalyse() async {
        let coeur = coeur
        (etatFilms, etatSeries) = await Task.detached { (try? coeur.etatReconnaissance(), try? coeur.etatReconnaissanceSeries()) }.value
    }

    /// Toujours dire pourquoi l'analyse s'arrête ; elle réessaie d'elle-même après une minute.
    private static func panneAnalyse(_ erreur: Error) -> String {
        switch erreur {
        case Erreur.IdentifiantsRefuses: String(localized: "TMDB refuse la clé : vérifiez-la ci-dessus.")
        case Erreur.LimiteAtteinte: String(localized: "TMDB demande de patienter : l’analyse reprend d’elle-même dans une minute.")
        case Erreur.Reseau: String(localized: "Connexion à TMDB perdue : l’analyse reprend d’elle-même dans une minute.")
        default: String(localized: "\(texte(erreur)) L’analyse reprend d’elle-même dans une minute.")
        }
    }

    /// « Synchroniser » : redemande leur liste aux sources Xtream actives, une par une. L'analyse des
    /// nouveautés suit d'elle-même (`reconnaitreEnFond` se réveille).
    func synchroniser() async {
        for s in sources where s.active && s.typeSource == .xtream { await actualiser(s) }
    }

    /// Films et séries de chaque plateforme dans le pays de l'app (TMDB/JustWatch), une fois par semaine :
    /// vérifié toutes les heures, ou dès qu'une clé TMDB est enregistrée.
    private func actualiserPlateformesEnFond() async {
        let region = Locale.current.region?.identifier ?? "FR", langue = Self.langueTmdb
        while !Task.isCancelled {
            if let cle = Trousseau.cleTmdb,
               let n = try? await horsEcran({ try await coeur.actualiserPlateformes(cleTmdb: cle, region: region, langue: langue, forcer: false) }),
               n > 0 {
                plateformesDuPays = (try? coeur.plateformesDuPays()) ?? []
                logosPlateformes = (try? coeur.logosPlateformes()) ?? [:]
                revisionFilms += 1
            }
            if let cle = Trousseau.cleTmdb,
               let n = try? await horsEcran({ try await coeur.actualiserPlateformesSeries(cleTmdb: cle, region: region, langue: langue, forcer: false) }),
               n > 0 { revisionSeries += 1 }
            let debut = ContinuousClock.now
            let avaitCle = Trousseau.cleTmdb != nil
            while !Task.isCancelled && ContinuousClock.now - debut < .seconds(3600) && (avaitCle || Trousseau.cleTmdb == nil) {
                try? await Task.sleep(for: .seconds(5))
            }
        }
    }

    func accesFilm(_ film: Film) throws -> (Source, Identifiants) { try acces(film.source) }

    /// Source Xtream et ses identifiants, pour ouvrir un film ou une série.
    func acces(_ id: Int64) throws -> (Source, Identifiants) {
        guard let source = source(id), let acces = try identifiants(de: source) else { throw ErreurLectureFavori.indisponible }
        return (source, acces)
    }
}
