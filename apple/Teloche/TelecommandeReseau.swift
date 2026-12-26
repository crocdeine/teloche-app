// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
import Network
import Security

enum CommandeTelecommande: Codable, Equatable {
    case lecture, pause, precedente, suivante
    case favori(String)
}

enum EtatLecteurDistant: String, Codable {
    case indisponible, lecture, pause

    init(_ etat: EtatLecture) {
        switch etat {
        case .lecture: self = .lecture
        case .pause: self = .pause
        default: self = .indisponible
        }
    }
}

struct LectureDistante: Codable, Equatable {
    let etat: EtatLecteurDistant
    let chaine: String?
}

struct FavoriDistant: Codable, Equatable, Identifiable {
    let id: String
    let nom: String
}

enum DemandeTelecommande: Codable {
    case jumelage(Data)
    case commande(CommandeTelecommande)
}

enum ReponseTelecommande: Codable, Equatable {
    case autorisation(UUID)
    case favoris([FavoriDistant])
    case lecture(LectureDistante)
}

struct AnnonceTelecommande: Hashable {
    let id: UUID
    let demandeCode: Bool

    init(id: UUID, demandeCode: Bool) {
        self.id = id
        self.demandeCode = demandeCode
    }

    init?(_ texte: NWTXTRecord) {
        guard texte["version"] == "2",
              let identifiant = texte["id"].flatMap(UUID.init(uuidString:)),
              let code = texte["code"], code == "1" || code == "0" else { return nil }
        self.init(id: identifiant, demandeCode: code == "1")
    }

    var texte: NWTXTRecord {
        NWTXTRecord(["version": "2", "id": id.uuidString, "code": demandeCode ? "1" : "0"])
    }
}

enum TelecommandeReseau {
    static let service = "_teloche-remote._tcp"
    static let tailleDemande = 4 * 1024
    static let tailleReponse = 4 * 1024 * 1024
    private static let alphabet = Array("23456789ABCDEFGHJKLMNPQRSTUVWXYZ")
    private static let longueurCode = 16

    static func nouveauCode() -> String {
        var hasard = SystemRandomNumberGenerator()
        return String((0..<longueurCode).map { _ in alphabet[Int.random(in: 0..<alphabet.count, using: &hasard)] })
    }

    static func normaliser(_ texte: String) -> String? {
        let code = texte.filter { !$0.isWhitespace && $0 != "-" }.uppercased()
        guard code.count == longueurCode, code.allSatisfy(alphabet.contains) else { return nil }
        return code
    }

    static func parametres(cle: Data) -> NWParameters {
        let tls = NWProtocolTLS.Options()
        let options = tls.securityProtocolOptions
        // Network prend en charge les clés prépartagées avec TLS 1.2 sur TCP.
        sec_protocol_options_set_min_tls_protocol_version(options, .TLSv12)
        sec_protocol_options_set_max_tls_protocol_version(options, .TLSv12)
        sec_protocol_options_set_tls_resumption_enabled(options, false)
        sec_protocol_options_set_tls_tickets_enabled(options, false)
        let suitePSK = tls_ciphersuite_t(rawValue: UInt16(TLS_PSK_WITH_AES_128_GCM_SHA256))!
        sec_protocol_options_append_tls_ciphersuite(options, suitePSK)
        let secret = cle.withUnsafeBytes { DispatchData(bytes: $0) }
        let identite = Data("teloche-remote-v2".utf8).withUnsafeBytes { DispatchData(bytes: $0) }
        sec_protocol_options_add_pre_shared_key(options, secret as __DispatchData, identite as __DispatchData)
        return NWParameters(tls: tls, tcp: NWProtocolTCP.Options())
    }
}

/// Chaque message JSON est précédé de sa taille sur quatre octets en ordre réseau.
@MainActor
final class CanalTelecommande<Emission: Encodable, Reception: Decodable> {
    private let connexion: NWConnection
    private let receptionMax: Int
    private var delai: Task<Void, Never>?
    private var ferme = false
    private var pret = false
    var quandPret: (() -> Void)?
    var quandFerme: (() -> Void)?
    var recevoir: ((Reception) -> Bool)?

    init(_ connexion: NWConnection, receptionMax: Int) {
        self.connexion = connexion
        self.receptionMax = receptionMax
    }

    func demarrer() {
        connexion.stateUpdateHandler = { [weak self] etat in
            MainActor.assumeIsolated { self?.changerEtat(etat) }
        }
        connexion.start(queue: .main)
        delai = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(10)) } catch { return }
            self?.fermer()
        }
    }

    private func changerEtat(_ etat: NWConnection.State) {
        guard !ferme else { return }
        switch etat {
        case .ready:
            guard !pret else { return }
            pret = true
            delai?.cancel()
            delai = nil
            quandPret?()
            lireMessage()
        case .waiting, .failed, .cancelled: fermer()
        default: break
        }
    }

    func envoyer(_ message: Emission) {
        guard pret, !ferme else { return }
        guard let donnees = try? JSONEncoder().encode(message),
              donnees.count <= TelecommandeReseau.tailleReponse else { fermer(); return }
        var taille = UInt32(donnees.count).bigEndian
        var messageComplet = withUnsafeBytes(of: &taille) { Data($0) }
        messageComplet.append(donnees)
        connexion.send(content: messageComplet, completion: .contentProcessed { [weak self] erreur in
            MainActor.assumeIsolated { if erreur != nil { self?.fermer() } }
        })
    }

    private func lireMessage() {
        lire(taille: 4) { [weak self] entete in
            guard let self else { return }
            let taille = entete.reduce(0) { ($0 << 8) | Int($1) }
            guard (1...self.receptionMax).contains(taille) else { self.fermer(); return }
            self.lire(taille: taille) { [weak self] donnees in
                guard let self else { return }
                guard let message = try? JSONDecoder().decode(Reception.self, from: donnees),
                      self.recevoir?(message) == true else { self.fermer(); return }
                self.lireMessage()
            }
        }
    }

    private func lire(taille: Int, apres: @escaping @MainActor @Sendable (Data) -> Void) {
        guard !ferme else { return }
        connexion.receive(minimumIncompleteLength: taille, maximumLength: taille) { [weak self] donnees, _, fin, erreur in
            MainActor.assumeIsolated {
                guard let self, !self.ferme else { return }
                guard erreur == nil, !fin, let donnees, donnees.count == taille else { self.fermer(); return }
                apres(donnees)
            }
        }
    }

    func fermer() {
        guard !ferme else { return }
        ferme = true
        delai?.cancel()
        delai = nil
        connexion.stateUpdateHandler = nil
        connexion.cancel()
        quandFerme?()
    }
}
