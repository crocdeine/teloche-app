// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import CoreSpotlight
import Foundation
import OSLog
import UniformTypeIdentifiers

struct FavoriSpotlight: Equatable {
    let id: String
    let nom: String

    static func estDisponible(_ chaine: ChaineListe) -> Bool {
        chaine.favori && chaine.nbVariantes > 0
    }

    static func disponibles(dans chaines: [ChaineListe]) -> [Self] {
        chaines.filter(estDisponible).map { Self(id: $0.id, nom: $0.nom) }
    }
}

@MainActor
final class SpotlightFavoris {
    private static let domaine = "teloche.favoris"
    private static let prefixe = domaine + ":"
    private let index = CSSearchableIndex(name: domaine)
    private let journal = Logger(subsystem: "io.github.crocdeine.teloche", category: "Spotlight")
    private var dernierIndex: [FavoriSpotlight]?
    private var aIndexer: [FavoriSpotlight]?
    private var enCours = false

    func actualiser(_ favoris: [FavoriSpotlight]) {
        guard CSSearchableIndex.isIndexingAvailable() else { return }
        aIndexer = favoris
        guard !enCours else { return }
        enCours = true
        Task {
            defer { enCours = false }
            while let suivants = aIndexer {
                aIndexer = nil
                guard suivants != dernierIndex else { continue }
                do {
                    if let dernierIndex {
                        let conserves = Set(suivants.map(\.id))
                        let retires = dernierIndex.filter { !conserves.contains($0.id) }
                        if !retires.isEmpty {
                            try await index.deleteSearchableItems(withIdentifiers: retires.map { Self.prefixe + $0.id })
                        }
                    } else {
                        // Réconcilie le domaine seul après un redémarrage ou une écriture interrompue.
                        try await index.deleteSearchableItems(withDomainIdentifiers: [Self.domaine])
                    }
                    if !suivants.isEmpty { try await index.indexSearchableItems(suivants.map(Self.element)) }
                    dernierIndex = suivants
                } catch {
                    dernierIndex = nil
                    journal.error("Impossible d’actualiser l’index des favoris.")
                }
            }
        }
    }

    static func element(_ favori: FavoriSpotlight) -> CSSearchableItem {
        let attributs = CSSearchableItemAttributeSet(contentType: .item)
        attributs.title = favori.nom
        attributs.contentDescription = String(localized: "Chaîne favorite dans Téloche")
        let element = CSSearchableItem(uniqueIdentifier: prefixe + favori.id, domainIdentifier: domaine, attributeSet: attributs)
        element.expirationDate = .distantFuture
        return element
    }

    static func identifiant(de activite: NSUserActivity) -> String? {
        guard activite.activityType == CSSearchableItemActionType,
              let valeur = activite.userInfo?[CSSearchableItemActivityIdentifier] as? String,
              valeur.hasPrefix(prefixe), valeur.count > prefixe.count else { return nil }
        return String(valeur.dropFirst(prefixe.count))
    }
}
