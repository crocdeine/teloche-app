// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Grille d'une chaîne : ses programmes jour par jour, à l'heure du Mac.
struct GrilleChaine: View {
    @Environment(GuideTV.self) private var guide
    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @Environment(\.dismiss) private var fermer
    let chaine: ChaineListe
    @State private var programmes: [ProgrammeTv] = []
    @State private var choix = false
    /// Rattrapage possible pour cette chaîne (archives chez le fournisseur), sinon `nil`.
    @State private var rattrapage: Rattrapage?

    private func revoir(_ p: ProgrammeTv) -> (() -> Void)? {
        guard let r = rattrapage, r.garde(p, maintenant: GuideTV.maintenant()) else { return nil }
        return {
            seance.revoir(p, de: chaine, avec: r)
            fermer()
        }
    }

    /// Programme qui commence dans plus de 5 minutes : rappel possible.
    private func rappel(_ p: ProgrammeTv) -> (() -> Void)? {
        guard p.debut - Rappels.avance > GuideTV.maintenant() else { return nil }
        return {
            Task { if let m = await Rappels.partage.basculer(p, chaine: chaine) { modele.message = m } }
        }
    }

    private func charger() {
        rattrapage = modele.faire { try modele.coeur.rattrapage(chaine: chaine.id) } ?? nil
        programmes = guide.programmes(chaine.id, passe: Int64(rattrapage?.jours ?? 0))
    }

    private var jours: [(Date, [ProgrammeTv])] {
        let calendrier = Calendar.current
        let groupes = Dictionary(grouping: programmes) {
            calendrier.startOfDay(for: Date(timeIntervalSince1970: TimeInterval($0.debut)))
        }
        return groupes.keys.sorted().map { ($0, groupes[$0]!) }
    }

    var body: some View {
        NavigationStack {
            List {
                ForEach(jours, id: \.0) { jour, liste in
                    Section(jour.formatted(.dateTime.weekday(.wide).day().month(.wide))) {
                        ForEach(liste, id: \.debut) { p in
                            LigneProgramme(programme: p, revoir: revoir(p), rappel: rappel(p),
                                           rappelActif: Rappels.partage.estProgramme(p, chaine: chaine.id))
                        }
                    }
                }
            }
            .overlay {
                if programmes.isEmpty {
                    ContentUnavailableView("Aucun programme", systemImage: "list.bullet.rectangle",
                                           description: Text("Aucun guide ne propose cette chaîne pour le moment."))
                }
            }
            .navigationTitle(chaine.nom)
            .titreCompact()
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Terminé") { fermer() } }
                ToolbarItem(placement: .secondaryAction) { Button("Changer de guide…") { choix = true } }
            }
            .sheet(isPresented: $choix, onDismiss: charger) { ChoixGuide(chaine: chaine) }
        }
        .tailleMinimaleMac(largeur: 460, hauteur: 520)
        .task { charger() }
    }
}

/// Un programme : horaire, titre, puis sous-titre et résumé ; celui en cours avec son avancement.
struct LigneProgramme: View {
    let programme: ProgrammeTv
    var resume = true
    /// Bouton « Revoir » (rattrapage) pour un programme passé encore disponible.
    var revoir: (() -> Void)? = nil
    /// Bouton cloche (rappel 5 minutes avant) pour un programme à venir.
    var rappel: (() -> Void)? = nil
    var rappelActif = false

    var body: some View {
        let p = programme
        let maintenant = GuideTV.maintenant()
        VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
            HStack(alignment: .firstTextBaseline) {
                Text(GuideTV.heure(p.debut)).font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                Text(p.titre).font(.headline)
                if let revoir {
                    Spacer()
                    Button("Revoir", systemImage: "gobackward", action: revoir)
                        .buttonStyle(.borderless)
                        .fixedSize()
                        .help("Revoir ce programme (rattrapage chez le fournisseur)")
                }
                if let rappel {
                    Spacer()
                    Button(rappelActif ? "Annuler le rappel" : "Me prévenir",
                           systemImage: rappelActif ? "bell.fill" : "bell", action: rappel)
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderless)
                        .frame(minWidth: 44, minHeight: 44)
                        .help(rappelActif ? "Annuler le rappel" : "Me prévenir 5 minutes avant le début")
                }
            }
            if let s = p.sousTitre { Text(s).font(.caption) }
            if p.debut <= maintenant && maintenant < p.fin {
                ProgressView(value: GuideTV.avancement(p, maintenant: maintenant))
                    .tint(Jetons.Couleur.accent)
                    .help(GuideTV.plage(p))
            }
            if resume, let d = p.description {
                Text(d).font(.caption).foregroundStyle(.secondary).lineLimit(3)
            }
        }
    }
}

extension ChaineListe: Identifiable {}

/// Choix manuel du guide d'une chaîne (conservé à chaque actualisation), ou retour à l'automatique.
struct ChoixGuide: View {
    @Environment(Modele.self) private var modele
    @Environment(GuideTV.self) private var guide
    @Environment(\.dismiss) private var fermer
    let chaine: ChaineListe
    @State private var choisi: Int64?
    @State private var canaux: [CanalGuide] = []
    @State private var recherche = ""

    var body: some View {
        NavigationStack {
            List {
                Picker("Guide", selection: $choisi) {
                    Text("Choisir un guide").tag(Int64?.none)
                    ForEach(guide.guides, id: \.id) { Text($0.nom).tag(Int64?.some($0.id)) }
                }
                ForEach(canaux.filter { recherche.isEmpty || ($0.nom ?? $0.identifiant).localizedStandardContains(recherche) },
                        id: \.identifiant) { c in
                    Button {
                        lier(choisi, c.identifiant)
                    } label: {
                        VStack(alignment: .leading) {
                            Text(c.nom ?? c.identifiant)
                            Text(c.identifiant).font(.caption).foregroundStyle(.secondary)
                        }
                    }
                    .buttonStyle(.plain)
                }
            }
            .searchable(text: $recherche, prompt: "Rechercher dans le guide")
            .navigationTitle("Guide de \(chaine.nom)")
            .titreCompact()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer() } }
                ToolbarItem(placement: .primaryAction) { Button("Automatique") { lier(nil, nil) } }
            }
            .onChange(of: choisi) { _, g in
                canaux = g.flatMap { g in modele.faire { try modele.coeur.canauxGuide(guide: g) } } ?? []
            }
        }
        .tailleMinimaleMac(largeur: 460, hauteur: 520)
    }

    private func lier(_ g: Int64?, _ identifiant: String?) {
        modele.faire { try modele.coeur.lierGuide(chaine: chaine.id, guide: g, identifiant: identifiant) }
        guide.recharger()
        // Les programmes d'une chaîne choisie à la main ne sont gardés qu'à la lecture suivante du guide.
        if let g { Task { await guide.actualiser(seulement: [g]) } }
        fermer()
    }
}

/// Recherche dans le guide : programmes en cours et à venir dont le titre correspond,
/// sur les chaînes de la liste. Un programme en cours se lance ; un programme à venir ouvre la grille.
struct ProgrammesTrouves: View {
    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    let recherche: String
    let grille: (ChaineListe) -> Void
    var lancer: () -> Void = {}
    @State private var trouves: [ProgrammeTrouve] = []

    var body: some View {
        let chaines = Dictionary(modele.chaines.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        let visibles = trouves.filter { chaines[$0.chaine] != nil }
        Group {
            if !visibles.isEmpty {
                Section("Programmes") {
                    ForEach(visibles, id: \.self) { t in
                        let c = chaines[t.chaine]!
                        Button {
                            if t.programme.debut <= GuideTV.maintenant() { seance.choisir(c); lancer() } else { grille(c) }
                        } label: {
                            VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
                                Text(t.programme.titre).lineLimit(1)
                                Text("\(c.nom) · \(ProgrammesTrouves.quand(t.programme))")
                                    .font(.caption).foregroundStyle(Jetons.Couleur.texteSecondaire).lineLimit(1)
                            }
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
        }
        .task(id: recherche) {
            // Attend la fin de la frappe ; la lecture de la base se fait hors du fil de l'écran.
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled else { return }
            let coeur = modele.coeur, texte = recherche, maintenant = GuideTV.maintenant()
            trouves = (try? await Task.detached { try coeur.chercherProgrammes(texte: texte, maintenant: maintenant, limite: 30) }.value) ?? []
        }
    }

    /// « En cours », « Aujourd'hui 20:50 », « Demain 21:00 » ou « sam. 13 déc. 21:00 ».
    static func quand(_ p: ProgrammeTv, maintenant: Date = .now) -> String {
        let debut = Date(timeIntervalSince1970: TimeInterval(p.debut))
        if p.debut <= Int64(maintenant.timeIntervalSince1970) { return String(localized: "programme.enCours", defaultValue: "En cours") }
        let heure = GuideTV.heure(p.debut)
        let cal = Calendar.current
        if cal.isDate(debut, inSameDayAs: maintenant) { return String(localized: "Aujourd'hui \(heure)") }
        if let demain = cal.date(byAdding: .day, value: 1, to: maintenant), cal.isDate(debut, inSameDayAs: demain) { return String(localized: "Demain \(heure)") }
        return debut.formatted(.dateTime.weekday(.abbreviated).day().month(.abbreviated)) + " " + heure
    }
}
