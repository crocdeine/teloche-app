// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
import Security

/// Identifiants des sources, rangés dans le Trousseau de l'appareil : jamais dans la base.
struct Trousseau {
    var service = "io.github.crocdeine.teloche"

    struct Echec: Error { let statut: OSStatus }

    #if os(macOS)
    /// Le trousseau protégé exige une signature liée à un compte développeur. L'app du .dmg n'en a pas :
    /// elle range ses clés dans le trousseau de session, chiffré lui aussi par le mot de passe du Mac.
    private static let protege: Bool = {
        guard let tache = SecTaskCreateFromSelf(nil) else { return false }
        return SecTaskCopyValueForEntitlement(tache, "com.apple.application-identifier" as CFString, nil) != nil
    }()
    #endif

    private func requete(_ reference: String) -> [String: Any] {
        var q: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: reference
        ]
        if reference.hasPrefix("m3u-") {
            q[kSecAttrSynchronizable as String] = false
            #if os(macOS)
            // Le trousseau historique du Mac n’applique pas les classes de protection iOS.
            q[kSecUseDataProtectionKeychain as String] = Self.protege
            #endif
        }
        return q
    }

    /// Enregistre ou remplace les identifiants rangés sous `reference`.
    func enregistrer(_ identifiants: Identifiants, reference: String) throws {
        let donnees = try JSONEncoder().encode([identifiants.utilisateur, identifiants.motDePasse])
        try enregistrer(donnees, reference: reference)
    }

    func enregistrer(_ donnees: Data, reference: String) throws {
        let q = requete(reference)
        var ajout = q
        ajout[kSecValueData as String] = donnees
        ajout[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        var statut = SecItemAdd(ajout as CFDictionary, nil)
        if statut == errSecDuplicateItem {
            let valeurs = [kSecValueData as String: donnees]
            statut = SecItemUpdate(q as CFDictionary, valeurs as CFDictionary)
        }
        guard statut == errSecSuccess else { throw Echec(statut: statut) }
    }

    func lire(reference: String) -> Identifiants? {
        guard let donnees = try? lireDonnees(reference: reference),
              let deux = try? JSONDecoder().decode([String].self, from: donnees), deux.count == 2
        else { return nil }
        return Identifiants(utilisateur: deux[0], motDePasse: deux[1])
    }

    func lireDonnees(reference: String) throws -> Data? {
        var q = requete(reference)
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var resultat: CFTypeRef?
        let statut = SecItemCopyMatching(q as CFDictionary, &resultat)
        if statut == errSecItemNotFound { return nil }
        guard statut == errSecSuccess else { throw Echec(statut: statut) }
        return resultat as? Data
    }

    /// Texte secret seul (adresse complète d'un guide externe, qui peut contenir des identifiants).
    func enregistrer(texte: String, reference: String) throws {
        try enregistrer(Identifiants(utilisateur: "", motDePasse: texte), reference: reference)
    }

    func lireTexte(reference: String) -> String? {
        lire(reference: reference)?.motDePasse
    }

    func supprimer(reference: String) {
        try? effacer(reference: reference)
    }

    func effacer(reference: String) throws {
        let statut = SecItemDelete(requete(reference) as CFDictionary)
        guard statut == errSecSuccess || statut == errSecItemNotFound else { throw Echec(statut: statut) }
    }
}
