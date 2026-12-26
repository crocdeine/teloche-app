// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

/// Fenêtre de temps de la page « Guide » du Mac, et la place de chaque programme dedans.
nonisolated struct PlageGuide: Equatable {
    static let demiHeure: Int64 = 1800

    let debut: Int64
    let duree: Int64
    var fin: Int64 { debut + duree }

    /// « Maintenant » : la demi-heure entamée et celle d'avant, pour voir le début de ce qui passe.
    static func maintenant(_ t: Int64) -> Int64 { (t / demiHeure - 1) * demiHeure }

    /// 20 h 30, le jour de `date` ou `jours` plus tard.
    static func soir(_ date: Date, jours: Int = 0, calendrier: Calendar = .current) -> Int64 {
        let jour = calendrier.date(byAdding: .day, value: jours, to: date)!
        return Int64(calendrier.date(bySettingHour: 20, minute: 30, second: 0, of: jour)!.timeIntervalSince1970)
    }

    /// La même heure, un autre jour.
    static func memeHeure(_ debut: Int64, le jour: Date, calendrier: Calendar = .current) -> Int64 {
        let h = calendrier.dateComponents([.hour, .minute], from: Date(timeIntervalSince1970: TimeInterval(debut)))
        return Int64(calendrier.date(bySettingHour: h.hour!, minute: h.minute!, second: 0, of: jour)!.timeIntervalSince1970)
    }

    /// Entre 1 h 30 et 6 h, selon la place.
    static func duree(largeur: CGFloat) -> Int64 {
        min(12, max(3, Int64(largeur / 125))) * demiHeure
    }

    /// Repères de l'en-tête, toutes les demi-heures.
    var reperes: [Int64] { Array(stride(from: debut, to: fin, by: Int64.Stride(Self.demiHeure))) }

    /// Position d'un instant, entre 0 et 1 ; `nil` hors de la fenêtre.
    func part(_ t: Int64) -> Double? {
        t >= debut && t < fin ? Double(t - debut) / Double(duree) : nil
    }

    struct Bloc: Identifiable {
        let programme: ProgrammeTv
        let x: Double
        let largeur: Double
        var id: Int64 { programme.debut }
    }

    /// Programmes visibles, coupés aux bords. Certains guides se chevauchent : le suivant l'emporte.
    func blocs(_ programmes: [ProgrammeTv]) -> [Bloc] {
        programmes.indices.compactMap { i in
            let p = programmes[i]
            let suivant = i + 1 < programmes.count ? programmes[i + 1].debut : .max
            let d = max(p.debut, debut), f = min(p.fin, suivant, fin)
            guard f > d else { return nil }
            return Bloc(programme: p, x: Double(d - debut) / Double(duree), largeur: Double(f - d) / Double(duree))
        }
    }

    /// Lignes de la page : chaînes lisibles qui ont un guide, favoris en tête. Favoris seuls : éditions comprises.
    static func chaines(_ toutes: [ChaineListe], enCours: [String: EnCoursEtSuivant], favoris: Bool) -> [ChaineListe] {
        let suivies = toutes.filter { c in enCours[c.id].map { $0.enCours != nil || $0.suivant != nil } ?? false }
        return favoris ? suivies.filter { $0.favori && $0.nbVariantes > 0 } : RechercheChaines.trouver("", dans: suivies)
    }
}

extension Rattrapage {
    /// Programme terminé et encore gardé par le fournisseur.
    nonisolated func garde(_ p: ProgrammeTv, maintenant: Int64) -> Bool {
        p.fin <= maintenant && p.debut >= maintenant - Int64(jours) * 86_400
    }
}
