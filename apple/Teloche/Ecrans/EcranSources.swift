// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI
import UniformTypeIdentifiers

/// Réglages > Sources : ajout (identifiants au Trousseau), actualisation avec bilan, limite, renommage, suppression.
struct EcranSources: View {
    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @State private var ajout = false

    #if os(macOS)
    private static let aide = String(localized: "Pour renommer une source, ressaisir son accès ou la supprimer : clic droit sur sa ligne.")
    #else
    private static let aide = String(localized: "Pour renommer une source, ressaisir son accès ou la supprimer : appui long sur sa ligne.")
    #endif

    var body: some View {
        List {
            ForEach(modele.sources, id: \.id) { source in
                LigneSource(source: source, enCours: modele.enActualisation.contains(source.id)) {
                    // Une mesure en arrière-plan cède sa connexion, comme pour la lecture.
                    seance.mesures.suspendre()
                    Task { await modele.actualiser(source) }
                }
            }
        }
        .overlay {
            if modele.sources.isEmpty {
                ContentUnavailableView("Aucune source", systemImage: "antenna.radiowaves.left.and.right",
                                       description: Text("Ajoutez un compte Xtream ou une playlist M3U."))
            }
        }
        .safeAreaInset(edge: .bottom) {
            VStack(alignment: .leading, spacing: Jetons.Espace.s) {
                if let message = modele.message {
                    Text(message)
                        .font(.callout)
                        .textSelection(.enabled)
                }
                if !modele.sources.isEmpty {
                    Text(Self.aide).font(.caption).foregroundStyle(.secondary)
                }
                Button("Ajouter une source…", systemImage: "plus") { ajout = true }
            }
            .padding(Jetons.Espace.m)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(.bar)
        }
        .sheet(isPresented: $ajout) { AjoutSource() }
        // Connexions ouvertes et date de fin à jour à chaque ouverture (une petite requête par compte Xtream).
        .task { await modele.verifierComptes() }
        .task { await modele.relireBilans() }
        // Les bilans s'affichent ici, pas en alerte dans la fenêtre principale.
        .onAppear { modele.sourcesOuvertes = true }
        .onDisappear { modele.sourcesOuvertes = false; modele.message = nil }
    }
}

private struct LigneSource: View {
    @Environment(Modele.self) private var modele
    let source: Source
    let enCours: Bool
    let actualiser: () -> Void
    @State private var nom = ""
    @State private var renommer = false
    @State private var agent = ""
    @State private var changerAgent = false
    /// Noms de cette source que l'association n'a pas osé trancher, recomptés après chaque actualisation.
    @State private var aVerifier = 0
    @State private var edition = false
    @State private var supprimer = false
    @State private var accesPerdu = false
    @State private var ressaisir = false
    @State private var utilisateur = ""
    @State private var secret = ""

    private var parAdresse: Bool { source.referenceTrousseau?.hasPrefix(Modele.prefixeWeb) == true }

    var body: some View {
        // Mac : une ligne. iPhone (trop étroit) : nom et bouton en haut, limite de connexions dessous.
        VStack(alignment: .leading, spacing: Jetons.Espace.s) {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: Jetons.Espace.m) {
                    titre
                    Spacer(minLength: Jetons.Espace.s)
                    limite.fixedSize()
                    bouton
                }
                VStack(alignment: .leading, spacing: Jetons.Espace.s) {
                    HStack(spacing: Jetons.Espace.m) {
                        titre
                        Spacer(minLength: Jetons.Espace.s)
                        bouton
                    }
                    limite
                }
            }
            if accesPerdu {
                Button("Ressaisir l’accès…", systemImage: "key") { ressaisir = true }
                    .boutonPrincipal()
                Text("L’accès à cette source n’est pas sur cet appareil : ses chaînes ne peuvent pas être lues.")
                    .font(.caption).foregroundStyle(Jetons.Couleur.erreur)
            }
            Button {
                edition = true
            } label: {
                Label(aVerifier == 0 ? "Édition" : aVerifier == 1 ? "Édition · 1 nom à vérifier" : "Édition · \(aVerifier) noms à vérifier",
                      systemImage: "checklist")
            }
            .buttonStyle(.bordered)
            .tint(aVerifier > 0 ? Jetons.Couleur.accent : nil)
            .disabled(enCours)
            Toggle(isOn: Binding(get: { source.active }, set: { modele.activer(source, $0) })) {
                Text("Source activée")
                if !source.active {
                    Text("Ses chaînes ne sont plus proposées ni actualisées. Rien n'est effacé.")
                }
            }
            Toggle("Actualiser le guide TV pendant la lecture",
                   isOn: Binding(get: { source.guideParallele }, set: { modele.definirGuideParallele(source, $0) }))
        }
        .padding(.vertical, Jetons.Espace.xs)
        .task(id: enCours) { compter() }
        .task(id: ressaisir) { accesPerdu = await modele.accesPerdu(source) }
        .sheet(isPresented: $edition, onDismiss: compter) { EcranEdition(source: source.id) }
        .contextMenu {
            Button("Renommer…") { nom = source.nom; renommer = true }
            Button("Identifiant du lecteur…") { agent = source.agent ?? ""; changerAgent = true }
            if source.referenceTrousseau?.hasPrefix("m3u-local:") == false {
                Button("Ressaisir l’accès…") { ressaisir = true }
            }
            Button("Supprimer…", role: .destructive) { supprimer = true }
        }
        .confirmationDialog("Supprimer « \(source.nom) » ?", isPresented: $supprimer, titleVisibility: .visible) {
            Button("Supprimer la source", role: .destructive) { modele.supprimer(source) }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("Ses chaînes, vos corrections et ses mesures seront effacées de cet appareil. Cette action est définitive.")
        }
        .alert("Ressaisir l’accès", isPresented: $ressaisir) {
            if parAdresse {
                TextField("Adresse de la playlist", text: $secret)
            } else {
                TextField("Utilisateur", text: $utilisateur)
                SecureField("Mot de passe", text: $secret)
            }
            Button("Enregistrer") {
                if parAdresse {
                    if let adresse = AjoutSource.adresseWeb(secret) { modele.ressaisir(source, adresse: adresse) }
                    else { modele.message = String(localized: "Cette adresse n’est pas valable. Rien n’a été changé.") }
                } else {
                    modele.ressaisir(source, identifiants: Identifiants(utilisateur: utilisateur, motDePasse: secret))
                }
                (utilisateur, secret) = ("", "")
            }
            .disabled(secret.isEmpty || (!parAdresse && utilisateur.isEmpty))
            Button("Annuler", role: .cancel) { (utilisateur, secret) = ("", "") }
        } message: {
            Text("Rangé dans le Trousseau de cet appareil. Vos corrections et vos favoris sont gardés.")
        }
        .alert("Renommer la source", isPresented: $renommer) {
            TextField("Nom", text: $nom)
            Button("Renommer") { modele.renommer(source, en: nom) }
                .disabled(nom.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            Button("Annuler", role: .cancel) {}
        }
        .alert("Identifiant du lecteur", isPresented: $changerAgent) {
            TextField("Par défaut", text: $agent)
            Button("Enregistrer") { modele.definirAgent(source, agent) }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("Seulement si votre fournisseur exige un lecteur précis (user-agent, par exemple « VLC/3.0.20 »). Laissez vide pour la valeur par défaut.")
        }
    }

    private var titre: some View {
        HStack(spacing: Jetons.Espace.m) {
            Image(systemName: source.typeSource == .xtream ? "server.rack" : "list.bullet.rectangle")
                .foregroundStyle(Jetons.Couleur.texteSecondaire)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
                Text(source.nom).font(.headline).lineLimit(1).truncationMode(.tail)
                Text(enCours ? modele.avancements[source.id].map { "\(Modele.texte($0)) (\($0.numero)/\($0.total))" } ?? "Actualisation en cours…"
                     : Modele.dateLocale(source.derniereActualisation).map { "Actualisée le \($0)" } ?? "Jamais actualisée")
                    .font(.caption).foregroundStyle(Jetons.Couleur.texteSecondaire)
                    .lineLimit(1)
                if let bilan = modele.bilans[source.id], !enCours {
                    Text(Modele.texte(bilan))
                        .font(.caption).foregroundStyle(Jetons.Couleur.texteSecondaire)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if let abonnement = Modele.etatAbonnement(source, maintenant: .now) {
                    Text(abonnement)
                        .font(.caption)
                        .foregroundStyle(Modele.finProche(source, maintenant: .now) ? Jetons.Couleur.erreur : Jetons.Couleur.texteSecondaire)
                        .lineLimit(2)
                }
            }
        }
    }

    private func compter() {
        aVerifier = Int(modele.faire { try modele.coeur.compterARelire(source: source.id) }?.aVerifier ?? 0)
    }

    /// Une limite annoncée au-delà de 10 (certains écrivent 999999) arrive ici ramenée à 1 par le cœur.
    private var limite: some View {
        let n = Int(source.limiteConnexions)
        return Stepper(value: Binding(get: { n }, set: { modele.forcerLimite(source, UInt32($0)) }),
                       in: 1...10) {
            Text("\(n) connexions à la fois")
                .lineLimit(1).minimumScaleFactor(0.8)
        }
        .disabled(enCours) // la base est en cours d'écriture
        .help("Nombre de flux ouverts en même temps sur cette source")
    }

    @ViewBuilder private var bouton: some View {
        if enCours {
            ProgressView().frame(width: 44, height: 44)
        } else {
            Button("Actualiser", systemImage: "arrow.clockwise", action: actualiser)
                .labelStyle(.iconOnly)
                .frame(minWidth: 44, minHeight: 44)
                .contentShape(Rectangle())
                .buttonStyle(.borderless)
        }
    }
}

/// Formulaire d'ajout. Les identifiants tapés ici vont directement au Trousseau.
struct AjoutSource: View {
    @Environment(Modele.self) private var modele
    @Environment(\.dismiss) private var fermer
    enum Genre: String, CaseIterable { case xtream = "Compte Xtream", adresse = "Playlist (adresse)", fichier = "Playlist (fichier)" }
    @State private var genre = Genre.xtream
    @State private var nom = ""
    @State private var serveur = ""
    @State private var utilisateur = ""
    @State private var motDePasse = ""
    @State private var adresse = ""
    @State private var fichier: URL?
    @State private var choisirFichier = false

    private var complet: Bool {
        guard !nom.trimmingCharacters(in: .whitespaces).isEmpty else { return false }
        switch genre {
        case .xtream: return Self.adresseWeb(serveur) != nil && !utilisateur.isEmpty && !motDePasse.isEmpty
        case .adresse: return Self.adresseWeb(adresse) != nil
        case .fichier: return fichier != nil
        }
    }

    /// Adresse prête à l'emploi : « http:// » ajouté s'il manque ; rien si vide, avec une espace ou d'un autre genre (« ftp:// »).
    static func adresseWeb(_ saisie: String) -> String? {
        let s = saisie.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !s.isEmpty, !s.contains(where: \.isWhitespace) else { return nil }
        guard let fin = s.range(of: "://"), !s[..<fin.lowerBound].contains(where: { "/?.".contains($0) }) else { return "http://" + s }
        let genre = s[..<fin.lowerBound].lowercased()
        guard ["http", "https"].contains(genre), fin.upperBound < s.endIndex else { return nil }
        return genre + s[fin.lowerBound...]
    }

    var body: some View {
        #if os(macOS)
        formulaire
        #else
        NavigationStack { formulaire.navigationTitle("Nouvelle source").navigationBarTitleDisplayMode(.inline) } // boutons Annuler / Ajouter
        #endif
    }

    private var formulaire: some View {
        Form {
            Picker("Type", selection: $genre) {
                ForEach(Genre.allCases, id: \.self) { Text(traduit($0.rawValue)) }
            }
            #if os(macOS)
            .pickerStyle(.segmented) // trop large pour l'iPhone, qui prend un menu
            #endif
            TextField("Nom affiché", text: $nom, prompt: Text("Source 1"))
            switch genre {
            case .xtream:
                TextField("Serveur", text: $serveur, prompt: Text("http://serveur:port"))
                TextField("Utilisateur", text: $utilisateur)
                SecureField("Mot de passe", text: $motDePasse)
            case .adresse:
                TextField("Adresse de la playlist", text: $adresse, prompt: Text("http://…"))
            case .fichier:
                LabeledContent("Fichier") {
                    Button(fichier?.lastPathComponent ?? String(localized: "Choisir…")) { choisirFichier = true }
                }
            }
            Text("Les identifiants sont rangés dans le Trousseau de cet appareil, jamais dans la base.")
                .font(.caption).foregroundStyle(.secondary)
        }
        .formStyle(.grouped)
        #if os(macOS)
        .frame(width: 460)
        #endif
        .fileImporter(isPresented: $choisirFichier,
                      allowedContentTypes: [UTType(filenameExtension: "m3u") ?? .plainText,
                                            UTType(filenameExtension: "m3u8") ?? .plainText, .plainText]) {
            fichier = try? $0.get()
        }
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer() } }
            ToolbarItem(placement: .confirmationAction) {
                Button("Ajouter") {
                    switch genre {
                    case .xtream:
                        modele.ajouterXtream(nom: nom, serveur: Self.adresseWeb(serveur) ?? serveur,
                                             identifiants: Identifiants(utilisateur: utilisateur, motDePasse: motDePasse))
                    case .adresse: modele.ajouterM3u(nom: nom, adresse: Self.adresseWeb(adresse) ?? adresse)
                    case .fichier: if let fichier { modele.ajouterM3u(nom: nom, fichier: fichier) }
                    }
                    fermer()
                }
                .disabled(!complet)
            }
        }
    }
}
