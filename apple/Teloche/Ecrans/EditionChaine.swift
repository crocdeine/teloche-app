// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Catégories des chaînes affichées, dans l'ordre de la liste.
extension Modele {
    var categories: [String] {
        var vues = Set<String>()
        return chaines.compactMap(\.categorie).filter { vues.insert($0).inserted }
    }
}

/// Choix d'une catégorie : une existante, une nouvelle, ou celle d'origine (`nil`).
private struct ChoixCategorie: View {
    @Environment(Modele.self) private var modele
    @Binding var categorie: String?
    @State private var nouvelle = false

    var body: some View {
        Picker("Catégorie", selection: Binding(get: { nouvelle ? "+" : categorie ?? "" },
                                               set: { nouvelle = $0 == "+"; if !nouvelle { categorie = $0.isEmpty ? nil : $0 } })) {
            Text("Catégorie d'origine").tag("")
            ForEach(modele.categories, id: \.self) { Text(traduitCategorie($0)).tag($0) }
            Text("Nouvelle catégorie…").tag("+")
        }
        if nouvelle {
            TextField("Nom de la catégorie", text: Binding(get: { categorie ?? "" }, set: { categorie = $0 }))
        }
    }
}

/// Renommer une chaîne et changer sa catégorie. Un nom vide rend le nom d'origine.
struct FicheChaine: View {
    @Environment(Modele.self) private var modele
    @Environment(\.dismiss) private var fermer
    let chaine: ChaineListe
    @State private var nom = ""
    @State private var categorie: String?
    @State private var logo: String?

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Nom", text: $nom)
                    if chaine.renommee {
                        Button("Reprendre le nom d'origine") { nom = "" }
                    }
                } footer: {
                    Text("Laisser vide pour reprendre le nom d'origine.")
                }
                Section { ChoixCategorie(categorie: $categorie) }
                ChoixLogo(id: chaine.id, choix: $logo)
            }
            .formStyle(.grouped)
            .navigationTitle("Modifier la chaîne")
            .titreCompact()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer() } }
                ToolbarItem(placement: .confirmationAction) { Button("OK") { enregistrer() } }
            }
        }
        .tint(Jetons.Couleur.accent)
        .tailleMinimaleMac(largeur: 360, hauteur: 420)
        .onAppear { nom = chaine.nom; categorie = chaine.categorie; logo = modele.choixLogos[chaine.id] }
    }

    private func enregistrer() {
        if logo != modele.choixLogos[chaine.id] {
            guard modele.faire({ try modele.coeur.choisirLogo(chaine: chaine.id, choix: logo) }) != nil else { return }
        }
        if nom != chaine.nom {
            guard modele.faire({ try modele.coeur.renommerChaine(chaine: chaine.id, nom: nom) }) != nil else { return }
        }
        if categorie != chaine.categorie {
            guard modele.faire({ try modele.coeur.changerCategorie(chaine: chaine.id, categorie: categorie) }) != nil else { return }
        }
        modele.recharger()
        fermer()
    }
}

/// Réordonner les chaînes d'une catégorie en les glissant. Les éditions suivent leur chaîne.
struct OrganiserCategorie: View {
    @Environment(Modele.self) private var modele
    @Environment(\.dismiss) private var fermer
    let categorie: String
    @State private var ordre: [ChaineListe] = []

    var body: some View {
        NavigationStack {
            List {
                ForEach(ordre, id: \.id) { c in
                    HStack(spacing: Jetons.Espace.s) {
                        LogoChaine(chaine: c)
                        Text(c.nom)
                    }
                }
                .onMove { ordre.move(fromOffsets: $0, toOffset: $1) }
            }
            #if os(iOS)
            .environment(\.editMode, .constant(.active))
            #endif
            .navigationTitle(traduitCategorie(categorie))
            .titreCompact()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("OK") {
                        guard modele.faire({ try modele.coeur.ordonnerChaines(chaines: ordre.map(\.id)) }) != nil else { return }
                        modele.recharger()
                        fermer()
                    }
                }
            }
        }
        .tailleMinimaleMac(largeur: 360, hauteur: 420)
        .onAppear { ordre = modele.chaines.filter { $0.parent == nil && $0.categorie == categorie } }
    }
}

/// Créer une chaîne pour un flux que le dictionnaire ne connaît pas, et lui associer ce flux.
struct NouvelleChaine: View {
    @Environment(Modele.self) private var modele
    @Environment(\.dismiss) private var fermer
    let variante: VarianteARelire
    let apres: () -> Void
    @State private var nom = ""
    @State private var categorie: String?

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Nom", text: $nom)
                } footer: {
                    Text("Le flux « \(variante.nomBrut) » sera rattaché à cette chaîne.")
                }
                Section { ChoixCategorie(categorie: $categorie) }
            }
            .formStyle(.grouped)
            .navigationTitle("Nouvelle chaîne")
            .titreCompact()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Créer") {
                        guard let id = modele.faire({ try modele.coeur.creerChaine(nom: nom, categorie: categorie) }) else { return }
                        modele.faire { try modele.coeur.corrigerVariante(variante: variante.variante, correction: .associer(chaine: id)) }
                        modele.recharger()
                        apres()
                        fermer()
                    }
                    .disabled(nom.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            }
        }
        .tailleMinimaleMac(largeur: 360, hauteur: 260)
        .onAppear { nom = variante.nomBrut }
    }
}

private struct ChoixLogo: View {
    @Environment(Modele.self) private var modele
    let id: String
    @Binding var choix: String?
    @State private var empreintePack: String?
    @State private var charge = false

    var body: some View {
        let disponibles = modele.fournisseurs[id] ?? LogosDisponibles()
        let pack = modele.fichierPack(id)
        let cles = disponibles.images.keys.filter { $0 != empreintePack }.sorted()
        Section("Logo de la chaîne") {
            option("Automatique", nil)
            if let pack {
                HStack {
                    vignette(pack)
                    VStack(alignment: .leading) {
                        option("Pack importé", "pack")
                        if let empreintePack, disponibles.images[empreintePack] != nil {
                            option("Même image du fournisseur", empreintePack)
                        }
                    }
                }
            }
            ForEach(Array(cles.enumerated()), id: \.element) { index, cle in
                HStack {
                    vignette(disponibles.images[cle])
                    option("Logo fournisseur \(index + 1)", cle)
                }
            }
            if !charge {
                ProgressView("Recherche des logos…")
            } else if let choix, choix == "pack" ? pack == nil : disponibles.images[choix] == nil {
                Text("Logo choisi indisponible. Le logo automatique est utilisé temporairement.")
                    .font(.caption).foregroundStyle(.secondary)
            } else if choix == nil {
                Text(pack != nil ? "Pack importé" : (disponibles.automatique == nil ? "Initiales de la chaîne" : "Logo fournisseur"))
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
        .task(id: modele.revisionLogos) {
            charge = false
            empreintePack = await Task.detached { pack.flatMap { ImageLogo.empreinte(fichier: $0) } }.value
            await modele.chargerLogos(id, tous: true)
            charge = true
        }
    }

    private func vignette(_ url: URL?) -> some View {
        LogoChaine.image(url, version: modele.versionLogos)?.resizable().scaledToFit().frame(width: 44, height: 44)
    }

    private func option(_ titre: LocalizedStringResource, _ valeur: String?) -> some View {
        Button { choix = valeur } label: {
            Label {
                Text(titre).foregroundStyle(.primary)
            } icon: {
                Image(systemName: choix == valeur ? "checkmark.circle.fill" : "circle")
                    .foregroundStyle(choix == valeur ? Jetons.Couleur.accent : Jetons.Couleur.texteSecondaire)
            }
                .frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
        }
        .buttonStyle(.borderless)
        .accessibilityAddTraits(choix == valeur ? .isSelected : [])
    }
}
