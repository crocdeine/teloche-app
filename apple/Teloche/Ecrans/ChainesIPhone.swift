// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(iOS)
import SwiftUI

/// Onglet Chaînes : les rayons, puis les chaînes du rayon touché. La recherche porte sur toutes les chaînes.
struct ChainesIPhone: View {
    let rayons: [RayonChaines]
    /// Identifiant du rayon ouvert.
    @Binding var chemin: [String]
    @Binding var recherche: String
    let actif: Bool
    let retour: RetourCarteIPhone?
    let lire: (ChaineListe, RetourCarteIPhone) -> Void

    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @Environment(\.verticalSizeClass) private var hauteur
    /// Résultats de la recherche ; `nil` : aucune recherche, ou premiers résultats attendus.
    @State private var trouvees: [Noeud]?
    @State private var ajout = false

    private struct Demande: Equatable {
        let texte: String
        let chaines: [ChaineListe]
    }

    private var texte: String { recherche.trimmingCharacters(in: .whitespaces) }
    private var logosActifs: Bool { actif && !seance.lecteurPleinEcran }

    var body: some View {
        NavigationStack(path: $chemin) {
            Group {
                if modele.sources.isEmpty {
                    BienvenueIPhone(ajouter: { ajout = true })
                } else if modele.chaines.isEmpty {
                    ContentUnavailableView("Aucune chaîne", systemImage: "tv",
                                           description: Text("Ajoutez ou actualisez une source dans Réglages > Sources."))
                } else if texte.isEmpty {
                    listeRayons
                } else {
                    resultats
                }
            }
            .navigationTitle("Chaînes")
            .searchable(text: $recherche, placement: .navigationBarDrawer(displayMode: hauteur == .compact ? .automatic : .always),
                        prompt: "Rechercher une chaîne")
            .navigationDestination(for: String.self) { id in
                PageRayonIPhone(rayon: rayons.first { $0.id == id }, logosActifs: logosActifs, retour: retour, lire: lire)
            }
        }
        .sheet(isPresented: $ajout) { AjoutSource() }
        .task(id: Demande(texte: texte, chaines: modele.chaines)) { await chercher() }
    }

    private var listeRayons: some View {
        ScrollView {
            LazyVStack(spacing: Jetons.Espace.s) {
                ChoixRangement()
                RayonsParPays(rayons: rayons, ligne: carte)
            }
            .padding(.horizontal, Jetons.Espace.m)
            .padding(.bottom, Jetons.Espace.m)
        }
        .environment(\.pagesLogos, PagesLogos(actif: logosActifs))
    }

    /// Nom du rayon, nombre de chaînes et premiers logos.
    private func carte(_ rayon: RayonChaines) -> some View {
        NavigationLink(value: rayon.id) {
            VStack(alignment: .leading, spacing: Jetons.Espace.s) {
                HStack(spacing: Jetons.Espace.s) {
                    Text(rayon.titre).font(.headline)
                    Spacer(minLength: 0)
                    Text(rayon.nombre, format: .number).monospacedDigit().accessibilityLabel("\(rayon.nombre) chaînes")
                        .foregroundStyle(Jetons.Couleur.texteSecondaire)
                    Image(systemName: "chevron.right").imageScale(.small).accessibilityHidden(true)
                        .foregroundStyle(Jetons.Couleur.texteSecondaire)
                }
                if rayon.nombre > 0 {
                    HStack(spacing: Jetons.Espace.s) {
                        ForEach(rayon.apercu) { LogoChaine(chaine: $0.chaine, taille: 36) }
                    }
                    // Très grand texte : les logos qui dépassent sont coupés, la carte garde sa largeur.
                    .frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
                    .clipped()
                }
            }
            .padding(Jetons.Espace.m)
            .background(Jetons.Couleur.surface, in: .rect(cornerRadius: Jetons.Rayon.moyen))
            .contentShape(.rect(cornerRadius: Jetons.Rayon.moyen))
        }
        .buttonStyle(.plain)
    }

    private var resultats: some View {
        ListeNoeudsIPhone(blocs: [.init(id: "", titre: "", noeuds: trouvees ?? [])], recherche: texte,
                          aucune: trouvees?.isEmpty == true, retour: retour) { chaine, carte in
            // Précédente et suivante restent dans les résultats.
            seance.ordreZapping = trouvees?.map(\.chaine)
            lire(chaine, carte)
        }
        .environment(\.pagesLogos, PagesLogos(trouvees?.map(\.chaine) ?? [], actif: logosActifs))
    }

    /// Attend la fin de la frappe ; les résultats précédents restent affichés jusqu'aux nouveaux.
    private func chercher() async {
        guard !texte.isEmpty else { return trouvees = nil }
        try? await Task.sleep(for: .milliseconds(250))
        guard !Task.isCancelled else { return }
        let nouvelles = await Task.detached { [texte, chaines = modele.chaines, editions = modele.editions] in
            RechercheChaines.trouverAvecEditions(texte, dans: chaines).map { Noeud(chaine: $0, editions: editions[$0.id] ?? []) }
        }.value
        if !Task.isCancelled { trouvees = nouvelles }
    }
}
#endif
