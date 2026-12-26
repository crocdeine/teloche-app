// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(macOS)
import SwiftUI

struct GrilleChainesMac: View {
    struct Rayon: Identifiable {
        enum Identifiant: Hashable { case favoris, enCeMoment, catalogue }

        let id: Identifiant
        let titre: String
        let chaines: [ChaineListe]
        var texteVide: String?
        var action: (titre: String, executer: () -> Void)?
    }

    let titre: String
    let rayons: [Rayon]
    let visible: Bool
    var parCategorie = true
    /// Page vide : ce message au centre, à la place des rayons.
    var vide: (titre: String, icone: String, aide: String)?

    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @FocusState private var focus: String?
    @State private var aFocaliser: String?
    @State private var repere: String?
    @State private var grille: ChaineListe?

    private static let minimumCarte: CGFloat = 190
    private static let maximumColonnes = 4

    var body: some View {
        let ids = rayons.flatMap { $0.chaines.map(\.id) }
        GeometryReader { cadre in
            let colonnes = Self.nombreColonnes(largeur: cadre.size.width - 2 * Jetons.Espace.l)
            ScrollViewReader { defilement in
                ScrollView {
                    VStack(alignment: .leading, spacing: Jetons.Espace.l) {
                        Text(titre).font(.largeTitle.bold()).accessibilityAddTraits(.isHeader)
                        ForEach(vide == nil ? rayons : []) { rayon in
                            section(rayon, colonnes: colonnes)
                                .environment(\.pagesLogos, PagesLogos(rayon.chaines, actif: visible,
                                                                     parCategorie: rayon.id == .catalogue && parCategorie))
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

    private func section(_ rayon: Rayon, colonnes: Int) -> some View {
        VStack(alignment: .leading, spacing: Jetons.Espace.m) {
            HStack {
                Text(rayon.titre).font(.title2.bold()).accessibilityAddTraits(.isHeader)
                Spacer()
                if let action = rayon.action {
                    Button(action.titre, systemImage: "chevron.right", action: action.executer)
                }
            }
            if rayon.chaines.isEmpty, let texte = rayon.texteVide {
                Text(texte).foregroundStyle(Jetons.Couleur.texteSecondaire)
            }
            LazyVGrid(
                columns: Array(repeating: GridItem(.flexible(), spacing: Jetons.Espace.m), count: colonnes),
                alignment: .leading, spacing: Jetons.Espace.m
            ) {
                ForEach(rayon.chaines, id: \.id) { chaine in
                    CarteChaineMac(chaine: chaine, visible: visible, focus: $focus) { lire(chaine) }
                        .menuChaine(chaine) { grille = $0 }
                        .id(chaine.id)
                        .onAppear {
                            if visible, aFocaliser == chaine.id { focus = chaine.id }
                        }
                }
            }
        }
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
        let nonVides = rayons.filter { !$0.chaines.isEmpty }
        guard let rayon = nonVides.firstIndex(where: { $0.chaines.contains { $0.id == id } }),
              let position = nonVides[rayon].chaines.firstIndex(where: { $0.id == id }),
              let voisin = Self.voisin(rayon: rayon, position: position, touche: touche,
                                       tailles: nonVides.map { $0.chaines.count }, colonnes: colonnes) else { return }
        rejoindre(nonVides[voisin.rayon].chaines[voisin.position].id, avec: defilement)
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
