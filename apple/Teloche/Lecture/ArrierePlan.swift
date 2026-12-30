// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

/// Lecture quand l'app passe en arrière-plan : une radio continue,
/// une chaîne de télé se met en pause et reprend au retour.
nonisolated enum ArrierePlan {
    /// « Radio », ou « Radio TR » pour celles d'un autre pays (catégorie RADIO du cœur).
    static func continuer(categorie: String?) -> Bool { categorie == "Radio" || categorie?.hasPrefix("Radio ") == true }
}

#if os(iOS)
import MediaPlayer
import UIKit

/// Écran verrouillé et centre de contrôle (iPhone) : nom et logo de la station, lecture/pause,
/// station précédente et suivante. L'app déclare « audio en arrière-plan » (`Configuration/Info-iOS.plist`).
@MainActor
final class CommandesVerrouillage {
    private let seance: SeanceLecture
    /// Pause posée par le passage en arrière-plan, à lever au retour.
    private var pauseAuto = false
    /// Chaîne quittée pendant son chargement : arrêtée (rien à mettre en pause), relancée au retour.
    private var aRelancer: (chaine: ChaineListe, pleinEcran: Bool)?

    init(seance: SeanceLecture) {
        self.seance = seance
        let c = MPRemoteCommandCenter.shared()
        c.togglePlayPauseCommand.addTarget { [weak self] _ in self?.seance.video.basculerPause(); return .success }
        c.playCommand.addTarget { [weak self] _ in self?.lire(true) ?? .commandFailed }
        c.pauseCommand.addTarget { [weak self] _ in self?.lire(false) ?? .commandFailed }
        c.nextTrackCommand.addTarget { [weak self] _ in self?.zapper(1) ?? .commandFailed }
        c.previousTrackCommand.addTarget { [weak self] _ in self?.zapper(-1) ?? .commandFailed }
    }

    private func lire(_ oui: Bool) -> MPRemoteCommandHandlerStatus {
        if (seance.video.etat == .pause) == oui { seance.video.basculerPause() }
        return .success
    }

    private func zapper(_ pas: Int) -> MPRemoteCommandHandlerStatus {
        let radios = seance.modele.chaines.filter { $0.parent == nil && ArrierePlan.continuer(categorie: $0.categorie) }
        guard ArrierePlan.continuer(categorie: seance.chaine?.categorie) else { return .noSuchContent }
        seance.zapper(pas, dans: radios)
        afficher()
        return .success
    }

    /// Passage en arrière-plan : une radio continue (et s'affiche sur l'écran verrouillé),
    /// une chaîne de télé se met en pause.
    func quitter() {
        if let chaine = seance.chaine, seance.video.etat == .chargement, !ArrierePlan.continuer(categorie: chaine.categorie) {
            aRelancer = (chaine, seance.lecteurPleinEcran)
            seance.arreter()
            return
        }
        guard seance.chaine != nil, seance.video.etat == .lecture else { return }
        if ArrierePlan.continuer(categorie: seance.chaine?.categorie) {
            afficher()
        } else {
            seance.video.basculerPause()
            pauseAuto = true
        }
    }

    func revenir() {
        if pauseAuto, seance.video.etat == .pause { seance.video.basculerPause() }
        pauseAuto = false
        if let (chaine, pleinEcran) = aRelancer, seance.chaine == nil {
            seance.choisir(chaine)
            seance.lecteurPleinEcran = pleinEcran
        }
        aRelancer = nil
    }

    private func afficher() {
        guard let c = seance.chaine else { return }
        var infos: [String: Any] = [MPMediaItemPropertyTitle: c.nom, MPMediaItemPropertyArtist: "Téloche",
                                    MPNowPlayingInfoPropertyIsLiveStream: true]
        if let url = seance.modele.logo(de: c.id), let image = UIImage(contentsOfFile: url.path) {
            infos[MPMediaItemPropertyArtwork] = MPMediaItemArtwork(boundsSize: image.size) { _ in image }
        }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = infos
    }
}
#endif
