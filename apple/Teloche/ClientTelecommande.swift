// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(iOS)
import Foundation
import Network
import Observation

@MainActor @Observable
final class ClientTelecommande {
    struct Mac: Identifiable, Hashable {
        let point: NWEndpoint
        let nom: String
        let annonce: AnnonceTelecommande
        var id: NWEndpoint { point }
    }

    enum Etat { case recherche, connexion, autorisation, associe }

    private(set) var etat = Etat.recherche
    private(set) var macs: [Mac] = []
    private(set) var mac: Mac?
    private(set) var lecture = LectureDistante(etat: .indisponible, chaine: nil)
    private(set) var favoris: [FavoriDistant] = []
    private(set) var message: String?
    @ObservationIgnored private let trousseau = TrousseauJumelage()
    @ObservationIgnored private var navigateur: NWBrowser?
    @ObservationIgnored private var canal: CanalTelecommande<DemandeTelecommande, ReponseTelecommande>?
    @ObservationIgnored private var jumelage: JumelageTelecommande?
    @ObservationIgnored private var tentativeAutomatique = false
    @ObservationIgnored private var autorisationRecue = false
    private static let attenteReseau = String(localized: "Réseau local indisponible. Vérifiez le Wi-Fi et l’autorisation dans Réglages.")

    func chercher() {
        guard navigateur == nil else { return }
        do { jumelage = try trousseau.lire() }
        catch { message = String(localized: "L’iPhone n’a pas pu lire le jumelage dans le Trousseau.") }

        let parametres = NWParameters.tcp
        parametres.requiredInterfaceType = .wifi
        let navigateur = NWBrowser(for: .bonjourWithTXTRecord(type: TelecommandeReseau.service, domain: nil), using: parametres)
        self.navigateur = navigateur
        navigateur.browseResultsChangedHandler = { [weak self, weak navigateur] resultats, _ in
            MainActor.assumeIsolated {
                guard let self, self.navigateur === navigateur else { return }
                self.macs = resultats.compactMap { resultat in
                    guard case let .service(nom, _, _, _) = resultat.endpoint,
                          case let .bonjour(texte) = resultat.metadata,
                          let annonce = AnnonceTelecommande(texte) else { return nil }
                    return Mac(point: resultat.endpoint, nom: String(nom.prefix(80)), annonce: annonce)
                }.sorted { $0.nom.localizedStandardCompare($1.nom) == .orderedAscending }
                self.reconnecterSiPossible()
            }
        }
        navigateur.stateUpdateHandler = { [weak self, weak navigateur] etat in
            MainActor.assumeIsolated {
                guard let self, self.navigateur === navigateur else { return }
                switch etat {
                case .waiting:
                    self.message = Self.attenteReseau
                case .ready:
                    if self.message == Self.attenteReseau { self.message = nil }
                    self.reconnecterSiPossible()
                case .failed, .cancelled:
                    self.navigateur = nil
                    self.macs = []
                    self.message = String(localized: "La recherche des Mac a été interrompue.")
                default: break
                }
            }
        }
        navigateur.start(queue: .main)
    }

    func connait(_ mac: Mac) -> Bool {
        !mac.annonce.demandeCode && jumelage?.id == mac.annonce.id
    }

    private func reconnecterSiPossible() {
        guard let mac = macs.first(where: { connait($0) }) else {
            tentativeAutomatique = false
            return
        }
        guard etat == .recherche, !tentativeAutomatique else { return }
        reconnecter(mac)
    }

    func reconnecter(_ mac: Mac) {
        guard etat == .recherche, connait(mac), let jumelage else { return }
        tentativeAutomatique = true
        connecter(mac, cle: jumelage.cle)
    }

    func connecter(_ mac: Mac, code: String) {
        guard etat == .recherche, mac.annonce.demandeCode,
              let code = TelecommandeReseau.normaliser(code) else { return }
        connecter(mac, cle: Data(code.utf8))
    }

    func connecter(codeQR: CodeQRJumelage) {
        guard let mac = macs.first(where: { $0.annonce.id == codeQR.id && $0.annonce.demandeCode }) else {
            message = String(localized: "Mac introuvable pour ce QR code. Vérifiez le Wi-Fi et scannez le code actuellement affiché.")
            return
        }
        connecter(mac, code: codeQR.code)
    }

    private func connecter(_ mac: Mac, cle: Data) {
        let parametres = TelecommandeReseau.parametres(cle: cle)
        parametres.requiredInterfaceType = .wifi
        let canal = CanalTelecommande<DemandeTelecommande, ReponseTelecommande>(
            NWConnection(to: mac.point, using: parametres), receptionMax: TelecommandeReseau.tailleReponse
        )
        self.mac = mac
        self.canal = canal
        message = nil
        etat = .connexion
        canal.quandPret = { [weak self] in
            if mac.annonce.demandeCode { self?.etat = .autorisation }
        }
        canal.recevoir = { [weak self] reponse in self?.traiter(reponse) == true }
        canal.quandFerme = { [weak self] in
            guard let self else { return }
            if self.message == nil {
                self.message = self.etat == .connexion && mac.annonce.demandeCode
                    ? String(localized: "Connexion impossible. Vérifiez le code affiché sur le Mac.")
                    : String(localized: "Connexion interrompue.")
            }
            self.revenirALaRecherche()
        }
        canal.demarrer()
    }

    private func traiter(_ reponse: ReponseTelecommande) -> Bool {
        switch reponse {
        case .autorisation(let id):
            guard let mac, mac.annonce.demandeCode, mac.annonce.id == id,
                  etat == .autorisation, !autorisationRecue else { return false }
            let jumelage = JumelageTelecommande.nouveau(id: id)
            do { try trousseau.enregistrer(jumelage) }
            catch {
                message = String(localized: "L’iPhone n’a pas pu enregistrer le jumelage dans le Trousseau.")
                return false
            }
            self.jumelage = jumelage
            autorisationRecue = true
            tentativeAutomatique = true
            canal?.envoyer(.jumelage(jumelage.cle))
        case .lecture(let lecture):
            guard mac?.annonce.demandeCode == false || autorisationRecue else { return false }
            self.lecture = lecture
            etat = .associe
        case .favoris(let favoris):
            guard etat == .associe else { return false }
            self.favoris = favoris
        }
        return true
    }

    func envoyer(_ commande: CommandeTelecommande) {
        guard etat == .associe else { return }
        canal?.envoyer(.commande(commande))
    }

    func deconnecter() {
        canal?.quandFerme = nil
        canal?.fermer()
        message = nil
        revenirALaRecherche()
    }

    private func revenirALaRecherche() {
        canal = nil
        mac = nil
        favoris = []
        lecture = .init(etat: .indisponible, chaine: nil)
        autorisationRecue = false
        etat = .recherche
    }

    func arreter() {
        deconnecter()
        arreterRecherche()
        jumelage = nil
        tentativeAutomatique = false
    }

    func relancerRecherche() {
        arreterRecherche()
        message = nil
        tentativeAutomatique = false
        chercher()
    }

    private func arreterRecherche() {
        navigateur?.stateUpdateHandler = nil
        navigateur?.browseResultsChangedHandler = nil
        navigateur?.cancel()
        navigateur = nil
        macs = []
    }
}
#endif
