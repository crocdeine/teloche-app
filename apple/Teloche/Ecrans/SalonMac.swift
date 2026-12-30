// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(macOS)
import SwiftUI

struct SalonMac: View {
    let actif: Bool
    let visible: Bool
    let ouvrirChaines: () -> Void
    let ouvrirTousLesFavoris: () -> Void

    @Environment(Modele.self) private var modele
    @Environment(GuideTV.self) private var guide
    @Environment(SeanceLecture.self) private var seance

    var body: some View {
        let favoris = modele.chaines.filter(FavoriSpotlight.estDisponible)
        let directs = ProgrammesSalon.enCeMoment(dans: modele.chaines, favoris: favoris, guide: guide.enCours)
        let rayons = [
            GrilleChainesMac.Rayon(
                id: .favoris, titre: String(localized: "Favoris"), noeuds: favoris.map { Noeud(chaine: $0) },
                texteVide: String(localized: "Dans Chaînes, faites un clic droit sur une chaîne, puis choisissez « Ajouter aux favoris »."),
                action: favoris.isEmpty ? (String(localized: "Ouvrir Chaînes"), ouvrirChaines) : (String(localized: "Tous les favoris"), ouvrirTousLesFavoris)
            )
        ] + (directs.isEmpty ? [] : [.init(id: .enCeMoment, titre: String(localized: "En ce moment"), noeuds: directs.map { Noeud(chaine: $0) })])
        let chainesAffichees = favoris + directs
        GrilleChainesMac(titre: String(localized: "Salon"), rayons: rayons, visible: visible,
                         vide: modele.sources.isEmpty
                             ? (String(localized: "Bienvenue dans Téloche"), "tv", String(localized: "Ajoutez un compte Xtream ou une playlist M3U pour voir vos chaînes.")) : nil)
            .onChange(of: actif ? chainesAffichees.map(\.id) : nil, initial: true) {
                if actif { seance.ordreZapping = chainesAffichees.isEmpty ? nil : chainesAffichees }
            }
    }
}
#endif
