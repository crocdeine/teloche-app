// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI
import UniformTypeIdentifiers

/// Pages des Réglages, rangées en « Général », « Télévision » et « Films et séries ».
/// Une seule liste pour la fenêtre Mac et l'onglet iPhone : ajouter une page ici l'ajoute partout.
enum PageReglages: String {
    case sources, lecture, actualisation, sauvegarde, telecommande, langue, avance, notes, sousTitres, aPropos
    case pays, evenements, guides, logos, liste, enregistrements

    /// Dernière page ouverte dans la fenêtre du Mac.
    static let cle = "pageReglages"

    static var general: [PageReglages] {
        #if os(iOS)
        [.sources, .lecture, .actualisation, .sauvegarde, .telecommande, .langue, .avance, .aPropos]
        #else
        [.sources, .lecture, .actualisation, .sauvegarde, .langue, .avance, .aPropos]
        #endif
    }
    static let television: [PageReglages] = [.pays, .evenements, .guides, .logos, .liste, .enregistrements]
    static let filmsEtSeries: [PageReglages] = [.notes, .sousTitres]

    var titre: String {
        switch self {
        case .sources: String(localized: "Sources")
        case .lecture: String(localized: "lecture.menu", defaultValue: "Lecture")
        case .actualisation: String(localized: "Actualisation")
        case .sauvegarde: String(localized: "Sauvegarde")
        case .telecommande: String(localized: "Télécommande")
        case .langue: String(localized: "Langue")
        case .avance: String(localized: "Avancé")
        case .aPropos: String(localized: "À propos et licences")
        case .notes: String(localized: "Films et séries (TMDB)")
        case .sousTitres: String(localized: "Sous-titres")
        case .pays: String(localized: "Pays")
        case .evenements: String(localized: "Événements")
        case .guides: String(localized: "Guides TV")
        case .logos: String(localized: "Logos")
        case .liste: String(localized: "Liste des chaînes")
        case .enregistrements: String(localized: "Enregistrements")
        }
    }

    var icone: String {
        switch self {
        case .sources: "antenna.radiowaves.left.and.right"
        case .lecture: "play.rectangle"
        case .actualisation: "arrow.clockwise"
        case .sauvegarde: "externaldrive.badge.timemachine"
        case .telecommande: "playpause"
        case .langue: "character.bubble"
        case .avance: "wrench.and.screwdriver"
        case .aPropos: "info.circle"
        case .notes: "star"
        case .sousTitres: "captions.bubble"
        case .pays: "globe"
        case .evenements: "sportscourt"
        case .guides: "list.bullet.rectangle"
        case .logos: "photo.on.rectangle"
        case .liste: "list.bullet"
        case .enregistrements: "record.circle"
        }
    }

    @MainActor @ViewBuilder var vue: some View {
        switch self {
        case .sources: EcranSources()
        case .lecture: PageLecture()
        case .actualisation: Form { ReglagesActualisation() }.formStyle(.grouped)
        case .sauvegarde: ReglagesSauvegarde()
        case .telecommande:
            #if os(iOS)
            TelecommandeIPhone()
            #else
            EmptyView()
            #endif
        case .langue: ReglagesLangue()
        case .avance: ReglagesAvances()
        case .aPropos: APropos()
        case .notes: ReglagesNotes()
        case .sousTitres: ReglagesSousTitres()
        case .pays: ReglagesPays()
        case .evenements: ReglagesThemes()
        case .guides: ReglagesGuides()
        case .logos: ReglagesLogos()
        case .liste: ReglagesListe()
        case .enregistrements: ReglagesEnregistrement()
        }
    }
}

/// Sommaire commun : `ligne` dessine chaque page (lien sur iPhone, ligne sélectionnable sur Mac).
struct SommaireReglages<Ligne: View>: View {
    @ViewBuilder let ligne: (PageReglages) -> Ligne

    var body: some View {
        Section("Général") { ForEach(PageReglages.general, id: \.self, content: ligne) }
        Section("Télévision") { ForEach(PageReglages.television, id: \.self, content: ligne) }
        Section("Films et séries") { ForEach(PageReglages.filmsEtSeries, id: \.self, content: ligne) }
    }
}

/// Fenêtre Réglages du Mac (⌘,) : barre latérale à gauche, page à droite, comme les Réglages Système.
struct EcranReglages: View {
    @AppStorage(PageReglages.cle) private var page = PageReglages.sources

    var body: some View {
        NavigationSplitView {
            List(selection: Binding<PageReglages?>(get: { page }, set: { if let choix = $0 { page = choix } })) {
                SommaireReglages { Label($0.titre, systemImage: $0.icone).tag($0) }
            }
            .navigationSplitViewColumnWidth(230)
            .toolbar(removing: .sidebarToggle)
        } detail: {
            page.vue.navigationTitle(page.titre)
        }
        #if os(macOS)
        .frame(minWidth: 780, minHeight: 500)
        #endif
    }
}

/// Option « Chaînes récentes » (Mac et iPhone).
struct ReglagesListe: View {
    @AppStorage("recentes") private var recentes = false

    var body: some View {
        Form {
            Section {
                Toggle("Chaînes récentes", isOn: $recentes)
            } footer: {
                Text("Ajoute « Récentes » dans Chaînes, après les favoris : les 10 dernières chaînes regardées.")
                    .font(.footnote).foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
    }
}

/// Réglages de lecture communs à la TV, aux films et aux séries.
struct PageLecture: View {
    @Environment(Modele.self) private var modele
    @Environment(SeanceLecture.self) private var seance
    @State private var plafond: Qualite?

    var body: some View {
        @Bindable var file = seance.mesures
        Form {
            Section {
                Picker("Qualité préférée", selection: Binding(get: { plafond }, set: regler)) {
                    Text("La meilleure").tag(Qualite?.none)
                    Text("Full HD au plus").tag(Qualite?.some(.fhd))
                    Text("HD au plus").tag(Qualite?.some(.hd))
                }
            } footer: {
                Text("À l’ouverture d’une chaîne, Téloche prend le meilleur flux sans dépasser cette qualité, pour économiser les données. S’il n’y en a pas, il prend le meilleur. Un choix fait dans le menu Qualité d’une chaîne reste prioritaire.")
                    .font(.footnote).foregroundStyle(.secondary)
            }
            Section {
                Toggle("Mesurer aussi les chaînes jamais regardées", isOn: $file.tout)
            } footer: {
                Text("Les mesures (image, son) servent à choisir le meilleur flux. Sinon, seules les chaînes déjà regardées sont mesurées.")
                    .font(.footnote).foregroundStyle(.secondary)
            }
            ReglagesSeries()
        }
        .formStyle(.grouped)
        .onAppear { plafond = modele.faire { try modele.coeur.qualitePreferee() } ?? nil }
    }

    private func regler(_ q: Qualite?) {
        plafond = q
        modele.faire { try modele.coeur.reglerQualitePreferee(qualite: q) }
    }
}

extension Trousseau {
    /// Clé TMDB de l'utilisateur : au Trousseau de l'appareil, hors sauvegarde, jamais affichée.
    static let tmdb = Trousseau(service: "teloche-tmdb")
    static var cleTmdb: String? { tmdb.cle }
}

/// Clé TMDB (fiches, plateformes, notes), et mentions des deux bases de notes.
struct ReglagesNotes: View {
    @Environment(Modele.self) private var modele
    @State private var presente = Trousseau.cleTmdb != nil

    var body: some View {
        Form {
            Section {
                SaisieCle(nom: String(localized: "Clé TMDB"), trousseau: .tmdb, presente: $presente)
            } footer: {
                Text("Sert à afficher les notes TMDB et IMDb sur les fiches, à reconnaître les films et les séries, et à les ranger par plateforme. Clé gratuite à créer sur themoviedb.org (Paramètres › API). Elle reste dans le Trousseau de cet appareil et n’entre pas dans la sauvegarde.")
                    .font(.footnote).foregroundStyle(.secondary)
            }
            if presente {
                Section {
                    if (modele.etatFilms?.films ?? 0) + (modele.etatSeries?.films ?? 0) == 0 {
                        if modele.etatFilms != nil, modele.enActualisation.isEmpty {
                            Text("Aucun film ni série à analyser : ajoutez une source ou touchez « Synchroniser ».").foregroundStyle(.secondary)
                        } else {
                            HStack(spacing: Jetons.Espace.s) {
                                ProgressView().controlSize(.small)
                                Text(modele.enActualisation.isEmpty ? "Préparation de l’analyse…"
                                     : "L’analyse commence dès que vos sources ont envoyé leurs films et séries.")
                            }
                        }
                    }
                    AvancementAnalyse(nom: String(localized: "Films"), etat: modele.etatFilms)
                    AvancementAnalyse(nom: String(localized: "Séries"), etat: modele.etatSeries)
                    if let m = modele.erreurAnalyse { Text(m).foregroundStyle(.red) }
                    Button(modele.enActualisation.isEmpty ? "Synchroniser" : "Synchronisation en cours…", systemImage: "arrow.triangle.2.circlepath") {
                        Task { await modele.synchroniser() }
                    }
                    .disabled(!modele.enActualisation.isEmpty)
                } header: {
                    Text("Analyse des films et des séries")
                } footer: {
                    Text("Se fait toute seule quand l’app est ouverte : chaque film et chaque série est cherché sur TMDB pour être rangé par genre et par plateforme. La première fois peut prendre quelques heures ; elle reprend où elle en était. « Synchroniser » redemande leur liste à vos sources Xtream, puis analyse les nouveautés.")
                        .font(.footnote).foregroundStyle(.secondary)
                }
            }
            Section("Mentions") {
                Text("Ce produit utilise l’API TMDB mais n’est ni approuvé ni certifié par TMDB.")
                Text("Information courtesy of IMDb (https://www.imdb.com). Used with permission.")
                Text("Plateformes de diffusion : données JustWatch.")
            }
            .font(.footnote).foregroundStyle(.secondary)
        }
        .formStyle(.grouped)
    }
}

/// Barre tant que l'analyse avance, puis le nombre reconnu.
private struct AvancementAnalyse: View {
    let nom: String
    let etat: EtatReconnaissance?

    var body: some View {
        if let e = etat, e.films > 0 {
            if e.cherches < e.films {
                ProgressView(value: Double(e.cherches), total: Double(e.films)) {
                    Text("\(nom) : \(e.cherches.formatted()) sur \(e.films.formatted())")
                }
            } else {
                LabeledContent("\(nom) trouvés sur TMDB", value: String(localized: "\(e.reconnus.formatted()) sur \(e.films.formatted())"))
            }
        }
    }
}

/// Options avancées (Mac et iPhone) : mode debug.
struct ReglagesAvances: View {
    @Environment(Modele.self) private var modele
    @AppStorage(JournalDebug.cle) private var modeDebug = false
    @State private var importer = false
    @State private var export: FichierJSON?
    @State private var resultat: String?
    private var enCours: Bool { !modele.enActualisation.isEmpty }
    @State private var present = FileManager.default.fileExists(atPath: JournalDebug.fichier.path)

    var body: some View {
        Form {
            Section {
                Toggle("Mode debug", isOn: $modeDebug)
            } footer: {
                Text("Note dans un journal chaque lecture, mesure, problème repéré, changement de flux et erreur, pour comprendre un souci plus tard. Jamais d’adresse de flux ni d’identifiant.")
                    .font(.footnote).foregroundStyle(.secondary)
            }
            Section {
                Button("Importer une préconfiguration…") { importer = true }.disabled(enCours)
                Button("Exporter mes corrections…") {
                    if let json = modele.faire({ try modele.coeur.exporterCorrections() }) { export = FichierJSON(texte: json) }
                }
                if let resultat { Text(resultat).font(.caption).foregroundStyle(.secondary) }
            } header: {
                Text("Reconnaissance des chaînes")
            } footer: {
                Text("Une préconfiguration est un fichier qui apprend à Téloche à reconnaître d’autres noms de chaînes. L’export contient les noms que vous avez rattachés vous-même, sans adresse ni identifiant, pour les réutiliser ailleurs.")
                    .font(.footnote).foregroundStyle(.secondary)
            }
            if present {
                Section("Journal") {
                    #if os(macOS)
                    Button("Afficher dans le Finder") { NSWorkspace.shared.activateFileViewerSelecting([JournalDebug.fichier]) }
                    #else
                    ShareLink("Partager le journal", item: JournalDebug.fichier)
                    #endif
                    Button("Vider le journal", role: .destructive) { JournalDebug.vider(); present = false }
                }
            }
        }
        .fileImporter(isPresented: $importer, allowedContentTypes: [.json]) { r in
            guard let url = try? r.get() else { return }
            Task { resultat = await modele.importerPreconfiguration(url) }
        }
        .fileExporter(isPresented: Binding(get: { export != nil }, set: { if !$0 { export = nil } }), document: export,
                      contentType: .json, defaultFilename: String(localized: "Corrections Téloche")) { r in
            switch r {
            case .success: resultat = String(localized: "Corrections exportées.")
            case .failure: resultat = String(localized: "Le fichier n’a pas pu être écrit. Choisissez un autre dossier.")
            }
        }
        .formStyle(.grouped)
        .onAppear { present = FileManager.default.fileExists(atPath: JournalDebug.fichier.path) }
    }
}

/// Fréquence d'actualisation automatique des listes et des guides (Mac et iPhone).
struct ReglagesActualisation: View {
    @Environment(Modele.self) private var modele
    @State private var intervalles: IntervallesActualisation?

    static let choix: [(UInt32, String)] = [(6, String(localized: "Toutes les 6 h")), (12, String(localized: "Toutes les 12 h")), (24, String(localized: "Tous les jours")),
                                            (48, String(localized: "Tous les 2 jours")), (168, String(localized: "Toutes les semaines")), (0, String(localized: "À la main seulement"))]

    var body: some View {
        Section {
            if let i = intervalles {
                Picker("Actualiser les listes", selection: Binding(get: { i.listesHeures }, set: { regler(listes: $0, guides: i.guidesHeures) })) {
                    ForEach(Self.choix, id: \.0) { Text($0.1).tag($0.0) }
                }
                Picker("Actualiser les guides", selection: Binding(get: { i.guidesHeures }, set: { regler(listes: i.listesHeures, guides: $0) })) {
                    ForEach(Self.choix, id: \.0) { Text($0.1).tag($0.0) }
                }
            }
        } footer: {
            Text("Vérifié au lancement puis toutes les 15 minutes, sans couper la chaîne regardée ni un enregistrement.")
                .font(.footnote).foregroundStyle(.secondary)
        }
        .onAppear { intervalles = modele.intervalles }
    }

    private func regler(listes: UInt32, guides: UInt32) {
        let i = IntervallesActualisation(listesHeures: listes, guidesHeures: guides)
        modele.reglerIntervalles(i)
        intervalles = i
    }
}

struct ReglagesGuides: View {
    @Environment(GuideTV.self) private var guide
    @State private var adresse = ""

    #if os(macOS)
    private static let aide = String(localized: "Programmes en avance ou en retard : clic droit sur le guide, puis « Décalage horaire ».")
    #else
    private static let aide = String(localized: "Programmes en avance ou en retard : appui long sur le guide, puis « Décalage horaire ».")
    #endif

    var body: some View {
        Form {
            Section {
                #if os(macOS)
                List { guides }
                    .frame(minHeight: 160)
                    .overlay { if guide.guides.isEmpty { aucunGuide } }
                #else
                // iPhone : les lignes directement dans la page, pas une petite liste qui défile dans une autre.
                if guide.guides.isEmpty { aucunGuide }
                guides
                #endif
            } header: {
                Text("Guides, dans l'ordre d'essai")
            } footer: {
                Text("Chaque chaîne prend le premier guide qui a ses programmes. Faites glisser pour changer l'ordre. \(Self.aide)")
                    .font(.caption).foregroundStyle(.secondary)
            }
            Section("Ajouter un guide externe") {
                HStack {
                    // L'adresse peut contenir des identifiants : elle va au Trousseau, jamais affichée en clair.
                    SecureField("Adresse XMLTV (http://…)", text: $adresse)
                    Button("Ajouter") {
                        let a = adresse
                        adresse = ""
                        Task { await guide.ajouterExterne(adresse: a) }
                    }
                    .disabled(adresse.isEmpty || guide.actualisation)
                }
            }
            Section {
                ViewThatFits(in: .horizontal) {
                    HStack { actualiser; Spacer(); couverture }
                    VStack(alignment: .leading, spacing: Jetons.Espace.s) { actualiser; couverture }
                }
                if guide.actualisation { LigneAvancement(nom: guide.titreEtape, avancement: guide.etape?.avancement) }
                if let m = guide.message { Text(m).font(.caption).foregroundStyle(.secondary) }
            }
        }
        .formStyle(.grouped)
    }

    private var guides: some View {
        ForEach(guide.guides, id: \.id) { LigneGuide(guide: $0) }
            .onMove { guide.deplacer(depuis: $0, vers: $1) }
    }

    private var aucunGuide: some View {
        Text("Aucun guide : actualisez vos sources ou ajoutez-en un ci-dessous.").foregroundStyle(.secondary)
    }

    private var actualiser: some View {
        Button("Actualiser maintenant") { Task { await guide.actualiser() } }
            .disabled(guide.actualisation)
    }

    @ViewBuilder private var couverture: some View {
        if let n = guide.sansProgramme {
            Text(n == 0 ? "Toutes les chaînes ont un programme" : "\(Int(n)) chaînes sans programme")
                .foregroundStyle(n == 0 ? Color.secondary : Jetons.Couleur.erreur)
        }
    }
}

/// Logos de chaînes : les packs locaux priment sur les images fournisseur.
struct ReglagesLogos: View {
    @Environment(Modele.self) private var modele
    @State private var choisir = false
    @State private var choisirPack = false
    @State private var apercu: ApercuPack?
    @State private var preparation = false
    @State private var bilan: String?

    var body: some View {
        Form {
            Section {
                LabeledContent("Logos importés", value: "\(modele.logos.count)")
                Button("Importer un pack de logos (.zip)…") { choisirPack = true }
                Button("Importer un dossier de logos…") { choisir = true }
                if let bilan { Text(bilan).font(.caption).foregroundStyle(.secondary) }
            } footer: {
                Text("Utilisez l’identifiant de chaîne, par exemple TF1.fr.png. Le ZIP accepte PNG, JPEG et WebP. En Automatique, le pack passe avant le logo fournisseur, puis les initiales. Le choix se règle dans Modifier la chaîne.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .fileImporter(isPresented: $choisir, allowedContentTypes: [.folder]) { resultat in
            guard let dossier = try? resultat.get() else { return }
            bilan = String(localized: "\(modele.importerLogos(depuis: dossier)) logos copiés.")
        }
        .background {
            // Second sélecteur sur une vue à part : deux fileImporter sur la même vue se gênent.
            Color.clear.fileImporter(isPresented: $choisirPack, allowedContentTypes: [.zip]) { resultat in
                guard let zip = try? resultat.get() else { return }
                bilan = String(localized: "Ouverture du pack…")
                preparation = true
                Task {
                    defer { preparation = false }
                    do { apercu = try await modele.preparerPack(zip); bilan = nil }
                    catch { bilan = Modele.texte(error) }
                }
            }
        }
        .disabled(preparation)
        .sheet(item: $apercu) { pack in
            ApercuLogos(pack: pack, bilan: $bilan)
        }
    }
}

private struct ApercuLogos: View {
    @Environment(Modele.self) private var modele
    @Environment(\.dismiss) private var fermer
    let pack: ApercuPack
    @Binding var bilan: String?
    @State private var copie = false

    var body: some View {
        NavigationStack {
            List {
                Section {
                    Text([pack.bilan.nom, pack.bilan.version].filter { !$0.isEmpty }.joined(separator: " · "))
                        .font(.headline)
                    ForEach(ApercuPack.Etat.allCases, id: \.self) { etat in
                        let n = pack.lignes.count { $0.etat == etat }
                        if n > 0 { LabeledContent(traduit(etat.rawValue), value: String(n)) }
                    }
                    if pack.bilan.ecartes > 0 {
                        LabeledContent("Fichiers écartés", value: String(pack.bilan.ecartes))
                    }
                } footer: {
                    Text("Seuls les ajouts et remplacements seront copiés. Les conflits, identifiants inconnus et images illisibles sont ignorés.")
                }
                Section("Détail") {
                    ForEach(pack.lignes) { ligne in
                        HStack {
                            VStack(alignment: .leading) {
                                Text(ligne.id)
                                Text(traduit(ligne.etat.rawValue)).font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer()
                            if let avant = ligne.avant { image(avant) }
                            if ligne.avant != nil && ligne.apres != nil { Image(systemName: "arrow.right") }
                            if let apres = ligne.apres { image(apres) }
                        }
                    }
                }
            }
            .navigationTitle("Aperçu du pack")
            .titreCompact()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer() }.disabled(copie) }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Importer") {
                        copie = true
                        Task { bilan = await modele.installerPack(pack); fermer() }
                    }
                    .disabled(copie || !pack.lignes.contains(where: \.aCopier))
                }
            }
        }
        .tailleMinimaleMac(largeur: 340, hauteur: 420)
        .interactiveDismissDisabled(copie)
        .onDisappear { try? FileManager.default.removeItem(at: pack.id) }
    }

    private func image(_ url: URL) -> some View {
        LogoChaine.image(url, version: modele.versionLogos)?.resizable().scaledToFit().frame(width: 44, height: 44)
    }
}

struct LigneGuide: View {
    @Environment(GuideTV.self) private var tv
    let guide: Guide

    var body: some View {
        let g = guide
        HStack {
            VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
                Text(g.nom).lineLimit(1).truncationMode(.middle)
                Text(Self.etat(g)).font(.caption).foregroundStyle(g.etat == nil || g.etat == "ok" ? Color.secondary : Jetons.Couleur.erreur)
            }
            Spacer()
            if g.typeGuide == .externe {
                Button("Retirer", systemImage: "minus.circle") { tv.retirer(g) }
                    .labelStyle(.iconOnly).buttonStyle(.borderless)
            }
        }
        .contextMenu {
            Picker("Décalage horaire", selection: Binding(get: { g.decalageMinutes }, set: { tv.decaler(g, minutes: $0) })) {
                ForEach(Array(stride(from: Int32(-360), through: 360, by: 30)), id: \.self) { Text(Self.decalage($0)).tag($0) }
            }
        }
    }

    /// « Aucun », « +1 h », « −30 min », « +2 h 30 ».
    static func decalage(_ minutes: Int32) -> String {
        guard minutes != 0 else { return String(localized: "Aucun") }
        let signe = minutes > 0 ? "+" : "−"
        let (h, m) = (abs(minutes) / 60, abs(minutes) % 60)
        if h == 0 { return String(localized: "\(signe)\(m) min") }
        return m == 0 ? String(localized: "\(signe)\(h) h") : String(localized: "\(signe)\(h) h \(m)")
    }

    /// « Externe · 812 chaînes · à jour le … » ou le message d'échec.
    static func etat(_ g: Guide) -> String {
        let type = switch g.typeGuide {
        case .m3u: String(localized: "Playlist M3U")
        case .xtream: "Xtream"
        case .externe: String(localized: "Externe")
        }
        guard let e = g.etat else { return String(localized: "\(type) · pas encore téléchargé") }
        if e != "ok" { return "\(type) · \(traduit(e))" }
        let decale = g.decalageMinutes == 0 ? "" : " · " + String(localized: "décalé de \(decalage(g.decalageMinutes))")
        return [type, String(localized: "\(Int(g.chainesCouvertes)) chaînes"),
                String(localized: "mis à jour le \(Modele.dateLocale(g.derniereMaj) ?? "?")")].joined(separator: " · ") + decale
    }
}
