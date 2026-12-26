// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Événements en direct (matchs, courses, concerts PPV) en cours ou dans les 24 heures.
/// Heures lues dans le nom des flux quand le fournisseur écrit le fuseau ; un toucher lance le flux.
struct EvenementsDirect: View {
    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @Environment(\.dismiss) private var fermer
    @State private var evenements: [EvenementDirect] = []
    @State private var recherche = ""
    @State private var themes: [ThemeEvenement] = []
    @State private var reglages = false

    private var filtres: [EvenementDirect] {
        recherche.isEmpty ? evenements : evenements.filter { $0.titre.localizedStandardContains(recherche) }
    }

    var body: some View {
        // Thèmes demandés ici, à la première ouverture, plutôt qu'au lancement de l'app.
        if modele.themesEvenements == nil { PremierChoixThemes() } else { liste }
    }

    private var liste: some View {
        NavigationStack {
            List {
                ForEach(groupes, id: \.0.id) { t, liste in
                    Section {
                        ForEach(liste, id: \.chaine) { ligne($0) }
                    } header: {
                        Label(t.nom, systemImage: ArbreThemes.icone(t.id) ?? "sportscourt")
                    }
                }
            }
            .searchable(text: $recherche, prompt: "Équipe, compétition…")
            .overlay {
                if evenements.isEmpty {
                    ContentUnavailableView("Aucun événement", systemImage: "sportscourt",
                                           description: Text("Aucun événement des thèmes choisis dans les prochaines 24 heures (Réglages > Événements)."))
                }
            }
            .navigationTitle("Événements en direct")
            .titreCompact()
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Terminé") { fermer() } }
                ToolbarItem(placement: .secondaryAction) { Button("Thèmes…") { reglages = true } }
            }
            .sheet(isPresented: $reglages, onDismiss: charger) {
                NavigationStack {
                    ReglagesThemes()
                        .navigationTitle("Thèmes")
                        .toolbar { ToolbarItem(placement: .confirmationAction) { Button("OK") { reglages = false } } }
                }
                #if os(macOS)
                .frame(width: 440, height: 560)
                #endif
            }
        }
        .tailleMinimaleMac(largeur: 460, hauteur: 520)
        .task { charger() }
    }

    /// Sections par thème, dans l'ordre de l'arbre ; dans chaque section, l'ordre du cœur (heure).
    private var groupes: [(ThemeEvenement, [EvenementDirect])] {
        ArbreThemes.sections(themes).flatMap(\.themes).compactMap { t in
            let l = filtres.filter { $0.theme == t.id }
            return l.isEmpty ? nil : (t, l)
        }
    }

    private func charger() {
        let maintenant = GuideTV.maintenant()
        themes = modele.coeur.themesEvenements()
        evenements = modele.faire { try modele.coeur.evenementsEnDirect(maintenant: maintenant) } ?? []
    }

    /// Heure à gauche en colonne fixe (pastille rouge « Direct » si ça a commencé), titre à droite.
    private func ligne(_ e: EvenementDirect) -> some View {
        let quand = Self.quand(e, maintenant: .now)
        let direct = e.debut.map { TimeInterval($0) <= Date.now.timeIntervalSince1970 } ?? e.enCours
        return Button {
            if let c = modele.chaines.first(where: { $0.id == e.chaine }) { seance.choisir(c) }
            fermer()
        } label: {
            HStack(alignment: .center, spacing: Jetons.Espace.m) {
                Group {
                    if direct {
                        Text("Direct")
                            .font(.caption.weight(.bold))
                            .foregroundStyle(.white)
                            .padding(.horizontal, 6).padding(.vertical, 2)
                            .background(.red, in: Capsule())
                    } else {
                        Text(quand)
                            .font(.callout.monospacedDigit().weight(.semibold))
                            .foregroundStyle(.secondary)
                    }
                }
                .frame(width: 76, alignment: .leading)
                Text(e.titre)
                    .lineLimit(2)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Image(systemName: "play.fill")
                    .font(.caption)
                    .foregroundStyle(.tertiary)
            }
            .padding(.vertical, 2)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(e.titre), \(quand)")
    }

    /// « 20:45 », « Demain 01:00 », « sam. 21:00 », « Direct » (annoncé sans heure) ou « Aujourd'hui ».
    static func quand(_ e: EvenementDirect, maintenant: Date) -> String {
        guard let debut = e.debut else { return e.enCours ? String(localized: "Direct") : String(localized: "Bientôt") }
        let date = Date(timeIntervalSince1970: TimeInterval(debut))
        if date <= maintenant { return String(localized: "programme.enCours", defaultValue: "En cours") }
        let heure = date.formatted(date: .omitted, time: .shortened)
        let cal = Calendar.current
        if cal.isDate(date, inSameDayAs: maintenant) { return heure }
        if let demain = cal.date(byAdding: .day, value: 1, to: maintenant), cal.isDate(date, inSameDayAs: demain) { return String(localized: "Demain \(heure)") }
        return "\(date.formatted(.dateTime.weekday(.abbreviated))) \(heure)"
    }
}
