// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
#if os(macOS)
import VLCKit
#else
import MobileVLCKit // même API 3.7 sur iPhone
#endif

/// Mesure d'un flux avec VLCKit 3.7 : sortie vidéo et audio factices
/// (rien à l'écran, aucun son), journaux de VLC coupés (ils contiennent
/// l'adresse en clair), une seule mesure à la fois.
@MainActor
final class MesureurVLC: NSObject, LecteurVideo, VLCMediaPlayerDelegate {
    /// Durée d'observation du débit une fois le flux lancé.
    var dureeDebit: Duration = .seconds(3)
    /// Attente avant de compter le débit : au démarrage, VLC remplit sa mémoire tampon
    /// et le débit paraît bien plus fort qu'il ne l'est.
    var chauffe: Duration = .seconds(2)

    private let bibliotheque = VLCLibrary(options: ["--quiet", "--vout=dummy", "--aout=dummy"])
    private var derniere: Task<Releve, Never>?
    /// États signalés par VLC pendant la mesure en cours. Lire `state` en
    /// boucle ne suffit pas : VLCKit 3 ne le met pas toujours à jour, et une
    /// erreur peut passer entre deux lectures.
    private var etatsVus: Set<VLCMediaPlayerState> = []
    private weak var lecteurCourant: VLCMediaPlayer?

    override init() {
        super.init()
        bibliotheque.loggers = nil
    }

    func mediaPlayerStateChanged(_ notification: Notification) {
        // Ignorer les messages tardifs d'un lecteur précédent.
        guard let lecteur = notification.object as? VLCMediaPlayer, lecteur === lecteurCourant else { return }
        etatsVus.insert(lecteur.state)
    }

    func mesurer(_ adresse: URL, delai: Duration = .seconds(10), agent: String? = nil, radio: Bool = false) async -> Releve {
        let precedente = derniere
        let tache = Task { [self] in
            _ = await precedente?.value // une mesure à la fois
            return await mesurerSeul(adresse, delai: delai, agent: agent, radio: radio)
        }
        derniere = tache
        return await withTaskCancellationHandler { await tache.value } onCancel: { tache.cancel() }
    }

    /// Arrête tout de suite la mesure en cours (la lecture a besoin de la connexion).
    func arreter() {
        lecteurCourant?.stop()
    }

    private func mesurerSeul(_ adresse: URL, delai: Duration, agent: String?, radio: Bool) async -> Releve {
        let horloge = ContinuousClock()
        let debut = horloge.now
        let lecteur = VLCMediaPlayer(library: bibliotheque)
        etatsVus = []
        lecteurCourant = lecteur
        lecteur.delegate = self
        let media = VLCMedia(url: adresse)
        if let agent { media.addOption(":http-user-agent=\(agent)") }
        lecteur.media = media
        lecteur.play()
        defer { lecteur.stop() }

        // 1. Attendre que la piste vidéo soit décrite (ou un échec, ou le délai).
        var pistes = Pistes()
        while true {
            if Task.isCancelled { return Releve(reussite: false, raisonEchec: "annulé") }
            if horloge.now - debut > delai {
                return Releve(reussite: false, raisonEchec: "délai dépassé")
            }
            if etatsVus.contains(.error) {
                return Releve(reussite: false, raisonEchec: "connexion impossible ou erreur du moteur")
            }
            if etatsVus.contains(.ended) || etatsVus.contains(.stopped) {
                return Releve(reussite: false, raisonEchec: "flux terminé ou interrompu")
            }
            pistes = Pistes(media.tracksInformation)
            // `state` de VLCKit 3 reste parfois sur « buffering » : on attend
            // plutôt une piste vidéo décrite et une première image décodée.
            if pistes.hauteur > 0, lecteur.videoSize.height > 0 { break }
            // Radio sans image : le son décodé suffit.
            if radio, pistes.hauteur == 0, pistes.nombreAudio > 0, media.statistics.decodedAudio > 0 { break }
            try? await Task.sleep(for: .milliseconds(100))
        }
        let demarrage = horloge.now - debut

        // 2. Observer le débit réel (octets lus par le démultiplexeur), après la chauffe.
        try? await Task.sleep(for: chauffe)
        if Task.isCancelled { return Releve(reussite: false, raisonEchec: "annulé") }
        let octetsAvant = media.statistics.demuxReadBytes
        let pertesAvant = media.statistics.lostAudioBuffers
        let debutDebit = horloge.now
        try? await Task.sleep(for: dureeDebit)
        if Task.isCancelled { return Releve(reussite: false, raisonEchec: "annulé") }
        // Compteur Int32 propre au démultiplexeur : peut repartir de zéro.
        let ecart = Int(media.statistics.demuxReadBytes) - Int(octetsAvant)
        let octets = Double(max(0, ecart))
        let secondes = (horloge.now - debutDebit) / .seconds(1)
        pistes = Pistes(media.tracksInformation) // plus complet après quelques secondes

        let taille = lecteur.videoSize
        let sansImage = pistes.hauteur == 0 && taille.height == 0
        return Releve(
            reussite: true,
            largeur: sansImage ? nil : pistes.largeur > 0 ? pistes.largeur : Int(taille.width),
            hauteur: sansImage ? nil : pistes.hauteur > 0 ? pistes.hauteur : Int(taille.height),
            imagesParSeconde: pistes.imagesParSeconde,
            codecVideo: pistes.codecVideo,
            codecAudio: pistes.codecAudio,
            pistesAudio: pistes.nombreAudio,
            debitKbps: secondes > 0 && ecart > 0 ? Int((octets * 8 / 1000 / secondes).rounded()) : nil,
            demarrageMs: Int(demarrage / .milliseconds(1)),
            canauxAudio: pistes.canauxAudio,
            frequenceAudio: pistes.frequenceAudio,
            pertesAudio: pistes.nombreAudio > 0 ? max(0, Int(media.statistics.lostAudioBuffers) - Int(pertesAvant)) : nil
        )
    }
}
