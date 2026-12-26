// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(macOS)
import SwiftUI

/// Page « Guide » : chaînes en lignes, heures en colonnes.
struct PageGuideMac: View {
    /// `false` pendant une recherche.
    let actif: Bool
    /// Début affiché ; `nil` : maintenant, qui avance avec l'heure.
    @State var depart: Int64?
    let ouvrirEvenements: () -> Void

    @Environment(Modele.self) private var modele
    @Environment(GuideTV.self) private var guide
    @Environment(SeanceLecture.self) private var seance
    @State private var favoris = false
    @AppStorage(PageReglages.cle) private var pageReglages = PageReglages.sources
    @Environment(\.openSettings) private var ouvrirReglages

    private enum Moment: Hashable { case maintenant, soir, demain }

    var body: some View {
        let chaines = PlageGuide.chaines(modele.chaines, enCours: guide.enCours, favoris: favoris)
        TimelineView(.everyMinute) { temps in
            let maintenant = Int64(temps.date.timeIntervalSince1970)
            let debut = depart ?? PlageGuide.maintenant(maintenant)
            VStack(alignment: .leading, spacing: Jetons.Espace.m) {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: Jetons.Espace.s) {
                        titre
                        Spacer(minLength: Jetons.Espace.m)
                        moments(debut: debut, le: temps.date)
                        filtres
                    }
                    VStack(alignment: .leading) {
                        HStack(spacing: Jetons.Espace.s) {
                            titre
                            Spacer()
                            filtres
                        }
                        moments(debut: debut, le: temps.date)
                    }
                }
                if chaines.isEmpty {
                    vide.frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    GrilleHoraire(chaines: chaines, debut: debut, maintenant: maintenant) { depart = $0 }
                }
            }
            .padding(Jetons.Espace.l)
        }
        .background(Jetons.Couleur.fond)
        .onChange(of: actif ? chaines.map(\.id) : nil, initial: true) {
            if actif { seance.ordreZapping = chaines }
        }
    }

    private var titre: some View {
        Text("Guide").font(.largeTitle.bold()).accessibilityAddTraits(.isHeader)
    }

    private func moments(debut: Int64, le date: Date) -> some View {
        HStack(spacing: Jetons.Espace.s) {
            Picker("Moment", selection: moment(le: date)) {
                Text("Maintenant").tag(Moment?.some(.maintenant))
                Text("Ce soir").tag(Moment?.some(.soir))
                Text("Demain soir").tag(Moment?.some(.demain))
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            Menu(Self.jour(Date(timeIntervalSince1970: TimeInterval(debut)))) {
                // Le guide garde la veille et les sept jours à venir.
                ForEach(-1..<7, id: \.self) { n in
                    let jour = Calendar.current.date(byAdding: .day, value: n, to: date)!
                    Button(Self.jour(jour)) { depart = PlageGuide.memeHeure(debut, le: jour) }
                }
            }
        }
        .fixedSize()
    }

    private var filtres: some View {
        HStack(spacing: Jetons.Espace.s) {
            Toggle("Favoris", systemImage: "star", isOn: $favoris)
                .toggleStyle(.button)
                .help("N’afficher que les favoris")
            Button("Événements en direct", systemImage: "sportscourt", action: ouvrirEvenements)
        }
        .fixedSize()
    }

    private func moment(le date: Date) -> Binding<Moment?> {
        Binding {
            switch depart {
            case nil: .maintenant
            case PlageGuide.soir(date): .soir
            case PlageGuide.soir(date, jours: 1): .demain
            default: nil
            }
        } set: { m in
            depart = switch m {
            case .soir: PlageGuide.soir(date)
            case .demain: PlageGuide.soir(date, jours: 1)
            default: nil
            }
        }
    }

    private static func jour(_ date: Date) -> String {
        let texte = date.formatted(.dateTime.weekday(.wide).day().month(.wide))
        return texte.prefix(1).uppercased() + texte.dropFirst()
    }

    private var vide: some View {
        ContentUnavailableView {
            Label(guide.actualisation ? "Mise à jour du guide en cours" : favoris ? "Aucun favori avec un programme" : "Pas de guide",
                  systemImage: favoris && !guide.actualisation ? "star" : "calendar")
        } description: {
            if modele.sources.isEmpty {
                Text("Ajoutez une source : son guide TV arrive avec ses chaînes.")
            } else if guide.actualisation {
                Text("Les programmes s’afficheront dès qu’ils seront reçus.")
            } else if !favoris {
                Text("Ajoutez ou actualisez un guide dans Réglages › Guides TV.")
            }
        } actions: {
            if modele.sources.isEmpty {
                BoutonAjoutSource()
            } else if !guide.actualisation, !favoris {
                Button("Ouvrir les réglages") {
                    pageReglages = .guides
                    ouvrirReglages()
                }
            }
        }
    }
}

private struct ProgrammeChoisi: Equatable {
    let chaine: ChaineListe
    let programme: ProgrammeTv
}

/// En-tête des heures, une ligne par chaîne, puis le programme choisi.
private struct GrilleHoraire: View {
    let chaines: [ChaineListe]
    let debut: Int64
    let maintenant: Int64
    let aller: (Int64) -> Void

    @State private var choix: ProgrammeChoisi?
    @State private var grille: ChaineListe?

    static let colonne: CGFloat = 176
    static let ligne: CGFloat = 52

    var body: some View {
        VStack(spacing: Jetons.Espace.m) {
            GeometryReader { cadre in
                let plage = PlageGuide(debut: debut, duree: PlageGuide.duree(largeur: cadre.size.width - Self.colonne))
                ScrollView {
                    // En-tête dans la liste : il garde la largeur des lignes, même avec une barre de défilement.
                    LazyVStack(spacing: 0, pinnedViews: .sectionHeaders) {
                        Section {
                            ForEach(chaines) { c in
                                LigneHoraire(chaine: c, plage: plage, maintenant: maintenant, choix: $choix) { grille = $0 }
                            }
                        } header: {
                            heures(plage)
                        }
                    }
                }
            }
            .background(Jetons.Couleur.surface)
            .clipShape(.rect(cornerRadius: Jetons.Rayon.carte))
            PanneauProgramme(choix: choix, maintenant: maintenant) { grille = $0 }
        }
        .sheet(item: $grille) { GrilleChaine(chaine: $0) }
    }

    private func heures(_ plage: PlageGuide) -> some View {
        // Une demi-heure reste commune d'une page à l'autre.
        let pas = plage.duree - PlageGuide.demiHeure
        return HStack(spacing: 0) {
            HStack {
                Button("Plus tôt", systemImage: "chevron.left") { aller(debut - pas) }
                    .disabled(debut <= maintenant - 86_400)
                    .help("Plus tôt")
                Button("Plus tard", systemImage: "chevron.right") { aller(debut + pas) }
                    .disabled(plage.fin >= maintenant + 7 * 86_400)
                    .help("Plus tard")
            }
            .labelStyle(.iconOnly)
            .padding(.leading, Jetons.Espace.m)
            .frame(width: Self.colonne, alignment: .leading)
            GeometryReader { cadre in
                ZStack(alignment: .topLeading) {
                    ForEach(plage.reperes, id: \.self) { t in
                        Text(GuideTV.heure(t))
                            .font(.callout.monospacedDigit())
                            .foregroundStyle(Jetons.Couleur.texteSecondaire)
                            .padding(.leading, Jetons.Espace.s)
                            .frame(height: cadre.size.height)
                            .offset(x: (plage.part(t) ?? 0) * cadre.size.width)
                    }
                    if let p = plage.part(maintenant) {
                        Circle().fill(Jetons.Couleur.accent)
                            .frame(width: 10, height: 10)
                            .offset(x: p * cadre.size.width - 5, y: cadre.size.height - 10)
                            .accessibilityHidden(true)
                    }
                }
            }
        }
        .frame(height: 40)
        .background(Jetons.Couleur.surface)
        .overlay(alignment: .bottom) { Jetons.Couleur.separateur.frame(height: 1) }
    }
}

/// Une chaîne : son nom à gauche, ses programmes à leur heure.
private struct LigneHoraire: View {
    let chaine: ChaineListe
    let plage: PlageGuide
    let maintenant: Int64
    @Binding var choix: ProgrammeChoisi?
    let ouvrirGrille: (ChaineListe) -> Void

    @Environment(Modele.self) private var modele
    @Environment(GuideTV.self) private var guide
    @Environment(SeanceLecture.self) private var seance
    @State private var programmes: [ProgrammeTv]?

    private struct Cle: Equatable { let chaine: String, plage: PlageGuide, actualisation: Bool }

    var body: some View {
        HStack(spacing: 0) {
            Button { seance.lireDepuisGrilleMac(chaine) } label: {
                HStack(spacing: Jetons.Espace.s) {
                    LogoChaine(chaine: chaine, taille: 28)
                    Text(chaine.nom).font(.headline).lineLimit(1)
                    Spacer(minLength: 0)
                }
                .padding(.leading, Jetons.Espace.m)
                .frame(width: GrilleHoraire.colonne, height: GrilleHoraire.ligne)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .help("Regarder \(chaine.nom)")
            .menuChaine(chaine, ouvrirGrille: ouvrirGrille)
            GeometryReader { cadre in
                let blocs = plage.blocs(programmes ?? [])
                ZStack(alignment: .topLeading) {
                    if programmes != nil, blocs.isEmpty {
                        Text("Aucun programme annoncé")
                            .foregroundStyle(Jetons.Couleur.texteSecondaire)
                            .padding(.leading, Jetons.Espace.s)
                            .frame(height: cadre.size.height)
                    }
                    ForEach(blocs) { b in
                        bloc(b.programme)
                            .frame(width: max(2, b.largeur * cadre.size.width - 4), height: cadre.size.height - 8)
                            .offset(x: b.x * cadre.size.width, y: 4)
                    }
                    if let p = plage.part(maintenant) {
                        Jetons.Couleur.accent
                            .frame(width: 2)
                            .offset(x: p * cadre.size.width - 1)
                            .allowsHitTesting(false)
                            .accessibilityHidden(true)
                    }
                }
            }
            .clipped()
        }
        .frame(height: GrilleHoraire.ligne)
        .overlay(alignment: .bottom) { Jetons.Couleur.surfaceElevee.frame(height: 1) }
        .task(id: Cle(chaine: chaine.id, plage: plage, actualisation: guide.actualisation)) {
            let l = try? await Task.detached { [coeur = modele.coeur, id = chaine.id, plage] in
                try coeur.programmes(chaine: id, depuis: plage.debut, jusqua: plage.fin)
            }.value
            if !Task.isCancelled { programmes = l ?? [] }
        }
    }

    private func bloc(_ p: ProgrammeTv) -> some View {
        let choisi = choix?.chaine.id == chaine.id && choix?.programme.debut == p.debut
        let enCours = p.debut <= maintenant && maintenant < p.fin
        return Button { choix = ProgrammeChoisi(chaine: chaine, programme: p) } label: {
            HStack(spacing: Jetons.Espace.xs) {
                Text(p.titre).lineLimit(1)
                if Rappels.partage.estProgramme(p, chaine: chaine.id) {
                    Image(systemName: "bell.fill").font(.caption).accessibilityLabel("Rappel posé")
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, Jetons.Espace.s)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(enCours ? Jetons.Couleur.separateur : Jetons.Couleur.surfaceElevee, in: .rect(cornerRadius: Jetons.Rayon.petit))
            .overlay {
                if choisi { RoundedRectangle(cornerRadius: Jetons.Rayon.petit).strokeBorder(Jetons.Couleur.focus, lineWidth: 2) }
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .help("\(p.titre), \(GuideTV.plage(p))")
        .accessibilityLabel("\(p.titre), \(chaine.nom), \(GuideTV.plage(p))")
        .accessibilityAddTraits(choisi ? .isSelected : [])
    }
}

/// Programme choisi dans la grille : regarder, revoir ou être prévenu.
private struct PanneauProgramme: View {
    let choix: ProgrammeChoisi?
    let maintenant: Int64
    let ouvrirGrille: (ChaineListe) -> Void

    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @State private var rattrapage: Rattrapage?

    var body: some View {
        HStack(spacing: Jetons.Espace.m) {
            if let choix {
                let p = choix.programme
                VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
                    Text(p.titre).font(.title3.bold()).lineLimit(1)
                    Text("\(choix.chaine.nom) · \(GuideTV.plage(p))").foregroundStyle(Jetons.Couleur.texteSecondaire)
                    if let d = p.description ?? p.sousTitre { Text(d).font(.callout).lineLimit(2).help(d) }
                }
                Spacer(minLength: 0)
                action(p, choix.chaine)
                Button("Toute la chaîne") { ouvrirGrille(choix.chaine) }.fixedSize()
            } else {
                Text("Cliquez sur un programme pour le regarder ou être prévenu.").foregroundStyle(Jetons.Couleur.texteSecondaire)
                Spacer(minLength: 0)
            }
        }
        .padding(Jetons.Espace.m)
        // Hauteur constante : la grille ne saute pas d'un programme à l'autre.
        .frame(height: 104)
        .background(Jetons.Couleur.surface, in: .rect(cornerRadius: Jetons.Rayon.carte))
        .task(id: choix?.chaine.id) {
            rattrapage = choix.flatMap { c in modele.faire { try modele.coeur.rattrapage(chaine: c.chaine.id) } ?? nil }
        }
    }

    @ViewBuilder
    private func action(_ p: ProgrammeTv, _ chaine: ChaineListe) -> some View {
        Group {
            if p.debut <= maintenant, maintenant < p.fin {
                Button("Regarder", systemImage: "play.fill") { seance.lireDepuisGrilleMac(chaine) }
            } else if let r = rattrapage, r.garde(p, maintenant: maintenant) {
                Button("Revoir", systemImage: "gobackward") { seance.revoir(p, de: chaine, avec: r) }
            } else if p.debut - Rappels.avance > maintenant {
                let pose = Rappels.partage.estProgramme(p, chaine: chaine.id)
                Button(pose ? "Annuler le rappel" : "Me prévenir", systemImage: pose ? "bell.slash" : "bell") {
                    Task { if let m = await Rappels.partage.basculer(p, chaine: chaine) { modele.message = m } }
                }
                .help(pose ? "Annuler le rappel" : "Me prévenir 5 minutes avant le début")
            }
        }
        .boutonPrincipal()
        .fixedSize()
    }
}
#endif
