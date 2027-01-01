// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

enum ErreurLectureFavori: LocalizedError {
    case indisponible, lectureImpossible

    var errorDescription: String? {
        switch self {
        case .indisponible: String(localized: "Cette chaîne n’est plus disponible dans les favoris de cet appareil.")
        case .lectureImpossible: String(localized: "Impossible de lancer cette chaîne dans Téloche.")
        }
    }
}

/// Ce qui est en cours de lecture : chaîne, menus Qualité et Fournisseur, variante ouverte.
/// Le cœur décide quelle variante lire ; ici on ouvre, on lit et on rend les observations.
@MainActor @Observable
final class SeanceLecture {
    let modele: Modele
    let video = LecteurVLC()
    #if os(macOS)
    private(set) var lecteurMacOuvert = false { didSet { if !lecteurMacOuvert, echec { arreter() } } }
    /// Film ou épisode ouvert dans sa fenêtre ; `nil` : fenêtre fermée.
    var videoMac: VideoMac?
    /// Rend tout de suite la connexion du film, puis ferme sa fenêtre : la télé en a besoin.
    @ObservationIgnored var fermerVideoMac: (() -> Void)?
    /// Lecteur PiP : petite fenêtre toujours au premier plan.
    let pip = FenetrePiP()
    private var activiteHandoff: NSUserActivity?
    var handoffPropose: Bool { activiteHandoff != nil }
    var peutProposerHandoff: Bool {
        variante != nil && rattrapage == nil && enregistrement.depuis == nil && modele.enActualisation.isEmpty
    }
    #else
    var lecteurPleinEcran = false { didSet { if !lecteurPleinEcran, echec { arreter() } } }
    #endif
    let enregistrement: Enregistrement
    /// Mesures en arrière-plan ; suspendues à chaque ouverture pour garder la connexion à la lecture.
    let mesures: FileMesures
    private(set) var chaine: ChaineListe?
    private(set) var variantes: [VarianteLecture] = []
    private(set) var menus: Menus?
    /// Choix des menus ; `nil` = Auto.
    private(set) var qualite: Qualite?
    private(set) var source: Int64?
    private(set) var variante: Int64?
    /// Programme passé en cours de lecture (rattrapage) : ni mesure, ni secours automatique.
    private(set) var rattrapage: ProgrammeTv?
    /// Bandeau discret affiché quelques secondes (« Source 2, FHD »).
    private(set) var bandeau: String?
    /// Appareil hors ligne : la chaîne attend le retour du réseau, rien n'est noté contre ses flux.
    private(set) var attendReseau = false
    /// Aucun flux ne marche : le lecteur reste à l'écran, sans connexion, et propose de recommencer.
    private(set) var echec = false
    var peutChangerDeFlux: Bool { echec ? variantes.count > 1 : variante != nil && rattrapage == nil }
    @ObservationIgnored var reseau: () async -> Bool = SecoursVideo.reseau
    @ObservationIgnored var retourReseau: () async -> Void = SecoursVideo.retourReseau
    @ObservationIgnored private var verification: Task<Void, Never>?
    @ObservationIgnored private var lecture: Lecture?
    @ObservationIgnored private var effacerBandeau: Task<Void, Never>?
    @ObservationIgnored private var chaineHandoffEnAttente: String?
    /// Variantes déjà tombées pour cette chaîne : une seule tentative chacune.
    @ObservationIgnored private var essayees: [Int64] = []
    /// Dernier flux rouvert après une coupure, et quand : un seul nouvel essai toutes les 5 minutes.
    @ObservationIgnored private var reprise: (variante: Int64, le: ContinuousClock.Instant)?
    /// Flux quitté pour un écran noir : il avait encore une image, on y revient si aucun autre ne marche.
    @ObservationIgnored private var quitteNoir: Int64?
    /// Flux quittés avec le bouton « Autre flux » (à part : ce ne sont pas des pannes).
    @ObservationIgnored private var quittes: [Int64] = []

    init(modele: Modele) {
        self.modele = modele
        enregistrement = Enregistrement { modele.message = $0 }
        mesures = FileMesures(modele: modele)
        mesures.surMesure = { [weak self] in self?.rafraichir() }
        video.surObservation = { [weak self] in self?.observation($0) }
        video.surPanne = { [weak self] in self?.panne($0) }
        video.surGene = { [weak self] in self?.noter("gêne", ["raison": $0 ?? "fin de la gêne"]) }
    }

    var varianteCourante: VarianteLecture? { variantes.first { $0.id == variante } }

    /// « · Instable » ou « · Écran noir » à la suite d'une entrée de menu ; vide sinon.
    func alerte(_ id: Int64) -> String {
        variantes.first { $0.id == id }?.alerte.map { " · \($0.libelle)" } ?? ""
    }

    private func preparerChaine(_ chaine: ChaineListe) {
        self.chaine = chaine
        mesures.chaineEnCours = chaine.id
        qualite = nil
        source = nil
        essayees = []
        quittes = []
        reprise = nil
        quitteNoir = nil
        rafraichir()
    }

    /// Clic sur une chaîne : préférence mémorisée, sinon la meilleure variante.
    func choisir(_ chaine: ChaineListe) {
        chaineHandoffEnAttente = nil
        preparerChaine(chaine)
        // Échec du cœur : `faire` a déjà donné la vraie raison.
        guard let choix = modele.faire({ try modele.coeur.choixInitial(chaine: chaine.id) }) else { return arreter() }
        guard let id = choix else {
            arreter()
            modele.message = String(localized: "Aucun flux pour \(chaine.nom) : ajoutez ou actualisez une source.")
            return
        }
        lire(id)
        #if os(macOS)
        ouvrirLecteurMac()
        #endif
    }

    func lireFavoriDepuisSpotlight(_ id: String) throws {
        guard let chaine = modele.chaines.first(where: { $0.id == id && FavoriSpotlight.estDisponible($0) }) else {
            throw ErreurLectureFavori.indisponible
        }
        choisirEtAfficher(chaine)
        guard variante != nil else { throw ErreurLectureFavori.lectureImpossible }
    }

    func continuerHandoff(_ activite: NSUserActivity, guideEnActualisation: Bool = false) {
        guard let id = HandoffChaine.identifiant(de: activite) else { return }
        chaineHandoffEnAttente = id
        reprendreHandoffSiPossible(guideEnActualisation: guideEnActualisation)
    }

    func reprendreHandoffSiPossible(guideEnActualisation: Bool) {
        guard let id = chaineHandoffEnAttente, !guideEnActualisation, modele.enActualisation.isEmpty else { return }
        chaineHandoffEnAttente = nil
        guard let chaine = modele.chaines.first(where: { $0.id == id && $0.nbVariantes > 0 }) else {
            modele.message = String(localized: "Cette chaîne n’est pas disponible sur cet appareil.")
            return
        }
        modele.message = nil
        choisirEtAfficher(chaine)
    }

    private func choisirEtAfficher(_ chaine: ChaineListe) {
        choisir(chaine)
        #if os(iOS)
        ouvrirLecteurIPhone()
        #endif
    }

    #if os(iOS)
    func lireDepuisNavigationIPhone(_ chaine: ChaineListe) {
        if self.chaine?.id != chaine.id || variante == nil || rattrapage != nil {
            choisir(chaine)
        }
        ouvrirLecteurIPhone()
    }

    func ouvrirLecteurIPhone() {
        if variante != nil { lecteurPleinEcran = true }
    }
    #endif

    #if os(macOS)
    func lireDepuisGrilleMac(_ chaine: ChaineListe) {
        if self.chaine?.id == chaine.id, variante != nil, rattrapage == nil {
            ouvrirLecteurMac()
        } else {
            choisir(chaine)
        }
    }

    /// La présentation n'ouvre et ne ferme aucune connexion.
    func ouvrirLecteurMac() { lecteurMacOuvert = variante != nil }
    func reduireLecteurMac() { lecteurMacOuvert = false }

    /// La fenêtre publie l’activité seulement après la fermeture du lecteur et de sa connexion.
    func preparerHandoff() -> NSUserActivity? {
        guard peutProposerHandoff, let id = chaine?.id else { return nil }
        mesures.suspenduesPourHandoff = true
        arreter()
        let activite = HandoffChaine.activite(chaine: id)
        activiteHandoff = activite
        return activite
    }

    func annulerHandoff() {
        guard let activiteHandoff else { return }
        activiteHandoff.invalidate()
        self.activiteHandoff = nil
    }

    private func reprendreLectureSurMac() {
        guard mesures.suspenduesPourHandoff else { return }
        annulerHandoff()
        mesures.suspenduesPourHandoff = false
    }
    #endif

    func choisir(qualite: Qualite?) { changer(qualite: qualite, source: source) }
    func choisir(source: Int64?) { changer(qualite: qualite, source: source) }

    /// Lit une variante précise (panneau d'informations), sans toucher à la préférence.
    func lireVariante(_ id: Int64) { lire(id) }

    private func changer(qualite: Qualite?, source: Int64?) {
        guard let chaine else { return }
        self.qualite = qualite
        self.source = source
        essayees = []; quittes = []
        modele.faire { try modele.coeur.memoriserChoix(chaine: chaine.id, qualite: qualite, source: source) }
        rafraichir()
        if let id = menus?.variante, id != variante { lire(id) }
    }

    private func rafraichir() {
        guard let chaine else { return }
        variantes = modele.faire { try modele.coeur.variantes(chaine: chaine.id) } ?? []
        menus = modele.faire { try modele.coeur.menus(chaine: chaine.id, qualite: qualite, source: source) }
    }

    /// Rend d'abord la place de connexion de l'ancienne variante, puis ouvre la nouvelle.
    private func lire(_ id: Int64, annonce: String? = nil) {
        #if os(macOS)
        reprendreLectureSurMac()
        fermerVideoMac?()
        #endif
        fermer()
        // Même en cas de refus du cœur, aucune chaîne ne doit sembler en lecture.
        defer { if variante == nil { terminerSeance() } }
        mesures.suspendre()
        guard let v = variantes.first(where: { $0.id == id }), let s = modele.source(v.source) else { return }
        do {
            let ouverte = try modele.coeur.ouvrirLecture(variante: id, identifiants: try modele.identifiants(de: s))
            guard let adresse = URL(string: ouverte.adresse()) else {
                ouverte.fermer()
                modele.message = String(localized: "Adresse de flux illisible.")
                return
            }
            lecture = ouverte
            variante = id
            let texte = [s.nom, v.qualite?.libelle].compactMap { $0 }.joined(separator: ", ")
            montrer(annonce.map { "\($0) \(texte)" } ?? texte)
            noter("lecture", ["source": s.nom, "qualite": v.qualite?.libelle ?? "inconnue", "annonce": annonce ?? ""])
            // Radio : image fixe ou noire par nature, non jugée.
            video.surveillance.imageFixe = ArrierePlan.continuer(categorie: self.chaine?.categorie)
            video.reglages = reglagesChaine()
            video.lire(adresse, agent: s.agent)
        } catch {
            // Source pleine (liste, guide ou autre lecture) : même qualité chez une source libre.
            // Le cœur écarte les sources pleines et les variantes essayées : jamais de boucle.
            if Self.sourcePleine(error), let chaine,
               let suivante = modele.faire({ try modele.coeur.secours(chaine: chaine.id, enEchec: id, dejaEssayees: essayees, qualite: qualite) }) ?? nil {
                essayees.append(id)
                lire(suivante, annonce: String(localized: "\(s.nom) occupée, lecture sur"))
            } else {
                modele.message = Modele.texte(error)
            }
        }
    }

    private static func sourcePleine(_ erreur: Error) -> Bool {
        switch erreur as? Erreur {
        case .LimiteAtteinte?, .ConnexionPriseParListe?, .ConnexionPriseParGuide?: true
        default: false
        }
    }

    // MARK: Réglages du lecteur (choisis par chaîne, rien d'office)

    private func reglagesChaine() -> ReglagesLecture {
        chaine.flatMap { c in modele.faire { try modele.coeur.reglagesLecture(chaine: c.id) } }
            ?? ReglagesLecture(format: nil, decalageSonMs: 0, volumeEgalise: false)
    }

    private func memoriserReglages() {
        guard let c = chaine else { return }
        modele.faire { try modele.coeur.memoriserReglagesLecture(chaine: c.id, reglages: video.reglages) }
    }

    /// `nil` : Auto ; « 16:9 », « 4:3 », « remplir », « recadrer » (bandes noires retirées si trouvées).
    func choisir(format: String?) {
        video.appliquerFormat(format)
        memoriserReglages()
        if format == "recadrer" {
            montrer(video.recadrer() ? String(localized: "Bandes noires retirées") : String(localized: "Pas de bandes noires : image inchangée"))
        }
    }

    /// Décalage du son pour cette chaîne, de −2 s à +2 s.
    func decalerSon(_ ms: Int32) {
        video.decalerSon(max(-2000, min(2000, ms)))
        memoriserReglages()
    }

    /// Le filtre se pose à l'ouverture du flux : la chaîne est relancée.
    func basculerVolumeEgalise() {
        video.reglages.volumeEgalise.toggle()
        memoriserReglages()
        if rattrapage == nil, let id = variante { lire(id) }
    }

    /// Revoir un programme passé (rattrapage Xtream). L'heure de début est donnée au serveur
    /// dans son fuseau ; le flux démarre 0 à 1 minute avant (l'adresse ne prend que les minutes).
    func revoir(_ programme: ProgrammeTv, de chaine: ChaineListe, avec r: Rattrapage) {
        chaineHandoffEnAttente = nil
        #if os(macOS)
        reprendreLectureSurMac()
        fermerVideoMac?()
        #endif
        fermer()
        mesures.suspendre()
        defer { if variante == nil { terminerSeance() } }
        preparerChaine(chaine)
        guard let s = modele.source(r.source) else {
            modele.message = String(localized: "La source de ce rattrapage n’est plus disponible.")
            return
        }
        do {
            guard let id = try modele.identifiants(de: s) else { throw Erreur.IdentifiantsManquants }
            let debut = SeanceLecture.debutRattrapage(programme.debut, fuseau: r.fuseau)
            let minutes = UInt32(max(1, min(24 * 60, (programme.fin - programme.debut + 59) / 60)))
            let ouverte = try modele.coeur.ouvrirRattrapage(variante: r.variante, debut: debut, dureeMinutes: minutes, identifiants: id)
            guard let adresse = URL(string: ouverte.adresse()) else {
                ouverte.fermer()
                modele.message = String(localized: "Adresse de rattrapage illisible.")
                return
            }
            lecture = ouverte
            variante = r.variante
            rattrapage = programme
            montrer(String(localized: "Revoir : \(programme.titre)"))
            // Radio : image fixe ou noire par nature, non jugée.
            video.surveillance.imageFixe = ArrierePlan.continuer(categorie: self.chaine?.categorie)
            video.reglages = reglagesChaine()
            video.lire(adresse, agent: s.agent)
            #if os(macOS)
            ouvrirLecteurMac()
            #endif
        } catch {
            modele.message = Modele.texte(error)
        }
    }

    /// « AAAA-MM-JJ:HH-MM » à l'heure du serveur (UTC si son fuseau est inconnu).
    nonisolated static func debutRattrapage(_ debut: Int64, fuseau: String?) -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = fuseau.flatMap(TimeZone.init(identifier:)) ?? TimeZone(identifier: "UTC")
        f.dateFormat = "yyyy-MM-dd:HH-mm"
        return f.string(from: Date(timeIntervalSince1970: TimeInterval(debut)))
    }

    private func observation(_ r: Releve) {
        guard let id = variante else { return }
        // Un programme passé ne dit rien de la qualité du direct : pas de mesure, pas de bascule.
        if rattrapage != nil {
            if !r.reussite {
                arreter()
                modele.message = String(localized: "Ce programme n'est pas disponible en rattrapage chez le fournisseur.")
            }
            return
        }
        if r.reussite { retenir(r, pour: id) } else {
            siEnLigne(id) { [weak self] in self?.retenir(r, pour: id); self?.basculer() }
        }
    }

    private func retenir(_ r: Releve, pour id: Int64) {
        let o = r.observation
        modele.faire(discret: true) { try modele.coeur.observer(variante: id, observation: o) }
        noter("mesure", ["reussite": r.reussite ? "oui" : "non", "raison": r.raisonEchec ?? "",
                         "releve": r.lignes.joined(separator: " · ")])
        rafraichir()
    }

    /// Avant d'accuser un flux, vérifie que l'appareil est en ligne. Sinon la connexion est rendue et le
    /// même flux repart au retour du réseau.
    private func siEnLigne(_ id: Int64, _ suite: @escaping () -> Void) {
        verification?.cancel()
        verification = Task { [weak self, reseau, retourReseau] in
            let enLigne = await reseau()
            guard !Task.isCancelled, let self, variante == id else { return }
            if enLigne { return suite() }
            noter("réseau absent")
            enregistrement.arreter(video)
            video.arreter()
            lecture?.fermer()
            lecture = nil
            attendReseau = true
            await retourReseau()
            guard !Task.isCancelled, variante == id else { return }
            lire(id, annonce: String(localized: "Réseau revenu, lecture sur"))
        }
    }

    /// Panne après le démarrage : notée comme un échec (la variante recule et sera remesurée).
    private func panne(_ raison: String) {
        guard let id = variante else { return }
        if let programme = rattrapage {
            // La fin du programme arrive comme une coupure : VLC voit seulement le flux s'arrêter.
            let coupe = FinVideo.filmCoupe(position: video.tempsFilm.position,
                                           duree: UInt32(clamping: programme.fin - programme.debut))
            arreter()
            if coupe { modele.message = String(localized: "Lecture du rattrapage interrompue.") }
            return
        }
        siEnLigne(id) { [weak self] in
            guard let self else { return }
            // Une coupure du serveur n'est pas une panne du flux : on le rouvre une fois avant de l'accuser.
            if raison != "écran noir", reprise.map({ $0.variante != id || .now - $0.le > .seconds(300) }) ?? true {
                reprise = (id, .now)
                noter("nouvel essai", ["raison": raison])
                return rouvrir(id)
            }
            let o = Releve(reussite: false, raisonEchec: raison).observation
            modele.faire(discret: true) { try self.modele.coeur.observer(variante: id, observation: o) }
            noter("panne", ["raison": raison])
            basculer(imagePresente: raison == "écran noir")
        }
    }

    /// Ferme le flux chez le fournisseur et le rouvre deux secondes après : il met un instant à compter la
    /// place rendue et refuserait sinon le nouvel essai. Ici, la place reste réservée (aucune mesure ne la prend).
    private func rouvrir(_ id: Int64) {
        let annonce = String(localized: "Le flux s’est coupé, nouvel essai…")
        enregistrement.arreter(video)
        noterBilan()
        video.arreter()
        montrer(annonce)
        verification = Task { [weak self] in
            try? await Task.sleep(for: .seconds(2))
            guard !Task.isCancelled, let self, variante == id else { return }
            lire(id, annonce: annonce)
        }
    }

    /// Bouton « Autre flux » : un autre flux de la même chaîne, même qualité, autre source d'abord.
    /// Rien n'est noté contre le flux quitté (choix de la personne, pas une panne mesurée).
    /// Appuis successifs : chaque flux une fois, puis on recommence le tour.
    func autreFlux() {
        if echec { return recommencer(autrement: true) }
        guard let chaine, let id = variante, rattrapage == nil else { return }
        let visee = varianteCourante?.qualite
        lecture?.fermer() // rendre la place d'abord : sinon sa source paraît pleine
        var deja = essayees + quittes + [id]
        var suivante = equivalent(chaine.id, id, visee, sauf: deja)
        if suivante == nil, !quittes.isEmpty { // tour fini : on repart des autres flux
            deja = essayees + [id]
            suivante = equivalent(chaine.id, id, visee, sauf: deja)
        }
        noter("autre flux", ["depuis": String(id), "vers": suivante.map(String.init) ?? "aucun"])
        guard let suivante else {
            lire(id, annonce: String(localized: "Pas d’autre flux équivalent, on reste sur"))
            return
        }
        quittes = deja.filter { !essayees.contains($0) }
        lire(suivante, annonce: String(localized: "Autre flux :"))
    }

    /// Après l'échec de tous les flux : un nouveau tour, depuis le début.
    func reessayer() { recommencer(autrement: false) }

    /// `autrement` : sans commencer par le flux que « Réessayer » prendrait.
    private func recommencer(autrement: Bool) {
        guard echec, let chaine else { return }
        preparerChaine(chaine)
        guard let premier = modele.faire({ try modele.coeur.choixInitial(chaine: chaine.id) }) ?? nil else { return arreter() }
        lire(autrement ? equivalent(chaine.id, premier, nil, sauf: [premier]) ?? premier : premier)
    }

    /// Prochain flux de même qualité selon l'ordre du secours (autre source et flux sain d'abord) ;
    /// le secours du cœur se rabat sur une autre qualité connue, écartée ici.
    private func equivalent(_ chaine: String, _ id: Int64, _ visee: Qualite?, sauf deja: [Int64]) -> Int64? {
        var deja = deja
        while let v = modele.faire({
            try modele.coeur.secours(chaine: chaine, enEchec: id, dejaEssayees: deja, qualite: visee)
        }) ?? nil {
            // Qualité pas encore mesurée : peut-être la même, on l'essaie.
            let q = variantes.first(where: { $0.id == v })?.qualite
            if visee == nil || q == nil || q == visee { return v }
            deja.append(v)
        }
        return nil
    }

    /// Secours automatique : même qualité, autre source d'abord ; jamais deux fois la même variante.
    /// `imagePresente` : le flux en cause tourne encore (écran noir). Faute d'autre flux, il est gardé.
    private func basculer(imagePresente: Bool = false) {
        guard let chaine, let id = variante else { return }
        essayees.append(id)
        lecture?.fermer() // rendre la place d'abord : sinon sa source paraît pleine au secours
        rafraichir()
        let suivante = modele.faire {
            try modele.coeur.secours(chaine: chaine.id, enEchec: id, dejaEssayees: essayees, qualite: qualite)
        } ?? nil
        if suivante == nil {
            let resteSur = String(localized: "Pas d’autre flux équivalent, on reste sur")
            if imagePresente, let v = varianteCourante, let s = modele.source(v.source),
               let place = try? modele.coeur.ouvrirLecture(variante: id, identifiants: modele.identifiants(de: s)) {
                lecture = place // la place rendue plus haut est reprise, sans rouvrir le flux
                noter("flux gardé")
                montrer([resteSur, [s.nom, v.qualite?.libelle].compactMap { $0 }.joined(separator: ", ")].joined(separator: " "))
                return video.garder()
            }
            if let noir = quitteNoir {
                quitteNoir = nil
                return lire(noir, annonce: resteSur)
            }
        }
        if imagePresente { quitteNoir = id }
        guard let suivante else {
            #if os(macOS)
            let aLEcran = lecteurMacOuvert
            #else
            let aLEcran = lecteurPleinEcran
            #endif
            if aLEcran {
                fermer()
                #if os(macOS)
                pip.fermer()
                #endif
                bandeau = nil
                echec = true
            } else {
                arreter()
                modele.message = String(localized: "Aucun flux ne fonctionne pour \(chaine.nom) en ce moment.")
            }
            return
        }
        noter("bascule", ["depuis": String(id), "vers": String(suivante)])
        lire(suivante, annonce: String(localized: "Bascule vers"))
    }

    /// Mode debug : la chaîne et la variante en cours sont jointes à chaque ligne.
    private func noter(_ evenement: String, _ details: [String: String] = [:]) {
        var d = details
        d["chaine"] = chaine?.nom
        d["variante"] = variante.map(String.init)
        JournalDebug.noter(evenement, d)
    }

    private func montrer(_ texte: String) {
        bandeau = texte
        effacerBandeau?.cancel()
        effacerBandeau = Task { [weak self] in
            try? await Task.sleep(for: .seconds(3))
            if !Task.isCancelled { self?.bandeau = nil }
        }
    }

    func basculerEnregistrement() {
        if enregistrement.depuis != nil { return enregistrement.arreter(video) }
        let nom = rattrapage.map { "\(chaine?.nom ?? "") - \($0.titre)" } ?? chaine?.nom ?? String(localized: "Chaîne")
        if let m = enregistrement.demarrer(video, chaine: nom) { modele.message = m }
    }

    /// Bilan du direct pour repérer les flux instables (pas pour un rattrapage).
    // Limite : la lecture en cours quand on quitte l'application n'est pas notée.
    private func noterBilan() {
        guard rattrapage == nil, let id = variante, let b = video.bilan() else { return }
        modele.faire(discret: true) { try modele.coeur.noterLecture(variante: id, bilan: b) }
    }

    private func fermer() {
        verification?.cancel()
        verification = nil
        attendReseau = false
        echec = false
        enregistrement.arreter(video) // changement de chaîne ou bascule : l'enregistrement s'arrête
        noterBilan()
        rattrapage = nil
        video.arreter()
        lecture?.fermer()
        lecture = nil
        variante = nil
    }

    func arreter() {
        fermer()
        terminerSeance()
    }

    private func terminerSeance() {
        effacerBandeau?.cancel()
        bandeau = nil
        chaineHandoffEnAttente = nil
        #if os(macOS)
        reduireLecteurMac()
        annulerHandoff()
        pip.fermer()
        #else
        lecteurPleinEcran = false
        #endif
        chaine = nil
        mesures.chaineEnCours = nil
        variantes = []
        menus = nil
    }

    /// Chaîne précédente (-1) ou suivante (+1) parmi celles qui ont un flux.
    /// Chaînes de la page d'où part la lecture (rayon ouvert, recherche…), dans son ordre, sans les éditions
    /// régionales (France 3 compte pour une chaîne, comme sur une télécommande) ; `nil` : toutes.
    @ObservationIgnored var ordreZapping: [ChaineListe]?

    /// Zapping dans ce que la page montre (il ignorait le filtre et la recherche).
    func zapper(_ pas: Int) { zapper(pas, dans: ordreZapping ?? modele.chaines) }

    func zapper(_ pas: Int, dans liste: [ChaineListe]) {
        let lisibles = liste.filter { $0.nbVariantes > 0 }
        guard !lisibles.isEmpty else { return }
        // Depuis une édition (France 3 Bretagne), on repart de sa chaîne.
        let i = lisibles.firstIndex { $0.id == chaine?.id || $0.id == chaine?.parent } ?? (pas > 0 ? -1 : 0)
        let suivante = lisibles[(i + pas + lisibles.count) % lisibles.count]
        guard suivante.id != chaine?.id else { return } // une seule chaîne montrée : rien à relancer
        choisir(suivante)
    }
}

extension Qualite {
    var libelle: String {
        switch self {
        case .sd: "SD"
        case .hd: "HD"
        case .fhd: "FHD"
        case .uhd: "UHD"
        }
    }
}
