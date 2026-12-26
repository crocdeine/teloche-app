// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Jetons de design : seule source des couleurs, rayons,
/// espacements, tailles et animations des éléments personnalisés. Aucune valeur en dur dans les vues :
/// le futur système de design se branche ici. `JetonsTests` vérifie l'accord avec le fichier JSON.
enum Jetons {
    enum Couleur {
        static let fond = Color(hex: 0x000000)
        static let surface = Color(hex: 0x1C1C1E)
        static let surfaceElevee = Color(hex: 0x2C2C2E)
        static let texte = Color(hex: 0xF8FAFC)
        static let texteSecondaire = Color(hex: 0x94A3B8)
        static let separateur = Color(hex: 0x38383A)
        static let accent = Color(hex: 0x0A84FF)
        /// Fond des boutons à texte blanc : `accent` ne donne que 3,65 pour 1.
        static let accentBouton = Color(hex: 0x0071E3)
        static let texteSurAccent = Color(hex: 0xFFFFFF)
        static let focus = Color(hex: 0xFFFFFF)
        static let succes = Color(hex: 0x30D158)
        static let alerte = Color(hex: 0xFFD60A)
        static let erreur = Color(hex: 0xEF4444)
    }

    enum Rayon {
        static let petit: CGFloat = 8
        static let moyen: CGFloat = 12
        static let carte: CGFloat = 16
        static let panneau: CGFloat = 24
    }

    enum Espace {
        static let xs: CGFloat = 4
        static let s: CGFloat = 8
        static let m: CGFloat = 16
        static let l: CGFloat = 24
        static let xl: CGFloat = 48
        static let xxl: CGFloat = 96
    }

    /// Tailles seulement : la police reste celle du système.
    enum Texte {
        static let legende: CGFloat = 13
        static let corps: CGFloat = 17
        static let sousTitre: CGFloat = 22
        static let titre: CGFloat = 29
        static let grandTitre: CGFloat = 38
    }

    enum Animation {
        static let rapide = 0.150
        static let normale = 0.250
        static let lente = 0.400
        static let ressort = SwiftUI.Animation.spring(response: 0.35, dampingFraction: 0.8)
    }
}

extension View {
    /// Bouton principal d'un écran : fond bleu assez foncé pour son texte blanc.
    func boutonPrincipal() -> some View {
        buttonStyle(.borderedProminent).tint(Jetons.Couleur.accentBouton)
    }
}

extension Color {
    init(hex: UInt32) {
        self.init(.sRGB, red: Double(hex >> 16 & 0xFF) / 255, green: Double(hex >> 8 & 0xFF) / 255,
                  blue: Double(hex & 0xFF) / 255)
    }
}
