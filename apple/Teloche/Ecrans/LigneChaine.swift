// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

struct LigneChaine: View {
    @Environment(Modele.self) private var modele
    @Environment(GuideTV.self) private var guide
    @Environment(\.dynamicTypeSize) private var tailleTexte
    let chaine: ChaineListe
    var sousTitre: String?
    var ouvrirGrille: (ChaineListe) -> Void = { _ in }

    static func editions(_ n: Int) -> String { String(localized: "\(n) régions et éditions") }

    var body: some View {
        HStack(spacing: Jetons.Espace.s) {
            LogoChaine(chaine: chaine)
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: Jetons.Espace.xs) {
                    Text(chaine.nom).lineLimit(1)
                    if chaine.favori { Image(systemName: "star.fill").imageScale(.small).accessibilityLabel("Favori") }
                }
                // Le programme de la chaîne passe avant le nombre de ses éditions (France 3 : le national).
                if let p = guide.enCours[chaine.id]?.enCours {
                    Text("\(p.titre) · jusqu'à \(GuideTV.heure(p.fin))")
                        .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                } else if let sousTitre {
                    Text(sousTitre).font(.caption).foregroundStyle(.secondary)
                }
                // Très grand texte : le badge passe sous le nom pour lui laisser la largeur.
                if tailleTexte.isAccessibilitySize, chaine.nbVariantes > 0 { BadgeQualite(qualite: chaine.meilleure) }
            }
            Spacer(minLength: Jetons.Espace.xs)
            if !tailleTexte.isAccessibilitySize, chaine.nbVariantes > 0 { BadgeQualite(qualite: chaine.meilleure) }
        }
        .foregroundStyle(chaine.nbVariantes == 0 ? .secondary : .primary)
        .help(chaine.nbVariantes == 0 ? "Aucun flux pour cette chaîne" : "Proposée par \(Int(chaine.nbSources)) sources")
        .menuChaine(chaine, ouvrirGrille: ouvrirGrille)
    }
}
