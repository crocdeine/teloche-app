// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(iOS)
import SwiftUI

/// Salon, catalogue et lecteur partagent la navigation et la même séance de lecture.
struct AccueilIPhone: View {
    private enum Onglet: Hashable { case salon, chaines, films, guide, reglages }

    @Environment(SeanceLecture.self) private var seance
    @Environment(\.scenePhase) private var phase
    @State private var verrouillage: CommandesVerrouillage?
    @State private var onglet: Onglet = .salon
    @State private var carteOuverte: RetourCarteIPhone?
    @State private var retour: RetourCarteIPhone?
    @State private var rechercheEnCours: String?
    // Le mini-lecteur peut recréer les onglets. Garder les clés de Chaînes au niveau de l'accueil.
    @SceneStorage("chaines.recherche") private var rechercheSauvegardee = ""
    @SceneStorage("chaines.categorie") private var categorie: String?
    @SceneStorage("chaines.favoris") private var favoris = false
    @SceneStorage("chaines.presentation") private var presentation: ParcoursChaines.Presentation = .liste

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
            NavigationStack {
                ChainesIPhone(recherche: rechercheChaines, categorie: $categorie, favoris: $favoris,
                              presentation: $presentation, actif: onglet == .chaines,
                              retour: onglet == .chaines ? retour : nil, lire: lire, ouvrir: seance.ouvrirLecteurIPhone)
            }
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
        .fullScreenCover(isPresented: $seance.lecteurPleinEcran, onDismiss: retourDuLecteur) { LecteurIPhone() }
        .onChange(of: onglet) { _, _ in
            retour = nil
            if onglet == .guide || onglet == .reglages { seance.ordreZapping = nil }
        }
        .onChange(of: presentation) { _, _ in retour = nil }
        .onChange(of: rechercheEnCours) { _, texte in
            if let texte { rechercheSauvegardee = texte }
        }
        .onAppear { verrouillage = verrouillage ?? CommandesVerrouillage(seance: seance) }
        .onChange(of: phase) { _, p in
            if p == .background { verrouillage?.quitter() } else if p == .active { verrouillage?.revenir() }
        }
    }

    // Le champ natif relit immédiatement le texte courant, sans attendre sa persistance.
    private var rechercheChaines: Binding<String> {
        Binding(get: { rechercheEnCours ?? rechercheSauvegardee },
                set: { rechercheEnCours = $0 })
    }

    private func ouvrirTousLesFavoris() {
        var parcours = ParcoursChaines(presentation: presentation,
                                        filtres: FiltresChaines(recherche: rechercheChaines.wrappedValue,
                                                              favoris: favoris, categorie: categorie))
        parcours.ouvrirTousLesFavoris()
        rechercheChaines.wrappedValue = parcours.filtres.recherche
        categorie = parcours.filtres.categorie
        favoris = parcours.filtres.favoris
        presentation = parcours.presentation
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

private struct ChainesIPhone: View {
    @Binding var recherche: String
    @Binding var categorie: String?
    @Binding var favoris: Bool
    @Binding var presentation: ParcoursChaines.Presentation
    let actif: Bool
    let retour: RetourCarteIPhone?
    let lire: (ChaineListe, RetourCarteIPhone) -> Void
    let ouvrir: () -> Void

    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @Environment(\.verticalSizeClass) private var hauteur
    @AppStorage("recentes") private var recentesActives = false
    @AccessibilityFocusState(for: .voiceOver) private var carteVoiceOver: String?
    @State private var grille: ChaineListe?
    @State private var ajout = false

    private var categories: [String] {
        var vues = Set<String>()
        return modele.chaines.compactMap(\.categorie).filter { vues.insert($0).inserted }
    }

    private var filtresDefilants: Bool {
        hauteur == .compact && presentation == .mosaique && !modele.sources.isEmpty
    }

    var body: some View {
        let recentes = categorie == Pastilles.recentes
        let filtres = FiltresChaines(recherche: recherche, favoris: favoris, categorie: recentes ? nil : categorie)
        let resultats = filtres.appliquer(a: modele.chaines, editions: modele.editions)
        let parentes = recentes ? resultats.recentes() : resultats.parentes
        let ordre = presentation == .liste ? parentes : parentes.map { resultats.chaineALire(pour: $0) ?? $0 }
        VStack(spacing: 0) {
            if !filtresDefilants { selecteurPresentation }
            if modele.sources.isEmpty {
                BienvenueIPhone(ajouter: { ajout = true })
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                if !filtresDefilants { pastilles }
                catalogue(resultats: resultats, parentes: parentes)
                    .environment(\.pagesLogos, PagesLogos(ordre, actif: actif && !seance.lecteurPleinEcran,
                                                         parCategorie: categorie == nil && !favoris && recherche.isEmpty))
            }
        }
        .navigationTitle("Chaînes")
        .searchable(text: $recherche, placement: .navigationBarDrawer(displayMode: filtresDefilants ? .automatic : .always),
                    prompt: "Rechercher une chaîne")
        .sheet(isPresented: $ajout) { AjoutSource() }
        .sheet(item: $grille) { GrilleChaine(chaine: $0) }
        .onChange(of: recentesActives) { _, actives in
            if !actives, categorie == Pastilles.recentes { categorie = nil }
        }
        .onChange(of: actif ? ordre.map(\.id) : nil, initial: true) {
            if actif { seance.ordreZapping = ordre }
        }
    }

    private var pastilles: some View {
        Pastilles(categories: (recentesActives ? [Pastilles.recentes] : []) + categories,
                  choix: $categorie, favoris: $favoris)
    }

    private var selecteurPresentation: some View {
        HStack(spacing: Jetons.Espace.s) {
            boutonPresentation("Liste", mode: .liste)
            boutonPresentation("Mosaïque", mode: .mosaique)
        }
        .padding(.horizontal, Jetons.Espace.m)
        .padding(.vertical, Jetons.Espace.xs)
    }

    private func boutonPresentation(_ titre: LocalizedStringKey, mode: ParcoursChaines.Presentation) -> some View {
        Button { presentation = mode } label: {
            Text(titre).font(.subheadline.weight(.semibold))
                .frame(maxWidth: .infinity, minHeight: 44)
                .background(presentation == mode ? Jetons.Couleur.separateur : Jetons.Couleur.surface,
                            in: .rect(cornerRadius: Jetons.Rayon.petit))
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(presentation == mode ? .isSelected : [])
    }

    @ViewBuilder private func catalogue(resultats: ResultatsChaines, parentes: [ChaineListe]) -> some View {
        if presentation == .mosaique {
            MosaiqueIPhone(parentes: parentes, resultats: resultats, retour: retour, lire: lire,
                           filtresDefilants: filtresDefilants) {
                if filtresDefilants {
                    selecteurPresentation
                    pastilles
                }
                if parentes.isEmpty { etatVide }
            }
        } else {
            let noeuds = parentes.map { Noeud(chaine: $0, editions: resultats.editions(de: $0)) }
            ScrollViewReader { defilement in
                List {
                    if recherche.count >= 3 { ProgrammesTrouves(recherche: recherche, grille: { grille = $0 }, lancer: ouvrir) }
                    OutlineGroup(noeuds, children: \.enfants, content: ligne)
                }
                .listStyle(.plain)
                .overlay { if parentes.isEmpty { etatVide } }
                .task(id: retour?.id) {
                    guard let retour, parentes.contains(where: { $0.id == (retour.parente ?? retour.carte) }) else { return }
                    await Task.yield()
                    guard !Task.isCancelled else { return }
                    if let parente = retour.parente { defilement.scrollTo(parente) }
                    defilement.scrollTo(retour.carte)
                    carteVoiceOver = retour.carte
                }
            }
        }
    }

    private func ligne(_ n: Noeud) -> some View {
        Button {
            lire(n.chaine, RetourCarteIPhone(carte: n.chaine.id, parente: n.chaine.parent))
        } label: {
            LigneChaine(chaine: n.chaine, sousTitre: n.enfants.map { LigneChaine.editions($0.count) }) { grille = $0 }
        }
        .tint(.primary)
        .swipeActions {
            Button(n.chaine.favori ? "Retirer" : "Favori", systemImage: n.chaine.favori ? "star.slash" : "star") {
                modele.basculerFavori(n.chaine.id)
            }
            .tint(.yellow)
        }
        .id(n.chaine.id)
        .listRowBackground(n.chaine.id == seance.chaine?.id ? Jetons.Couleur.separateur : nil)
        .accessibilityFocused($carteVoiceOver, equals: n.chaine.id)
    }

    @ViewBuilder private var etatVide: some View {
        if modele.chaines.isEmpty {
            ContentUnavailableView("Aucune chaîne", systemImage: "tv",
                                   description: Text("Ajoutez ou actualisez une source dans Réglages > Sources."))
        } else if categorie == Pastilles.recentes, recherche.isEmpty, !favoris {
            ContentUnavailableView("Aucune chaîne récente", systemImage: "clock",
                                   description: Text("Les chaînes que vous regardez apparaîtront ici."))
        } else if favoris, recherche.isEmpty {
            ContentUnavailableView("Aucun favori", systemImage: "star",
                                   description: Text("Dans Liste, glissez une chaîne vers la gauche pour l’ajouter."))
        } else if presentation == .mosaique {
            ContentUnavailableView("Aucune chaîne correspondante", systemImage: "magnifyingglass")
        }
    }
}

/// Pastilles de catégories défilant à l'horizontale ; la choisie en clair.
private struct Pastilles: View {
    let categories: [String]
    @Binding var choix: String?
    @Binding var favoris: Bool
    /// Pastille « Récentes » (option de Réglages), placée en premier.
    static let recentes = "Récentes"
    /// Suit la taille du texte choisie sur l'iPhone.
    @ScaledMetric(relativeTo: .subheadline) private var rond = 36.0

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: Jetons.Espace.s) {
                // Rond étoile : n'afficher que les favoris (se combine avec la catégorie).
                Button { favoris.toggle() } label: {
                    Image(systemName: favoris ? "star.fill" : "star")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(favoris ? Jetons.Couleur.fond : Jetons.Couleur.texte)
                        .frame(width: rond, height: rond)
                        .background(favoris ? Jetons.Couleur.texte : Jetons.Couleur.surface, in: .circle)
                        .frame(minWidth: 44, minHeight: 44)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Favoris")
                .accessibilityAddTraits(favoris ? .isSelected : [])
                pastille(String(localized: "Toutes"), nil)
                ForEach(categories, id: \.self) { pastille(traduitCategorie($0), $0) }
            }
            .padding(.horizontal, Jetons.Espace.m)
            .padding(.vertical, Jetons.Espace.xs)
        }
    }

    private func pastille(_ titre: String, _ valeur: String?) -> some View {
        let choisie = choix == valeur
        return Button { choix = valeur } label: {
            Text(titre)
                .font(.subheadline.weight(choisie ? .semibold : .regular))
                .foregroundStyle(choisie ? Jetons.Couleur.fond : Jetons.Couleur.texte)
                .padding(.horizontal, Jetons.Espace.m)
                .frame(minHeight: 36)
                .background(choisie ? Jetons.Couleur.texte : Jetons.Couleur.surface, in: .capsule)
                .frame(minHeight: 44) // zone de toucher
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(choisie ? .isSelected : [])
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
                    ListeSurimpression(visible: $chaines)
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
