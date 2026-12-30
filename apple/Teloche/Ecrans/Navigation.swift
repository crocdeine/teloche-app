// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Confort de navigation : recherche commune, palette ⌘K, liste en surimpression, « Ce soir ».
nonisolated enum RechercheChaines {
    /// Minuscules, sans accents ni espaces ni tirets : « France-5 » → « france5 ».
    static func plier(_ texte: String) -> String {
        texte.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: Locale(identifier: "fr_FR"))
            .filter { $0.isLetter || $0.isNumber }
    }

    /// Chaînes lisibles (premier niveau, au moins un flux) dont le nom, ou le titre du programme en cours,
    /// contient `texte` ; favoris en tête, puis les noms qui commencent par le texte, puis l'ordre de la liste.
    /// Texte vide : toutes, favoris en tête.
    static func trouver(_ texte: String, dans chaines: [ChaineListe], titres: [String: String] = [:],
                        limite: Int = .max) -> [ChaineListe] {
        let t = plier(texte)
        let lisibles = chaines.enumerated().filter { $0.element.parent == nil && $0.element.nbVariantes > 0 }
        let trouvees = lisibles.compactMap { (i, c) -> (Int, ChaineListe)? in
            if t.isEmpty { return (c.favori ? 0 : 2, c) }
            let nom = plier(c.nom)
            if nom.hasPrefix(t) { return (c.favori ? 0 : 1, c) }
            if nom.contains(t) || titres[c.id].map({ plier($0).contains(t) }) == true { return (c.favori ? 0 : 2, c) }
            return nil
        }
        // Tri stable : rang, puis l'ordre d'origine de la liste.
        let ordre = Dictionary(uniqueKeysWithValues: lisibles.map { ($0.element.id, $0.offset) })
        return trouvees.sorted { ($0.0, ordre[$0.1.id]!) < ($1.0, ordre[$1.1.id]!) }.prefix(limite).map(\.1)
    }

    /// Page de recherche : comme `trouver`, plus les éditions trouvées par leur propre nom quand leur chaîne
    /// ne l'est pas (« bretagne » → France 3 Bretagne) ou n'a pas de flux. Rien à chercher : aucune chaîne.
    static func trouverAvecEditions(_ texte: String, dans chaines: [ChaineListe]) -> [ChaineListe] {
        let t = plier(texte)
        guard !t.isEmpty else { return [] }
        let trouvees = trouver(texte, dans: chaines)
        let ids = Set(trouvees.map(\.id))
        return trouvees + chaines.filter { c in
            guard let parent = c.parent, c.nbVariantes > 0, !ids.contains(parent) else { return false }
            return plier(c.nom).contains(t)
        }
    }

    /// Ce soir : aujourd'hui à 21 h 15, heure locale (même après minuit : la soirée du jour).
    static func soiree(_ maintenant: Date = Date(), calendrier: Calendar = .current) -> Int64 {
        let jour = calendrier.startOfDay(for: maintenant)
        return Int64(calendrier.date(bySettingHour: 21, minute: 15, second: 0, of: jour)!.timeIntervalSince1970)
    }
}

/// Une ligne : logo, nom, programme en cours.
struct LigneNavigation: View {
    @Environment(GuideTV.self) private var guide
    let chaine: ChaineListe
    var enAvant = false

    var body: some View {
        HStack(spacing: Jetons.Espace.m) {
            LogoChaine(chaine: chaine, taille: 28)
            VStack(alignment: .leading, spacing: 1) {
                Text(chaine.nom).font(.headline).lineLimit(1)
                if let p = guide.enCours[chaine.id]?.enCours {
                    Text(p.titre).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
            }
            Spacer(minLength: 0)
            if chaine.favori { Image(systemName: "star.fill").font(.caption).foregroundStyle(.yellow) }
        }
        .padding(.vertical, 2)
        .fontWeight(enAvant ? .semibold : .regular)
        .contentShape(Rectangle())
    }
}

/// Palette ⌘K (Mac) : taper, flèches, Entrée.
struct PaletteChaines: View {
    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @Environment(GuideTV.self) private var guide
    @Binding var visible: Bool
    @State private var texte = ""
    @State private var choix = 0
    @FocusState private var focus: Bool

    private var resultats: [ChaineListe] {
        RechercheChaines.trouver(texte, dans: modele.chaines,
                                 titres: guide.enCours.compactMapValues { $0.enCours?.titre }, limite: 12)
    }

    var body: some View {
        let r = resultats
        VStack(spacing: 0) {
            TextField("Chaîne ou programme", text: $texte)
                .textFieldStyle(.plain).font(.title2).padding(Jetons.Espace.m)
                .focused($focus)
                .onChange(of: texte) { choix = 0 }
                .onKeyPress(.downArrow) { choix = min(choix + 1, max(r.count - 1, 0)); return .handled }
                .onKeyPress(.upArrow) { choix = max(choix - 1, 0); return .handled }
                .onKeyPress(.escape) { visible = false; return .handled }
                .onSubmit { if r.indices.contains(choix) { lancer(r[choix]) } }
            Divider()
            ScrollViewReader { defile in
                ScrollView {
                    VStack(spacing: 0) {
                        ForEach(Array(r.enumerated()), id: \.element.id) { i, c in
                            Button { lancer(c) } label: {
                                LigneNavigation(chaine: c, enAvant: i == choix)
                                    .padding(.horizontal, Jetons.Espace.m).padding(.vertical, 4)
                                    .background(i == choix ? Color.accentColor.opacity(0.25) : .clear,
                                                in: RoundedRectangle(cornerRadius: 6))
                            }
                                .buttonStyle(.plain)
                                .accessibilityAddTraits(i == choix ? .isSelected : [])
                                .id(i)
                        }
                        if r.isEmpty { Text("Aucune chaîne").foregroundStyle(.secondary).padding().frame(maxWidth: .infinity) }
                    }
                    .padding(Jetons.Espace.s)
                }
                .onChange(of: choix) { defile.scrollTo(choix) }
            }
            .frame(maxHeight: 360)
        }
        .frame(width: 480)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 12))
        .shadow(radius: 20)
        .onAppear { focus = true }
    }

    private func lancer(_ c: ChaineListe) {
        visible = false
        seance.choisir(c)
    }
}

/// Liste en surimpression : sur le côté de l'image (Mac), dans un panneau à mi-hauteur (iPhone).
struct ListeSurimpression: View {
    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @Binding var visible: Bool
    /// Rayon ouvert dans Chaînes ; `nil` : toutes les chaînes, favoris en tête.
    var rayon: RayonChaines?
    /// Mac : repli seul après 5 s sans geste.
    @State private var geste = Date()

    var body: some View {
        let chaines = rayon?.chaines.filter { $0.nbVariantes > 0 } ?? RechercheChaines.trouver("", dans: modele.chaines)
        let titre = rayon?.titre ?? String(localized: "Chaînes")
        ScrollViewReader { defile in
            List(chaines, id: \.id) { c in
                Button {
                    seance.choisir(c)
                    #if os(macOS)
                    visible = false
                    #endif
                } label: { LigneNavigation(chaine: c, enAvant: c.id == seance.chaine?.id) }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(c.id == seance.chaine?.id ? .isSelected : [])
                    .listRowBackground(c.id == seance.chaine?.id ? Color.accentColor.opacity(0.25) : Color.clear)
            }
            .scrollContentBackground(.hidden)
            .onAppear { if let id = seance.chaine?.id { defile.scrollTo(id, anchor: .center) } }
        }
        #if os(macOS)
        .safeAreaInset(edge: .top, spacing: 0) { EntetePanneau(titre: titre) { visible = false } }
        .frame(width: 320)
        .background(.ultraThinMaterial)
        .onContinuousHover { _ in geste = Date() }
        .onKeyPress(.escape) { visible = false; return .handled }
        .task(id: geste) {
            try? await Task.sleep(for: .seconds(5))
            if !Task.isCancelled { visible = false }
        }
        #else
        .safeAreaInset(edge: .top, spacing: 0) {
            Text(titre).font(.headline).accessibilityAddTraits(.isHeader).padding(.top, Jetons.Espace.l)
        }
        #endif
    }
}

/// « Ce soir » : ce qui passe à 21 h 15 sur chaque chaîne qui a un guide, favoris en tête.
struct CeSoir: View {
    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @State private var programmes: [EnCoursEtSuivant] = []
    var lancer: () -> Void = {}

    var body: some View {
        let parId = Dictionary(modele.chaines.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        let ordre = RechercheChaines.trouver("", dans: modele.chaines)
        let rang = Dictionary(uniqueKeysWithValues: ordre.enumerated().map { ($1.id, $0) })
        List(programmes.filter { rang[$0.chaine] != nil && $0.enCours != nil }
                       .sorted { rang[$0.chaine]! < rang[$1.chaine]! }, id: \.chaine) { e in
            if let c = parId[e.chaine], let p = e.enCours {
                Button { choisir(p, c) } label: {
                    HStack(spacing: Jetons.Espace.m) {
                        LogoChaine(chaine: c)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(c.nom).font(.headline)
                            Text("\(GuideTV.heure(p.debut)) · \(p.titre)").lineLimit(1)
                            if let s = e.suivant {
                                Text("\(GuideTV.heure(s.debut)) · \(s.titre)").font(.caption).foregroundStyle(.secondary).lineLimit(1)
                            }
                        }
                        Spacer(minLength: 0)
                        Image(systemName: p.debut <= GuideTV.maintenant() ? "play.fill"
                              : Rappels.partage.estProgramme(p, chaine: c.id) ? "bell.fill" : "bell")
                            .foregroundStyle(.secondary)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .overlay {
            if programmes.allSatisfy({ $0.enCours == nil }) {
                ContentUnavailableView("Pas de programme ce soir", systemImage: "moon.stars",
                                       description: Text("Ajoutez ou actualisez un guide dans les Réglages."))
            }
        }
        .navigationTitle("Ce soir, \(GuideTV.heure(RechercheChaines.soiree()))")
        .onAppear {
            programmes = modele.faire {
                try modele.coeur.enCoursEtSuivant(chaines: modele.chaines.map(\.id), maintenant: RechercheChaines.soiree())
            } ?? []
        }
    }

    /// Déjà commencé : la chaîne se lance ; sinon, rappel 5 minutes avant (ou annulé s'il existait).
    private func choisir(_ p: ProgrammeTv, _ c: ChaineListe) {
        if p.debut <= GuideTV.maintenant() {
            seance.choisir(c)
            lancer()
        } else {
            Task { if let m = await Rappels.partage.basculer(p, chaine: c) { modele.message = m } }
        }
    }
}
