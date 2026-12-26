// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(macOS)
import SwiftUI

struct BarreLectureMac: View {
    let chaine: ChaineListe
    @Environment(GuideTV.self) private var guide
    @Environment(SeanceLecture.self) private var seance

    var body: some View {
        HStack(spacing: Jetons.Espace.s) {
            LogoChaine(chaine: chaine, taille: 36).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
                Label(labelLecture(chaine), systemImage: seance.video.etat == .pause ? "pause.fill" : "play.fill")
                    .font(.headline)
                    .lineLimit(1)
                if let programme = guide.enCours[chaine.id]?.enCours {
                    Text(programme.titre).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
            }
            Spacer(minLength: Jetons.Espace.s)
            Button("Ouvrir", systemImage: "arrow.up.left.and.arrow.down.right", action: seance.ouvrirLecteurMac)
            Button("Arrêter", systemImage: "stop.fill", action: seance.arreter)
        }
        .padding(Jetons.Espace.s)
        .background(Jetons.Couleur.surface, in: .rect(cornerRadius: Jetons.Rayon.moyen))
        .padding(.horizontal, Jetons.Espace.l)
        .padding(.bottom, Jetons.Espace.m)
    }

    private func labelLecture(_ chaine: ChaineListe) -> String {
        switch seance.video.etat {
        case .pause: String(localized: "En pause · \(chaine.nom)")
        case .chargement: String(localized: "Chargement · \(chaine.nom)")
        default: String(localized: "En lecture · \(chaine.nom)")
        }
    }
}
#endif
