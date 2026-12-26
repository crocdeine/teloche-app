// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Network

/// Que tenter quand le flux d'un film ou d'un épisode tombe : la même version une fois, puis d'autres
/// versions dans la même langue. Tout repart à zéro dès que l'image a repris une minute.
struct SecoursVideo {
    enum Essai { case meme, autre, aucun }

    /// Autres versions essayées pour une même panne, au plus.
    static let maximum = 3
    /// Où la lecture est repartie en dernier.
    var depart: UInt32?
    private(set) var ecartees: Set<String> = []
    private var essais = 0

    mutating func tomber(version: String, position: UInt32) -> Essai {
        if let depart, position >= depart + 60 { self = SecoursVideo() }
        essais += 1
        if essais == 1 { return .meme }
        ecartees.insert(version)
        return ecartees.count > Self.maximum ? .aucun : .autre
    }

    /// Appareil relié à un réseau ; sinon, inutile d'essayer d'autres versions.
    static func reseau() async -> Bool {
        for await chemin in NWPathMonitor() { return chemin.status == .satisfied }
        return true
    }

    /// Rend la main quand le réseau est revenu (ou la tâche annulée), avec un instant pour qu'il réponde.
    static func retourReseau() async {
        for await chemin in NWPathMonitor() where chemin.status == .satisfied { break }
        try? await Task.sleep(for: .seconds(2))
    }

    /// Ouvre dès que le téléchargement de la liste rend la connexion de la source ; `enAttente` à chaque refus.
    @MainActor static func quandLaListeEstRecue<T>(pause: Duration = .seconds(1), enAttente: () -> Void, ouvrir: () throws -> T) async throws -> T {
        while true {
            do { return try ouvrir() } catch Erreur.ConnexionPriseParListe {
                enAttente()
                try await Task.sleep(for: pause)
            }
        }
    }

    /// Même langue principale ; une langue inconnue n'est jamais supposée la bonne.
    static func memeLangue(_ a: String?, _ b: String?) -> Bool {
        guard let principale = a?.split(separator: "+").first, let b else { return false }
        return b.split(separator: "+").contains(principale)
    }
}

/// Repère un film arrêté sans que VLC annonce d'erreur : serveur muet au démarrage, connexion coupée
/// (VLC se met seul en pause) ou image figée. Dans les trois cas, la position ne bouge plus.
struct BlocageVideo {
    static let demarrage: Duration = .seconds(30)
    static let figee: Duration = .seconds(15)
    private var position: UInt32?
    private var depuis: Duration = .zero
    private var commence = false

    /// `suspendu` : pause voulue, ou app qui n'est pas au premier plan sur iPhone.
    mutating func examiner(position p: UInt32, suspendu: Bool, a t: Duration) -> Bool {
        if suspendu || p != position {
            if let position, p != position { commence = true }
            (position, depuis) = (p, t)
            return false
        }
        return t - depuis >= (commence ? Self.figee : Self.demarrage)
    }
}

struct VersionDeSecours {
    let contenu: ContenuVideo
    let qualite: String?
    /// Durée de cette version sur celle de la précédente : certaines sont accélérées de 4 %.
    let rapport: Double
}

extension Modele {
    /// Autre version de la même vidéo, dans la même langue ; la même qualité d'abord.
    func versionDeSecours(_ contenu: ContenuVideo, sauf ecartees: Set<String>) async -> VersionDeSecours? {
        switch contenu {
        case .film(let film, _):
            let toutes = (try? coeur.versionsFilm(source: film.source, vodId: film.vodId, langueOriginale: nil, pays: [])) ?? []
            let candidats = toutes.map { (contenu: ContenuVideo.film(film, $0), langue: $0.langue, qualite: $0.qualite) }
            guard let ici = candidats.first(where: { $0.contenu.version == contenu.version }) else { return nil }
            let possibles = candidats.filter { !ecartees.contains($0.contenu.version) && SecoursVideo.memeLangue(ici.langue, $0.langue) }
            return (possibles.first { $0.qualite == ici.qualite } ?? possibles.first)
                .map { VersionDeSecours(contenu: $0.contenu, qualite: $0.qualite, rapport: 1) }
        case .episode(let serie, let episode):
            let toutes = (try? coeur.versionsSerie(source: serie.source, seriesId: serie.seriesId)) ?? []
            guard let ici = toutes.first(where: { $0.source == serie.source && $0.seriesId == serie.seriesId }) else { return nil }
            let possibles = toutes.filter { !ecartees.contains("\($0.source)-\($0.seriesId)") && SecoursVideo.memeLangue(ici.langue, $0.langue) }
            for v in possibles.filter({ $0.qualite == ici.qualite }) + possibles.filter({ $0.qualite != ici.qualite }) {
                guard !Task.isCancelled else { return nil }
                if let trouvee = await self.episode(episode, dans: v) { return trouvee }
            }
            return nil
        }
    }

    /// Le même épisode dans une autre version de la série ; `nil` s'il n'y est pas.
    func episode(_ episode: Episode, dans v: VersionSerie) async -> VersionDeSecours? {
        guard let (_, acces) = try? acces(v.source),
              let p = try? await coeur.episodeDansVersion(source: v.source, seriesId: v.seriesId, saison: episode.saison, numero: episode.numero,
                                                          dureeS: episode.dureeS, identifiants: acces) else { return nil }
        let rapport = if let avant = episode.dureeS, let apres = p.episode.dureeS, avant > 0, apres > 0 { Double(apres) / Double(avant) } else { 1.0 }
        return VersionDeSecours(contenu: .episode(p.serie, p.episode), qualite: v.qualite, rapport: rapport)
    }
}
