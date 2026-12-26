// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(iOS)
import SwiftUI

struct CarteChaineIPhone: View {
    let chaine: ChaineListe
    let dansGrille: Bool
    let ouvrir: () -> Void

    @Environment(GuideTV.self) private var guide
    @Environment(SeanceLecture.self) private var seance
    @Environment(\.dynamicTypeSize) private var tailleTexte

    private var programme: ProgrammeTv? { guide.enCours[chaine.id]?.enCours }
    private var enLecture: Bool { seance.chaine?.id == chaine.id && seance.variante != nil }

    var body: some View {
        Button(action: ouvrir) {
            contenu
                .padding(Jetons.Espace.s)
                .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                .background { fond }
                .overlay {
                    if dansGrille, enLecture {
                        RoundedRectangle(cornerRadius: Jetons.Rayon.moyen).strokeBorder(.white, lineWidth: 2)
                    }
                }
                .contentShape(.rect(cornerRadius: Jetons.Rayon.moyen))
        }
        .buttonStyle(.plain)
        .disabled(chaine.nbVariantes == 0)
        .accessibilityLabel(chaine.favori ? String(localized: "\(chaine.nom), favori") : chaine.nom)
        .accessibilityValue(valeurAccessible)
        .accessibilityHint("Ouvre le lecteur en plein écran")
    }

    @ViewBuilder private var contenu: some View {
        if dansGrille {
            // Variante B : le grand logo est dans le fond, le texte garde la partie gauche.
            HStack(alignment: .top, spacing: 0) {
                textes.frame(maxWidth: .infinity, alignment: .leading)
                Color.clear.frame(width: tailleTexte.isAccessibilitySize ? 0 : 48)
            }
            .overlay(alignment: .topTrailing) { symbole }
            .frame(minHeight: 96, alignment: .top)
        } else {
            HStack(spacing: Jetons.Espace.s) {
                LogoChaine(chaine: chaine, taille: 40)
                textes
                Spacer(minLength: Jetons.Espace.xs)
                symbole
            }
        }
    }

    private var textes: some View {
        VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
            Text(chaine.nom).font(.headline)
                .lineLimit(tailleTexte.isAccessibilitySize ? nil : 2)
            Text(texteProgramme).font(.subheadline)
                .foregroundStyle(dansGrille ? .white.opacity(0.78) : Jetons.Couleur.texteSecondaire)
                .lineLimit(tailleTexte.isAccessibilitySize ? nil : 2)
            if dansGrille, let programme, chaine.nbVariantes > 0 {
                ProgressView(value: GuideTV.avancement(programme)).tint(.white)
            }
        }
    }

    @ViewBuilder private var fond: some View {
        if dansGrille {
            FondLogoChaine(chaine: chaine, rayon: Jetons.Rayon.moyen)
        } else {
            RoundedRectangle(cornerRadius: Jetons.Rayon.moyen)
                .fill(enLecture ? Jetons.Couleur.separateur : Jetons.Couleur.surface)
        }
    }

    private var texteProgramme: String {
        guard chaine.nbVariantes > 0 else { return String(localized: "Aucun flux disponible") }
        return programme?.titre ?? String(localized: "Programme indisponible")
    }

    private var valeurAccessible: String {
        enLecture ? String(localized: "En lecture. \(texteProgramme)") : texteProgramme
    }

    private var symbole: some View {
        Image(systemName: enLecture ? "waveform" : chaine.favori ? "star.fill" : "play.fill")
            .imageScale(.small)
    }
}

struct RetourCarteIPhone: Identifiable {
    let id = UUID()
    let carte: String
    var parente: String?
}
#endif
