// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Thèmes des événements en direct (choisis le 2026-12-11), présentés comme une liste à cocher :
/// une section par sport qui a des compétitions (Football), une pour les autres sports, une pour le reste.
/// Seuls les thèmes « feuilles » sont enregistrés ; le cœur montre aussi les sous-thèmes d'un parent coché.
enum ArbreThemes {
    struct Section: Identifiable {
        let id: String
        let titre: String
        let icone: String?
        let themes: [ThemeEvenement]
    }

    nonisolated static func sections(_ themes: [ThemeEvenement]) -> [Section] {
        let enfants = { (p: String?) in themes.filter { $0.parent == p } }
        var sections: [Section] = []
        var sportsSimples: [ThemeEvenement] = []
        var divers: [ThemeEvenement] = []
        for racine in enfants(nil) {
            let sous = enfants(racine.id)
            if sous.isEmpty { divers.append(racine); continue }
            for t in sous {
                let comp = enfants(t.id)
                if comp.isEmpty { sportsSimples.append(t) } else { sections.append(Section(id: t.id, titre: traduit(t.nom), icone: icone(t.id), themes: comp)) }
            }
        }
        if !sportsSimples.isEmpty { sections.append(Section(id: "sports", titre: String(localized: "Autres sports"), icone: nil, themes: sportsSimples)) }
        if !divers.isEmpty { sections.append(Section(id: "divers", titre: String(localized: "Divers"), icone: nil, themes: divers)) }
        return sections
    }

    /// Les feuilles sous les thèmes choisis : un ancien choix « foot » devient toutes ses compétitions.
    nonisolated static func feuilles(_ choix: Set<String>, dans themes: [ThemeEvenement]) -> Set<String> {
        func sous(_ id: String) -> [String] {
            let e = themes.filter { $0.parent == id }
            return e.isEmpty ? [id] : e.flatMap { sous($0.id) }
        }
        return Set(choix.flatMap(sous))
    }

    /// Symbole du sport ; une compétition prend celui de son sport.
    nonisolated static func icone(_ id: String) -> String? {
        switch id {
        case "foot": "soccerball"
        case "handball": "figure.handball"
        case "basket": "basketball"
        case "hockey": "hockey.puck"
        case "foot-us": "football"
        case "rugby": "figure.rugby"
        case "tennis": "tennisball"
        case "moteur": "flag.checkered"
        case "combat": "figure.boxing"
        case "cyclisme": "bicycle"
        case "hiver": "figure.skiing.downhill"
        case "cricket": "cricket.ball"
        case "golf": "figure.golf"
        case "spectacles": "music.mic"
        case "autres": "questionmark.circle"
        default: id.hasPrefix("foot-") ? "soccerball" : nil
        }
    }
}

/// Liste à cocher des thèmes ; « Tout » / « Aucun » dans l'en-tête d'une section à compétitions.
struct ListeThemes: View {
    let themes: [ThemeEvenement]
    @Binding var choix: Set<String>

    var body: some View {
        ForEach(ArbreThemes.sections(themes)) { s in
            Section {
                ForEach(s.themes, id: \.id) { ligne($0, icone: s.icone == nil) }
            } header: {
                HStack {
                    if let i = s.icone { Label(s.titre, systemImage: i) } else { Text(s.titre) }
                    Spacer()
                    if s.icone != nil {
                        let ids = Set(s.themes.map(\.id))
                        Button(ids.isSubset(of: choix) ? "Aucune" : "Toutes") {
                            if ids.isSubset(of: choix) { choix.subtract(ids) } else { choix.formUnion(ids) }
                        }
                        .font(.caption)
                        .buttonStyle(.borderless)
                    }
                }
            } footer: {
                if s.id == "divers" {
                    Text("« Autres » : flux dont le sport n'est pas reconnu, souvent des emplacements vides.")
                }
            }
        }
    }

    private func ligne(_ t: ThemeEvenement, icone: Bool) -> some View {
        let coche = choix.contains(t.id)
        return Button {
            if coche { choix.remove(t.id) } else { choix.insert(t.id) }
        } label: {
            HStack {
                if icone, let i = ArbreThemes.icone(t.id) {
                    Label(traduit(t.nom), systemImage: i)
                } else {
                    Text(traduit(t.nom))
                }
                Spacer()
                Image(systemName: "checkmark")
                    .fontWeight(.semibold)
                    .foregroundStyle(.tint)
                    .opacity(coche ? 1 : 0)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(coche ? .isSelected : [])
    }
}

/// À la place des événements tant que les thèmes n'ont jamais été choisis (choix conseillé déjà coché).
struct PremierChoixThemes: View {
    @Environment(Modele.self) private var modele
    @Environment(\.dismiss) private var fermer
    @State private var themes: [ThemeEvenement] = []
    @State private var choix: Set<String> = []

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Text("Cochez ce que vous suivez : l'écran des événements ne montrera que cela.")
                        .foregroundStyle(.secondary)
                }
                ListeThemes(themes: themes, choix: $choix)
            }
            .formStyle(.grouped)
            .navigationTitle("Événements à suivre")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Continuer") { modele.choisirThemes(choix) }
                }
            }
        }
        #if os(macOS)
        .frame(width: 440, height: 620)
        #endif
        .task {
            themes = modele.coeur.themesEvenements()
            choix = ArbreThemes.feuilles(Set(themes.filter(\.defaut).map(\.id)), dans: themes)
        }
    }
}

/// Réglages > Événements.
struct ReglagesThemes: View {
    @Environment(Modele.self) private var modele
    @State private var themes: [ThemeEvenement] = []

    var body: some View {
        Form {
            ListeThemes(themes: themes, choix: Binding(
                get: { ArbreThemes.feuilles(Set(modele.themesEvenements ?? themes.filter(\.defaut).map(\.id)), dans: themes) },
                set: { modele.choisirThemes($0) }
            ))
        }
        .formStyle(.grouped)
        .task { themes = modele.coeur.themesEvenements() }
    }
}
