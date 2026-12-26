// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
import UserNotifications

/// Rappels de programmes (choisis le 2026-12-11) : une notification 5 minutes avant le début,
/// avec un bouton « Regarder » qui ouvre la chaîne. Le système garde les rappels lui-même :
/// rien dans la base, rien sur un serveur.
@MainActor @Observable
final class Rappels: NSObject, UNUserNotificationCenterDelegate {
    static let partage = Rappels()
    static let avance: Int64 = 5 * 60
    private static let categorie = "rappel"
    private static let regarder = "regarder"

    /// Rappels en attente (identifiants « rappel|chaîne|début »).
    private(set) var enAttente: Set<String> = []
    /// Ouvre la chaîne demandée depuis une notification.
    @ObservationIgnored var ouvrir: ((String) -> Void)?

    /// À appeler une fois au lancement : la notification ouvre la chaîne, même app ouverte.
    func installer() {
        let centre = UNUserNotificationCenter.current()
        centre.delegate = self
        let action = UNNotificationAction(identifier: Self.regarder, title: String(localized: "Regarder"), options: [.foreground])
        centre.setNotificationCategories([UNNotificationCategory(identifier: Self.categorie, actions: [action], intentIdentifiers: [])])
        Task { await relire() }
    }

    nonisolated static func identifiant(chaine: String, debut: Int64) -> String { "rappel|\(chaine)|\(debut)" }

    nonisolated static func chaine(de identifiant: String) -> String? {
        let morceaux = identifiant.split(separator: "|", maxSplits: 2)
        return morceaux.count == 3 && morceaux[0] == "rappel" ? String(morceaux[1]) : nil
    }

    func estProgramme(_ p: ProgrammeTv, chaine: String) -> Bool {
        enAttente.contains(Self.identifiant(chaine: chaine, debut: p.debut))
    }

    /// Programme un rappel, ou l'annule s'il existe déjà. Renvoie un message en cas d'échec.
    func basculer(_ p: ProgrammeTv, chaine: ChaineListe) async -> String? {
        let id = Self.identifiant(chaine: chaine.id, debut: p.debut)
        let centre = UNUserNotificationCenter.current()
        if enAttente.contains(id) {
            centre.removePendingNotificationRequests(withIdentifiers: [id])
            await relire()
            return nil
        }
        let attente = p.debut - Self.avance - GuideTV.maintenant()
        if let refus = Self.refus(attente: attente, dejaPoses: enAttente.count) { return refus }
        guard (try? await centre.requestAuthorization(options: [.alert, .sound])) == true else {
            return String(localized: "Notifications refusées : autorisez Téloche dans les Réglages du système.")
        }
        let contenu = UNMutableNotificationContent()
        contenu.title = String(localized: "Dans 5 minutes sur \(chaine.nom)")
        contenu.body = String(localized: "\(p.titre), à \(GuideTV.heure(p.debut))")
        contenu.sound = .default
        contenu.categoryIdentifier = Self.categorie
        let declencheur = UNTimeIntervalNotificationTrigger(timeInterval: TimeInterval(attente), repeats: false)
        do {
            try await centre.add(UNNotificationRequest(identifier: id, content: contenu, trigger: declencheur))
        } catch {
            return String(localized: "Rappel impossible : \(error.localizedDescription)")
        }
        await relire()
        return nil
    }

    /// Au-delà de 64 rappels, le système en abandonne sans prévenir : on refuse le suivant en le disant.
    nonisolated static func refus(attente: Int64, dejaPoses: Int) -> String? {
        if attente <= 0 { return String(localized: "Ce programme commence dans moins de 5 minutes.") }
        if dejaPoses >= 64 { return String(localized: "64 rappels sont déjà posés, c'est le maximum du système. Retirez-en un pour ajouter celui-ci.") }
        return nil
    }

    private func relire() async {
        let demandes = await UNUserNotificationCenter.current().pendingNotificationRequests()
        enAttente = Set(demandes.map(\.identifier).filter { Self.chaine(de: $0) != nil })
    }

    nonisolated func userNotificationCenter(_ centre: UNUserNotificationCenter, willPresent notification: UNNotification) async
        -> UNNotificationPresentationOptions {
        [.banner, .sound]
    }

    nonisolated func userNotificationCenter(_ centre: UNUserNotificationCenter, didReceive reponse: UNNotificationResponse) async {
        guard reponse.actionIdentifier != UNNotificationDismissActionIdentifier,
              let chaine = Self.chaine(de: reponse.notification.request.identifier) else { return }
        await MainActor.run {
            ouvrir?(chaine)
            Task { await relire() }
        }
    }
}
