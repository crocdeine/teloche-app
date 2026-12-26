// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(macOS)
import SwiftUI

/// Carte d'une chaîne sur Mac, à la couleur de son logo : Salon, Mosaïque et page de recherche.
struct CarteChaineMac: View {
    let chaine: ChaineListe
    let visible: Bool
    let focus: FocusState<String?>.Binding
    let lire: () -> Void

    @Environment(GuideTV.self) private var guide

    var body: some View {
        let programme = guide.enCours[chaine.id]?.enCours
        let nom = chaine.favori ? String(localized: "\(chaine.nom), favori") : chaine.nom
        let titre: String = chaine.nbVariantes > 0 ? programme?.titre ?? String(localized: "Programme indisponible") : String(localized: "Aucun flux disponible")
        let plage: String = programme.map { GuideTV.plage($0) } ?? " "
        let avancement: Double = programme.map { GuideTV.avancement($0) } ?? 0
        let secondaire = Color.white.opacity(0.78)
        Button(action: lire) {
            VStack(alignment: .leading, spacing: Jetons.Espace.s) {
                // Le texte garde la moitié gauche ; le grand logo du fond occupe la droite.
                HStack(spacing: 0) {
                    VStack(alignment: .leading, spacing: Jetons.Espace.s) {
                        HStack(spacing: Jetons.Espace.xs) {
                            Text(chaine.nom).font(.headline).lineLimit(1)
                            if chaine.favori {
                                Image(systemName: "star.fill").imageScale(.small).accessibilityHidden(true)
                            }
                        }
                        Text(titre)
                            .font(.subheadline)
                            .foregroundStyle(secondaire)
                            .lineLimit(2, reservesSpace: true)
                        // Text(" ") : la carte garde la même hauteur que ses voisines.
                        Text(plage).font(.caption).foregroundStyle(secondaire)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    Color.clear.frame(maxWidth: .infinity)
                }
                ProgressView(value: avancement).tint(.white)
                    .opacity(programme == nil ? 0 : 1)
            }
            .padding(Jetons.Espace.m)
            .frame(maxWidth: .infinity, minHeight: 120, alignment: .leading)
            .background(FondLogoChaine(chaine: chaine, rayon: Jetons.Rayon.carte))
            .overlay {
                if focus.wrappedValue == chaine.id {
                    RoundedRectangle(cornerRadius: Jetons.Rayon.carte)
                        .strokeBorder(Jetons.Couleur.focus, lineWidth: 2)
                }
            }
            .contentShape(.rect(cornerRadius: Jetons.Rayon.carte))
        }
        .buttonStyle(.plain)
        .focusable(visible)
        .focused(focus, equals: chaine.id)
        .onKeyPress(.return) { lire(); return .handled }
        .accessibilityLabel(programme.map { "\(nom), \($0.titre)" } ?? nom)
        .accessibilityHint(chaine.nbVariantes > 0 ? "Lance la lecture" : "Aucun flux disponible")
        .help(chaine.nom)
    }
}
#endif
