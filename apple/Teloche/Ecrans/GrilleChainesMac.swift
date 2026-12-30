// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(macOS)
import SwiftUI

struct GrilleChainesMac: View {
    struct Rayon: Identifiable {
        enum Identifiant: Hashable { case favoris, enCeMoment, bloc(String) }

        let id: Identifiant
        let titre: String
        let noeuds: [Noeud]
        var texteVide: String?
        var action: (titre: String, executer: () -> Void)?
    }

    let titre: String
    let rayons: [Rayon]
    let visible: Bool
    /// Page Chaînes : bouton « Lignes » ou « Cartes » à côté du titre.
    var lignes: Binding<Bool>?
    /// Page vide : ce message au centre, à la place des rayons.
    var vide: (titre: String, icone: String, aide: String)?

    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @FocusState private var focus: String?
    @State private var aFocaliser: String?
    @State private var repere: String?
    @State private var grille: ChaineListe?
    /// En lignes : chaînes dont les éditions régionales sont montrées dessous.
    @State private var depliees: Set<String> = []

    private var enLignes: Bool { lignes?.wrappedValue == true }

    private static let minimumCarte: CGFloat = 190
    private static let maximumColonnes = 4

    var body: some View {
        let ids = rayons.flatMap { montres($0).map(\.id) }
        GeometryReader { cadre in
            let colonnes = enLignes ? 1 : Self.nombreColonnes(largeur: cadre.size.width - 2 * Jetons.Espace.l)
            ScrollViewReader { defilement in
                ScrollView {
                    VStack(alignment: .leading, spacing: Jetons.Espace.l) {
                        HStack {
                            Text(titre).font(.largeTitle.bold()).accessibilityAddTraits(.isHeader)
                            Spacer()
                            if let lignes, vide == nil {
                                Button(enLignes ? "Cartes" : "Lignes", systemImage: enLignes ? "square.grid.2x2" : "list.bullet") {
                                    lignes.wrappedValue.toggle()
                                }
                            }
                        }
                        ForEach(vide == nil ? rayons : []) { rayon in
                            section(rayon, colonnes: colonnes)
                                .environment(\.pagesLogos, PagesLogos(montres(rayon).map(\.chaine), actif: visible))
                            if rayon.id == .favoris {
                                SalonFilms()
                                SalonSeries()
                            }
                        }
                    }
                    .padding(Jetons.Espace.l)
                    .onKeyPress(keys: [.upArrow, .downArrow, .leftArrow, .rightArrow]) { touche in
                        guard Self.flecheSansRaccourci(touche.modifiers), let focus else { return .ignored }
                        deplacerFocus(depuis: focus, touche: touche.key, colonnes: colonnes, avec: defilement)
                        return .handled
                    }
                }
                .task(id: visible) {
                    guard visible, let repere, ids.contains(repere) else { return }
                    // Recherche effacée au clavier : le champ garde la frappe, la carte ne la prend pas.
                    guard !(NSApp.keyWindow?.firstResponder is NSText) else { return }
                    await Task.yield()
                    guard !Task.isCancelled else { return }
                    rejoindre(repere, avec: defilement)
                }
            }
        }
        .overlay {
            if let vide {
                ContentUnavailableView {
                    Label(vide.titre, systemImage: vide.icone)
                } description: {
                    Text(vide.aide)
                } actions: {
                    if modele.sources.isEmpty { BoutonAjoutSource() }
                }
            }
        }
        .background(Jetons.Couleur.fond)
        .sheet(item: $grille) { GrilleChaine(chaine: $0) }
        .onChange(of: focus) { _, chaine in
            if let chaine {
                repere = chaine
                aFocaliser = nil
            }
        }
        .onChange(of: ids) { anciens, nouveaux in
            guard let repere, !nouveaux.contains(repere) else { return }
            aFocaliser = nil
            self.repere = nouveaux.isEmpty ? nil : nouveaux[min(anciens.firstIndex(of: repere) ?? 0, nouveaux.count - 1)]
        }
    }

    /// En lignes, une chaîne dépliée est suivie de ses éditions régionales.
    private func montres(_ rayon: Rayon) -> [Noeud] {
        guard enLignes, !depliees.isEmpty else { return rayon.noeuds }
        return rayon.noeuds.flatMap { [$0] + (depliees.contains($0.id) ? $0.enfants ?? [] : []) }
    }

    private func section(_ rayon: Rayon, colonnes: Int) -> some View {
        VStack(alignment: .leading, spacing: Jetons.Espace.m) {
            if !rayon.titre.isEmpty {
                HStack {
                    Text(rayon.titre).font(.title2.bold()).accessibilityAddTraits(.isHeader)
                    Spacer()
                    if let action = rayon.action {
                        Button(action.titre, systemImage: "chevron.right", action: action.executer)
                    }
                }
            }
            if rayon.noeuds.isEmpty, let texte = rayon.texteVide {
                Text(texte).foregroundStyle(Jetons.Couleur.texteSecondaire)
            }
            LazyVGrid(
                columns: Array(repeating: GridItem(.flexible(), spacing: Jetons.Espace.m), count: colonnes),
                alignment: .leading, spacing: enLignes ? Jetons.Espace.xs : Jetons.Espace.m
            ) {
                ForEach(montres(rayon)) { noeud in
                    let chaine = noeud.chaine
                    CarteChaineMac(chaine: chaine, visible: visible, focus: $focus, enLigne: enLignes) { lire(chaine) }
                        .menuChaine(chaine) { grille = $0 }
                        // Dans la marge de la page : les logos restent alignés, avec ou sans triangle.
                        .overlay(alignment: .leading) {
                            if enLignes, let enfants = noeud.enfants { depliant(noeud.id, nombre: enfants.count).offset(x: -Jetons.Espace.l) }
                        }
                        .padding(.leading, noeud.estEdition ? Jetons.Espace.l : 0)
                        .id(chaine.id)
                        .onAppear {
                            if visible, aFocaliser == chaine.id { focus = chaine.id }
                        }
                }
            }
        }
    }

    /// Triangle devant une chaîne à éditions régionales.
    private func depliant(_ id: String, nombre: Int) -> some View {
        let ouvert = depliees.contains(id)
        return Button { if ouvert { depliees.remove(id) } else { depliees.insert(id) } } label: {
            Image(systemName: "chevron.right")
                .font(.footnote.weight(.semibold))
                .foregroundStyle(Jetons.Couleur.texteSecondaire)
                .rotationEffect(.degrees(ouvert ? 90 : 0))
                .frame(width: Jetons.Espace.l, height: Jetons.Espace.xl)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(LigneChaine.editions(nombre))
        .accessibilityValue(ouvert ? "Déplié" : "Replié")
        .help(LigneChaine.editions(nombre))
    }

    private func lire(_ chaine: ChaineListe) {
        repere = chaine.id
        guard chaine.nbVariantes > 0 else {
            modele.message = String(localized: "Aucun flux disponible pour \(chaine.nom).")
            return
        }
        seance.lireDepuisGrilleMac(chaine)
    }

    private func deplacerFocus(depuis id: String, touche: KeyEquivalent, colonnes: Int, avec defilement: ScrollViewProxy) {
        let nonVides = rayons.map(montres).filter { !$0.isEmpty }
        guard let rayon = nonVides.firstIndex(where: { $0.contains { $0.id == id } }),
              let position = nonVides[rayon].firstIndex(where: { $0.id == id }),
              let voisin = Self.voisin(rayon: rayon, position: position, touche: touche,
                                       tailles: nonVides.map(\.count), colonnes: colonnes) else { return }
        rejoindre(nonVides[voisin.rayon][voisin.position].id, avec: defilement)
    }

    static func voisin(rayon: Int, position: Int, touche: KeyEquivalent, tailles: [Int], colonnes: Int) -> (rayon: Int, position: Int)? {
        let nombre = tailles[rayon]
        if let position = voisin(position, touche: touche, nombre: nombre, colonnes: colonnes) {
            return (rayon, position)
        }
        let colonne = position % colonnes
        if touche == .downArrow, position / colonnes == (nombre - 1) / colonnes, tailles.indices.contains(rayon + 1) {
            return (rayon + 1, min(colonne, tailles[rayon + 1] - 1))
        }
        if touche == .upArrow, position < colonnes, rayon > 0 {
            let finPrecedente = tailles[rayon - 1] - 1
            let debutDerniereLigne = finPrecedente - finPrecedente % colonnes
            return (rayon - 1, min(debutDerniereLigne + colonne, finPrecedente))
        }
        return nil
    }

    private func rejoindre(_ id: String, avec defilement: ScrollViewProxy) {
        aFocaliser = id
        defilement.scrollTo(id)
        focus = id
    }

    static func nombreColonnes(largeur: CGFloat) -> Int {
        let pas = minimumCarte + Jetons.Espace.m
        return Int(min(CGFloat(maximumColonnes), max(1, (largeur + Jetons.Espace.m) / pas)))
    }

    static func flecheSansRaccourci(_ modificateurs: EventModifiers) -> Bool {
        // macOS ajoute les marqueurs du pavé numérique et de la touche de fonction aux flèches.
        // Seuls les modificateurs d'un raccourci doivent laisser la touche au système.
        modificateurs.isDisjoint(with: [.command, .control, .option, .shift])
    }

    static func voisin(_ position: Int, touche: KeyEquivalent, nombre: Int, colonnes: Int) -> Int? {
        let prochain: Int
        switch touche {
        case .leftArrow where position % colonnes > 0: prochain = position - 1
        case .rightArrow where position % colonnes < colonnes - 1: prochain = position + 1
        case .upArrow: prochain = position - colonnes
        case .downArrow: prochain = position + colonnes
        default: return nil
        }
        return (0..<nombre).contains(prochain) ? prochain : nil
    }
}
#endif
