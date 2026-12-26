// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

extension Passage {
    /// Passage en cours à `position`, s'il reste assez à sauter pour que le bouton serve.
    static func actuel(_ passages: [Passage], position: UInt32) -> Passage? {
        passages.last { $0.debutS <= position && position + 3 <= $0.finS ?? .max }
    }

    var libelle: String {
        switch genre {
        case .resume: String(localized: "Passer le résumé")
        case .intro: String(localized: "Passer l’intro")
        case .generique: finS == nil ? String(localized: "Épisode suivant") : String(localized: "Passer le générique")
        }
    }
}

/// Fin d'un épisode (petite carte en bas à droite). Le cœur dit quel épisode suit
/// (`finEpisode`) ; ici, seulement quoi montrer et quand. Sans lecteur ni base, donc testable.
enum FinVideo {
    /// La carte apparaît dans les dernières secondes ; l'épisode finit normalement, rien n'est coupé.
    static let annonceS: UInt32 = 10

    enum Carte: Equatable {
        /// `dans` : secondes avant le départ tout seul ; `nil` : attend un geste.
        case suivant(Episode, dans: UInt32?)
        case toujoursLa(Episode)
    }

    enum Suite: Equatable {
        case lancer(Episode)
        /// Fin arrivée sans que la carte ait pu s'afficher (durée inconnue, curseur poussé au bout) :
        /// le compte à rebours se fait après.
        case compter(Episode, UInt32)
        case attendre(Carte)
        case coupure
        case fermer
    }

    /// Carte pendant les dernières secondes. `reponse` : ce que le cœur prévoit si l'épisode va au bout.
    static func carte(_ reponse: FinEpisode?, reste: UInt32, annulee: Bool) -> Carte? {
        guard !annulee, reste <= annonceS else { return nil }
        return switch reponse {
        case .suivant(let e, let secondes): .suivant(e, dans: secondes == 0 ? nil : min(reste, secondes))
        case .toujoursLa(let e): .toujoursLa(e)
        default: nil
        }
    }

    /// Film ou rattrapage arrêté loin de la fin d'un fichier de durée connue : le flux est tombé.
    static func filmCoupe(position: UInt32, duree: UInt32) -> Bool {
        duree > 0 && Double(position) < 0.95 * Double(duree)
    }

    /// Que faire quand l'image s'arrête.
    static func suite(_ reponse: FinEpisode, annoncee: Bool, annulee: Bool) -> Suite {
        switch reponse {
        case .coupure: .coupure
        case .terminee: .fermer
        case _ where annulee: .fermer
        case .suivant(let e, 0): .attendre(.suivant(e, dans: nil))
        case .suivant(let e, let secondes): annoncee ? .lancer(e) : .compter(e, secondes)
        case .toujoursLa(let e): .attendre(.toujoursLa(e))
        }
    }
}
