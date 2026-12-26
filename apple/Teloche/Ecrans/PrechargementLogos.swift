// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Les résultats sont déjà filtrés (recherche, favoris, pays, éditions).
/// Une page est partagée par ses lignes, sans copie des images ni des chaînes.
struct PagesLogos: Sendable {
    static let taille = 200
    let actif: Bool
    private var pages: [String: [String]] = [:]

    init(_ chaines: [ChaineListe] = [], actif: Bool = true, parCategorie: Bool = true) {
        self.actif = actif
        guard actif else { return }
        let groupes = Dictionary(grouping: chaines) { parCategorie ? ($0.categorie ?? "Autres") : "" }
        for groupe in groupes.values {
            for i in stride(from: 0, to: groupe.count, by: Self.taille) {
                let ids = groupe[i...].prefix(Self.taille).map(\.id)
                for id in ids { pages[id] = ids }
            }
        }
    }

    subscript(id: String) -> [String] { pages[id] ?? [] }
}

extension EnvironmentValues {
    @Entry var pagesLogos = PagesLogos()
}

struct DemandeLogos: Hashable {
    let ids: [String]
    let revision: Int
    let lecture: Bool
}

/// Une tâche par page, annulée dès que sa dernière ligne disparaît.
@MainActor final class PrechargementLogos {
    private struct Travail {
        var lignes: Set<UUID>
        let tache: Task<Void, Never>
    }
    private var travaux: [DemandeLogos: Travail] = [:]

    @discardableResult
    func afficher(_ demande: DemandeLogos, ligne: UUID, charger: @escaping @MainActor (String) async -> Void) -> Task<Void, Never> {
        if let tache = travaux[demande]?.tache {
            travaux[demande]?.lignes.insert(ligne)
            return tache
        }
        let tache = Task(priority: .utility) {
            // Ne pas anticiper sur les catégories traversées en défilant.
            try? await Task.sleep(for: .milliseconds(200))
            for id in demande.ids {
                guard !Task.isCancelled else { return }
                await charger(id)
                if demande.lecture { try? await Task.sleep(for: .milliseconds(150)) }
            }
        }
        travaux[demande] = Travail(lignes: [ligne], tache: tache)
        return tache
    }

    func masquer(_ demande: DemandeLogos, ligne: UUID) {
        travaux[demande]?.lignes.remove(ligne)
        if travaux[demande]?.lignes.isEmpty == true {
            travaux.removeValue(forKey: demande)?.tache.cancel()
        }
    }
}

struct ChargementLogo: ViewModifier {
    let id: String
    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @Environment(\.pagesLogos) private var pages
    @Environment(\.scenePhase) private var phase
    @State private var ligne = UUID()
    @State private var participation: DemandeLogos?

    func body(content: Content) -> some View {
        let etat = seance.video.etat
        let actif = pages.actif && phase == .active && etat != .chargement
        let demande = DemandeLogos(ids: actif ? pages[id] : [], revision: modele.revisionLogos, lecture: etat == .lecture)
        content
            .task(id: actif ? "\(id):\(modele.revisionLogos)" : nil) {
                if actif { await modele.chargerLogos(id) }
            }
            .onChange(of: demande, initial: true) {
                quitter()
                guard !demande.ids.isEmpty else { return }
                participation = demande
                // La tâche est annulée à la disparition de la ligne : capture forte sans cycle durable.
                modele.prechargement.afficher(demande, ligne: ligne) { id in
                    await modele.chargerLogos(id, anticiper: true)
                }
            }
            .onDisappear { quitter() }
    }

    private func quitter() {
        if let participation { modele.prechargement.masquer(participation, ligne: ligne) }
        participation = nil
    }
}
