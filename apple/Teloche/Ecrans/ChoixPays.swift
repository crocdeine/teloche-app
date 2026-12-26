// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Premier lancement : le pays dont la liste montre les chaînes.
/// Les autres pays restent téléchargés à chaque actualisation et s'ajoutent dans Réglages > Pays.
struct PremierChoixPays: View {
    @Environment(Modele.self) private var modele
    @State private var choix = Modele.paysAppareil

    /// Pays des sources s'il y en a, plus quelques pays courants et celui de l'appareil.
    private var proposes: [String] {
        let dispo = (try? modele.coeur.paysDisponibles().map(\.code)) ?? []
        let courants = ["FR", "BE", "CH", "CA", "QC", "UK", "US", "DE", "ES", "IT", "PT", "NL", "TR", "AR", "MA", "DZ", "TN"]
        var vus = Set<String>()
        return ([Modele.paysAppareil] + dispo + courants).filter { $0 != "?" && $0 != "ADULTES" && vus.insert($0).inserted }
            .sorted { Modele.nomPays($0).localizedCompare(Modele.nomPays($1)) == .orderedAscending }
    }

    var body: some View {
        NavigationStack {
            List(proposes, id: \.self, selection: Binding(get: { choix }, set: { if let c = $0 { choix = c } })) { code in
                Text(Modele.nomPays(code)).tag(code)
            }
            .navigationTitle("Votre pays")
            .safeAreaInset(edge: .top) {
                Text("La liste montrera d'abord les chaînes de ce pays. Les autres restent disponibles : Réglages > Pays.")
                    .font(.callout).foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding()
            }
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Continuer") { modele.choisirPays([choix]) }
                }
            }
        }
        #if os(macOS)
        .frame(width: 420, height: 480)
        #endif
        .interactiveDismissDisabled()
    }
}

/// Réglages > Pays : cocher les pays dont la liste montre les chaînes (au moins un).
struct ReglagesPays: View {
    @Environment(Modele.self) private var modele
    @State private var dispo: [PaysDisponible] = []

    var body: some View {
        let choisis = Set(modele.paysAffiches ?? dispo.map(\.code))
        Form {
            Section {
                ForEach(dispo, id: \.code) { p in
                    Toggle(isOn: Binding(
                        get: { choisis.contains(p.code) },
                        set: { oui in
                            let nouveaux = oui ? choisis.union([p.code]) : choisis.subtracting([p.code])
                            if !nouveaux.isEmpty { modele.choisirPays(dispo.map(\.code).filter(nouveaux.contains)) }
                        })) {
                        LabeledContent(Modele.nomPays(p.code), value: "\(p.lignes)")
                    }
                }
            } footer: {
                Text("Tous les pays restent téléchargés à chaque actualisation ; seuls ceux cochés apparaissent dans la liste.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .overlay { if dispo.isEmpty { Text("Aucune source actualisée.").foregroundStyle(.secondary) } }
        .task(id: modele.sources.map(\.derniereActualisation)) {
            dispo = (try? modele.coeur.paysDisponibles()) ?? []
        }
    }
}
