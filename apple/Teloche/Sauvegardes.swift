// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
import SwiftUI

/// Dossier choisi par l'utilisateur, gardé par un signet (il reste accessible après un redémarrage).
enum Signet {
    static func enregistrer(_ url: URL, cle: String) throws {
        let acces = url.startAccessingSecurityScopedResource()
        defer { if acces { url.stopAccessingSecurityScopedResource() } }
        #if os(macOS)
        let signet = try url.bookmarkData(options: .withSecurityScope, includingResourceValuesForKeys: nil, relativeTo: nil)
        #else
        let signet = try url.bookmarkData(options: [], includingResourceValuesForKeys: nil, relativeTo: nil)
        #endif
        UserDefaults.standard.set(signet, forKey: cle)
    }

    static func lire(_ cle: String) -> URL? {
        guard let signet = UserDefaults.standard.data(forKey: cle) else { return nil }
        var perime = false
        #if os(macOS)
        return try? URL(resolvingBookmarkData: signet, options: .withSecurityScope, relativeTo: nil, bookmarkDataIsStale: &perime)
        #else
        return try? URL(resolvingBookmarkData: signet, options: [], relativeTo: nil, bookmarkDataIsStale: &perime)
        #endif
    }
}

/// Sauvegarde automatique (choisie le 2026-12-12) : le cœur écrit un JSON de ce qui a été fait à la
/// main (corrections, favoris, choix…, jamais d'identifiant) ; ici on le range. Au lancement, puis
/// 5 secondes après une action, une sauvegarde est écrite si elle diffère de la dernière ; les 10
/// dernières sont gardées, plus une par jour pendant 30 jours. Dossier choisi dans les Réglages (iCloud Drive conseillé), sinon celui de l'app.
@MainActor @Observable
final class Sauvegardes {
    nonisolated static let garder = 10
    nonisolated static let garderJours = 30
    private static let cle = "dossierSauvegardes"
    nonisolated private static let prefixe = "Téloche "

    private let coeur: Coeur
    private let parDefaut: URL
    /// Jamais pendant les tests : ils écrivaient leurs sauvegardes d'essai dans le vrai dossier de
    /// l'utilisateur, où elles prenaient la place des siennes (constaté le 1er janv. 2027).
    private(set) var dossierChoisi: URL? = ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil
        ? Signet.lire(Sauvegardes.cle) : nil
    /// Date de la dernière sauvegarde présente dans le dossier.
    private(set) var derniere: Date?
    /// Erreur de la dernière tentative (dossier inaccessible…), sinon rien.
    private(set) var probleme: String?
    @ObservationIgnored private var attente: Task<Void, Never>?

    init(coeur: Coeur, dossierApp: URL) {
        self.coeur = coeur
        parDefaut = dossierApp.appending(path: "Sauvegardes")
    }

    var dossier: URL { dossierChoisi ?? parDefaut }

    func choisir(_ url: URL) throws {
        try Signet.enregistrer(url, cle: Self.cle)
        dossierChoisi = url
        Task { await sauvegarder() }
    }

    /// Sauvegarde 5 secondes après une action (plusieurs actions de suite : une seule écriture). L'attente
    /// n'est pas repoussée par les suivantes : pendant une analyse, il n'y avait plus aucune sauvegarde.
    func planifier() {
        guard attente == nil else { return }
        attente = Task {
            try? await Task.sleep(for: .seconds(5))
            attente = nil
            await sauvegarder()
        }
    }

    func sauvegarder() async {
        let coeur = coeur
        do {
            let json = try await Task.detached { try coeur.exporterSauvegarde() }.value
            _ = try avecAcces { try Self.ecrire(json, dans: $0, le: Date()) }
            probleme = nil
        } catch {
            probleme = String(localized: "Sauvegarde impossible : \(Modele.texte(error))")
        }
        derniere = try? avecAcces { try Self.fichiers(dans: $0).last.flatMap(Self.date) }
    }

    /// Sauvegardes présentes, de la plus récente à la plus ancienne.
    func liste() -> [URL] {
        ((try? avecAcces { try Self.fichiers(dans: $0) }) ?? []).reversed()
    }

    private func avecAcces<T>(_ action: (URL) throws -> T) throws -> T {
        let acces = dossier.startAccessingSecurityScopedResource()
        defer { if acces { dossier.stopAccessingSecurityScopedResource() } }
        return try action(dossier)
    }

    // MARK: Rangement (sans état, testé)

    /// « Téloche 2026-12-12 10h05.json » : l'ordre des noms est l'ordre des dates.
    nonisolated static func nom(_ date: Date) -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd HH'h'mm"
        return prefixe + f.string(from: date) + ".json"
    }

    nonisolated static func date(_ url: URL) -> Date? {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd HH'h'mm"
        return f.date(from: String(url.deletingPathExtension().lastPathComponent.dropFirst(prefixe.count)))
    }

    /// Sauvegardes du dossier, de la plus ancienne à la plus récente.
    nonisolated static func fichiers(dans dossier: URL) throws -> [URL] {
        guard FileManager.default.fileExists(atPath: dossier.path) else { return [] }
        return try FileManager.default.contentsOfDirectory(at: dossier, includingPropertiesForKeys: nil)
            .filter { $0.lastPathComponent.hasPrefix(prefixe) && $0.pathExtension == "json" && date($0) != nil }
            .sorted { $0.lastPathComponent < $1.lastPathComponent }
    }

    /// Écrit `json` s'il diffère de la dernière sauvegarde, puis ne garde que les `garder` dernières et la
    /// dernière de chacun des `garderJours` derniers jours. Quand seule la position d'une vidéo a bougé,
    /// la nouvelle prend la place de la dernière. Renvoie vrai si un fichier a été écrit.
    @discardableResult
    nonisolated static func ecrire(_ json: String, dans dossier: URL, le date: Date, garder: Int = garder) throws -> Bool {
        try FileManager.default.createDirectory(at: dossier, withIntermediateDirectories: true)
        let avant = try fichiers(dans: dossier)
        let derniere = avant.last
        let ancien = derniere.flatMap { try? String(contentsOf: $0, encoding: .utf8) }
        if ancien == json { return false }
        let cible = dossier.appending(path: nom(date))
        try json.write(to: cible, atomically: true, encoding: .utf8)
        if let derniere, let ancien, derniere.lastPathComponent != cible.lastPathComponent, jour(derniere) == jour(cible),
           sansPositions(ancien) == sansPositions(json) {
            try FileManager.default.removeItem(at: derniere)
        }
        let presents = try fichiers(dans: dossier)
        let parJour = Dictionary(presents.map { (jour($0), $0) }, uniquingKeysWith: { _, plusRecent in plusRecent })
        let gardes = Set(presents.suffix(garder) + parJour.sorted { $0.key < $1.key }.suffix(garderJours).map(\.value))
        for vieux in presents where !gardes.contains(vieux) {
            try FileManager.default.removeItem(at: vieux)
        }
        return true
    }

    /// « 2026-12-12 », tiré du nom.
    nonisolated private static func jour(_ url: URL) -> String { String(url.lastPathComponent.dropFirst(prefixe.count).prefix(10)) }

    /// Le JSON du cœur a une valeur par ligne : on retire celles qui avancent toutes seules pendant une vidéo.
    nonisolated private static func sansPositions(_ json: String) -> [Substring] {
        json.split(separator: "\n").filter { l in !["\"position_s\"", "\"duree_s\"", "\"maj_le\""].contains { l.contains($0) } }
    }
}

/// Réglages › Sauvegarde : dossier, dernière sauvegarde, sauvegarder maintenant, restaurer.
struct ReglagesSauvegarde: View {
    @Environment(Modele.self) private var modele
    @State private var choisirDossier = false
    @State private var choisirFichier = false
    @State private var aRestaurer: (texte: String, resume: ResumeSauvegarde)?
    @State private var message: String?

    var body: some View {
        let s = modele.sauvegardes
        Form {
            Section {
                LabeledContent("Dossier", value: s.dossierChoisi?.lastPathComponent ?? String(localized: "dossier de l'app"))
                LabeledContent("Dernière sauvegarde",
                               value: s.derniere.map { $0.formatted(date: .abbreviated, time: .shortened) } ?? String(localized: "aucune"))
                Button("Choisir le dossier…") { choisirDossier = true }
                Button("Sauvegarder maintenant") { Task { await s.sauvegarder() } }
                if let p = s.probleme { Text(p).font(.caption).foregroundStyle(Jetons.Couleur.erreur) }
            } footer: {
                Text("Vos corrections, favoris, choix de qualité et de guide, sources (sans identifiants) et réglages sont sauvegardés automatiquement ; les 10 dernières versions sont gardées, plus une par jour pendant 30 jours. Choisissez un dossier d'iCloud Drive pour les retrouver sur un autre appareil.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            Section {
                Button("Restaurer une sauvegarde…") { choisirFichier = true }
                if let message { Text(message).font(.caption).foregroundStyle(.secondary) }
            } footer: {
                Text("Ajoute ce qui manque, sans rien effacer. Les identifiants restent dans le Trousseau de chaque appareil.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .task { await s.sauvegarder() }
        .fileImporter(isPresented: $choisirDossier, allowedContentTypes: [.folder]) { r in
            do { try s.choisir(try r.get()) } catch { message = String(localized: "Dossier refusé : \(error.localizedDescription)") }
        }
        .fileImporter(isPresented: $choisirFichier, allowedContentTypes: [.json]) { r in
            guard let url = try? r.get() else { return }
            let acces = url.startAccessingSecurityScopedResource()
            defer { if acces { url.stopAccessingSecurityScopedResource() } }
            guard let texte = try? String(contentsOf: url, encoding: .utf8) else { message = String(localized: "Fichier illisible."); return }
            if let resume = modele.faire({ try modele.coeur.lireSauvegarde(json: texte) }) { aRestaurer = (texte, resume) }
        }
        .confirmationDialog("Restaurer cette sauvegarde ?", isPresented: Binding(get: { aRestaurer != nil }, set: { if !$0 { aRestaurer = nil } }),
                            titleVisibility: .visible) {
            Button("Restaurer") {
                if let texte = aRestaurer?.texte { Task { message = await modele.restaurer(texte) } }
            }
        } message: {
            if let r = aRestaurer?.resume { Text(Modele.texte(r)) }
        }
    }
}
