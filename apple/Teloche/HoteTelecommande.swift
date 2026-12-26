// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(macOS)
import Foundation
import Network
import Observation

@MainActor @Observable
final class HoteTelecommande {
    enum Etat { case arrete, demarrage, disponible, demande, enregistrement, associe }

    private(set) var etat = Etat.arrete
    private(set) var code: String?
    private(set) var iphoneMemorise = false
    private(set) var message: String?
    @ObservationIgnored private let trousseau: TrousseauJumelage
    @ObservationIgnored private var annonce: NWListener?
    @ObservationIgnored private var publication: AnnonceTelecommande?
    @ObservationIgnored private var canal: CanalTelecommande<ReponseTelecommande, DemandeTelecommande>?
    @ObservationIgnored private var lecture = LectureDistante(etat: .indisponible, chaine: nil)
    @ObservationIgnored private var favoris: [FavoriDistant] = []
    @ObservationIgnored private var commander: ((CommandeTelecommande) -> Void)?

    init(trousseau: TrousseauJumelage = TrousseauJumelage()) {
        self.trousseau = trousseau
    }

    /// Lu à l'ouverture de la page, hors du fil de l'écran, jamais au lancement : tant que macOS attend
    /// une réponse sur le Trousseau, l'app restait figée sans fenêtre.
    func verifierJumelage() async {
        let trousseau = trousseau
        // Trousseau illisible : on laisse proposer « Oublier cet iPhone ».
        iphoneMemorise = await Task.detached { do { return try trousseau.lire() != nil } catch { return true } }.value
    }

    var portLocal: NWEndpoint.Port? { annonce?.port }

    var codeQR: CodeQRJumelage? {
        guard let code, let id = publication?.id else { return nil }
        return CodeQRJumelage(id: id, code: code)
    }

    func demarrer(commander: @escaping (CommandeTelecommande) -> Void) {
        guard etat == .arrete else { return }
        self.commander = commander
        message = nil
        etat = .demarrage
        do {
            let jumelage = try trousseau.lire()
            iphoneMemorise = jumelage != nil
            if let jumelage {
                try publier(.init(id: jumelage.id, demandeCode: false), cle: jumelage.cle)
            } else {
                try publierCode()
            }
        } catch {
            arreter()
            message = String(localized: "La télécommande n’a pas pu démarrer. Vérifiez le réseau local et le Trousseau.")
        }
    }

    private func publierCode() throws {
        let code = TelecommandeReseau.nouveauCode()
        try publier(.init(id: UUID(), demandeCode: true), cle: Data(code.utf8))
        self.code = code
    }

    private func publier(_ publication: AnnonceTelecommande, cle: Data) throws {
        let annonce = try NWListener(using: TelecommandeReseau.parametres(cle: cle))
        retirerAnnonce()
        self.annonce = annonce
        self.publication = publication
        annonce.service = NWListener.Service(name: nil, type: TelecommandeReseau.service, domain: nil, txtRecord: publication.texte)
        annonce.stateUpdateHandler = { [weak self, weak annonce] etat in
            MainActor.assumeIsolated {
                guard let self, self.annonce === annonce else { return }
                switch etat {
                case .ready:
                    if self.etat == .demarrage { self.etat = .disponible }
                    self.message = nil
                case .waiting:
                    self.message = String(localized: "En attente du réseau local. Vérifiez son autorisation dans Réglages Système.")
                case .failed, .cancelled:
                    self.arreter()
                    self.message = String(localized: "La télécommande n’a pas pu démarrer sur le réseau local.")
                default: break
                }
            }
        }
        annonce.newConnectionHandler = { [weak self, weak annonce] connexion in
            MainActor.assumeIsolated {
                guard let self, self.annonce === annonce else { connexion.cancel(); return }
                self.accueillir(connexion, demandeCode: publication.demandeCode)
            }
        }
        annonce.start(queue: .main)
    }

    private func accueillir(_ connexion: NWConnection, demandeCode: Bool) {
        guard canal == nil else { connexion.cancel(); return }
        let canal = CanalTelecommande<ReponseTelecommande, DemandeTelecommande>(
            connexion, receptionMax: TelecommandeReseau.tailleDemande
        )
        self.canal = canal
        canal.quandPret = { [weak self] in
            guard let self else { return }
            if demandeCode { self.etat = .demande }
            else { self.confirmerConnexion() }
        }
        canal.recevoir = { [weak self] demande in self?.traiter(demande) == true }
        canal.quandFerme = { [weak self] in
            self?.canal = nil
            self?.etat = .disponible
        }
        canal.demarrer()
    }

    private func traiter(_ demande: DemandeTelecommande) -> Bool {
        switch demande {
        case .jumelage(let cle):
            guard etat == .enregistrement, let id = publication?.id,
                  cle.count == JumelageTelecommande.tailleCle else { return false }
            do {
                try trousseau.enregistrer(.init(id: id, cle: cle))
                iphoneMemorise = true
                try publier(.init(id: id, demandeCode: false), cle: cle)
                code = nil
                confirmerConnexion()
            } catch {
                arreter()
                message = String(localized: "Le jumelage n’a pas pu être terminé. Réactivez la télécommande pour réessayer.")
            }
            return true
        case .commande(let commande):
            guard etat == .associe else { return false }
            if case .favori(let id) = commande, !favoris.contains(where: { $0.id == id }) { return true }
            commander?(commande)
            return true
        }
    }

    private func confirmerConnexion() {
        etat = .associe
        canal?.envoyer(.lecture(lecture))
        canal?.envoyer(.favoris(favoris))
    }

    func autoriser() {
        guard etat == .demande, let id = publication?.id else { return }
        etat = .enregistrement
        canal?.envoyer(.autorisation(id))
    }

    func refuser() { canal?.fermer() }

    func actualiser(lecture: LectureDistante) {
        guard lecture != self.lecture else { return }
        self.lecture = lecture
        if etat == .associe { canal?.envoyer(.lecture(lecture)) }
    }

    func actualiser(favoris: [FavoriDistant]) {
        guard favoris != self.favoris else { return }
        self.favoris = favoris
        if etat == .associe { canal?.envoyer(.favoris(favoris)) }
    }

    func oublier() {
        let commandes = commander
        arreter()
        do {
            try trousseau.effacer()
            iphoneMemorise = false
            if let commandes { demarrer(commander: commandes) }
        } catch {
            message = String(localized: "Le Mac n’a pas pu supprimer le jumelage du Trousseau. Réessayez.")
        }
    }

    private func retirerAnnonce() {
        annonce?.stateUpdateHandler = nil
        annonce?.newConnectionHandler = nil
        annonce?.cancel()
        annonce = nil
        publication = nil
    }

    func arreter() {
        retirerAnnonce()
        canal?.quandFerme = nil
        canal?.fermer()
        canal = nil
        code = nil
        commander = nil
        message = nil
        etat = .arrete
    }
}
#endif
