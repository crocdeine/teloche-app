// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Une ligne du menu « Version » du lecteur : « Français · 1080p ».
struct VersionLisible: Identifiable {
    enum Entree {
        case film(VersionFilm), serie(VersionSerie)
    }

    let entree: Entree
    let libelle: String

    /// Même forme que `ContenuVideo.version`.
    var id: String {
        switch entree {
        case .film(let v): "\(v.source)-\(v.vodId)"
        case .serie(let v): "\(v.source)-\(v.seriesId)"
        }
    }

    /// Ajoute le nom de la source aux libellés qui se répètent.
    static func distinguer(_ l: [(libelle: String, source: String)]) -> [String] {
        l.map { v in l.count { $0.libelle == v.libelle } > 1 ? "\(v.libelle) · \(v.source)" : v.libelle }
    }
}

extension Modele {
    func versionsLisibles(_ contenu: ContenuVideo) -> [VersionLisible] {
        let l: [(entree: VersionLisible.Entree, libelle: String, source: Int64)] = switch contenu {
        case .film(let f, _):
            versionsConnues(f, nil).map { (.film($0), "\(FicheFilmVue.langue($0.langue)) · \(FicheFilmVue.qualite($0))", $0.source) }
        case .episode(let s, _):
            ((try? coeur.versionsSerie(source: s.source, seriesId: s.seriesId)) ?? [])
                .map { (.serie($0), "\(FicheFilmVue.langue($0.langue)) · \($0.libelleQualite)", $0.source) }
        }
        let libelles = VersionLisible.distinguer(l.map { ($0.libelle, source($0.source)?.nom ?? "") })
        return zip(l, libelles).map { VersionLisible(entree: $0.entree, libelle: $1) }
    }

    /// Le même film ou le même épisode dans la version choisie ; `nil` si l'épisode n'y est pas.
    func contenu(_ contenu: ContenuVideo, dans version: VersionLisible) async -> VersionDeSecours? {
        switch (contenu, version.entree) {
        case (.film(let f, _), .film(let v)): VersionDeSecours(contenu: .film(f, v), qualite: v.qualite, rapport: 1)
        case (.episode(_, let e), .serie(let v)): await episode(e, dans: v)
        default: nil
        }
    }
}
