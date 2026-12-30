// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Écran de lecture : l'image, l'état du flux et le bandeau « Fournisseur, qualité ».
struct EcranLecture: View {
    @Environment(SeanceLecture.self) private var seance
    @Environment(GuideTV.self) private var guide
    @Environment(\.accessibilityVoiceOverEnabled) private var vocal
    @State private var visible = false
    @State private var mouvement = 0
    @State private var largeur: CGFloat = 0
    #if os(iOS)
    // iPhone tenu droit : l'image en haut, les commandes toujours visibles dessous.
    @Environment(\.verticalSizeClass) private var hauteur
    private var vertical: Bool { hauteur == .regular }
    #else
    private let vertical = false
    /// Curseur posé sur l'image : lui seul s'efface avec les commandes.
    @State private var survol = false
    #endif

    private func montrer() {
        visible = true
        mouvement += 1
    }

    var body: some View {
        // Un seul arbre de vues pour les deux sens : la vue VLC n'est pas recréée en tournant l'iPhone.
        VStack(spacing: 0) {
            image
                .frame(height: vertical ? largeur * 9 / 16 : nil)
                #if os(iOS)
                // À l'horizontale, l'image occupe tout l'écran, sous la barre du haut et les commandes.
                .ignoresSafeArea(edges: vertical ? [] : .all)
                #endif
            if vertical, let c = seance.chaine {
                CarteDirect(chaine: c, programme: guide.enCours[c.id]?.enCours, reveil: {})
                    .padding(Jetons.Espace.m)
                ScrollView { SuiteLecteur(chaine: c) }
            }
        }
        .background(Jetons.Couleur.fond.ignoresSafeArea())
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { largeur = $0 }
        .overlay(alignment: .top) {
            if let texte = seance.bandeau {
                Bandeau(texte: texte)
                    .padding(.top, Jetons.Espace.l)
                    .transition(.move(edge: .top).combined(with: .opacity))
            }
        }
        .overlay(alignment: .bottom) {
            // Cachée sans être retirée : un menu ouvert depuis la carte reste ouvert.
            if !vertical, let c = seance.chaine {
                CarteDirect(chaine: c, programme: guide.enCours[c.id]?.enCours, reveil: montrer)
                    .padding(Jetons.Espace.m)
                    .commandesVisibles(visible)
            }
        }
        .contentShape(.rect)
        #if os(macOS)
        .onContinuousHover {
            if case .active = $0 { survol = true; montrer() } else { survol = false }
        }
        // Double-clic sur l'image : plein écran, comme les lecteurs du Mac.
        .onTapGesture(count: 2) { NSApp.keyWindow?.toggleFullScreen(nil) }
        #else
        // À l'horizontale, toucher l'image montre ou cache les commandes ; cachées, la barre du haut s'efface aussi.
        .onTapGesture { if vertical { return }; if visible { visible = false } else { montrer() } }
        .toolbar(vertical || visible || seance.chaine == nil ? .visible : .hidden, for: .navigationBar)
        .statusBarHidden(!vertical && !visible && seance.chaine != nil)
        #endif
        .onAppear(perform: montrer)
        .onChange(of: seance.chaine?.id) { montrer() }
        // Son coupé, haché ou décalé, buffering : les commandes réapparaissent avec « Autre flux » en avant.
        .onChange(of: seance.video.gene) { if $1 != nil { montrer() } }
        .task(id: mouvement) {
            guard await CommandesLecteur.inactives(vocal: vocal) else { return }
            visible = false
            #if os(macOS)
            // Cet écran reste en place sous les autres pages : le curseur n'y est effacé que lecteur ouvert.
            if survol, seance.lecteurMacOuvert, seance.video.etat == .lecture { NSCursor.setHiddenUntilMouseMoves(true) }
            #endif
        }
        .animation(Jetons.Animation.ressort, value: seance.bandeau)
        .animation(.easeOut(duration: Jetons.Animation.normale), value: visible)
        #if os(iOS)
        .navigationTitle(seance.chaine?.nom ?? "Téloche")
        .sousTitreNavigation(seance.chaine.flatMap { guide.enCours[$0.id]?.enCours.map { "\($0.titre) · \(GuideTV.plage($0))" } } ?? "")
        #endif
    }

    /// L'image et l'état du flux (chargement, erreur).
    private var image: some View {
        ZStack {
            Jetons.Couleur.fond
            #if os(macOS)
            VueVideo(lecteur: seance.video, pip: seance.pip)
                .opacity(seance.variante == nil ? 0 : 1)
            if seance.pip.actif { LectureEnPiP(pip: seance.pip) }
            #else
            VueVideo(lecteur: seance.video)
                .opacity(seance.variante == nil ? 0 : 1)
            #endif
            switch seance.video.etat {
            // Erreur : le secours cherche déjà un autre flux ; `echec` s'il n'y en a plus.
            case .chargement, .erreur:
                ProgressView().controlSize(.large).tint(Jetons.Couleur.texte)
            default:
                if seance.echec, let c = seance.chaine {
                    lectureImpossible(c)
                } else if seance.attendReseau {
                    ContentUnavailableView("Pas de réseau", systemImage: "wifi.slash",
                                           description: Text("La chaîne reprendra toute seule au retour de la connexion."))
                        .foregroundStyle(Jetons.Couleur.texteSecondaire)
                } else {
                    #if os(macOS)
                    if seance.handoffPropose { invitationHandoff.foregroundStyle(Jetons.Couleur.texteSecondaire) }
                    #endif
                }
            }
        }
    }

    /// Assez bas pour tenir dans l'image d'un iPhone tenu droit.
    private func lectureImpossible(_ chaine: ChaineListe) -> some View {
        VStack(spacing: Jetons.Espace.m) {
            VStack(spacing: Jetons.Espace.xs) {
                Label("Lecture impossible", systemImage: "exclamationmark.triangle").font(.title2)
                Text("Aucun flux ne fonctionne pour \(chaine.nom) en ce moment.")
                    .font(.callout)
                    .foregroundStyle(Jetons.Couleur.texteSecondaire)
                    .multilineTextAlignment(.center)
            }
            HStack(spacing: Jetons.Espace.s) {
                Button("Réessayer", systemImage: "arrow.clockwise", action: seance.reessayer)
                    .boutonPrincipal()
                Button("Autre flux", systemImage: "arrow.triangle.2.circlepath", action: seance.autreFlux)
                    .buttonStyle(.bordered)
                    .disabled(!seance.peutChangerDeFlux)
            }
            #if os(iOS)
            .controlSize(.large)
            #endif
        }
        .foregroundStyle(Jetons.Couleur.texte)
        .padding(Jetons.Espace.m)
    }

    #if os(macOS)
    private var invitationHandoff: some View {
        ContentUnavailableView {
            Label("Continuer sur l’iPhone", systemImage: "iphone")
        } description: {
            Text("Sur l’iPhone, ouvrez le sélecteur d’apps et touchez la bannière Téloche.")
        } actions: {
            Button("Retirer l’invitation") { seance.annulerHandoff() }
        }
    }
    #endif
}

/// Carte du direct : chaîne, programme, avancement, puis les commandes d'un lecteur
/// (chaîne précédente, pause, chaîne suivante, son, Qualité, Fournisseur, plein écran sur Mac).
private struct CarteDirect: View {
    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    let chaine: ChaineListe
    let programme: ProgrammeTv?
    /// Repousse le masquage automatique quand on se sert des commandes.
    let reveil: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: Jetons.Espace.s) {
            VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
                HStack(spacing: Jetons.Espace.s) {
                    Circle().fill(Jetons.Couleur.succes).frame(width: 8, height: 8)
                    Text("En direct · \(chaine.nom)").lineLimit(1)
                }
                .font(.footnote)
                .foregroundStyle(Jetons.Couleur.texteSecondaire)
                if let p = programme {
                    Text(p.titre).font(.title2.weight(.semibold)).lineLimit(1)
                    TimelineView(.periodic(from: .now, by: 30)) { _ in
                        ProgressView(value: GuideTV.avancement(p)).tint(Jetons.Couleur.texte)
                    }
                    .accessibilityLabel(GuideTV.plage(p))
                }
            }
            .foregroundStyle(Jetons.Couleur.texte)
            // Une ligne si la place suffit (Mac), sinon les menus passent dessous (iPhone).
            ViewThatFits(in: .horizontal) {
                HStack(spacing: Jetons.Espace.m) { transport; Spacer(); autreFlux; son; menus; pleinEcran }
                VStack(alignment: .leading, spacing: Jetons.Espace.s) {
                    HStack(spacing: Jetons.Espace.m) { transport; Spacer(); autreFlux; son; pleinEcran }
                    // iPhone étroit : Qualité et Fournisseur l'un sous l'autre plutôt que de déborder.
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: Jetons.Espace.m) { menus }
                        VStack(alignment: .leading, spacing: Jetons.Espace.s) { menus }
                    }
                }
            }
        }
        .font(.footnote)
        .padding(.horizontal, Jetons.Espace.l)
        .padding(.vertical, Jetons.Espace.m)
        .panneau(rayon: Jetons.Rayon.panneau)
    }

    private var transport: some View {
        HStack(spacing: Jetons.Espace.s) {
            commande("Chaîne précédente", "backward.end.fill", raccourci: ("⌘↑", .init(.upArrow, modifiers: .command))) { seance.zapper(-1) }
            commande(seance.video.etat == .pause ? "Lecture" : "Pause",
                     seance.video.etat == .pause ? "play.fill" : "pause.fill", grand: true,
                     raccourci: (String(localized: "espace"), .init(.space, modifiers: []))) { seance.video.basculerPause() }
                .disabled(seance.variante == nil)
            commande("Chaîne suivante", "forward.end.fill", raccourci: ("⌘↓", .init(.downArrow, modifiers: .command))) { seance.zapper(1) }
        }
    }

    /// Autre flux de la même chaîne, même qualité. Mis en avant (texte, couleur d'alerte) quand le
    /// lecteur repère une gêne : jamais de changement automatique pour le son ou le buffering.
    @ViewBuilder private var autreFlux: some View {
        if let gene = seance.video.gene.map(traduit) {
            Button("Autre flux", systemImage: "arrow.triangle.2.circlepath") { seance.autreFlux(); reveil() }
                .labelStyle(.titleAndIcon)
                .font(.footnote.weight(.semibold))
                .foregroundStyle(Jetons.Couleur.fond)
                .padding(.horizontal, Jetons.Espace.s)
                .frame(minHeight: 28)
                .background(Jetons.Couleur.alerte, in: .capsule)
                .buttonStyle(.plain)
                .keyboardShortcut(Self.autreFluxClavier)
                .help("Problème repéré (\(gene)) : passer à un autre flux de même qualité")
                .accessibilityHint("Problème repéré : \(gene)")
        } else {
            commande("Autre flux", "arrow.triangle.2.circlepath", raccourci: ("⌥⌘R", Self.autreFluxClavier)) { seance.autreFlux() }
                .disabled(!seance.peutChangerDeFlux)
        }
    }

    @ViewBuilder private var son: some View {
        @Bindable var video = seance.video
        let icone = video.muet || video.volume == 0 ? "speaker.slash.fill"
            : video.volume < 0.5 ? "speaker.wave.1.fill" : "speaker.wave.3.fill"
        commande(video.muet ? "Remettre le son" : "Couper le son", icone) { video.muet.toggle() }
        #if os(macOS)
        // Sur iPhone, le volume se règle avec les boutons de l'appareil.
        Slider(value: $video.volume, in: 0...1) { Text("Volume") } onEditingChanged: { _ in reveil() }
            .labelsHidden()
            .frame(width: 96)
            .onChange(of: video.volume) { if video.muet { video.muet = false } }
        #endif
    }

    private var menus: some View {
        Group {
            MenuQualite().fixedSize()
            MenuFournisseur().fixedSize()
        }
    }

    @ViewBuilder private var pleinEcran: some View {
        #if os(macOS)
        // Plein écran du système (aussi ⌃⌘F et menu Fenêtre), comme le veut le guide d'Apple.
        commande("Plein écran", "arrow.up.left.and.arrow.down.right") { NSApp.keyWindow?.toggleFullScreen(nil) }
        #endif
    }

    private static let autreFluxClavier = KeyboardShortcut("r", modifiers: [.command, .option])

    /// `raccourci` : le même que dans le menu « Lecture » du Mac. Le bouton passe avant le menu, que macOS
    /// ne met pas toujours à jour tant qu'il n'a pas été ouvert.
    private func commande(_ titre: LocalizedStringResource, _ icone: String, grand: Bool = false,
                          raccourci: (texte: String, touche: KeyboardShortcut)? = nil, action: @escaping () -> Void) -> some View {
        let titre = String(localized: titre)
        return Button(titre, systemImage: icone) { action(); reveil() }
            .labelStyle(.iconOnly)
            .font(grand ? .title2 : .body)
            .foregroundStyle(Jetons.Couleur.texte)
            #if os(iOS)
            .frame(width: 44, height: 44) // zone de toucher minimale
            #else
            .frame(width: 28, height: 28)
            #endif
            .contentShape(.rect)
            .buttonStyle(.plain)
            .keyboardShortcut(raccourci?.touche)
            #if os(macOS)
            .help(raccourci.map { "\(titre) (\($0.texte))" } ?? titre)
            #else
            .help(titre)
            #endif
    }
}

/// Bandeau en verre (Liquid Glass sur macOS et iOS 26, matériau translucide avant).
private struct Bandeau: View {
    let texte: String

    var body: some View {
        let contenu = Label {
            Text(texte)
        } icon: {
            Image(systemName: "waveform.path.ecg").foregroundStyle(Jetons.Couleur.succes)
        }
            .font(.body.weight(.medium))
            .foregroundStyle(Jetons.Couleur.texte)
            .padding(.horizontal, Jetons.Espace.l)
            .padding(.vertical, Jetons.Espace.s)
        if #available(macOS 26, iOS 26, *) {
            contenu.glassEffect(.regular, in: .capsule)
        } else {
            contenu.background(.ultraThinMaterial, in: .capsule)
        }
    }
}

extension View {
    /// Panneau translucide : verre sur macOS et iOS 26, matériau avant (repli du design system).
    @ViewBuilder func panneau(rayon: CGFloat) -> some View {
        if #available(macOS 26, iOS 26, *) {
            glassEffect(.regular, in: .rect(cornerRadius: rayon))
        } else {
            background(.ultraThinMaterial, in: .rect(cornerRadius: rayon))
        }
    }

    /// Programme en cours sous le titre (iOS : à partir de la version 26 seulement).
    @ViewBuilder func sousTitreNavigation(_ texte: String) -> some View {
        #if os(macOS)
        navigationSubtitle(texte)
        #else
        if #available(iOS 26, *) { navigationSubtitle(texte) } else { self }
        #endif
    }
}

/// Sous le lecteur, iPhone tenu droit : éditions régionales, la suite du programme, puis les autres chaînes.
private struct SuiteLecteur: View {
    @Environment(Modele.self) private var modele
    @Environment(GuideTV.self) private var guide
    @Environment(SeanceLecture.self) private var seance
    let chaine: ChaineListe
    @State private var aSuivre: [ProgrammeTv] = []
    @State private var grille: ChaineListe?

    /// La chaîne parente et ses éditions (France 3 et ses régions) ; vide pour une chaîne sans édition.
    private var editions: [ChaineListe] {
        let racine = chaine.parent ?? chaine.id
        let enfants = modele.chaines.filter { $0.parent == racine && $0.nbVariantes > 0 }
        guard !enfants.isEmpty else { return [] }
        return modele.chaines.filter { $0.id == racine } + enfants
    }

    var body: some View {
        LazyVStack(alignment: .leading, spacing: Jetons.Espace.s) {
            if !editions.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: Jetons.Espace.s) {
                        ForEach(editions, id: \.id) { e in
                            Button(e.nom) { seance.choisir(e) }
                                .buttonStyle(.bordered)
                                .tint(e.id == chaine.id ? .accentColor : .secondary)
                                .accessibilityAddTraits(e.id == chaine.id ? .isSelected : [])
                        }
                    }
                    .padding(.horizontal, Jetons.Espace.m)
                }
            }
            if !aSuivre.isEmpty {
                titre("À suivre")
                ForEach(aSuivre, id: \.debut) { p in
                    Button { grille = chaine } label: {
                        HStack(alignment: .firstTextBaseline, spacing: Jetons.Espace.m) {
                            Text(GuideTV.heure(p.debut)).font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                            Text(p.titre).lineLimit(1)
                            Spacer(minLength: 0)
                        }
                        .frame(minHeight: 44)
                        .contentShape(.rect)
                    }
                    .tint(.primary)
                    .padding(.horizontal, Jetons.Espace.m)
                }
            }
            titre("Autres chaînes")
            ForEach(modele.chaines.filter { $0.parent == nil && $0.nbVariantes > 0 && $0.id != chaine.id }, id: \.id) { c in
                Button { seance.choisir(c) } label: {
                    LigneChaine(chaine: c) { grille = $0 }
                        .frame(minHeight: 44)
                        .contentShape(.rect)
                }
                .tint(.primary)
                .padding(.horizontal, Jetons.Espace.m)
            }
        }
        .padding(.bottom, Jetons.Espace.l)
        .sheet(item: $grille) { GrilleChaine(chaine: $0) }
        // Les 4 prochains programmes, relus à chaque changement de chaîne.
        .task(id: chaine.id) {
            let maintenant = GuideTV.maintenant()
            aSuivre = Array(guide.programmes(chaine.id, jours: 1).filter { $0.debut > maintenant }.prefix(4))
        }
    }

    private func titre(_ texte: LocalizedStringResource) -> some View {
        Text(texte).font(.headline)
            .padding(.horizontal, Jetons.Espace.m)
            .padding(.top, Jetons.Espace.m)
            .accessibilityAddTraits(.isHeader)
    }
}
