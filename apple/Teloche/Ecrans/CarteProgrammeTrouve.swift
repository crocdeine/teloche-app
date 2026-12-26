// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Programme trouvé par la recherche : un clic le lance ou ouvre la grille, la cloche pose un rappel.
struct CarteProgrammeTrouve: View {
    let trouve: ResultatsRecherche.ProgrammeDeChaine
    let ouvrir: () -> Void
    @Environment(Modele.self) private var modele

    var body: some View {
        let programme = trouve.programme
        let maintenant = GuideTV.maintenant()
        HStack(spacing: Jetons.Espace.s) {
            Button(action: ouvrir) {
                HStack(spacing: Jetons.Espace.s) {
                    VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
                        Text(programme.titre).font(.headline).lineLimit(1)
                        Text("\(trouve.chaine.nom) · \(ProgrammesTrouves.quand(programme))")
                            .font(.subheadline).foregroundStyle(Jetons.Couleur.texteSecondaire).lineLimit(1)
                    }
                    Spacer(minLength: 0)
                    if programme.debut <= maintenant { Image(systemName: "play.fill").accessibilityHidden(true) }
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityHint(programme.debut <= maintenant ? "Lance la chaîne" : "Ouvre les programmes de la chaîne")
            // Même règle que la grille : un rappel sonne 5 minutes avant.
            if programme.debut - Rappels.avance > maintenant {
                let pose = Rappels.partage.estProgramme(programme, chaine: trouve.chaine.id)
                Button(pose ? "Annuler le rappel" : "Me le rappeler", systemImage: pose ? "bell.fill" : "bell") {
                    Task { if let m = await Rappels.partage.basculer(programme, chaine: trouve.chaine) { modele.message = m } }
                }
                .labelStyle(.iconOnly)
                .buttonStyle(.borderless)
                .help(pose ? "Annuler le rappel" : "Me le rappeler 5 minutes avant")
            }
        }
        .padding(Jetons.Espace.m)
        .background(Jetons.Couleur.surface, in: .rect(cornerRadius: Jetons.Rayon.moyen))
    }
}
