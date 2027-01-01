// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
#if os(macOS)
import VLCKit
#else
import MobileVLCKit // même API 3.7 sur iPhone
import UIKit
#endif

enum EtatLecture: Equatable { case arrete, chargement, lecture, pause, erreur }

/// Lecture d'un flux avec image et son (VLCKit 3.7). Journaux VLC coupés : ils contiennent
/// l'adresse en clair. Relève les propriétés du flux en cours sans connexion en plus.
// Limite : classe concrète ; un protocole commun avec MesureurVLC quand un second moteur arrivera.
@MainActor @Observable
final class LecteurVLC: NSObject, VLCMediaPlayerDelegate {
    private(set) var etat = EtatLecture.arrete
    /// Pistes du flux en cours (menu « Pistes ») ; vides tant que rien n'est lu.
    private(set) var pistesAudio: [ChoixPiste] = []
    private(set) var sousTitres: [ChoixPiste] = []
    private(set) var audioCourant = -1
    private(set) var sousTitreCourant = -1
    /// Volume (0 à 1) et son coupé : gardés d'une chaîne à l'autre et d'un lancement à l'autre.
    /// Muet pendant les tests automatiques (1er janv. 2027).
    var volume = ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] != nil ? 0
        : UserDefaults.standard.object(forKey: "volume") as? Double ?? 1 {
        didSet { UserDefaults.standard.set(volume, forKey: "volume"); appliquerSon() }
    }
    var muet = false { didSet { appliquerSon() } }
    /// Appelé une fois par flux : propriétés relevées, ou échec (erreur du moteur, délai).
    @ObservationIgnored var surObservation: ((Releve) -> Void)?
    /// Appelé au plus une fois par flux, après la première image : raison de la panne avérée
    /// (plus de données, image figée, écran noir, flux interrompu).
    @ObservationIgnored var surPanne: ((String) -> Void)?
    /// Gêne en cours (son coupé, son haché, buffering) : pas de bascule, le bouton « Autre flux »
    /// est mis en avant. `nil` quand tout va bien.
    private(set) var gene: String? {
        didSet { if gene != oldValue { surGene?(gene) } }
    }
    @ObservationIgnored var surGene: ((String?) -> Void)?
    /// Règles de panne ; réglables (tests, réglages futurs).
    @ObservationIgnored var surveillance = Surveillance()
    /// Intervalle entre deux relevés de surveillance.
    @ObservationIgnored var pas: Duration = .seconds(2)
    /// Réglages choisis pour la chaîne (format, décalage du son, volume égalisé), à donner avant
    /// `lire` ; par défaut rien n'est changé.
    var reglages = ReglagesLecture(format: nil, decalageSonMs: 0, volumeEgalise: false)
    /// Décalage des sous-titres, pour la séance seulement (en millisecondes).
    private(set) var decalageSousTitresMs = 0
    /// Dernières captures (niveaux de gris 32 × 18), pour repérer des bandes noires.
    @ObservationIgnored private var captures: [[UInt8]] = []
    @ObservationIgnored private var recadre = false
    /// Au-delà, on signale un échec. Plus long que le délai de mesure (10 s) :
    /// on regarde la chaîne, un flux lent ne doit pas passer pour cassé.
    @ObservationIgnored var delai: Duration = .seconds(15)
    /// Vue où VLC dessine l'image ; placée dans l'interface par `VueVideo`.
    #if os(macOS)
    @ObservationIgnored let vue = VLCVideoView()
    #else
    @ObservationIgnored let vue = UIView()
    #endif

    /// `--no-snapshot-preview` : captures (écran noir) invisibles. `--no-volume-save` : sinon VLC enregistre le
    /// volume dans ses propres réglages à chaque lecture, sur le fil de l'écran, derrière un verrou qui a bloqué
    /// l'app pour de bon (pris sur le fait le 1er janv. 2027). Le volume est déjà gardé par l'app.
    @ObservationIgnored private let bibliotheque = VLCLibrary(options: ["--quiet", "--no-osd", "--no-snapshot-preview", "--no-volume-save"])
    @ObservationIgnored private var lecteur: VLCMediaPlayer?
    /// Avertissements de VLC sur le son (son haché ou désynchronisé alors qu'il arrive).
    @ObservationIgnored private let journalSon = JournalSon()
    @ObservationIgnored private var suivi: Task<Void, Never>?
    @ObservationIgnored private var erreurVue = false
    /// Après la première image : fin du flux vue par le moteur, et passages en mémoire tampon.
    @ObservationIgnored private var finVue = false
    /// Pause demandée par l'utilisateur (VLC peut aussi passer seul en pause à la fin d'un flux).
    @ObservationIgnored private(set) var pauseVoulue = false
    @ObservationIgnored private var enLecture = false
    @ObservationIgnored private var tamponsVus: [ContinuousClock.Instant] = []
    /// Première image du flux en cours : début du bilan de lecture.
    @ObservationIgnored private var premiereImage: ContinuousClock.Instant?
    /// Règles du flux en cours ; gardent aussi les petits incidents pour le bilan.
    @ObservationIgnored private var regles = Surveillance()
    /// Petite capture lue pour repérer un écran noir (fichier temporaire, écrasé à chaque fois).
    @ObservationIgnored private let capture = FileManager.default.temporaryDirectory
        .appendingPathComponent("teloche-capture-\(UUID().uuidString).png")

    override init() {
        super.init()
        bibliotheque.loggers = [journalSon]
        #if os(macOS)
        vue.backColor = .black
        vue.fillScreen = false
        #else
        vue.backgroundColor = .black
        vue.isUserInteractionEnabled = false // le toucher passe à SwiftUI (montrer / cacher les commandes)
        #endif
    }

    /// VLC : 100 = volume normal (jusqu'à 200 en amplifié, non proposé).
    private func appliquerSon() {
        lecteur?.audio?.volume = Int32((volume * 100).rounded())
        lecteur?.audio?.isMuted = muet
        lecteur?.currentAudioPlaybackDelay = Int(reglages.decalageSonMs) * 1000
    }

    /// Décalage du son de la chaîne, appliqué tout de suite (microsecondes pour VLC).
    func decalerSon(_ ms: Int32) {
        reglages.decalageSonMs = ms
        appliquerSon()
    }

    func decalerSousTitres(_ ms: Int) {
        decalageSousTitresMs = ms
        lecteur?.currentVideoSubTitleDelay = ms * 1000
    }

    /// Format de l'image : Auto, rapport forcé (16:9, 4:3), remplir la vue (rogne les bords), ou
    /// recadrer sur l'image utile (bandes noires retirées, seulement si on en a trouvé).
    func appliquerFormat(_ format: String?) {
        reglages.format = format
        recadre = false
        guard let l = lecteur else { return }
        definir(l, \.videoAspectRatio, format == "16:9" || format == "4:3" ? format : nil)
        switch format {
        case "remplir":
            let taille = vue.bounds.size
            definir(l, \.videoCropGeometry, taille.height > 0 ? "\(Int(taille.width)):\(Int(taille.height))" : nil)
        case "recadrer":
            definir(l, \.videoCropGeometry, nil)
            _ = recadrer()
        default:
            definir(l, \.videoCropGeometry, nil)
        }
    }

    /// Retire les bandes noires si les 3 dernières captures en montrent les mêmes ; faux sinon.
    @discardableResult
    func recadrer() -> Bool {
        guard let l = lecteur, let bandes = Cadre.bandes(captures),
              let geometrie = Cadre.geometrie(bandes, video: l.videoSize) else { return false }
        definir(l, \.videoCropGeometry, geometrie)
        recadre = true
        return true
    }

    /// VLC copie la chaîne reçue : un pointeur valable le temps de l'appel suffit.
    private func definir(_ l: VLCMediaPlayer, _ propriete: ReferenceWritableKeyPath<VLCMediaPlayer, UnsafeMutablePointer<CChar>?>,
                         _ valeur: String?) {
        guard let valeur else { l[keyPath: propriete] = nil; return }
        valeur.withCString { l[keyPath: propriete] = UnsafeMutablePointer(mutating: $0) }
    }

    func mediaPlayerStateChanged(_ notification: Notification) {
        guard let l = notification.object as? VLCMediaPlayer, l === lecteur else { return }
        if l.state == .playing { appliquerSon() } // le décalage du son demande une lecture lancée
        switch l.state {
        case .error: erreurVue = true; etat = .erreur
        case .paused: etat = .pause
        case .playing where !erreurVue: etat = .lecture; enLecture = true // l'image arrive après le délai : on efface l'erreur
        case .buffering where enLecture: tamponsVus.append(.now); enLecture = false
        case .ended, .stopped: finVue = true
        default: break
        }
    }

    /// `agent` : identifiant de lecteur imposé par la source (user-agent), sinon celui de VLC.
    func lire(_ adresse: URL, agent: String? = nil, debutFilm: UInt32? = nil) {
        arreter()
        let l = VLCMediaPlayer(library: bibliotheque)
        l.delegate = self
        #if os(macOS)
        l.setVideoView(vue)
        #else
        l.drawable = vue
        #endif
        let media = VLCMedia(url: adresse)
        if let agent { media.addOption(":http-user-agent=\(agent)") }
        // Volume égalisé, seulement si choisi pour la chaîne : le filtre ne corrige que les écarts de niveau.
        if reglages.volumeEgalise { media.addOption(":audio-filter=normvol") }
        if let debutFilm { media.addOption(":start-time=\(debutFilm)") }
        l.media = media
        lecteur = l
        erreurVue = false
        finVue = false
        pauseVoulue = false
        enLecture = false
        tamponsVus = []
        premiereImage = nil
        regles = surveillance
        captures = []
        recadre = false
        decalageSousTitresMs = 0
        etat = .chargement
        appliquerSon() // dès maintenant : VLC ne retient plus le volume, il démarrerait à 100 %
        l.play()
        suivi = Task { [weak self] in await self?.suivre(l, media, film: debutFilm != nil) }
    }

    /// Attend la première image décrite pour relever le flux, comme `MesureurVLC`. Un film ou un épisode
    /// n'a ni délai maximal ni surveillance du direct : seules ses pistes sont relues.
    private func suivre(_ l: VLCMediaPlayer, _ media: VLCMedia, film: Bool) async {
        let debut = ContinuousClock.now
        while !Task.isCancelled {
            if erreurVue { return signaler(Releve(reussite: false, raisonEchec: "connexion impossible ou erreur du moteur")) }
            if !film, ContinuousClock.now - debut > delai {
                etat = .erreur
                return signaler(Releve(reussite: false, raisonEchec: "aucune image dans le délai"))
            }
            let p = Pistes(media.tracksInformation)
            // Radio : souvent sans image, le son décodé suffit.
            let sonSeul = surveillance.imageFixe && p.hauteur == 0 && p.nombreAudio > 0 && media.statistics.decodedAudio > 0
            if sonSeul || (p.hauteur > 0 && l.videoSize.height > 0) {
                if etat != .pause { etat = .lecture }
                signaler(Releve(reussite: true, largeur: sonSeul ? nil : p.largeur, hauteur: sonSeul ? nil : p.hauteur,
                                imagesParSeconde: p.imagesParSeconde, codecVideo: p.codecVideo,
                                codecAudio: p.codecAudio, pistesAudio: p.nombreAudio,
                                demarrageMs: Int((ContinuousClock.now - debut) / .milliseconds(1)),
                                canauxAudio: p.canauxAudio, frequenceAudio: p.frequenceAudio,
                                languesAudio: p.languesAudio))
                relirePistes(l)
                premiereImage = .now
                if reglages.format != nil { appliquerFormat(reglages.format) }
                return film ? await relirePistesDuFilm(l) : await surveiller(l, media)
            }
            try? await Task.sleep(for: .milliseconds(100))
        }
    }

    /// Après la première image : un relevé par `pas` (octets reçus, images affichées, capture).
    /// Pas de surveillance pendant une pause volontaire.
    private func surveiller(_ l: VLCMediaPlayer, _ media: VLCMedia) async {
        let debut = premiereImage ?? .now
        var precedente: [UInt8]?
        var sonComptes = journalSon.incidents
        while !Task.isCancelled {
            try? await Task.sleep(for: pas)
            if Task.isCancelled { return }
            // VLC 3 passe seul en pause quand un flux http se termine.
            if erreurVue || finVue || (l.state == .paused && !pauseVoulue) { return panne("flux interrompu") }
            relirePistes(l) // des pistes peuvent apparaître après la première image
            if pauseVoulue { regles.reprendre(); gene = nil; precedente = nil; sonComptes = journalSon.incidents; continue }
            let gris = ImageNoire.lire(capture)
            if let gris { captures = Array((captures + [gris]).suffix(3)) }
            if reglages.format == "recadrer", !recadre { recadrer() }
            let noire = gris.map(ImageNoire.estNoire)
            let identique = gris.flatMap { g in precedente.map { ImageNoire.identiques($0, g) } }
            precedente = gris
            try? FileManager.default.removeItem(at: capture)
            if l.state == .playing || l.state == .buffering { prendreCapture(l) } // lue au relevé suivant
            let maintenant = ContinuousClock.now - debut
            let son = journalSon.incidents
            for _ in sonComptes..<max(sonComptes, son) { regles.incidentSon(a: maintenant) }
            sonComptes = son
            let stats = media.statistics
            if let raison = regles.examiner(a: maintenant, octets: Int(stats.demuxReadBytes),
                                            images: Int(stats.displayedPictures), noire: noire, identique: identique,
                                            audio: Int(stats.decodedAudio),
                                            lu: l.time.value.map { .milliseconds($0.int64Value) }) {
                return panne(raison)
            }
            gene = regles.gene
        }
    }

    /// Hors du fil principal : quand le flux se termine, VLC a besoin du fil principal pour fermer
    /// la vidéo pendant que la capture l'attend (blocage constaté sur la mire courte).
    private func prendreCapture(_ l: VLCMediaPlayer) {
        // VLCKit lève une exception Objective-C quand la capture échoue (plantage constaté sur iPhone
        // le 2026-12-10) : `TelocheCaptureSure` (CaptureSure.m) la rattrape, pas de capture ce tour-là.
        guard l.hasVideoOut else { return }
        nonisolated(unsafe) let lecteur = l
        let chemin = capture.path
        Task.detached(priority: .utility) { _ = TelocheCaptureSure(lecteur, chemin, 32, 18) }
    }

    /// Des pistes apparaissent après la première image, ou quand un fichier de sous-titres est ajouté.
    private func relirePistesDuFilm(_ l: VLCMediaPlayer) async {
        while true {
            do { try await Task.sleep(for: .seconds(1)) } catch { return } // arrêté : ne plus rien écrire
            relirePistes(l)
        }
    }

    private func relirePistes(_ l: VLCMediaPlayer) {
        var descriptions: [Int: String] = [:]
        for case let p as [String: Any] in l.media?.tracksInformation ?? [] {
            guard let id = (p[VLCMediaTracksInformationId] as? NSNumber)?.intValue else { continue }
            let d = p[VLCMediaTracksInformationDescription] as? String ?? ""
            let langue = p[VLCMediaTracksInformationLanguage] as? String ?? ""
            descriptions[id] = "\(d) [\(langue)]" // code langue `qad` = audiodescription
        }
        let audio = ListePistes.choix(noms: l.audioTrackNames, ids: l.audioTrackIndexes, sousTitres: false,
                                      descriptions: descriptions)
        let st = ListePistes.choix(noms: l.videoSubTitlesNames, ids: l.videoSubTitlesIndexes, sousTitres: true)
        if audio != pistesAudio { pistesAudio = audio }
        if st != sousTitres { sousTitres = st }
        if audioCourant != Int(l.currentAudioTrackIndex) { audioCourant = Int(l.currentAudioTrackIndex) }
        if sousTitreCourant != Int(l.currentVideoSubTitleIndex) { sousTitreCourant = Int(l.currentVideoSubTitleIndex) }
    }

    func choisirAudio(_ id: Int) {
        guard let l = lecteur else { return }
        l.currentAudioTrackIndex = Int32(id)
        relirePistes(l)
    }

    func choisirSousTitres(_ id: Int) {
        guard let l = lecteur else { return }
        l.currentVideoSubTitleIndex = Int32(id)
        relirePistes(l)
    }

    /// Ajoute et affiche un fichier de sous-titres de l'appareil (OpenSubtitles), choisi par un geste.
    /// Il rejoint la liste `sousTitres` quand VLC l'a lu. `false` : rien en lecture, ou fichier refusé.
    func ajouterSousTitres(_ fichier: URL) -> Bool {
        guard let l = lecteur, fichier.isFileURL else { return false }
        return l.addPlaybackSlave(fichier, type: .subtitle, enforce: true) == 0
    }

    /// Bilan du flux en cours depuis sa première image (durée, pauses de chargement, images
    /// perdues) ; `nil` avant la première image. À lire avant `arreter()`.
    func bilan() -> BilanLecture? {
        guard let debut = premiereImage, let stats = lecteur?.media?.statistics else { return nil }
        return BilanLecture(dureeS: UInt32((ContinuousClock.now - debut) / .seconds(1)),
                            pauses: UInt32(tamponsVus.count),
                            imagesPerdues: UInt32(max(0, stats.lostPictures)),
                            imagesAffichees: UInt32(max(0, stats.displayedPictures)),
                            noirS: UInt32(regles.noirTotal(a: .now - debut) / .seconds(1)),
                            sansDonneesS: UInt32(regles.sansDonneesCumule / .seconds(1)),
                            incidentsSon: UInt32(regles.incidentsSonCumules),
                            attenteS: UInt32(regles.attenteCumulee / .seconds(1)))
    }

    /// VLC écrit le flux reçu dans `dossier`, sans le réencoder ; même connexion que la lecture.
    /// `false` seulement sans lecture en cours. La réponse de VLCKit 3.7 n'est pas fiable (elle dit
    /// « échec » alors que le fichier s'écrit, constaté le 2026-12-11 sur la mire) : on l'ignore.
    func demarrerEnregistrement(dans dossier: URL) -> Bool {
        guard let lecteur else { return false }
        _ = lecteur.startRecording(atPath: dossier.path)
        return true
    }

    func arreterEnregistrement() {
        _ = lecteur?.stopRecording()
    }

    private func panne(_ raison: String) {
        etat = .erreur
        surPanne?(raison)
    }

    /// Écran noir sans autre flux à proposer : la lecture continue, l'image n'est plus jugée
    /// (coupure et absence de données le restent).
    func garder() {
        guard let l = lecteur, let media = l.media else { return }
        regles.reprendre() // sinon le noir déjà compté la relancerait au relevé suivant
        regles.imageFixe = true
        etat = .lecture
        suivi = Task { [weak self] in await self?.surveiller(l, media) }
    }

    private func signaler(_ r: Releve) {
        surObservation?(r)
    }

    var tempsFilm: (position: UInt32, duree: UInt32, fin: Bool) {
        let position = lecteur?.time.value?.int64Value ?? 0
        let longueur = lecteur?.media?.length.value?.int64Value ?? 0
        return (UInt32(clamping: position / 1000), UInt32(clamping: longueur / 1000), finVue)
    }

    func avancerFilm(a fraction: Double) {
        lecteur?.position = Float(fraction)
    }

    /// Un cran de volume, entre 0 et 1 ; le son coupé revient, comme avec le curseur.
    func changerVolume(_ pas: Double) {
        volume = (min(1, max(0, volume + pas)) * 100).rounded() / 100
        muet = false
    }

    func basculerPause() {
        guard let l = lecteur else { return }
        reglerPause(l.isPlaying)
    }

    func reglerPause(_ enPause: Bool) {
        guard let l = lecteur else { return }
        pauseVoulue = enPause
        guard l.isPlaying == enPause else { return }
        if enPause { l.pause() } else { l.play() }
    }

    func arreter() {
        try? FileManager.default.removeItem(at: capture)
        suivi?.cancel()
        suivi = nil
        lecteur?.delegate = nil
        lecteur?.stop()
        lecteur = nil
        premiereImage = nil
        pistesAudio = []
        sousTitres = []
        audioCourant = -1
        sousTitreCourant = -1
        gene = nil
        etat = .arrete
    }
}

/// Journal de VLC réduit aux avertissements du son joué en retard ou en avance : trou comblé par du
/// silence (« playback way too early… playing silence »), rattrapage (« playback too late… up-sampling »),
/// dérive abandonnée (« timing screwed »). Messages relevés sur des mires le 2026-12-17 (VLCKit 3.7.3).
/// Appelé depuis les fils de VLC.
nonisolated final class JournalSon: NSObject, VLCLogging, @unchecked Sendable {
    var level: VLCLogLevel = .warning
    private let verrou = NSLock()
    private var compte = 0
    var incidents: Int { verrou.withLock { compte } }

    func handleMessage(_ message: String, logLevel: VLCLogLevel, context: VLCLogContext?) {
        guard Self.estIncident(message) else { return }
        verrou.withLock { compte += 1 }
    }

    static func estIncident(_ message: String) -> Bool {
        message.hasPrefix("playback ") || message.hasPrefix("timing screwed")
    }
}
