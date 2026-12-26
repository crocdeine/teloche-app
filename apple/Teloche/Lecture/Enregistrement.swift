// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Darwin
import Foundation
import SwiftUI

/// Enregistrement de la chaîne regardée (choisi le 2026-12-11), dans un dossier choisi dans les
/// Réglages (disque externe possible). Même connexion que la lecture : aucune place en plus.
/// VLC écrit d'abord dans un sous-dossier caché (son nom de fichier peut reprendre l'adresse du
/// flux) ; à l'arrêt, le fichier est renommé « Chaîne AAAA-MM-JJ HHhMM.ts ».
@MainActor @Observable
final class Enregistrement {
    private static let cle = "dossierEnregistrements"
    /// Début de l'enregistrement en cours.
    private(set) var depuis: Date?
    private(set) var dossier: URL? = Enregistrement.lireDossier()
    @ObservationIgnored private var enCours: (temporaire: URL, nom: String, acces: URL)?
    nonisolated private static let prefixe = ".teloche-en-cours-"

    private let signaler: (String) -> Void
    private static let avertissement = String(localized: "Rangement des enregistrements incomplet. Vérifiez l’accès au dossier et l’espace libre, puis relancez Téloche pour réessayer.")

    /// Au lancement : range ce qu'un plantage ou un arrêt brutal a laissé dans un dossier caché.
    init(signaler: @escaping (String) -> Void) {
        self.signaler = signaler
        guard let dossier else { return }
        let acces = dossier.startAccessingSecurityScopedResource()
        defer { if acces { dossier.stopAccessingSecurityScopedResource() } }
        if !Self.recuperer(dans: dossier) { signaler(Self.avertissement) }
    }

    /// Dossier temporaire « .teloche-en-cours-<8 caractères>-<nom final> » : le nom survit à un plantage.
    nonisolated static func temporaire(dans dossier: URL, nom: String) -> URL {
        dossier.appendingPathComponent(prefixe + UUID().uuidString.prefix(8) + "-" + nom, isDirectory: true)
    }

    /// Range les enregistrements interrompus sous leur nom (« Enregistrement interrompu » s'il manque).
    nonisolated static func recuperer(dans dossier: URL) -> Bool {
        let fm = FileManager.default
        guard let contenu = try? fm.contentsOfDirectory(at: dossier, includingPropertiesForKeys: nil) else { return false }
        var complet = true
        for d in contenu where d.lastPathComponent.hasPrefix(prefixe) {
            let reste = d.lastPathComponent.dropFirst(prefixe.count)
            // Ancien format (avant le 2026-12-12) : un UUID seul, sans le nom.
            let ancien = UUID(uuidString: String(reste)) != nil
            let nom = !ancien && reste.count > 9 && reste.dropFirst(8).first == "-" ? String(reste.dropFirst(9)) : String(localized: "Enregistrement interrompu")
            if !ranger(d, nom: nom, dans: dossier) { complet = false }
        }
        return complet
    }

    /// Mémorise le dossier choisi (signet : il reste accessible après un redémarrage).
    func choisir(_ url: URL) throws {
        try Signet.enregistrer(url, cle: Self.cle)
        dossier = url
    }

    private static func lireDossier() -> URL? { Signet.lire(cle) }

    /// Dossier choisi mais absent : disque débranché, le plus souvent. Revérifié à chaque usage.
    var probleme: String? {
        if dossier == nil { dossier = Self.lireDossier() } // rebranché depuis le lancement
        guard let dossier else {
            return UserDefaults.standard.data(forKey: Self.cle) == nil ? nil : Self.debranche
        }
        let acces = dossier.startAccessingSecurityScopedResource()
        defer { if acces { dossier.stopAccessingSecurityScopedResource() } }
        return FileManager.default.fileExists(atPath: dossier.path) ? nil : Self.debranche
    }
    private static let debranche = String(localized: "Le dossier des enregistrements est introuvable. Rebranchez le disque, ou choisissez un autre dossier dans Réglages > Enregistrements.")

    /// Espace libre sur le disque du dossier, en octets.
    func espaceLibre() -> Int64? {
        guard let dossier else { return nil }
        let acces = dossier.startAccessingSecurityScopedResource()
        defer { if acces { dossier.stopAccessingSecurityScopedResource() } }
        return (try? dossier.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey]))?.volumeAvailableCapacityForImportantUsage
    }

    /// Démarre ; renvoie un message si c'est impossible.
    func demarrer(_ video: LecteurVLC, chaine: String) -> String? {
        guard depuis == nil else { return nil }
        if let probleme { return probleme }
        guard let dossier else { return String(localized: "Choisissez d'abord un dossier dans Réglages > Enregistrements.") }
        guard dossier.startAccessingSecurityScopedResource() || FileManager.default.isWritableFile(atPath: dossier.path) else {
            return String(localized: "Le dossier d'enregistrement n'est plus accessible : choisissez-le de nouveau dans les Réglages.")
        }
        let maintenant = Date()
        let nom = Self.nom(chaine: chaine, le: maintenant)
        let temporaire = Self.temporaire(dans: dossier, nom: nom)
        do {
            try FileManager.default.createDirectory(at: temporaire, withIntermediateDirectories: false)
        } catch {
            dossier.stopAccessingSecurityScopedResource()
            return String(localized: "Impossible d'écrire dans le dossier d'enregistrement.")
        }
        guard video.demarrerEnregistrement(dans: temporaire) else {
            _ = rmdir(temporaire.path)
            dossier.stopAccessingSecurityScopedResource()
            return String(localized: "Le lecteur n'a pas pu commencer l'enregistrement.")
        }
        enCours = (temporaire, nom, dossier)
        depuis = maintenant
        return nil
    }

    /// Arrête et range le fichier sous son nom définitif (VLC le ferme juste après l'arrêt).
    func arreter(_ video: LecteurVLC) {
        guard let e = enCours else { return }
        video.arreterEnregistrement()
        enCours = nil
        depuis = nil
        Task {
            try? await Task.sleep(for: .seconds(1))
            if !Self.ranger(e.temporaire, nom: e.nom, dans: e.acces) {
                signaler(Self.avertissement)
            }
            e.acces.stopAccessingSecurityScopedResource()
        }
    }

    nonisolated static func ranger(_ temporaire: URL, nom: String, dans dossier: URL) -> Bool {
        let fm = FileManager.default
        guard let fichiers = try? fm.contentsOfDirectory(at: temporaire, includingPropertiesForKeys: nil) else { return false }
        for (i, f) in fichiers.enumerated() {
            let ext = f.pathExtension.isEmpty ? "ts" : f.pathExtension
            var cible = dossier.appendingPathComponent(i == 0 ? "\(nom).\(ext)" : "\(nom) (\(i + 1)).\(ext)")
            var n = i + 2
            while fm.fileExists(atPath: cible.path) {
                cible = dossier.appendingPathComponent("\(nom) (\(n)).\(ext)")
                n += 1
            }
            do { try fm.moveItem(at: f, to: cible) }
            catch { return false }
        }
        // Suppression non récursive : un fichier arrivé après la lecture du dossier reste intact.
        return rmdir(temporaire.path) == 0
    }

    /// « TF1 2026-12-11 20h45 » ; caractères interdits dans un nom de fichier remplacés.
    nonisolated static func nom(chaine: String, le date: Date) -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "fr_FR")
        f.dateFormat = "yyyy-MM-dd HH'h'mm"
        let propre = chaine.map { "/:\\".contains($0) ? "-" : $0 }
        return "\(String(propre)) \(f.string(from: date))"
    }
}

/// Réglages > Enregistrements : dossier de destination et espace libre.
struct ReglagesEnregistrement: View {
    @Environment(SeanceLecture.self) private var seance
    @State private var choisir = false
    @State private var erreur: String?
    @State private var probleme: String?

    var body: some View {
        let e = seance.enregistrement
        Form {
            Section {
                LabeledContent("Dossier", value: e.dossier?.lastPathComponent ?? String(localized: "aucun"))
                if let libre = e.espaceLibre() {
                    LabeledContent("Espace libre", value: ByteCountFormatter.string(fromByteCount: libre, countStyle: .file))
                }
                Button("Choisir le dossier…") { choisir = true }
                if let m = erreur ?? probleme { Text(m).font(.caption).foregroundStyle(Jetons.Couleur.erreur) }
            } footer: {
                Text("Le bouton Enregistrer du lecteur enregistre la chaîne regardée jusqu'à l'arrêt ou au changement de chaîne. Compter environ 2 à 4 Go par heure en HD : un disque externe convient bien.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .onAppear { probleme = e.probleme }
        .fileImporter(isPresented: $choisir, allowedContentTypes: [.folder]) { resultat in
            do { try e.choisir(try resultat.get()); (erreur, probleme) = (nil, nil) } catch { erreur = String(localized: "Dossier refusé : \(error.localizedDescription)") }
        }
    }
}

/// Bouton du lecteur : rond rouge pendant l'enregistrement.
struct BoutonEnregistrer: View {
    @Environment(SeanceLecture.self) private var seance

    var body: some View {
        let actif = seance.enregistrement.depuis != nil
        Button(actif ? "Arrêter l'enregistrement" : "Enregistrer",
               systemImage: actif ? "stop.circle.fill" : "record.circle") { seance.basculerEnregistrement() }
            .foregroundStyle(actif ? Jetons.Couleur.erreur : Color.primary)
            .disabled(seance.variante == nil)
            .help(actif ? "Arrêter l'enregistrement" : "Enregistrer la chaîne regardée")
    }
}
