// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// « Où en étais-je ? » : résumés des derniers épisodes vus, proposés après deux semaines sans regarder.
struct RappelVue: View {
    let titre: String
    let rappel: Rappel
    /// Épisode du bouton principal de la fiche.
    let suivant: Episode?
    let lire: (Episode) -> Void
    @Environment(\.dismiss) private var fermer

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: Jetons.Espace.l) {
                Text(Self.pause(rappel.jours)).foregroundStyle(.secondary)
                ForEach(rappel.episodes) { e in
                    VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
                        Text([e.code, e.titre].compactMap { $0 }.joined(separator: " · ")).font(.headline)
                        Text(e.resume ?? "")
                    }
                    .frame(maxWidth: 600, alignment: .leading)
                    .accessibilityElement(children: .combine)
                }
                if let suivant {
                    Button(suivant.action, systemImage: "play.fill") {
                        fermer()
                        lire(suivant)
                    }
                    .boutonPrincipal()
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding()
        }
        .background(Jetons.Couleur.fond)
        .foregroundStyle(Jetons.Couleur.texte)
        .navigationTitle(titre)
        .toolbar { Button("Fermer") { fermer() } }
        #if os(macOS)
        .frame(minWidth: 480, idealWidth: 560, minHeight: 360, idealHeight: 480)
        #endif
    }

    /// « Dernière lecture il y a 5 semaines. »
    nonisolated static func pause(_ jours: UInt32) -> String {
        switch jours {
        case ..<60: String(localized: "Dernière lecture il y a \(Int(jours / 7)) semaines.")
        case ..<730: String(localized: "Dernière lecture il y a \(Int(jours / 30)) mois.")
        default: String(localized: "Dernière lecture il y a \(Int(jours / 365)) ans.")
        }
    }
}
