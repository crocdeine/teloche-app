// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Fenêtre principale, avec le Salon et le lecteur sur Mac.
struct ContentView: View {
    let favoris: [FavoriSpotlight]
    private static let sousTest = ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] != nil
    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @Environment(GuideTV.self) private var guide
    @State private var infos = false
    @State private var evenements = false
    @State private var palette = false
    @State private var surimpression = false
    #if os(macOS)
    private enum SectionMac { case salon, chaines, guide, films, series }
    @State private var sectionMac: SectionMac = .salon
    /// « Ce soir », dans le Salon : le guide s'ouvre sur la soirée plutôt que sur maintenant.
    @State private var guideCeSoir = false
    /// Rayons de la page Chaînes, calculés à chaque changement de la liste ou du rangement.
    @State private var rayons: [RayonChaines] = []
    @State private var rayonChoisi: String?
    @AppStorage(RangementChaines.cle) private var rangement = RangementChaines.categories
    @State private var recherche = ""
    @State private var hoteTelecommande = HoteTelecommande()
    @State private var afficherTelecommande = false
    /// Texte tapé à gauche : la page de recherche couvre la section ouverte, retrouvée quand il est effacé.
    private var texteCherche: String { recherche.trimmingCharacters(in: .whitespaces) }
    private var rechercheActive: Bool { !texteCherche.isEmpty }
    /// Le lecteur, ou l'invitation à continuer sur l'iPhone, couvre la page.
    private var grilleVisible: Bool { !seance.lecteurMacOuvert && !seance.handoffPropose }
    /// À l'ouverture, la première catégorie : le Salon montre déjà les favoris.
    private var rayon: RayonChaines? { rayons.first { $0.id == rayonChoisi } ?? rayons.first { $0.pays != nil } }

    private func afficher(_ section: SectionMac) {
        recherche = ""
        retourALaGrille()
        sectionMac = section
    }

    private func ouvrirRayon(_ id: String) {
        rayonChoisi = id
        afficher(.chaines)
    }

    private func afficherGuide(ceSoir: Bool = false) {
        guideCeSoir = ceSoir
        afficher(.guide)
    }

    private func sectionChoisie(_ section: SectionMac) -> Bool { sectionMac == section && !rechercheActive }

    private func retourALaGrille() {
        surimpression = false
        seance.reduireLecteurMac()
        seance.annulerHandoff()
    }

    private var navigationMac: some View {
        VStack(spacing: 0) {
            VStack(spacing: Jetons.Espace.xs) {
                LigneLateraleMac(titre: Text("Salon"), icone: "house", choisie: sectionChoisie(.salon)) { afficher(.salon) }
                LigneLateraleMac(titre: Text("Chaînes"), icone: "tv", choisie: sectionChoisie(.chaines)) { afficher(.chaines) }
                LigneLateraleMac(titre: Text("Guide"), icone: "calendar", choisie: sectionChoisie(.guide)) { afficherGuide() }
                LigneLateraleMac(titre: Text("Films"), icone: "film", choisie: sectionChoisie(.films)) { afficher(.films) }
                LigneLateraleMac(titre: Text("Séries"), icone: "play.square.stack", choisie: sectionChoisie(.series)) { afficher(.series) }
            }
            .padding(Jetons.Espace.s)
            if sectionChoisie(.chaines), rayon != nil {
                RayonsMac(rayons: rayons, choisi: rayon?.id, ouvrir: ouvrirRayon)
            }
            Spacer(minLength: 0)
            BandeauActualisation()
        }
        // Recherche toujours visible à gauche ; ses résultats s'ouvrent dans la
        // grande zone, même par-dessus une chaîne en lecture.
        .searchable(text: $recherche, placement: .sidebar, prompt: "Rechercher")
        .onChange(of: texteCherche) { _, texte in
            if !texte.isEmpty { retourALaGrille() }
            // Films et Séries n'ont pas de liste de chaînes : le zapping quitte celles de la recherche.
            else if sectionMac == .films || sectionMac == .series { seance.ordreZapping = nil }
        }
        .navigationSplitViewColumnWidth(min: 220, ideal: 260)
    }

    private var fenetreMac: some View {
        NavigationSplitView {
            navigationMac
        } detail: {
            ZStack {
                // Les supports gardent leur identité pendant le passage entre grille et lecteur.
                EcranLecture().afficheSurMac(!grilleVisible)
                SalonMac(actif: sectionChoisie(.salon), visible: sectionChoisie(.salon) && grilleVisible,
                         ouvrirChaines: { afficher(.chaines) }, ouvrirTousLesFavoris: { ouvrirRayon(RayonChaines.favoris) })
                    .afficheSurMac(sectionChoisie(.salon) && grilleVisible)
                if sectionMac == .guide {
                    PageGuideMac(actif: sectionChoisie(.guide), depart: guideCeSoir ? PlageGuide.soir(.now) : nil) { evenements = true }
                        .afficheSurMac(sectionChoisie(.guide) && grilleVisible)
                }
                if sectionMac == .films { VitrineFilms().afficheSurMac(sectionChoisie(.films) && grilleVisible) }
                if sectionMac == .series { VitrineSeries().afficheSurMac(sectionChoisie(.series) && grilleVisible) }
                if sectionMac == .chaines {
                    PageChainesMac(rayon: rayon, visible: !rechercheActive && grilleVisible, actif: !rechercheActive)
                        .afficheSurMac(!rechercheActive && grilleVisible)
                }
                if rechercheActive { PageRechercheMac(texte: texteCherche, visible: grilleVisible).afficheSurMac(grilleVisible) }
            }
            // Même fond pour toutes les sections : sans lui, macOS met son gris.
            .background(Jetons.Couleur.fond)
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if grilleVisible, seance.variante != nil, let chaine = seance.chaine {
                    BarreLectureMac(chaine: chaine)
                }
            }
            .navigationTitle(grilleVisible ? "Téloche" : seance.chaine?.nom ?? "Téloche")
            .navigationSubtitle(grilleVisible ? "" : titreProgrammeMac)
            .overlay(alignment: .trailing) {
                if surimpression, !grilleVisible {
                    ListeSurimpression(visible: $surimpression, rayon: sectionChoisie(.chaines) ? rayon : nil)
                        .transition(.move(edge: .trailing))
                }
            }
            .animation(.easeOut(duration: Jetons.Animation.normale), value: surimpression)
            .inspector(isPresented: presentationInfos) {
                PanneauInfos(fermer: { infos = false }).inspectorColumnWidth(min: 240, ideal: 280)
            }
        }
        .toolbar { barreMac }
        .barreEffaceeEnPleinEcran(!grilleVisible)
        .task(id: RayonChaines.Demande(chaines: modele.chaines, rangement: rangement, choisis: modele.paysAffiches)) {
            let nouveaux = await RayonChaines.horsEcran(modele, par: rangement)
            if !Task.isCancelled { rayons = nouveaux }
        }
        .focusedSceneValue(\.lecteurDevant, LecteurDevant(video: seance.video, pip: seance.pip, tele: grilleVisible ? nil : seance))
    }

    private var presentationInfos: Binding<Bool> {
        Binding(get: { infos && !grilleVisible }, set: { infos = $0 })
    }

    @ToolbarContentBuilder
    private var barreMac: some ToolbarContent {
        ToolbarItemGroup(placement: .navigation) {
            if !grilleVisible {
                let retour = switch sectionMac {
                case _ where rechercheActive: String(localized: "Retour aux résultats")
                case .guide: String(localized: "Retour au guide")
                case .films: String(localized: "Retour aux films")
                case .series: String(localized: "Retour aux séries")
                case .chaines: String(localized: "Retour aux chaînes")
                case .salon: String(localized: "Retour au Salon")
                }
                Button(retour, systemImage: "chevron.backward", action: retourALaGrille)
                    .labelStyle(.titleAndIcon)
                    .help("\(retour) (Échap)")
                    .keyboardShortcut(.cancelAction)
            }
        }
        ToolbarItemGroup {
            // Raccourcis vers la page « Guide » et les événements, sans passer par la colonne de gauche.
            if sectionChoisie(.salon), grilleVisible, !modele.sources.isEmpty {
                Button("Ce soir", systemImage: "moon.stars") { afficherGuide(ceSoir: true) }
                    .help("Programmes de ce soir, dans le guide")
                Button("Événements en direct", systemImage: "sportscourt") { evenements = true }
                    .help("Matchs, courses et concerts en cours ou dans les 24 heures")
            }
            if !grilleVisible {
                Button("Chaînes", systemImage: "list.bullet") { surimpression.toggle() }
                    .labelStyle(.titleAndIcon)
                    .keyboardShortcut("l", modifiers: .command)
                    .help("Liste des chaînes sur l’image (⌘L)")
                MenuPistes()
                MenuImageSon()
                Button("Lecteur PiP", systemImage: seance.pip.actif ? "pip.exit" : "pip.enter") {
                    seance.pip.basculer(seance.video)
                }
                .keyboardShortcut("p", modifiers: [.command, .option])
                .disabled(seance.variante == nil)
                .help("Lecteur PiP : petite fenêtre toujours au premier plan (⌥⌘P)")
                BoutonEnregistrer()
                Button("Infos", systemImage: "info.circle") { infos.toggle() }
                    .keyboardShortcut("i", modifiers: .command)
            }
        }
        ToolbarItemGroup(placement: .secondaryAction) {
            Button("Télécommande", systemImage: "playpause") { afficherTelecommande = true }
            Button("Continuer sur l’iPhone", systemImage: "iphone") {
                if !guide.actualisation { seance.preparerHandoff()?.becomeCurrent() }
            }
            .disabled(!seance.peutProposerHandoff || guide.actualisation)
            Button("Rechercher une chaîne", systemImage: "magnifyingglass") { palette.toggle() }
                .keyboardShortcut("k", modifiers: .command)
            MenuMesures()
            // Même fenêtre que ⌘, et le menu Téloche > Réglages.
            SettingsLink { Label("Réglages", systemImage: "gearshape") }
        }
    }

    private func commanderLecteur(_ commande: CommandeTelecommande) {
        switch (commande, seance.video.etat) {
        case (.lecture, .pause): seance.video.reglerPause(false)
        case (.pause, .lecture): seance.video.reglerPause(true)
        case (.precedente, _): seance.zapper(-1)
        case (.suivante, _): seance.zapper(1)
        case (.favori(let id), _):
            guard seance.chaine?.id != id || seance.variante == nil,
                  let chaine = modele.chaines.first(where: { $0.id == id && FavoriSpotlight.estDisponible($0) }) else { return }
            seance.choisir(chaine)
        default: break
        }
    }

    private var lectureDistante: LectureDistante {
        LectureDistante(etat: EtatLecteurDistant(seance.video.etat), chaine: seance.variante == nil ? nil : seance.chaine?.id)
    }
    #endif

    private var actualisationSuspenduePourHandoff: Bool { seance.mesures.suspenduesPourHandoff }

    var body: some View {
        Group {
        #if os(iOS)
        AccueilIPhone() // onglets et mini-lecteur
        #else
        fenetreMac
        #endif
        }
        .sheet(isPresented: $evenements) { EvenementsDirect() }
        #if os(macOS)
        .sheet(isPresented: $afficherTelecommande) {
            TelecommandeMac(hote: hoteTelecommande, commander: commanderLecteur)
        }
        .onChange(of: lectureDistante, initial: true) { _, lecture in
            hoteTelecommande.actualiser(lecture: lecture)
        }
        .onChange(of: favoris, initial: true) { _, favoris in
            hoteTelecommande.actualiser(favoris: favoris.map { FavoriDistant(id: $0.id, nom: $0.nom) })
        }
        .overlay(alignment: .top) {
            if palette { PaletteChaines(visible: $palette).padding(.top, 80) }
        }
        #endif
        .sheet(isPresented: Binding(get: { modele.paysAffiches == nil && !Self.sousTest }, set: { _ in })) { PremierChoixPays() }
        .alerteTeloche(modele)
        .onDisappear {
            #if os(macOS)
            hoteTelecommande.arreter()
            #endif
            seance.arreter()
        }
        .onChange(of: modele.chaines.count) { guide.recharger() }
        .task {
            // Pas d'actualisation réelle quand l'app sert d'hôte aux tests.
            guard ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil else { return }
            // Dictionnaires mis à jour avec l'app : les listes déjà téléchargées sont rangées de nouveau, sans réseau.
            if let n = try? await modele.coeur.reclasserListes(), n > 0 { await modele.rechargerHorsEcran() }
            // Liste enregistrée affichée tout de suite ; actualisée en fond si elle date de plus d'un jour,
            // sauf si une chaîne est déjà en lecture (elle garde la connexion).
            if seance.variante == nil, !actualisationSuspenduePourHandoff {
                seance.mesures.suspendre()
                await modele.actualiserAnciennes()
            }
            modele.alerterFinAbonnement()
            if !actualisationSuspenduePourHandoff { await guide.actualiserSiBesoin() }
            // Notes IMDb (fichier public) recopiées en fond, une fois par semaine au plus.
            Task { [coeur = modele.coeur] in _ = try? await coeur.actualiserNotesImdb(forcer: false) }
            // Films reconnus sur TMDB peu à peu (titres traduits, doublons réunis).
            Task { [modele] in await modele.reconnaitreEnFond() }
            // Programme en cours et suivant tenus à jour, minute par minute ; listes et guides
            // périmés actualisés toutes les 15 minutes (Réglages › Liste), jamais pendant un enregistrement.
            var minutes = 0
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(60))
                guide.recharger()
                minutes += 1
                guard minutes % 15 == 0, seance.enregistrement.depuis == nil, !actualisationSuspenduePourHandoff else { continue }
                if modele.listesAActualiser {
                    // La mesure en cours rend sa connexion ; une chaîne en lecture garde la sienne
                    // (la source pleine échoue sans bruit et sera retentée au tour suivant).
                    seance.mesures.suspendre()
                    await modele.actualiserAnciennes()
                }
                if !actualisationSuspenduePourHandoff { await guide.actualiserSiBesoin() }
            }
        }
    }

    #if os(macOS)
    private var titreProgrammeMac: String {
        seance.chaine.flatMap { guide.enCours[$0.id]?.enCours }
            .map { "\($0.titre) · \(GuideTV.plage($0))" } ?? ""
    }
    #endif
}

#if os(macOS)
private extension View {
    /// En plein écran, la barre du haut s'efface et revient quand le curseur touche le haut de l'écran.
    /// macOS 14 : elle reste affichée, le réglage n'existe pas.
    @ViewBuilder func barreEffaceeEnPleinEcran(_ effacee: Bool) -> some View {
        if #available(macOS 15, *) {
            windowToolbarFullScreenVisibility(effacee ? .onHover : .automatic)
        } else {
            self
        }
    }

    func afficheSurMac(_ visible: Bool) -> some View {
        opacity(visible ? 1 : 0)
            .disabled(!visible)
            .allowsHitTesting(visible)
            .accessibilityHidden(!visible)
    }
}
#endif

extension View {
    /// Messages du modèle (erreurs, bilans). Posée aussi sur le lecteur plein écran de l'iPhone :
    /// une alerte de la racine ne peut pas s'afficher par-dessus.
    func alerteTeloche(_ modele: Modele) -> some View {
        alert("Téloche", isPresented: Binding(get: { modele.message != nil && !modele.sourcesOuvertes },
                                              set: { if !$0 { modele.message = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(modele.message ?? "")
        }
    }
}

/// Menu Qualité : Auto, puis chaque niveau mesuré avec sa source entre parenthèses.
struct MenuQualite: View {
    @Environment(SeanceLecture.self) private var seance

    var body: some View {
        Menu {
            Toggle("Auto", isOn: Binding(get: { seance.qualite == nil }, set: { _ in seance.choisir(qualite: nil) }))
            Divider()
            ForEach(seance.menus?.qualites ?? [], id: \.variante) { c in
                if let q = c.qualite {
                    Toggle("\(q.libelle) (\(c.nomSource))\(seance.alerte(c.variante))",
                           isOn: Binding(get: { seance.qualite == q }, set: { _ in seance.choisir(qualite: q) }))
                } else {
                    Button("Non mesurée (\(c.nomSource))") { seance.lireVariante(c.variante) }
                }
            }
        } label: {
            let q = seance.varianteCourante?.qualite?.libelle ?? String(localized: "non mesurée")
            Text("Qualité · \(seance.qualite == nil ? String(localized: "Auto (\(q))") : q)")
        }
        .disabled(seance.menus == nil)
        .help("Qualité")
    }
}

/// Menu Fournisseur : Auto, puis chaque source qui propose la chaîne, avec sa meilleure qualité mesurée.
struct MenuFournisseur: View {
    @Environment(SeanceLecture.self) private var seance

    var body: some View {
        Menu {
            Toggle("Auto", isOn: Binding(get: { seance.source == nil }, set: { _ in seance.choisir(source: nil) }))
            Divider()
            ForEach(seance.menus?.fournisseurs ?? [], id: \.source) { c in
                Toggle("\(c.nom) (\(c.meilleure?.libelle ?? String(localized: "non mesurée")))\(seance.alerte(c.variante))",
                       isOn: Binding(get: { seance.source == c.source }, set: { _ in seance.choisir(source: c.source) }))
            }
        } label: {
            let f = seance.varianteCourante?.nomSource ?? "?"
            Text("Fournisseur · \(seance.source == nil ? String(localized: "Auto (\(f))") : f)")
        }
        .disabled(seance.menus == nil)
        .help("Fournisseur")
    }
}

/// Menu Pistes de la télévision : pistes du flux en cours.
struct MenuPistes: View {
    @Environment(SeanceLecture.self) private var seance

    var body: some View { MenuPistesVideo(video: seance.video) }
}

/// Pistes audio (dont l'audiodescription) et sous-titres d'une lecture. `chercher` : ouvre la
/// recherche de sous-titres (films et épisodes).
struct MenuPistesVideo: View {
    let video: LecteurVLC
    var chercher: (() -> Void)?

    var body: some View {
        Menu {
            Section("Audio") {
                ForEach(video.pistesAudio) { p in
                    Toggle(p.libelle, isOn: Binding(get: { video.audioCourant == p.id }, set: { _ in video.choisirAudio(p.id) }))
                }
            }
            if !video.sousTitres.isEmpty || chercher != nil {
                Section("Sous-titres") {
                    ForEach(video.sousTitres) { p in
                        Toggle(p.libelle, isOn: Binding(get: { video.sousTitreCourant == p.id }, set: { _ in video.choisirSousTitres(p.id) }))
                    }
                    if let chercher { Button("Chercher des sous-titres…", systemImage: "magnifyingglass", action: chercher) }
                }
            }
        } label: {
            Label("Pistes", systemImage: "captions.bubble")
                .labelStyle(.titleAndIcon)
        }
        .disabled(chercher == nil && !ListePistes.utile(audio: video.pistesAudio, sousTitres: video.sousTitres))
        .help("Pistes : audio, audiodescription, sous-titres")
    }
}

/// Image et son : réglés à la main pour la chaîne, ou « Ajuster automatiquement »
/// (bandes noires). Rien n'est changé tant qu'on n'y touche pas ; le choix est gardé par chaîne,
/// sauf le décalage des sous-titres, pour la séance seulement.
struct MenuImageSon: View {
    @Environment(SeanceLecture.self) private var seance

    var body: some View {
        Menu {
            ReglagesImageSon(video: seance.video, choisir: { seance.choisir(format: $0) }, decalerSon: { seance.decalerSon($0) },
                             volume: { seance.basculerVolumeEgalise() })
        } label: {
            Label("Image et son", systemImage: "slider.horizontal.3")
        }
        .disabled(seance.variante == nil)
        .help("Format de l'image, décalage du son et des sous-titres, volume égalisé")
    }
}

/// Contenu du menu « Image et son », commun à la télé, aux films et aux épisodes.
struct ReglagesImageSon: View {
    let video: LecteurVLC
    let choisir: (String?) -> Void
    let decalerSon: (Int32) -> Void
    /// Télé seulement, comme le recadrage automatique (il se sert des images relevées pendant le direct).
    var volume: (() -> Void)?

    static let formats: [(String?, String)] = [(nil, String(localized: "Auto")), ("16:9", "16:9"), ("4:3", "4:3"), ("remplir", String(localized: "Remplir l'écran"))]

    static func duree(_ ms: Int) -> String {
        ms == 0 ? String(localized: "aucun") : (Double(ms) / 1000).formatted(.number.precision(.fractionLength(2)).sign(strategy: .always())) + " s"
    }

    var body: some View {
        let r = video.reglages
        Section("Image") {
            ForEach(Self.formats, id: \.1) { f in
                Toggle(f.1, isOn: Binding(get: { r.format == f.0 }, set: { _ in choisir(f.0) }))
            }
            if volume != nil {
                Toggle("Ajuster automatiquement", isOn: Binding(get: { r.format == "recadrer" }, set: { _ in choisir("recadrer") }))
            }
        }
        Section("Son, décalage : \(Self.duree(Int(r.decalageSonMs)))") {
            Button("Son en avance (−50 ms)") { decalerSon(r.decalageSonMs - 50) }
            Button("Son en retard (+50 ms)") { decalerSon(r.decalageSonMs + 50) }
            if r.decalageSonMs != 0 { Button("Remettre à zéro") { decalerSon(0) } }
            if let volume { Toggle("Volume égalisé", isOn: Binding(get: { r.volumeEgalise }, set: { _ in volume() })) }
        }
        if !video.sousTitres.isEmpty {
            Section("Sous-titres, décalage : \(Self.duree(video.decalageSousTitresMs))") {
                Button("Plus tôt (−250 ms)") { video.decalerSousTitres(video.decalageSousTitresMs - 250) }
                Button("Plus tard (+250 ms)") { video.decalerSousTitres(video.decalageSousTitresMs + 250) }
                if video.decalageSousTitresMs != 0 { Button("Remettre à zéro") { video.decalerSousTitres(0) } }
            }
        }
    }
}

/// Mesures en arrière-plan : progression, « Analyser maintenant », portée.
struct MenuMesures: View {
    @Environment(SeanceLecture.self) private var seance

    var body: some View {
        @Bindable var file = seance.mesures
        Menu("Mesures", systemImage: "gauge.with.dots.needle.33percent") {
            if let texte = file.texteAnalyse {
                Text(texte)
                Button("Arrêter l'analyse") { file.arreterAnalyse() }
            } else {
                Text(file.restantes == 0 ? "Mesures à jour" : "\(file.restantes) variantes à mesurer")
            }
            Divider()
            Button("Analyser cette chaîne maintenant") { Task { await file.analyser(chaine: seance.chaine?.id) } }
                .disabled(seance.chaine == nil)
            Button("Analyser toute la liste maintenant") { Task { await file.analyser(chaine: nil) } }
            Toggle("Mesurer aussi les chaînes jamais regardées", isOn: $file.tout)
        }
    }
}
