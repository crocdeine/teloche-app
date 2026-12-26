// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
import Observation

/// Guide TV : le cœur télécharge et rattache, ici on garde ce qu'on affiche
/// (programme en cours et suivant de chaque chaîne) et on lit les identifiants dans le Trousseau.
@MainActor @Observable
final class GuideTV {
    private let modele: Modele
    private(set) var guides: [Guide] = []
    private(set) var sansProgramme: UInt32?
    /// Programme en cours et suivant, par chaîne.
    private(set) var enCours: [String: EnCoursEtSuivant] = [:]
    private(set) var actualisation = false
    /// Guide et étape en cours, relus deux fois par seconde pendant une actualisation.
    private(set) var etape: AvancementGuide?
    /// Bilan ou erreur de la dernière actualisation, jamais d'adresse ni d'identifiant.
    var message: String?

    init(modele: Modele) {
        self.modele = modele
        recharger()
    }

    static func maintenant() -> Int64 { Int64(Date().timeIntervalSince1970) }

    func recharger() {
        guides = modele.faire { try modele.coeur.guides() } ?? []
        enCours = Dictionary(
            ((modele.faire { try modele.coeur.enCoursEtSuivant(chaines: modele.chaines.map(\.id), maintenant: Self.maintenant()) }) ?? [])
                .map { ($0.chaine, $0) },
            uniquingKeysWith: { a, _ in a })
    }

    /// Dernier essai de chaque guide, pour espacer ceux qui échouent (oublié à la fermeture de l'app).
    @ObservationIgnored private var essais: [Int64: Date] = [:]

    /// Télécharge les guides `seulement` (tous si absent), un par un ; un guide en échec n'arrête pas les autres.
    func actualiser(seulement: [Int64]? = nil) async {
        guard !actualisation else { return }
        for id in seulement ?? guides.map(\.id) { essais[id] = Date() }
        actualisation = true
        let suivi = Task { [weak self, coeur = modele.coeur] in
            while !Task.isCancelled {
                let etape = coeur.avancementGuides()
                if self?.etape != etape { self?.etape = etape }
                try? await Task.sleep(for: .milliseconds(500))
            }
        }
        defer { suivi.cancel(); etape = nil; actualisation = false; recharger() }
        // Identifiants absents : le cœur note l'échec du guide concerné, les autres continuent.
        let identifiants = modele.sources.compactMap { s in
            (try? modele.identifiants(de: s)).flatMap { $0 }.map { IdentifiantsSource(source: s.id, identifiants: $0) }
        }
        let externes = guides.compactMap { g in
            g.referenceTrousseau.flatMap { modele.trousseau.lireTexte(reference: $0) }.map { AdresseGuide(guide: g.id, adresse: $0) }
        }
        do {
            let r = try await modele.coeur.actualiserGuides(identifiants: identifiants, externes: externes, seulement: seulement)
            sansProgramme = r.chainesSansProgramme
            let echecs = r.guides.filter { $0.etat != "ok" }.count
            message = echecs == 0 ? nil : String(localized: "Guides en échec : \(echecs) sur \(r.guides.count). Voir Réglages > Guides TV.")
        } catch {
            message = Modele.texte(error)
        }
    }

    /// Au lancement puis toutes les 15 minutes : seulement les guides plus anciens que l'intervalle choisi.
    func actualiserSiBesoin() async {
        let coupees = Set(modele.sources.filter { !$0.active }.map(\.id))
        let ids = Self.aActualiser(guides, coupees: coupees, essais: essais, maintenant: Date(), heures: Double(modele.intervalles.guidesHeures))
        if !ids.isEmpty { await actualiser(seulement: ids) }
    }

    /// Attente avant de réessayer un guide qui vient d'échouer.
    static let attenteApresEchec: TimeInterval = 2 * 3600

    /// Guides périmés, jugés un par un : ni ceux d'une source coupée, ni ceux essayés il y a peu.
    static func aActualiser(_ guides: [Guide], coupees: Set<Int64>, essais: [Int64: Date], maintenant: Date, heures: Double) -> [Int64] {
        guides.filter { g in
            perime(g.derniereMaj, maintenant: maintenant, heures: heures)
                && !(g.source.map(coupees.contains) ?? false)
                && essais[g.id].map { maintenant.timeIntervalSince($0) >= attenteApresEchec } ?? true
        }.map(\.id)
    }

    /// `derniere_maj` de la base (« AAAA-MM-JJ hh:mm:ss » UTC) : absente ou plus vieille que `heures`
    /// (0 : à la main seulement, sauf un guide jamais téléchargé).
    static func perime(_ maj: String?, maintenant: Date, heures: Double = 24) -> Bool {
        guard let date = Modele.date(utc: maj) else { return true }
        return heures > 0 && maintenant.timeIntervalSince(date) > heures * 3600
    }

    /// L'adresse entière va au Trousseau ; le cœur ne garde qu'une forme masquée pour l'affichage.
    func ajouterExterne(adresse: String) async {
        guard let adresse = AjoutSource.adresseWeb(adresse) else {
            message = String(localized: "Adresse de guide invalide : elle doit commencer par http:// ou https://.")
            return
        }
        let reference = UUID().uuidString
        modele.faire {
            try modele.trousseau.enregistrer(texte: adresse, reference: reference)
            _ = try modele.coeur.ajouterGuideExterne(referenceTrousseau: reference, adresseMasquee: Self.affichage(adresse))
        }
        recharger()
        await actualiser()
    }

    /// Ce qu'on montre d'une adresse de guide : serveur et nom du fichier seulement. Les identifiants
    /// peuvent être dans la requête, devant le serveur (`u:p@`) ou dans le chemin : rien de tout ça.
    static func affichage(_ adresse: String) -> String {
        guard let c = URLComponents(string: adresse), let hote = c.host else { return String(localized: "Guide externe") }
        return "\(hote) · \(c.path.split(separator: "/").last.map(String.init) ?? "")"
    }

    func retirer(_ guide: Guide) {
        modele.faire { try modele.coeur.retirerGuideExterne(guide: guide.id) }
        if let reference = guide.referenceTrousseau { modele.trousseau.supprimer(reference: reference) }
        recharger()
    }

    func decaler(_ guide: Guide, minutes: Int32) {
        modele.faire { try modele.coeur.decalerGuide(guide: guide.id, minutes: minutes) }
        recharger()
    }

    func deplacer(depuis: IndexSet, vers: Int) {
        var ordre = guides.map(\.id)
        ordre.move(fromOffsets: depuis, toOffset: vers)
        modele.faire { try modele.coeur.ordonnerGuides(ordre: ordre) }
        recharger()
    }

    /// Le rattrapage étend le passé sans réduire les jours à venir.
    func programmes(_ chaine: String, jours: Int64 = 7, passe: Int64 = 0) -> [ProgrammeTv] {
        let maintenant = Self.maintenant()
        let debut = maintenant - max(3 * 3600, passe * 86_400)
        let fin = maintenant + jours * 86_400
        return modele.faire { try modele.coeur.programmes(chaine: chaine, depuis: debut, jusqua: fin) } ?? []
    }

    // MARK: Affichage

    /// « Guide TV · Ma source », ou « Guide TV » entre deux guides.
    var titreEtape: String { Self.titre(etape, guides: guides) }

    static func titre(_ etape: AvancementGuide?, guides: [Guide]) -> String {
        guard let nom = guides.first(where: { $0.id == etape?.guide })?.nom else { return String(localized: "Guide TV") }
        return String(localized: "Guide TV · \(nom)")
    }

    /// « 20:45 » (« 8:45 PM » selon l'appareil) dans son fuseau (stockage en UTC).
    static func heure(_ secondes: Int64, fuseau: TimeZone = .current) -> String {
        let f = DateFormatter()
        f.timeZone = fuseau
        f.setLocalizedDateFormatFromTemplate("jmm")
        return f.string(from: Date(timeIntervalSince1970: TimeInterval(secondes)))
    }

    static func plage(_ p: ProgrammeTv, fuseau: TimeZone = .current) -> String {
        "\(heure(p.debut, fuseau: fuseau)) – \(heure(p.fin, fuseau: fuseau))"
    }

    /// Part écoulée du programme, entre 0 et 1.
    static func avancement(_ p: ProgrammeTv, maintenant: Int64 = maintenant()) -> Double {
        guard p.fin > p.debut else { return 0 }
        return min(1, max(0, Double(maintenant - p.debut) / Double(p.fin - p.debut)))
    }
}
