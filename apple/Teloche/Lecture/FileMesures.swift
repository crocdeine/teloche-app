// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

/// Mesures en arrière-plan : le cœur dit quoi mesurer, ici on mesure,
/// une variante à la fois, sans image ni son. La lecture passe toujours avant :
/// `suspendre()` rend la connexion avant qu'une chaîne s'ouvre.
@MainActor @Observable
final class FileMesures {
    let modele: Modele
    /// Chaîne regardée : ses variantes passent en premier.
    var chaineEnCours: String?
    /// Mesurer aussi les chaînes jamais regardées (réglage de l'utilisateur).
    var tout = UserDefaults.standard.bool(forKey: "mesurerTout") {
        didSet { UserDefaults.standard.set(tout, forKey: "mesurerTout") }
    }
    /// Variante mesurée en ce moment, et nombre de variantes encore à mesurer.
    private(set) var enMesure: Int64?
    private(set) var restantes = 0
    /// Analyse demandée (« Analyser maintenant ») : affichée avec sa progression.
    private(set) var analyse: (chaine: String?, total: Int)?
    /// Avancement de l'analyse, le même partout (menu Mesures du Mac, panneau Infos).
    var texteAnalyse: String? {
        guard let a = analyse else { return nil }
        return a.total == 0 ? String(localized: "L'analyse attend la fin de la lecture : la connexion de la source sert à regarder la chaîne.")
            : String(localized: "Analyse : \(max(0, a.total - restantes)) / \(a.total)")
    }
    /// Appelé après chaque mesure enregistrée (menus à rafraîchir).
    @ObservationIgnored var surMesure: (() -> Void)?
    /// Pause entre deux mesures, et attente quand il n'y a rien à mesurer.
    @ObservationIgnored var pause: Duration = .seconds(2)
    @ObservationIgnored var attente: Duration = .seconds(10)
    @ObservationIgnored var suspenduesPourHandoff = false {
        didSet { if suspenduesPourHandoff { suspendre() } }
    }

    @ObservationIgnored private let mesureur = MesureurVLC()
    @ObservationIgnored private var boucle: Task<Void, Never>?
    @ObservationIgnored private var mesure: Task<Void, Never>?
    @ObservationIgnored private var lecture: Lecture?
    /// Change à chaque `suspendre()` et à chaque analyse demandée : une file calculée avant ne sert plus.
    @ObservationIgnored private var version = 0

    init(modele: Modele) {
        self.modele = modele
    }

    func demarrer() {
        guard boucle == nil else { return }
        boucle = Task { [weak self] in
            while !Task.isCancelled, let self {
                let rien = await self.mesurerSuivante() == false
                try? await Task.sleep(for: rien ? self.attente : self.pause)
            }
        }
    }

    func arreterTout() {
        boucle?.cancel()
        boucle = nil
        suspendre()
    }

    /// Arrête la mesure en cours et rend sa connexion, tout de suite. La file reprend ensuite.
    func suspendre() {
        version += 1
        mesure?.cancel()
        mesureur.arreter()
        lecture?.fermer()
        lecture = nil
        enMesure = nil
    }

    func analyser(chaine: String?) async {
        modele.faire { try modele.coeur.analyser(chaine: chaine) }
        version += 1
        let total = await lireFile().count
        analyse = (chaine, total)
    }

    /// Variantes à mesurer, lues hors du fil de l'écran (plusieurs secondes sur une grosse liste).
    private func lireFile() async -> [AMesurer] {
        do {
            return try await horsEcran { [coeur = modele.coeur, chaineEnCours, tout] in
                try coeur.fileMesures(chaineEnCours: chaineEnCours, tout: tout)
            }
        } catch {
            modele.message = Modele.texte(error)
            return []
        }
    }

    func arreterAnalyse() {
        modele.faire { try modele.coeur.arreterAnalyse() }
        analyse = nil
    }

    /// Mesure la première variante possible ; `false` s'il n'y avait rien à mesurer.
    private func mesurerSuivante() async -> Bool {
        guard !suspenduesPourHandoff else { return false }
        let (avant, chaine) = (version, chaineEnCours)
        let file = await lireFile()
        // Une lecture a pu s'ouvrir pendant le calcul : elle garde sa connexion, on recalcule après la pause.
        guard avant == version, chaine == chaineEnCours, !Task.isCancelled else { return true }
        restantes = file.count
        // Analyse lancée pendant une lecture (total 0) : la file se remplit une fois la connexion rendue.
        if let a = analyse, file.count > a.total { analyse = (a.chaine, file.count) }
        // Analyse terminée ; pendant une lecture, la file peut être vide seulement parce que la source est pleine.
        if file.isEmpty, analyse != nil, chaineEnCours == nil { arreterAnalyse() }
        for a in file {
            guard let s = modele.source(a.source),
                  let ouverte = try? modele.coeur.ouvrirLecture(variante: a.variante, identifiants: try modele.identifiants(de: s)),
                  let adresse = URL(string: ouverte.adresse()) else { continue } // place prise ou identifiants absents
            lecture = ouverte
            enMesure = a.variante
            let tache = Task { [mesureur] in
                let r = await mesureur.mesurer(adresse, agent: s.agent, radio: a.radio)
                guard !Task.isCancelled else { return } // suspendue pour la lecture : rien à noter
                self.noter(a.variante, r)
            }
            mesure = tache
            await tache.value
            if lecture === ouverte { lecture?.fermer(); lecture = nil }
            enMesure = nil
            return true
        }
        return false
    }

    private func noter(_ variante: Int64, _ r: Releve) {
        let o = r.observation
        modele.faire(discret: true) { try modele.coeur.observer(variante: variante, observation: o) }
        surMesure?()
    }
}
