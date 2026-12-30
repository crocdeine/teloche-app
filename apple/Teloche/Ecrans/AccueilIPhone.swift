// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(iOS)
import SwiftUI

/// Salon, catalogue et lecteur partagent la navigation et la même séance de lecture.
struct AccueilIPhone: View {
    private enum Onglet: Hashable { case salon, chaines, films, guide, reglages }

    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @Environment(\.scenePhase) private var phase
    @State private var verrouillage: CommandesVerrouillage?
    @State private var onglet: Onglet = .salon
    @State private var carteOuverte: RetourCarteIPhone?
    @State private var retour: RetourCarteIPhone?
    /// Rayons de Chaînes, calculés à chaque changement de la liste ou du rangement.
    @State private var rayons: [RayonChaines] = []
    @AppStorage(RangementChaines.cle) private var rangement = RangementChaines.categories
    // Le mini-lecteur peut recréer les onglets : ce qui est ouvert dans Chaînes est gardé au niveau de l'accueil.
    @State private var cheminChaines: [String] = []
    @State private var rechercheChaines = ""

    /// Rayon à l'écran dans l'onglet Chaînes : le zapping et la liste sur l'image s'y limitent.
    private var rayonOuvert: RayonChaines? { onglet == .chaines ? rayons.first { $0.id == cheminChaines.last } : nil }

    var body: some View {
        @Bindable var seance = seance
        TabView(selection: $onglet) {
            NavigationStack {
                SalonIPhone(actif: onglet == .salon, retour: onglet == .salon ? retour : nil,
                            ouvrirChaines: { onglet = .chaines }, ouvrirTousLesFavoris: ouvrirTousLesFavoris) { chaine in
                    lire(chaine, carte: RetourCarteIPhone(carte: chaine.id))
                }
                .environment(\.pagesLogos, PagesLogos(actif: onglet == .salon && !seance.lecteurPleinEcran))
            }
            .safeAreaInset(edge: .bottom, spacing: 0) { piedOnglet(actualisation: true) }
            .tabItem { Label("Salon", systemImage: "house") }
            .tag(Onglet.salon)
            ChainesIPhone(rayons: rayons, chemin: $cheminChaines, recherche: $rechercheChaines, actif: onglet == .chaines,
                          retour: onglet == .chaines ? retour : nil, lire: lire)
            .safeAreaInset(edge: .bottom, spacing: 0) { piedOnglet(actualisation: true) }
            .tabItem { Label("Chaînes", systemImage: "tv") }
            .tag(Onglet.chaines)
            NavigationStack { CatalogueIPhone() }
                .safeAreaInset(edge: .bottom, spacing: 0) { piedOnglet(actualisation: true) }
                .tabItem { Label("Films et séries", systemImage: "film") }
                .tag(Onglet.films)
            NavigationStack { GuideIPhone() }
                .safeAreaInset(edge: .bottom, spacing: 0) { piedOnglet() }
                .tabItem { Label("Guide", systemImage: "list.bullet.rectangle") }
                .tag(Onglet.guide)
            NavigationStack { ReglagesIPhone() }
                .safeAreaInset(edge: .bottom, spacing: 0) { piedOnglet() }
                .tabItem { Label("Réglages", systemImage: "gearshape") }
                .tag(Onglet.reglages)
        }
        .miniLecteurNatif(actif: seance.variante != nil) { MiniLecteur(natif: true, ouvrir: seance.ouvrirLecteurIPhone) }
        .fullScreenCover(isPresented: $seance.lecteurPleinEcran, onDismiss: retourDuLecteur) { LecteurIPhone(rayon: rayonOuvert) }
        .onChange(of: onglet) { _, _ in
            retour = nil
            // Le Salon pose son propre ordre ; Films et séries gardent le dernier.
            if onglet != .salon, onglet != .films { seance.ordreZapping = rayonOuvert?.chaines }
        }
        .onChange(of: rayonOuvert) { _, rayon in
            if onglet == .chaines { seance.ordreZapping = rayon?.chaines }
        }
        .onChange(of: cheminChaines) { retour = nil }
        .task(id: RayonChaines.Demande(chaines: modele.chaines, rangement: rangement, choisis: modele.paysAffiches)) {
            let nouveaux = await RayonChaines.horsEcran(modele, par: rangement)
            if !Task.isCancelled { rayons = nouveaux }
        }
        .onAppear { verrouillage = verrouillage ?? CommandesVerrouillage(seance: seance) }
        .onChange(of: phase) { _, p in
            if p == .background { verrouillage?.quitter() } else if p == .active { verrouillage?.revenir() }
        }
    }

    private func ouvrirTousLesFavoris() {
        rechercheChaines = ""
        cheminChaines = [RayonChaines.favoris]
        onglet = .chaines
    }

    private func lire(_ chaine: ChaineListe, carte: RetourCarteIPhone) {
        seance.lireDepuisNavigationIPhone(chaine)
        if seance.lecteurPleinEcran { carteOuverte = carte }
    }

    private func retourDuLecteur() {
        retour = carteOuverte
        carteOuverte = nil
    }

    @ViewBuilder private func piedOnglet(actualisation: Bool = false) -> some View {
        VStack(spacing: 0) {
            if actualisation { EtatActualisationIPhone() }
            if #unavailable(iOS 26.1), seance.variante != nil {
                MiniLecteur(ouvrir: seance.ouvrirLecteurIPhone)
            }
        }
    }
}

private struct EtatActualisationIPhone: View {
    @Environment(Modele.self) private var modele
    @Environment(GuideTV.self) private var guide

    var body: some View {
        if !modele.enActualisation.isEmpty || guide.actualisation {
            HStack(spacing: Jetons.Espace.s) {
                ProgressView().controlSize(.small).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
                    if modele.enActualisation.count > 1 {
                        Text("Actualisation des listes de chaînes")
                    } else if let id = modele.enActualisation.first {
                        Text(etapeListe(id))
                    }
                    if guide.actualisation {
                        Text(guide.titreEtape).lineLimit(1).truncationMode(.middle)
                        Text(guide.etape.map { "\(Modele.texte($0.avancement)) (\($0.avancement.numero)/\($0.avancement.total))" } ?? "Préparation…")
                            .foregroundStyle(Jetons.Couleur.texteSecondaire).monospacedDigit()
                    }
                }
                .font(.footnote)
                .accessibilityElement(children: .combine)
            }
            .padding(.horizontal, Jetons.Espace.m)
            .padding(.vertical, Jetons.Espace.xs)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(.bar)
        }
    }

    private func etapeListe(_ id: Int64) -> String {
        modele.avancements[id].map { "\(Modele.texte($0)) (\($0.numero)/\($0.total))" } ?? String(localized: "Actualisation de la liste des chaînes")
    }
}

private extension View {
    /// Le mini-lecteur reste déployé pendant le direct pour garder Pause et Arrêter accessibles.
    @ViewBuilder func miniLecteurNatif(actif: Bool, @ViewBuilder _ contenu: () -> some View) -> some View {
        if #available(iOS 26.1, *) {
            tabViewBottomAccessory(isEnabled: actif, content: contenu)
                .tabBarMinimizeBehavior(actif ? .never : .onScrollDown)
        } else {
            self
        }
    }
}

/// Mini-lecteur au-dessus des onglets. Ouvrir, Pause et Arrêter ont des zones distinctes.
private struct MiniLecteur: View {
    @Environment(SeanceLecture.self) private var seance
    @Environment(GuideTV.self) private var guide
    @Environment(\.verticalSizeClass) private var hauteur
    var natif = false
    let ouvrir: () -> Void

    private var compact: Bool { natif || hauteur == .compact }

    var body: some View {
        if let chaine = seance.chaine, seance.variante != nil {
            if natif {
                contenu(chaine)
            } else {
                contenu(chaine)
                    .background(.ultraThinMaterial, in: .rect(cornerRadius: Jetons.Rayon.carte))
                    .padding(.horizontal, Jetons.Espace.s)
            }
        }
    }

    private func contenu(_ chaine: ChaineListe) -> some View {
        HStack(spacing: Jetons.Espace.xs) {
            Button(action: ouvrir) {
                HStack(spacing: Jetons.Espace.s) {
                    LogoChaine(chaine: chaine, taille: compact ? 28 : 40).accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 2) {
                        if !compact {
                            Label("Direct", systemImage: "circle.fill")
                                .font(.caption2).foregroundStyle(Jetons.Couleur.texteSecondaire)
                        }
                        Text([chaine.nom, guide.enCours[chaine.id]?.enCours?.titre].compactMap { $0 }.joined(separator: " · "))
                            .font(.subheadline.weight(.semibold)).lineLimit(compact ? 1 : 2)
                        if !compact {
                            Text([seance.varianteCourante?.qualite?.libelle, seance.varianteCourante?.nomSource].compactMap { $0 }
                                .joined(separator: " · "))
                                .font(.caption).foregroundStyle(Jetons.Couleur.texteSecondaire).lineLimit(1)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .frame(minWidth: 44, minHeight: 44)
                .contentShape(.rect)
            }
            .accessibilityHint("Ouvre le lecteur en plein écran")
            commande(seance.video.etat == .pause ? "Lecture" : "Pause",
                     icone: seance.video.etat == .pause ? "play.fill" : "pause.fill",
                     action: seance.video.basculerPause)
            commande("Arrêter", icone: "stop.fill", action: seance.arreter)
        }
        .buttonStyle(.plain)
        .padding(.horizontal, Jetons.Espace.s)
        .padding(.vertical, compact ? 0 : Jetons.Espace.s)
    }

    private func commande(_ titre: LocalizedStringKey, icone: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Label(titre, systemImage: icone)
                .labelStyle(.iconOnly)
                .font(.title3)
                .frame(width: 44, height: 44)
                .contentShape(.rect)
        }
    }
}

/// Lecteur plein écran : l'image, la carte du direct, et les menus Qualité, Fournisseur, Pistes, Infos.
private struct LecteurIPhone: View {
    let rayon: RayonChaines?
    @Environment(\.dismiss) private var fermer
    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @State private var infos = false
    @State private var chaines = false

    var body: some View {
        NavigationStack {
            EcranLecture()
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button {
                            fermer()
                        } label: {
                            Label("Réduire", systemImage: "chevron.down")
                                .frame(minWidth: 44, minHeight: 44)
                                .contentShape(.rect)
                        }
                    }
                    ToolbarItemGroup(placement: .primaryAction) {
                        MenuPistes()
                        MenuImageSon()
                        BoutonEnregistrer()
                        if let id = seance.chaine?.id {
                            let favori = modele.estFavori(id)
                            Button(favori ? "Retirer des favoris" : "Ajouter aux favoris",
                                   systemImage: favori ? "star.fill" : "star") { modele.basculerFavori(id) }
                        }
                        Button("Infos", systemImage: "info.circle") { infos = true }
                    }
                    ToolbarItem(placement: .bottomBar) {
                        Button("Chaînes", systemImage: "list.bullet") { chaines = true }
                    }
                }
                .navigationBarTitleDisplayMode(.inline)
                // Glisser vers le bas ferme le lecteur, comme dans Musique ou Photos.
                .simultaneousGesture(DragGesture(minimumDistance: 40).onEnded {
                    if $0.translation.height > 120, abs($0.translation.width) < $0.translation.height { fermer() }
                })
                .sheet(isPresented: $infos) {
                    PanneauInfos().presentationDetents([.medium, .large])
                }
                .alerteTeloche(modele)
                // Liste en surimpression : l'image reste visible au-dessus du panneau.
                .sheet(isPresented: $chaines) {
                    ListeSurimpression(visible: $chaines, rayon: rayon)
                        .presentationDetents([.medium, .large])
                        .presentationBackgroundInteraction(.enabled(upThrough: .medium))
                }
        }
    }
}

/// Onglet Guide : programme en cours et suivant de chaque chaîne ; toucher ouvre sa grille.
private struct GuideIPhone: View {
    @Environment(Modele.self) private var modele
    @Environment(GuideTV.self) private var guide
    @State private var grille: ChaineListe?
    @State private var evenements = false
    @State private var soir = false

    var body: some View {
        Group {
            if soir { CeSoir() } else { maintenant }
        }
        .toolbar {
            ToolbarItem(placement: .principal) {
                Picker("Moment", selection: $soir) {
                    Text("Maintenant").tag(false)
                    Text("Ce soir").tag(true)
                }
                .pickerStyle(.segmented)
                .fixedSize()
            }
        }
    }

    private var maintenant: some View {
        List(modele.chaines.filter { $0.parent == nil && guide.enCours[$0.id] != nil }, id: \.id) { c in
            Button { grille = c } label: {
                HStack(spacing: Jetons.Espace.m) {
                    LogoChaine(chaine: c)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(c.nom).font(.headline)
                        if let p = guide.enCours[c.id]?.enCours {
                            Text("\(GuideTV.heure(p.debut)) · \(p.titre)").font(.subheadline).lineLimit(1)
                        }
                        if let p = guide.enCours[c.id]?.suivant {
                            Text("\(GuideTV.heure(p.debut)) · \(p.titre)").font(.caption).foregroundStyle(.secondary).lineLimit(1)
                        }
                    }
                }
            }
            .tint(.primary)
        }
        .listStyle(.plain)
        .navigationTitle("Guide")
        .toolbar { Button("Événements en direct", systemImage: "sportscourt") { evenements = true } }
        .sheet(isPresented: $evenements) { EvenementsDirect() }
        .sheet(item: $grille) { GrilleChaine(chaine: $0) }
        .overlay {
            if guide.enCours.isEmpty {
                ContentUnavailableView("Pas de guide", systemImage: "list.bullet.rectangle",
                                       description: Text("Ajoutez un guide dans Réglages > Guides TV."))
            }
        }
    }
}

/// Onglet Réglages : même sommaire que la fenêtre Réglages du Mac.
private struct ReglagesIPhone: View {
    var body: some View {
        List {
            SommaireReglages { page in
                NavigationLink { page.vue.navigationTitle(page.titre) } label: {
                    Label(page.titre, systemImage: page.icone)
                }
            }
        }
        .navigationTitle("Réglages")
        .toolbar { MenuMesures() }
    }
}
#endif
