// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(macOS)
import SwiftUI

/// Chaîne sur Mac : carte à la couleur de son logo (Salon, Chaînes, recherche) ou ligne (Chaînes).
struct CarteChaineMac: View {
    let chaine: ChaineListe
    let visible: Bool
    let focus: FocusState<String?>.Binding
    var enLigne = false
    let lire: () -> Void

    @Environment(GuideTV.self) private var guide
    @Environment(SeanceLecture.self) private var seance

    private var programme: ProgrammeTv? { guide.enCours[chaine.id]?.enCours }
    private var titre: String {
        chaine.nbVariantes > 0 ? programme?.titre ?? String(localized: "Programme indisponible") : String(localized: "Aucun flux disponible")
    }

    var body: some View {
        let nom = chaine.favori ? String(localized: "\(chaine.nom), favori") : chaine.nom
        let rayon = enLigne ? Jetons.Rayon.petit : Jetons.Rayon.carte
        Button(action: lire) {
            Group {
                if enLigne {
                    ViewThatFits(in: .horizontal) { ligne(entiere: true); ligne(entiere: false) }
                } else { carte }
            }
            .overlay {
                if focus.wrappedValue == chaine.id {
                    RoundedRectangle(cornerRadius: rayon).strokeBorder(Jetons.Couleur.focus, lineWidth: 2)
                }
            }
            .contentShape(.rect(cornerRadius: rayon))
        }
        .buttonStyle(.plain)
        .focusable(visible)
        .focused(focus, equals: chaine.id)
        .onKeyPress(.return) { lire(); return .handled }
        .accessibilityLabel(programme.map { "\(nom), \($0.titre)" } ?? nom)
        .accessibilityHint(chaine.nbVariantes > 0 ? "Lance la lecture" : "Aucun flux disponible")
        .help(chaine.nom)
    }

    private var nomEtoile: some View {
        HStack(spacing: Jetons.Espace.xs) {
            Text(chaine.nom).font(.headline).lineLimit(1)
            if chaine.favori {
                Image(systemName: "star.fill").imageScale(.small).accessibilityHidden(true)
            }
        }
    }

    private var avancement: some View {
        ProgressView(value: programme.map { GuideTV.avancement($0) } ?? 0).tint(.white)
            .opacity(programme == nil ? 0 : 1)
    }

    private var carte: some View {
        let secondaire = Color.white.opacity(0.78)
        return VStack(alignment: .leading, spacing: Jetons.Espace.s) {
            // Le texte garde la moitié gauche ; le grand logo du fond occupe la droite.
            HStack(spacing: 0) {
                VStack(alignment: .leading, spacing: Jetons.Espace.s) {
                    nomEtoile
                    Text(titre)
                        .font(.subheadline)
                        .foregroundStyle(secondaire)
                        .lineLimit(2, reservesSpace: true)
                    // Text(" ") : la carte garde la même hauteur que ses voisines.
                    Text(programme.map { GuideTV.plage($0) } ?? " ").font(.caption).foregroundStyle(secondaire)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                Color.clear.frame(maxWidth: .infinity)
            }
            avancement
        }
        .padding(Jetons.Espace.m)
        .frame(maxWidth: .infinity, minHeight: 120, alignment: .leading)
        .background(FondLogoChaine(chaine: chaine, rayon: Jetons.Rayon.carte))
    }

    /// Logo, nom, programme, avancement et qualité mesurée, en colonnes d'une ligne à l'autre.
    /// Fenêtre étroite : logo, nom et programme seulement.
    private func ligne(entiere: Bool) -> some View {
        HStack(spacing: Jetons.Espace.m) {
            LogoChaine(chaine: chaine, taille: 36)
            nomEtoile.frame(width: entiere ? 190 : 120, alignment: .leading)
            Text(programme.map { String(localized: "\($0.titre) · jusqu'à \(GuideTV.heure($0.fin))") } ?? titre)
                .font(.subheadline)
                .foregroundStyle(Jetons.Couleur.texteSecondaire)
                .lineLimit(1)
                .frame(minWidth: 0, idealWidth: 140, maxWidth: .infinity, alignment: .leading)
            if entiere {
                avancement.frame(width: 120)
                BadgeQualite(qualite: chaine.meilleure)
                    .frame(minWidth: 96, alignment: .trailing)
                    .opacity(chaine.nbVariantes == 0 ? 0 : 1)
            }
        }
        .padding(Jetons.Espace.s)
        .background(seance.chaine?.id == chaine.id && seance.variante != nil ? Jetons.Couleur.separateur : .clear,
                    in: .rect(cornerRadius: Jetons.Rayon.petit))
    }
}
#endif
