// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

/// Tout ce qu'une recherche trouve : chaînes, programmes du guide, séries et films.
nonisolated struct ResultatsRecherche: Sendable {
    /// Dans l'ordre de la page.
    enum Categorie: CaseIterable, Sendable {
        case chaines, programmes, series, films

        var titre: String {
            switch self {
            case .chaines: String(localized: "Chaînes")
            case .programmes: String(localized: "Programmes TV")
            case .series: String(localized: "Séries")
            case .films: String(localized: "Films")
            }
        }
    }

    struct ProgrammeDeChaine: Hashable, Sendable {
        let chaine: ChaineListe
        let programme: ProgrammeTv
    }

    /// Plafonds de lecture ; au-delà, le compte s'écrit « 60+ ».
    static let plafondProgrammes: UInt32 = 200 // maximum du cœur
    static let plafondTitres: UInt32 = 60

    let texte: String
    var chaines: [ChaineListe] = []
    var programmes: [ProgrammeDeChaine] = []
    var series: [Serie] = []
    var films: [Film] = []
    /// Catégories qui ont plus de résultats que ceux lus.
    var suite: Set<Categorie> = []
    /// Une des lectures a échoué.
    var incomplet = false

    init(texte: String) { self.texte = texte }

    func nombre(_ categorie: Categorie) -> Int {
        switch categorie {
        case .chaines: chaines.count
        case .programmes: programmes.count
        case .series: series.count
        case .films: films.count
        }
    }

    func compte(_ categorie: Categorie) -> String {
        "\(nombre(categorie))\(suite.contains(categorie) ? "+" : "")"
    }

    var presentes: [Categorie] { Categorie.allCases.filter { nombre($0) > 0 } }
    var vide: Bool { presentes.isEmpty }

    /// Le filtre choisi, ou `nil` (« Tout ») s'il n'a plus aucun résultat.
    func filtre(_ choix: Categorie?) -> Categorie? { choix.flatMap { nombre($0) > 0 ? $0 : nil } }

    /// Chaînes, séries et films. Lit la base : à appeler hors du fil de l'écran.
    static func chercher(_ texte: String, chaines: [ChaineListe], coeur: Coeur) -> ResultatsRecherche {
        var r = ResultatsRecherche(texte: texte)
        r.chaines = RechercheChaines.trouverAvecEditions(texte, dans: chaines)
        do {
            let series = try coeur.chercherSeries(texte: texte, limite: plafondTitres + 1)
            r.series = Array(series.prefix(Int(plafondTitres)))
            if series.count > plafondTitres { r.suite.insert(.series) }
        } catch { r.incomplet = true }
        do {
            let films = try coeur.chercherFilms(texte: texte, limite: plafondTitres + 1)
            r.films = Array(films.prefix(Int(plafondTitres)))
            if films.count > plafondTitres { r.suite.insert(.films) }
        } catch { r.incomplet = true }
        return r
    }

    /// Ajoute les programmes du guide : à part, car un gros guide prend plusieurs secondes à lire.
    func avecProgrammes(dans chaines: [ChaineListe], coeur: Coeur, maintenant: Int64) -> ResultatsRecherche {
        var r = self
        do {
            let trouves = try coeur.chercherProgrammes(texte: texte, maintenant: maintenant, limite: Self.plafondProgrammes)
            r.programmes = Self.programmes(trouves, dans: chaines)
            if trouves.count >= Self.plafondProgrammes { r.suite.insert(.programmes) }
        } catch { r.incomplet = true }
        return r
    }

    /// Programmes des chaînes lisibles de la liste. Une édition ne répète pas le programme de sa chaîne
    /// (le journal de France 3 n'apparaît pas une fois par région).
    static func programmes(_ trouves: [ProgrammeTrouve], dans chaines: [ChaineListe]) -> [ProgrammeDeChaine] {
        struct Passage: Hashable { let chaine: String, debut: Int64, titre: String }
        let lisibles = Dictionary(chaines.filter { $0.nbVariantes > 0 }.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        let retenus = trouves.compactMap { t in lisibles[t.chaine].map { ProgrammeDeChaine(chaine: $0, programme: t.programme) } }
        let passages = Set(retenus.map { Passage(chaine: $0.chaine.id, debut: $0.programme.debut, titre: $0.programme.titre) })
        return retenus.filter { r in
            guard let parent = r.chaine.parent else { return true }
            return !passages.contains(Passage(chaine: parent, debut: r.programme.debut, titre: r.programme.titre))
        }
    }
}
