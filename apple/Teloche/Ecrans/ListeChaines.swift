// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

#if os(macOS)
/// Liste des chaînes : chacune une seule fois, éditions repliées sous leur parente,
/// chaînes sans flux grisées. La recherche a sa propre page (`PageRechercheMac`).
struct ListeChaines: View {
    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    let filtres: FiltresChaines
    let resultats: ResultatsChaines
    /// `false` pendant une recherche : la liste, cachée, garde son défilement et ses catégories ouvertes.
    let actif: Bool
    @State private var replies: Set<String> = []
    /// Grosses catégories (plus de `Self.page` lignes, comme « Autre » ou « Événements PPV ») : repliées au lancement,
    /// affichées par pages. La liste du Mac figeait l'app plus d'une minute avec 22 000 lignes ouvertes.
    @State private var ouvertes: Set<String> = []
    @State private var pages: [String: Int] = [:]
    static let page = PagesLogos.taille
    @State private var selection: String?
    @State private var grille: ChaineListe?
    @AppStorage("recentes") private var recentesActives = false

    private static func categorie(_ c: ChaineListe) -> String { c.categorie ?? "Autres" }

    /// Les 10 dernières chaînes lancées (une édition compte pour sa chaîne), la plus récente en tête.
    private var recentes: [ChaineListe] {
        let vue = { (p: ChaineListe) in ([p] + (modele.editions[p.id] ?? [])).compactMap(\.vueLe).max() }
        return resultats.parentes.filter { vue($0) != nil }.sorted { vue($0)! > vue($1)! }.prefix(10).map { $0 }
    }

    var body: some View {
        // Filtrées une fois (et non une fois par catégorie). Catégories dans l'ordre du dictionnaire,
        // « Autres » pour les chaînes sans catégorie.
        let parentes = resultats.parentes
        let parCategorie = Dictionary(grouping: parentes, by: Self.categorie)
        var vues = Set<String>()
        let categories = parentes.map(Self.categorie).filter { vues.insert($0).inserted }
        return List(selection: $selection) {
            if recentesActives, !recentes.isEmpty {
                Section("Récentes") {
                    ForEach(recentes, id: \.id) { LigneChaine(chaine: $0) { grille = $0 }.tag("recente:" + $0.id) }
                }
            }
            // Une section repliable par catégorie (les bouquets viendront du dictionnaire).
            ForEach(categories, id: \.self) { cat in
                let toutes = parCategorie[cat] ?? [], nom = traduitCategorie(cat)
                let grosse = toutes.count > Self.page
                let ouverte = grosse ? ouvertes.contains(cat) : !replies.contains(cat)
                let montrees = grosse ? (pages[cat] ?? 1) * Self.page : toutes.count
                Section(grosse ? "\(nom) (\(toutes.count))" : nom, isExpanded: Binding(get: { ouverte }, set: { ouvrir in
                    if grosse { if ouvrir { ouvertes.insert(cat) } else { ouvertes.remove(cat) } }
                    else if ouvrir { replies.remove(cat) } else { replies.insert(cat) }
                })) {
                    // Rien n'est construit tant que la section est fermée.
                    if ouverte {
                        let chargees = Array(toutes.prefix(montrees))
                        OutlineGroup(chargees.map { Noeud(chaine: $0, editions: resultats.editions(de: $0)) },
                                     children: \.enfants) {
                            LigneChaine(chaine: $0.chaine, sousTitre: $0.enfants.map { LigneChaine.editions($0.count) }) { grille = $0 }
                        }
                        .environment(\.pagesLogos, PagesLogos(chargees, parCategorie: false))
                        if toutes.count > montrees {
                            Button("Afficher \(min(Self.page, toutes.count - montrees)) de plus (\(toutes.count - montrees) restantes)") {
                                pages[cat] = (pages[cat] ?? 1) + 1
                            }
                            .buttonStyle(.borderless)
                        }
                    }
                }
            }
        }
        // Ligne choisie en gris, texte normal (pas de blanc sur l'accent en petite taille).
        .tint(Jetons.Couleur.separateur)
        .sheet(item: $grille) { GrilleChaine(chaine: $0) }
        .onChange(of: actif ? parentes.map(\.id) : nil, initial: true) {
            if actif { seance.ordreZapping = parentes }
        }
        .overlay {
            if modele.chaines.isEmpty {
                ContentUnavailableView {
                    Label("Aucune chaîne", systemImage: "tv")
                } description: {
                    Text(modele.sources.isEmpty ? "Ajoutez une source pour voir ses chaînes." : "Actualisez vos sources dans Réglages › Sources.")
                } actions: {
                    if modele.sources.isEmpty { BoutonAjoutSource() }
                }
            } else if filtres.favoris, parentes.isEmpty {
                ContentUnavailableView("Aucun favori", systemImage: "star",
                                       description: Text("Clic droit sur une chaîne, puis « Ajouter aux favoris »."))
            }
        }
        .safeAreaInset(edge: .bottom) { BandeauActualisation() }
        .onChange(of: selection) { _, id in
            let id = id.map { $0.replacingOccurrences(of: "recente:", with: "") }
            guard let id, id != seance.chaine?.id,
                  let chaine = modele.chaines.first(where: { $0.id == id }) else { return }
            seance.choisir(chaine)
            // Lors d'un premier clic refusé, la chaîne reste nil et onChange ne se déclenche pas.
            if seance.variante == nil { selection = nil }
        }
        .onChange(of: seance.chaine?.id) { _, id in selection = id }
    }
}
#endif

/// Chaîne de la liste ; ses éditions deviennent des enfants repliables.
struct Noeud: Identifiable {
    let chaine: ChaineListe
    let enfants: [Noeud]?
    var id: String { chaine.id }

    init(chaine: ChaineListe, editions: [ChaineListe] = []) {
        self.chaine = chaine
        enfants = editions.isEmpty ? nil : editions.map { Noeud(chaine: $0) }
    }
}

struct LigneChaine: View {
    @Environment(Modele.self) private var modele
    @Environment(GuideTV.self) private var guide
    @Environment(\.dynamicTypeSize) private var tailleTexte
    let chaine: ChaineListe
    var sousTitre: String?
    var ouvrirGrille: (ChaineListe) -> Void = { _ in }

    static func editions(_ n: Int) -> String { String(localized: "\(n) régions et éditions") }

    var body: some View {
        HStack(spacing: Jetons.Espace.s) {
            LogoChaine(chaine: chaine)
            VStack(alignment: .leading, spacing: 0) {
                Text(chaine.nom).lineLimit(1)
                // Le programme de la chaîne passe avant le nombre de ses éditions (France 3 : le national).
                if let p = guide.enCours[chaine.id]?.enCours {
                    Text("\(p.titre) · jusqu'à \(GuideTV.heure(p.fin))")
                        .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                } else if let sousTitre {
                    Text(sousTitre).font(.caption).foregroundStyle(.secondary)
                }
                // Très grand texte : le badge passe sous le nom pour lui laisser la largeur.
                if tailleTexte.isAccessibilitySize, chaine.nbVariantes > 0 { BadgeQualite(qualite: chaine.meilleure) }
            }
            Spacer(minLength: Jetons.Espace.xs)
            if !tailleTexte.isAccessibilitySize, chaine.nbVariantes > 0 { BadgeQualite(qualite: chaine.meilleure) }
        }
        .foregroundStyle(chaine.nbVariantes == 0 ? .secondary : .primary)
        .help(chaine.nbVariantes == 0 ? "Aucun flux pour cette chaîne" : "Proposée par \(Int(chaine.nbSources)) sources")
        .menuChaine(chaine, ouvrirGrille: ouvrirGrille)
    }
}
