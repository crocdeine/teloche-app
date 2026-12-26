// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Page Édition : relire les variantes « à vérifier »
/// et « non associées ». Chaque action devient une correction réappliquée à chaque actualisation.
struct EcranEdition: View {
    @Environment(Modele.self) private var modele
    @Environment(\.dismiss) private var fermer
    @Environment(\.horizontalSizeClass) private var taille
    @State private var onglet = true // true : à vérifier ; false : non associées
    @State private var source: Int64?
    @State private var recherche = ""
    @State private var liste: [VarianteARelire] = []
    @State private var comptes = ComptesRelecture(aVerifier: 0, nonAssociees: 0)
    /// Ouverte depuis le bouton « Édition » d'une source (Réglages > Sources) : cette source d'abord.
    init(source: Int64? = nil) { _source = State(initialValue: source) }

    /// Une correction a eu lieu : la liste de l'app est rechargée une seule fois, en quittant la page.
    @State private var modifie = false
    /// Un catalogue peut compter 300 000 noms non associés : on n'en montre qu'une page, la recherche affine.
    private let limite: UInt32 = 200

    var body: some View {
        NavigationStack {
            List {
                ForEach(liste, id: \.variante) { v in
                    LigneARelire(variante: v) { toutLeGroupe in
                        modifie = true
                        if toutLeGroupe { charger() } else { retirer(v) }
                    }
                }
                if liste.count == Int(limite) {
                    Text("Seuls les \(limite) premiers noms sont affichés : tapez un nom dans la recherche.")
                        .font(.caption).foregroundStyle(.secondary)
                }
            }
            .overlay {
                if liste.isEmpty {
                    ContentUnavailableView("Rien à relire", systemImage: "checkmark.circle")
                }
            }
            .searchable(text: $recherche, prompt: "Rechercher un nom")
            .navigationTitle("Édition")
            .titreCompact()
            .safeAreaInset(edge: .top) {
                Group {
                    if taille == .compact {
                        VStack(alignment: .leading, spacing: Jetons.Espace.s) { choixListe; choixSource }
                    } else {
                        HStack { choixListe.fixedSize(); Spacer(); choixSource.fixedSize() }
                    }
                }
                .padding(Jetons.Espace.m)
                .background(.bar)
            }
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Terminé") { fermer() } }
            }
        }
        .tailleMinimaleMac(largeur: 600, hauteur: 400)
        .onAppear(perform: charger)
        .onDisappear { if modifie { modele.recharger() } }
        .onChange(of: source) { charger() }
        .onChange(of: onglet) { charger() }
        .task(id: recherche) {
            try? await Task.sleep(for: .milliseconds(300)) // attendre la fin de la frappe
            if !Task.isCancelled { charger() }
        }
    }

    private var choixListe: some View {
        Picker("Liste", selection: $onglet) {
            Text("À vérifier (\(comptes.aVerifier))").tag(true)
            Text("Non associées (\(comptes.nonAssociees))").tag(false)
        }
        .pickerStyle(.segmented)
        .labelsHidden()
    }

    private var choixSource: some View {
        Picker("Source", selection: $source) {
            Text("Toutes les sources").tag(Int64?.none)
            ForEach(modele.sources, id: \.id) { Text($0.nom).tag(Int64?.some($0.id)) }
        }
        .labelsHidden()
    }

    private func charger() {
        liste = modele.faire {
            try modele.coeur.aRelire(source: source, aVerifier: onglet, recherche: recherche, limite: limite)
        } ?? []
        comptes = modele.faire { try modele.coeur.compterARelire(source: source) } ?? comptes
    }

    /// Retire la ligne corrigée sans relire la page entière.
    private func retirer(_ v: VarianteARelire) {
        liste.removeAll { $0.variante == v.variante }
        comptes = modele.faire { try modele.coeur.compterARelire(source: source) } ?? comptes
    }
}

/// Une ligne : un clic sur la proposition, ou « Associer… » pour chercher une autre chaîne.
/// (Un menu de toutes les chaînes par ligne coûtait jusqu'à 14 millions d'entrées)
private struct LigneARelire: View {
    @Environment(Modele.self) private var modele
    let variante: VarianteARelire
    let apres: (_ toutLeGroupe: Bool) -> Void
    @Environment(\.horizontalSizeClass) private var taille
    @State private var choix = false
    @State private var nouvelle = false

    var body: some View {
        Group {
            if taille == .compact {
                // iPhone droit : le nom sur toute la largeur, les boutons dessous.
                VStack(alignment: .leading, spacing: Jetons.Espace.s) { noms; HStack(spacing: Jetons.Espace.m) { boutons } }
                    .buttonStyle(.bordered) // dans une liste iOS, sans style, toucher la ligne déclenche tous les boutons
            } else {
                HStack(spacing: Jetons.Espace.m) { noms; Spacer(); boutons }
            }
        }
        .padding(.vertical, Jetons.Espace.xs)
        .sheet(isPresented: $choix) {
            ChoixChaine(titre: variante.nomBrut) { corriger(.associer(chaine: $0)) }
        }
        .sheet(isPresented: $nouvelle) {
            NouvelleChaine(variante: variante) { apres(false) }
        }
    }

    private var noms: some View {
        VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
            Text(variante.nomBrut).font(.headline)
            Text([variante.nomSource, variante.groupe].compactMap { $0 }.joined(separator: " · "))
                .font(.caption).foregroundStyle(.secondary)
        }
    }

    @ViewBuilder private var boutons: some View {
        if let id = variante.proposition, let nom = variante.nomProposition {
            Button("Associer à \(nom)") { corriger(.associer(chaine: id)) }
                .boutonPrincipal()
        }
        Button(variante.proposition == nil ? "Associer…" : "Autre…") { choix = true }
        Menu {
            Button("Nouvelle chaîne…") { nouvelle = true }
            Button("Dissocier") { corriger(.dissocier) }
            Button("Ignorer") { corriger(.ignorer) }
            if let groupe = variante.groupe {
                Button("Ignorer tout le groupe « \(groupe) »") {
                    modele.faire { try modele.coeur.ignorerGroupe(source: variante.source, groupe: groupe) }
                    apres(true)
                }
            }
        } label: {
            Image(systemName: "ellipsis.circle")
        }
        .menuStyle(.borderlessButton)
        .fixedSize()
    }

    private func corriger(_ c: Correction) {
        guard modele.faire({ try modele.coeur.corrigerVariante(variante: variante.variante, correction: c) }) != nil else { return }
        apres(false)
    }
}

/// Chercher la chaîne à associer : quelques lettres suffisent, 50 résultats au plus.
private struct ChoixChaine: View {
    @Environment(Modele.self) private var modele
    @Environment(\.dismiss) private var fermer
    let titre: String
    let choisir: (String) -> Void
    @State private var recherche = ""

    private var resultats: [ChaineListe] {
        let r = recherche.trimmingCharacters(in: .whitespaces)
        guard !r.isEmpty else { return [] }
        return Array(modele.chaines.lazy.filter { $0.nom.localizedStandardContains(r) }.prefix(50))
    }

    var body: some View {
        NavigationStack {
            List(resultats, id: \.id) { c in
                Button {
                    choisir(c.id)
                    fermer()
                } label: {
                    VStack(alignment: .leading) {
                        Text(c.nom).foregroundStyle(.primary)
                        if let categorie = c.categorie {
                            Text(traduitCategorie(categorie)).font(.caption).foregroundStyle(.secondary)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
                }
                .buttonStyle(.borderless)
            }
            .overlay {
                if resultats.isEmpty {
                    ContentUnavailableView(recherche.isEmpty ? "Tapez le nom de la chaîne" : "Aucune chaîne",
                                           systemImage: "magnifyingglass")
                }
            }
            .searchable(text: $recherche, prompt: "Nom de la chaîne")
            .navigationTitle("Associer « \(titre) »")
            .titreCompact()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer() } }
            }
        }
        .tailleMinimaleMac(largeur: 420, hauteur: 480)
    }
}
