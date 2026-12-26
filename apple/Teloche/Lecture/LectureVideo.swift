// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Ce que lit le lecteur plein écran : un film dans une de ses versions, ou un épisode.
enum ContenuVideo: Equatable {
    /// La reprise reste suivie sur le film, même si une autre version est lue.
    case film(Film, VersionFilm?)
    case episode(Serie, Episode)

    var cle: String {
        switch self {
        case .film(let f, _): "film-\(f.id)"
        case .episode(let s, let e): "\(s.id)-\(e.id)"
        }
    }

    /// Entrée du fournisseur réellement lue.
    var version: String {
        switch self {
        case .film(let f, let v): "\(v?.source ?? f.source)-\(v?.vodId ?? f.vodId)"
        case .episode(let s, _): "\(s.source)-\(s.seriesId)"
        }
    }

    var source: Int64 {
        switch self {
        case .film(let f, let v): v?.source ?? f.source
        case .episode(let s, _): s.source
        }
    }

    var titre: String {
        switch self {
        case .film(let f, _): f.titre
        case .episode(let s, let e): [s.titre, e.code, e.titre].compactMap { $0 }.joined(separator: " · ")
        }
    }

    var tmdb: Int64? {
        switch self {
        case .film(let f, _): f.tmdb
        case .episode(let s, _): s.tmdb
        }
    }
}

/// Lecteur des films et des épisodes : reprise, position notée toutes les 15 secondes, pistes et
/// sous-titres, épisode suivant.
struct LectureVideo: View {
    let contenu: ContenuVideo
    /// Numéro TMDB lu sur la fiche, si la liste ne l'avait pas.
    let tmdb: Int64?
    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @Environment(\.dismiss) private var fermer
    @Environment(\.scenePhase) private var phase
    @State private var video = LecteurVLC()
    @Environment(\.accessibilityVoiceOverEnabled) private var vocal
    @State private var visible = true
    @State private var mouvement = 0
    /// Appareil hors ligne : la lecture attend le retour du réseau.
    @State private var horsLigne = false
    /// La liste de la source se télécharge sur sa seule connexion : la lecture part ensuite d'elle-même.
    @State private var attendListe = false
    @State private var versions: [VersionLisible] = []
    #if os(macOS)
    @State private var pip = FenetrePiP()
    #endif
    /// Épisode lancé à la suite, ou autre version prise en secours ; `nil` : le contenu de départ.
    @State private var suite: ContenuVideo?
    @State private var lecture: Lecture?
    @State private var position: UInt32 = 0
    @State private var duree: UInt32 = 0
    @State private var curseur: Double?
    @State private var arret: Arret?
    /// Change à chaque « Réessayer » : la lecture repart où elle s'est arrêtée.
    @State private var essai = 0
    @State private var carte: FinVideo.Carte?
    @State private var annulee = false
    /// Épisodes partis tout seuls depuis le dernier geste.
    @State private var enchaines: UInt32 = 0
    @State private var chercheSousTitres = false
    /// Durée lue dans le fichier, une fois connue : sert à demander les passages à sauter.
    @State private var dureeFichier: UInt32 = 0
    @State private var passages: [Passage] = []
    @State private var passage: Passage?
    /// Déjà sauté : le bouton ne revient pas si l'image reprend un peu avant la fin du passage.
    @State private var saute: Passage?
    /// Épisode lancé par le bouton quand le générique va jusqu'au bout.
    @State private var apres: Episode?

    @State private var secours = SecoursVideo()
    /// Recherche d'une version de secours en cours.
    @State private var enSecours = false
    /// Dit quelques secondes que le flux a changé.
    @State private var avis: String?
    #if os(iOS)
    /// En pause parce que l'app est passée en arrière-plan : reprend au retour, comme la télé.
    @State private var pauseAuto = false
    #endif

    private enum Arret: Equatable {
        /// Avec la raison donnée par le cœur, si elle est connue.
        case impossible(String?), coupure

        var message: String {
            switch self {
            case .impossible(let raison): raison ?? String(localized: "Lecture impossible : le flux ne répond pas.")
            case .coupure: String(localized: "La lecture s’est coupée avant la fin.")
            }
        }
    }
    private struct Cle: Equatable { let contenu: String, essai: Int }
    private struct ClePassages: Equatable { let contenu: String, duree: UInt32 }

    private var actuel: ContenuVideo { suite ?? contenu }

    /// Toujours là tant que l'image ne tourne pas : chargement, pause, message.
    private var commandesMontrees: Bool { visible || video.etat != .lecture || arret != nil || curseur != nil }

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            image.ignoresSafeArea()
                .contentShape(.rect)
                #if os(macOS)
                .onTapGesture(count: 2, perform: pleinEcran)
                #else
                .onTapGesture { if visible { visible = false } else { montrer() } }
                #endif
            etatVideo
            VStack(spacing: Jetons.Espace.m) {
                entete.commandesVisibles(commandesMontrees)
                if let avis {
                    Text(avis).font(.subheadline)
                        .padding(.horizontal, Jetons.Espace.m).padding(.vertical, Jetons.Espace.s)
                        .background(.regularMaterial, in: .capsule)
                }
                Spacer(minLength: 0)
                HStack { Spacer(minLength: 0); proposition }
                commandes.commandesVisibles(commandesMontrees)
            }
            .padding(Jetons.Espace.m)
        }
        .foregroundStyle(Jetons.Couleur.texte)
        .preferredColorScheme(.dark)
        .animation(.easeOut(duration: Jetons.Animation.normale), value: commandesMontrees)
        #if os(macOS)
        .focusedSceneValue(\.lecteurDevant, LecteurDevant(video: video, pip: pip))
        .onContinuousHover { if case .active = $0 { montrer() } }
        .background {
            AccesFenetre {
                liberer()
                if seance.videoMac?.contenu.cle == contenu.cle { seance.videoMac = nil }
            }
        }
        .onAppear {
            seance.fermerVideoMac = { liberer(); seance.videoMac = nil; seance.fermerVideoMac = nil }
        }
        #else
        .statusBarHidden(!commandesMontrees)
        .persistentSystemOverlays(commandesMontrees ? .automatic : .hidden)
        #endif
        .task(id: mouvement) {
            guard await CommandesLecteur.inactives(vocal: vocal) else { return }
            visible = false
            #if os(macOS)
            if video.etat == .lecture { NSCursor.setHiddenUntilMouseMoves(true) }
            #endif
        }
        .sheet(isPresented: $chercheSousTitres) {
            RechercheSousTitres(contenu: actuel, tmdb: actuel.tmdb ?? tmdb, video: video)
        }
        .task(id: Cle(contenu: actuel.cle, essai: essai)) { await lire() }
        .task(id: actuel.version) { versions = modele.versionsLisibles(actuel) }
        .task(id: ClePassages(contenu: actuel.cle, duree: dureeFichier)) { await chargerPassages() }
        .task(id: avis) {
            guard let avis else { return }
            AccessibilityNotification.Announcement(avis).post()
            try? await Task.sleep(for: .seconds(6))
            if !Task.isCancelled { self.avis = nil }
        }
        .onChange(of: phase) { if phase == .background { enregistrer() } }
        #if os(iOS)
        // Vaut aussi pour un flux qui démarre alors que l'app est déjà en arrière-plan.
        .onChange(of: phase == .background && video.etat == .lecture) { _, aCouper in
            if aCouper { video.reglerPause(true); pauseAuto = true }
        }
        .onChange(of: phase) {
            if phase == .active, pauseAuto { video.reglerPause(false); pauseAuto = false }
        }
        #endif
        .onDisappear {
            liberer()
            #if os(macOS)
            pip.fermer()
            #endif
            if case .episode = contenu { modele.revisionSeries += 1 }
        }
    }

    // MARK: Commandes

    private func montrer() {
        visible = true
        mouvement += 1
    }

    @ViewBuilder private var image: some View {
        #if os(macOS)
        VueVideo(lecteur: video, pip: pip)
        #else
        VueVideo(lecteur: video)
        #endif
    }

    @ViewBuilder private var etatVideo: some View {
        if horsLigne {
            ContentUnavailableView("Pas de réseau", systemImage: "wifi.slash",
                                   description: Text("La lecture reprendra au même endroit au retour de la connexion."))
        } else if attendListe {
            ContentUnavailableView {
                Label("Téléchargement de la liste en cours", systemImage: "arrow.down.circle")
            } description: {
                Text("Votre source n’a plus de connexion libre. La lecture démarrera toute seule dès que la liste sera reçue.")
                if let a = modele.avancements[actuel.source] { Text(Modele.texte(a)).monospacedDigit() }
            }
        } else if enSecours {
            ProgressView().controlSize(.large)
        } else if let arret = arret ?? (video.etat == .erreur ? .impossible(nil) : nil) {
            VStack(spacing: Jetons.Espace.m) {
                Text(arret.message).multilineTextAlignment(.center)
                Button("Réessayer", systemImage: "arrow.clockwise", action: reessayer).boutonPrincipal()
            }
            .padding().background(.regularMaterial, in: .rect(cornerRadius: Jetons.Rayon.carte))
        } else if video.etat == .chargement {
            ProgressView().controlSize(.large)
        } else {
            #if os(macOS)
            if pip.actif { LectureEnPiP(pip: pip) }
            #endif
        }
    }

    /// Titre, pistes et fermeture, en haut de l'image.
    private var entete: some View {
        HStack(spacing: Jetons.Espace.m) {
            Text(actuel.titre).font(.headline).lineLimit(1)
            Spacer()
            MenuPistesVideo(video: video) { chercheSousTitres = true }
                .fixedSize()
            Button("Fermer", systemImage: "xmark") { fermer() }
                .labelStyle(.iconOnly)
                #if os(iOS)
                .frame(minWidth: 44, minHeight: 44)
                .contentShape(.rect)
                #endif
                .help("Fermer")
        }
        .padding(.horizontal, Jetons.Espace.m)
        .padding(.vertical, Jetons.Espace.s)
        .panneau(rayon: Jetons.Rayon.panneau)
        #if os(macOS)
        .padding(.top, Jetons.Espace.l) // sous les boutons rouge, orange et vert
        #endif
    }

    /// Épisode suivant, passer l'intro…
    @ViewBuilder private var proposition: some View {
        if let carte {
            CarteFinVue(carte: carte, lire: { lancer($0, geste: true) }, refuser: refuser)
        } else if arret == nil, let passage, passage != saute, passage.finS != nil || apres != nil {
            Button(passage.libelle, systemImage: passage.finS == nil ? "forward.end.fill" : "forward.fill") { sauter(passage) }
                .boutonPrincipal().controlSize(.large)
        }
    }

    private var commandes: some View {
        VStack(spacing: Jetons.Espace.s) {
            HStack(spacing: Jetons.Espace.m) {
                Text(TempsFilm.libelle(UInt32(curseur ?? Double(position))))
                Slider(value: Binding(get: { curseur ?? Double(position) }, set: { curseur = $0 }),
                       in: 0...Double(max(1, duree))) { Text("Position") } onEditingChanged: { actif in
                    if !actif, let cible = curseur {
                        aller(a: cible)
                        curseur = nil
                    }
                }
                .labelsHidden()
                .disabled(duree == 0)
                Text(TempsFilm.libelle(duree))
            }
            .monospacedDigit()
            .font(.footnote)
            HStack(spacing: Jetons.Espace.l) {
                commande("Reculer de 10 secondes", "gobackward.10") { aller(a: Double(position) - 10) }
                    .keyboardShortcut(.leftArrow, modifiers: [])
                    .disabled(duree == 0)
                commande(video.etat == .pause ? "Lire" : "Pause", video.etat == .pause ? "play.fill" : "pause.fill", grand: true) {
                    enchaines = 0
                    video.basculerPause()
                }
                .keyboardShortcut(.space, modifiers: [])
                commande("Avancer de 10 secondes", "goforward.10") { aller(a: Double(position) + 10) }
                    .keyboardShortcut(.rightArrow, modifiers: [])
                    .disabled(duree == 0)
                Spacer()
                if versions.count > 1 { menuVersion }
                menuImageSon
                #if os(macOS)
                // Sur iPhone, le volume se règle avec les boutons de l'appareil.
                commande(video.muet ? "Remettre le son" : "Couper le son",
                         video.muet || video.volume == 0 ? "speaker.slash.fill" : "speaker.wave.3.fill") { video.muet.toggle() }
                Slider(value: Binding(get: { video.volume }, set: { video.volume = $0; video.muet = false }), in: 0...1) { Text("Volume") }
                    .labelsHidden()
                    .frame(width: 96)
                commande(pip.actif ? "Revenir dans la grande fenêtre" : "Lecteur PiP : petite fenêtre toujours au premier plan (⌥⌘P)",
                         pip.actif ? "pip.exit" : "pip.enter") { pip.basculer(video) }
                    .keyboardShortcut("p", modifiers: [.command, .option])
                    .disabled(lecture == nil)
                commande("Plein écran", "arrow.up.left.and.arrow.down.right", action: pleinEcran)
                #endif
            }
        }
        .padding(.horizontal, Jetons.Espace.l)
        .padding(.vertical, Jetons.Espace.m)
        .panneau(rayon: Jetons.Rayon.panneau)
    }

    private var menuVersion: some View {
        Menu("Version", systemImage: "square.stack") {
            Section("Version") {
                ForEach(versions) { v in
                    Toggle(v.libelle, isOn: Binding(get: { v.id == actuel.version }, set: { _ in Task { await choisir(v) } }))
                }
            }
        }
        .modifier(MenuCommande())
        .disabled(enSecours || attendListe)
        .help("Version : langue et qualité")
    }

    private var menuImageSon: some View {
        Menu("Image et son", systemImage: "slider.horizontal.3") {
            ReglagesImageSon(video: video, choisir: { video.appliquerFormat($0) }, decalerSon: { video.decalerSon(max(-2000, min(2000, $0))) })
        }
        .modifier(MenuCommande())
        .disabled(lecture == nil)
        .help("Format de l’image, décalage du son et des sous-titres")
    }

    private func commande(_ titre: LocalizedStringResource, _ icone: String, grand: Bool = false, action: @escaping () -> Void) -> some View {
        let titre = String(localized: titre)
        return Button(titre, systemImage: icone) { action(); montrer() }
            .labelStyle(.iconOnly)
            .font(grand ? .title2 : .body)
            #if os(iOS)
            .frame(width: 44, height: 44) // zone de toucher minimale
            #else
            .frame(width: 28, height: 28)
            #endif
            .contentShape(.rect)
            .buttonStyle(.plain)
            .help(titre)
    }

    private func aller(a cible: Double) {
        guard duree > 0 else { return }
        enchaines = 0
        let but = min(max(0, cible), Double(duree) - 1)
        position = UInt32(max(0, but))
        video.avancerFilm(a: but / Double(duree))
    }

    #if os(macOS)
    private func pleinEcran() { NSApp.keyWindow?.toggleFullScreen(nil) }
    #endif

    // MARK: Lecture

    /// Note la position puis rend la connexion : la source n'en permet souvent qu'une.
    private func liberer() {
        enregistrer()
        video.arreter()
        lecture?.fermer()
        lecture = nil
    }

    private func enregistrer() {
        guard lecture != nil else { return }
        let temps = video.tempsFilm
        if temps.position > 0 { position = temps.position }
        if temps.duree > 0 { duree = temps.duree }
        guard position > 0 else { return }
        switch actuel {
        case .film(let f, _):
            try? modele.coeur.noterPositionFilm(source: f.source, vodId: f.vodId, positionS: position, dureeS: duree)
        case .episode(let s, let e):
            try? modele.coeur.noterPositionEpisode(source: s.source, seriesId: s.seriesId, saison: e.saison, numero: e.numero,
                                                   positionS: avancee, dureeS: duree)
        }
    }

    /// Générique de fin commencé : l'épisode est vu, même s'il dure plus de 5 % du fichier.
    private var avancee: UInt32 {
        if let g = passages.last, g.genre == .generique, g.finS == nil, position >= g.debutS { duree } else { position }
    }

    private func reessayer() {
        liberer()
        enchaines = 0
        secours = SecoursVideo()
        essai += 1
    }

    /// Flux tombé : la même version une fois, puis une autre dans la même langue, au même endroit.
    /// Rien ne marche : le message et « Réessayer ».
    private func secourir() async throws {
        let commencee = dureeFichier > 0
        (carte, enSecours) = (nil, true)
        defer { enSecours = false }
        liberer()
        let relance = try await relancer()
        try Task.checkCancellation()
        if relance {
            secours.depart = position
            essai += 1
        } else {
            arret = commencee ? .coupure : .impossible(nil)
        }
    }

    private func relancer() async throws -> Bool {
        if await !SecoursVideo.reseau() {
            horsLigne = true
            defer { horsLigne = false }
            await SecoursVideo.retourReseau()
            try Task.checkCancellation()
        }
        let essai = secours.tomber(version: actuel.version, position: position)
        // Le fournisseur met un instant à compter la place rendue.
        if essai != .aucun { try await Task.sleep(for: .seconds(2)) }
        switch essai {
        case .meme:
            avis = String(localized: "Le flux s’est coupé, nouvel essai…")
            return true
        case .autre:
            guard let autre = await modele.versionDeSecours(actuel, sauf: secours.ecartees) else { return false }
            try Task.checkCancellation()
            avis = autre.qualite.map { String(localized: "Flux coupé : une autre version prend la suite (\($0)).") }
                    ?? String(localized: "Flux coupé : une autre version prend la suite.")
            changer(pour: autre)
            return true
        case .aucun: return false
        }
    }

    /// Version choisie dans le menu : reprend au même endroit.
    private func choisir(_ v: VersionLisible) async {
        guard v.id != actuel.version, !enSecours else { return }
        enSecours = true
        defer { enSecours = false }
        let avant = actuel
        guard let autre = await modele.contenu(avant, dans: v) else {
            avis = String(localized: "Cet épisode n’est pas dans cette version.")
            return
        }
        // Coupé, fermé ou passé à l'épisode suivant pendant la recherche : ne rien relancer.
        guard lecture != nil || arret != nil, actuel == avant else { return }
        liberer()
        // Le fournisseur met un instant à compter la place rendue.
        try? await Task.sleep(for: .seconds(2))
        enchaines = 0
        secours = SecoursVideo()
        changer(pour: autre)
        essai += 1
    }

    /// Autre version du même contenu, au même endroit ; le décalage du son valait pour l'ancien fichier.
    private func changer(pour autre: VersionDeSecours) {
        changer(pour: autre.contenu)
        position = UInt32(Double(position) * autre.rapport)
        video.reglages.decalageSonMs = 0
    }

    /// Autre fichier : sa durée et ses passages sont à relire.
    private func changer(pour contenu: ContenuVideo) {
        (duree, dureeFichier, curseur) = (0, 0, nil)
        (passages, passage, saute, apres) = ([], nil, nil, nil)
        suite = contenu
    }

    /// Lance un autre épisode de la même série. `geste` : demandé par un appui, sinon parti tout seul.
    private func lancer(_ episode: Episode, geste: Bool) {
        guard case .episode(let serie, _) = actuel else { return }
        liberer()
        enchaines = geste ? 0 : enchaines + 1
        (position, secours) = (0, SecoursVideo())
        changer(pour: .episode(serie, episode))
    }

    /// « Annuler » : l'épisode finit, puis le lecteur se ferme. Image déjà arrêtée : il se ferme.
    private func refuser() {
        enchaines = 0
        (annulee, carte) = (true, nil)
        if video.tempsFilm.fin { fermer() }
    }

    // MARK: Intro, résumé et générique

    private func chargerPassages() async {
        guard dureeFichier > 0, case .episode(let s, let e) = actuel, let tmdb = s.tmdb ?? tmdb else { return }
        let l = (try? await modele.coeur.passagesEpisode(tmdb: tmdb, saison: e.saison, numero: e.numero, dureeS: dureeFichier)) ?? []
        if !Task.isCancelled { passages = l }
    }

    private func suivrePassages() {
        let p = Passage.actuel(passages, position: position)
        guard p != passage else { return }
        (passage, apres) = (p, nil)
        if let p, p.finS == nil {
            switch fin(position: duree) {
            case .suivant(let e, _), .toujoursLa(let e): apres = e
            default: break // dernier épisode : rien à proposer
            }
        }
    }

    private func sauter(_ p: Passage) {
        enchaines = 0
        if let fin = p.finS {
            saute = p
            position = fin
            video.avancerFilm(a: Double(fin) / Double(max(1, duree)))
        } else if let apres { lancer(apres, geste: true) }
    }

    private func ouvrir() throws -> (lecture: Lecture, agent: String?, debut: UInt32, duree: UInt32) {
        switch actuel {
        case .film(let film, let version):
            var flux = film
            if let version { (flux.source, flux.vodId) = (version.source, version.vodId) }
            let (source, acces) = try modele.accesFilm(flux)
            let suivi = try modele.coeur.suiviFilm(source: film.source, vodId: film.vodId)
            // Hauteur de l'image connue : la qualité de cette version devient mesurée.
            video.surObservation = { [coeur = modele.coeur] r in
                guard r.reussite, let h = r.hauteur, h > 0 else { return }
                try? coeur.noterQualiteFilm(source: flux.source, vodId: flux.vodId, hauteur: UInt32(h))
                // Langues des pistes audio lues dans le fichier : la langue de cette version devient vérifiée.
                try? coeur.noterLanguesFilm(source: flux.source, vodId: flux.vodId, langues: r.languesAudio)
            }
            return (try modele.coeur.ouvrirFilm(source: flux.source, vodId: flux.vodId, identifiants: acces),
                    source.agent, suivi.positionS, suivi.dureeS)
        case .episode(let serie, let episode):
            let (source, acces) = try modele.acces(serie.source)
            return (try modele.coeur.ouvrirEpisode(source: serie.source, seriesId: serie.seriesId, saison: episode.saison,
                                                   numero: episode.numero, identifiants: acces),
                    source.agent, episode.positionS, episode.dureeS ?? 0)
        }
    }

    private func lire() async {
        (arret, carte, annulee) = (nil, nil, false)
        defer { attendListe = false }
        do {
            seance.arreter()
            seance.mesures.suspendre()
            let o = try await SecoursVideo.quandLaListeEstRecue(enAttente: { attendListe = true }, ouvrir: ouvrir)
            attendListe = false
            lecture = o.lecture
            guard let url = URL(string: o.lecture.adresse()) else { arret = .impossible(nil); return }
            // Après une coupure, repartir d'où l'image s'est arrêtée, même avant la première minute.
            if position == 0 { position = o.debut }
            video.lire(url, agent: o.agent, debutFilm: position)
            if duree == 0 { duree = o.duree }
            var prochain = ContinuousClock.now + .seconds(15)
            var prevue: FinEpisode?
            var annoncee = false
            var blocage = BlocageVideo()
            let debut = ContinuousClock.now
            while !Task.isCancelled {
                try await Task.sleep(for: .seconds(1))
                let temps = video.tempsFilm
                if temps.duree > 0 {
                    duree = temps.duree
                    if dureeFichier == 0 { dureeFichier = temps.duree }
                }
                if temps.position > 0 { position = temps.position }
                suivrePassages()
                if video.etat == .erreur { try await secourir(); return }
                if temps.fin { try await finir(annoncee: annoncee); return }
                #if os(iOS)
                let suspendu = video.pauseVoulue || phase != .active
                #else
                let suspendu = video.pauseVoulue
                #endif
                if blocage.examiner(position: temps.position, suspendu: suspendu, a: .now - debut) {
                    // Arrêté tout près de la fin d'un fichier connu : c'est une fin, pas une coupure.
                    if dureeFichier == 0 { try await secourir() } else { try await finir(annoncee: annoncee) }
                    return
                }
                // Durée donnée par le fichier seulement : celle du fournisseur peut être fausse.
                let reste = temps.duree > temps.position ? temps.duree - temps.position : 0
                if temps.duree > 0, temps.position > 0, reste <= FinVideo.annonceS {
                    if prevue == nil { prevue = fin(position: temps.duree) }
                    carte = FinVideo.carte(prevue, reste: reste, annulee: annulee)
                    annoncee = annoncee || carte != nil
                } else {
                    (prevue, carte) = (nil, nil) // retour en arrière avec le curseur
                }
                if ContinuousClock.now >= prochain {
                    enregistrer()
                    prochain = .now + .seconds(15)
                }
            }
        } catch is CancellationError {
        } catch { arret = .impossible(Modele.texte(error)) }
    }

    /// Réponse du cœur pour l'épisode en cours ; `nil` pour un film.
    private func fin(position: UInt32) -> FinEpisode? {
        guard case .episode(let s, let e) = actuel else { return nil }
        return try? modele.coeur.finEpisode(source: s.source, seriesId: s.seriesId, saison: e.saison, numero: e.numero,
                                            positionS: position, dureeS: duree, enchaines: enchaines)
    }

    /// L'image s'est arrêtée d'elle-même.
    private func finir(annoncee: Bool) async throws {
        guard let reponse = fin(position: avancee) else {
            if FinVideo.filmCoupe(position: position, duree: dureeFichier) { try await secourir() } else { fermer() }
            return
        }
        enregistrer()
        switch FinVideo.suite(reponse, annoncee: annoncee, annulee: annulee) {
        case .lancer(let e): lancer(e, geste: false)
        case .compter(let e, let secondes):
            for s in stride(from: secondes, to: 0, by: -1) {
                carte = .suivant(e, dans: s)
                try await Task.sleep(for: .seconds(1))
                if annulee { return }
            }
            lancer(e, geste: false)
        case .attendre(let c): carte = c
        case .coupure: try await secourir()
        case .fermer: fermer()
        }
    }
}

/// Menu à la taille des autres boutons du lecteur.
private struct MenuCommande: ViewModifier {
    func body(content: Content) -> some View {
        content
            .labelStyle(.iconOnly)
            .menuStyle(.button)
            .buttonStyle(.plain)
            .menuIndicator(.hidden)
            #if os(iOS)
            .frame(width: 44, height: 44) // zone de toucher minimale
            #else
            .frame(width: 28, height: 28)
            #endif
            .contentShape(.rect)
    }
}

/// Petite carte de fin d'épisode : le générique reste visible.
struct CarteFinVue: View {
    let carte: FinVideo.Carte
    let lire: (Episode) -> Void
    let refuser: () -> Void

    private var episode: Episode {
        switch carte {
        case .suivant(let e, _), .toujoursLa(let e): e
        }
    }

    private var annonce: String {
        switch carte {
        case .suivant(_, let s?): String(localized: "Épisode suivant dans \(s) s")
        case .suivant(_, nil): String(localized: "Épisode suivant")
        case .toujoursLa: String(localized: "3 épisodes d’affilée sans un geste")
        }
    }

    private var titre: String {
        demande ? String(localized: "Toujours là ?") : [episode.code, episode.titre].compactMap { $0 }.joined(separator: " · ")
    }

    private var demande: Bool {
        if case .toujoursLa = carte { true } else { false }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Jetons.Espace.s) {
            Text(annonce).font(.subheadline).foregroundStyle(.secondary).monospacedDigit()
            Text(titre).font(.headline).lineLimit(2)
            HStack {
                Button(demande ? "Continuer" : "Lire", systemImage: "play.fill") { lire(episode) }
                    .boutonPrincipal()
                Button(demande ? "Arrêter" : "Annuler", action: refuser).buttonStyle(.bordered)
            }
        }
        .foregroundStyle(Jetons.Couleur.texte)
        .padding(Jetons.Espace.m)
        .frame(maxWidth: 300, alignment: .leading)
        .background(.regularMaterial, in: .rect(cornerRadius: Jetons.Rayon.carte))
        .accessibilityElement(children: .contain)
    }
}
