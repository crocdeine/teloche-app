// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

/// Rangement de la page Chaînes, gardé d'une ouverture à l'autre.
nonisolated enum RangementChaines: String, CaseIterable {
    case categories, bouquets

    static let cle = "chaines.rangement"

    var titre: String {
        switch self {
        case .categories: String(localized: "Catégories")
        case .bouquets: String(localized: "Bouquets")
        }
    }
}

/// Chaîne d'un rayon ; ses éditions régionales deviennent des enfants repliables.
nonisolated struct Noeud: Identifiable, Equatable {
    let chaine: ChaineListe
    let enfants: [Noeud]?
    /// Rangée sous sa chaîne (France 3 Bretagne sous France 3).
    let estEdition: Bool
    var id: String { chaine.id }

    init(chaine: ChaineListe, editions: [ChaineListe] = [], estEdition: Bool = false) {
        self.chaine = chaine
        self.estEdition = estEdition
        enfants = editions.isEmpty ? nil : editions.map { Noeud(chaine: $0, estEdition: true) }
    }
}

/// Rayon de la page Chaînes (version B) : Favoris, Récentes, puis les
/// catégories ou les bouquets de chaque pays.
nonisolated struct RayonChaines: Identifiable, Equatable {
    struct Bloc: Identifiable, Equatable {
        let id: String
        /// Vide : le rayon n'a qu'un bloc.
        let titre: String
        let noeuds: [Noeud]
        var chaines: [ChaineListe] { noeuds.map(\.chaine) }
    }

    /// Ce qui oblige à recalculer les rayons.
    struct Demande: Equatable {
        let chaines: [ChaineListe]
        let rangement: RangementChaines
        let choisis: [String]?
    }

    static let favoris = "favoris"
    static let recentes = "recentes"
    /// Faux pays du rayon « Autres pays » : chaînes de pays non choisis, que diffuse une liste d'un pays choisi.
    static let ailleurs = "AILLEURS"

    let id: String
    let titre: String
    /// Code du pays ; `nil` : Favoris et Récentes.
    let pays: String?
    let blocs: [Bloc]

    var chaines: [ChaineListe] { blocs.flatMap(\.chaines) }
    var nombre: Int { blocs.reduce(0) { $0 + $1.noeuds.count } }
    /// Premières chaînes, pour les petits logos de l'iPhone.
    var apercu: [Noeud] { Array(blocs.lazy.flatMap(\.noeuds).prefix(6)) }

    /// Pays présents, dans l'ordre d'affichage ; « Autres pays » n'en est pas un.
    static func pays(de rayons: [RayonChaines]) -> [String] {
        var dejaVus: Set = [ailleurs]
        return rayons.compactMap(\.pays).filter { dejaVus.insert($0).inserted }
    }

    /// Pays dépliés, d'après le choix gardé (codes séparés par des virgules) ; `nil`, jamais touché : le premier seulement.
    static func paysDeplies(_ choix: String?, parmi pays: [String]) -> [String] {
        choix.map { $0.split(separator: ",").map(String.init) } ?? Array(pays.prefix(1))
    }

    private init(id: String, titre: String, pays: String? = nil, blocs: [Bloc]) {
        self.id = id
        self.titre = titre
        self.pays = pays
        self.blocs = blocs
    }

    private init(id: String, titre: String, pays: String? = nil, noeuds: [Noeud]) {
        self.init(id: id, titre: titre, pays: pays, blocs: [Bloc(id: "", titre: "", noeuds: noeuds)])
    }

    /// Une fois par changement de la liste, sans bloquer l'écran : elle peut compter 70 000 lignes.
    @MainActor static func horsEcran(_ modele: Modele, par rangement: RangementChaines) async -> [RayonChaines] {
        await Task.detached { [chaines = modele.chaines, editions = modele.editions, choisis = modele.paysAffiches] in
            calculer(chaines, editions: editions, par: rangement, choisis: choisis)
        }.value
    }

    /// `choisis` : pays choisis dans Réglages, seuls à ouvrir des rayons ; `nil` : tous.
    static func calculer(_ chaines: [ChaineListe], editions: [String: [ChaineListe]], par rangement: RangementChaines,
                         choisis: [String]?) -> [RayonChaines] {
        let choisis = choisis.map(Set.init)
        func estChoisie(_ chaine: ChaineListe) -> Bool { choisis?.contains(chaine.pays) ?? true }

        /// La chaîne elle-même ou, sans flux (France 3 national absent), sa première édition lisible.
        func noeud(_ chaine: ChaineListe, sauf favorites: Set<String> = []) -> Noeud {
            let siennes = editions[chaine.id] ?? []
            let montree = chaine.nbVariantes > 0 ? chaine : siennes.first { $0.nbVariantes > 0 } ?? chaine
            return Noeud(chaine: montree, editions: siennes.filter { $0.id != montree.id && !favorites.contains($0.id) })
        }

        let premieres = chaines.filter { $0.parent == nil }
        // Une édition en favori a sa propre place : elle n'est pas répétée sous sa chaîne.
        let etoiles = chaines.filter(\.favori), idsEtoiles = Set(etoiles.map(\.id))
        var dejaVues = Set<String>()
        let favorites = etoiles.map { noeud($0, sauf: idsEtoiles) }.filter { dejaVues.insert($0.id).inserted }
        // Une édition regardée compte pour sa chaîne.
        let vues = Dictionary(chaines.compactMap { c in c.vueLe.map { (c.parent ?? c.id, $0) } }, uniquingKeysWith: max)
        let regardees = premieres.filter { vues[$0.id] != nil }.sorted { vues[$0.id]! > vues[$1.id]! }.prefix(10).map { noeud($0) }

        // Une chaîne déplacée à la main suit sa nouvelle catégorie : celle-ci appartient au pays de la plupart de ses chaînes.
        let paysDesCategories = Dictionary(grouping: premieres.filter(estChoisie), by: categorie).mapValues { groupe in
            Dictionary(grouping: groupe, by: \.pays).max { ($0.value.count, $1.key) < ($1.value.count, $0.key) }!.key
        }

        struct Cle: Hashable { let pays, nom: String }
        struct Etagere { var rang: UInt32; let position: Int; var contenu: [(categorie: String, noeud: Noeud)] = [] }
        var etageres: [Cle: Etagere] = [:]
        var dAilleurs: [String: [Noeud]] = [:]
        for (position, chaine) in premieres.enumerated() {
            let categorie = categorie(chaine)
            guard let pays = paysDesCategories[categorie] else {
                dAilleurs[chaine.pays, default: []].append(noeud(chaine))
                continue
            }
            let nom = nomSansPays(categorie, pays: pays)
            // Sans bouquet, la chaîne reste dans sa catégorie, après les bouquets.
            let bouquet = rangement == .bouquets && estChoisie(chaine) ? chaine.bouquet : nil
            let cle = bouquet.map { Cle(pays: chaine.pays, nom: $0) } ?? Cle(pays: pays, nom: nom)
            let rang = bouquet == nil ? .max : chaine.rangBouquet
            etageres[cle, default: Etagere(rang: rang, position: position)].contenu.append((nom, noeud(chaine)))
            etageres[cle]!.rang = min(etageres[cle]!.rang, rang)
        }

        let blocsDAilleurs = ranger(dAilleurs.keys).map { Bloc(id: $0, titre: Modele.nomPays($0), noeuds: dAilleurs[$0]!) }
        return [RayonChaines(id: favoris, titre: String(localized: "Favoris"), noeuds: favorites),
                RayonChaines(id: recentes, titre: String(localized: "Récentes"), noeuds: regardees)]
            + ranger(Set(etageres.keys.map(\.pays))).flatMap { code in
                etageres.filter { $0.key.pays == code }
                    .sorted { ($0.value.rang, $0.value.position) < ($1.value.rang, $1.value.position) }
                    .map { cle, etagere in
                        let id = "\(code)/\(cle.nom)", titre = traduitCategorie(cle.nom)
                        // « Général » réunit plus de la moitié des chaînes : découpé par catégorie.
                        return etagere.rang == 0
                            ? RayonChaines(id: id, titre: titre, pays: code, blocs: parCategorie(etagere.contenu))
                            : RayonChaines(id: id, titre: titre, pays: code, noeuds: etagere.contenu.map(\.noeud))
                    }
            }
            + (blocsDAilleurs.isEmpty ? [] : [RayonChaines(id: ailleurs, titre: String(localized: "Autres pays"), pays: ailleurs, blocs: blocsDAilleurs)])
    }

    private static func parCategorie(_ contenu: [(categorie: String, noeud: Noeud)]) -> [Bloc] {
        let groupes = Dictionary(grouping: contenu, by: \.categorie)
        var dejaVues = Set<String>()
        return contenu.map(\.categorie).filter { dejaVues.insert($0).inserted }
            .map { Bloc(id: $0, titre: traduitCategorie($0), noeuds: groupes[$0]!.map(\.noeud)) }
    }

    private static func categorie(_ chaine: ChaineListe) -> String { chaine.categorie ?? "Autres" }

    /// « Belgique › Sport » se lit déjà sous « Belgique » : « Sport » ; « Radio BE » : « Radio ».
    private static func nomSansPays(_ categorie: String, pays: String) -> String {
        if categorie == "Radio \(pays)" { return "Radio" }
        guard pays != "FR", pays != "THEMES", let coupe = categorie.range(of: " › ") else { return categorie }
        return String(categorie[coupe.upperBound...])
    }

    private static func ranger(_ pays: some Collection<String>) -> [String] {
        pays.sorted {
            let (a, b) = (rang(pays: $0), rang(pays: $1))
            return a == b ? Modele.nomPays($0).localizedCompare(Modele.nomPays($1)) == .orderedAscending : a < b
        }
    }

    /// Pays de l'appareil, puis les autres, puis les thématiques, les adultes et le pays inconnu.
    private static func rang(pays: String) -> Int {
        pays == Modele.paysAppareil ? -1 : ["THEMES", "ADULTES", "?"].firstIndex(of: pays).map { $0 + 1 } ?? 0
    }
}
