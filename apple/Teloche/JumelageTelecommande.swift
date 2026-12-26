// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

struct JumelageTelecommande: Codable, Equatable {
    static let tailleCle = 32
    let id: UUID
    let cle: Data

    static func nouveau(id: UUID) -> Self {
        var hasard = SystemRandomNumberGenerator()
        let cle = Data((0..<tailleCle).map { _ in UInt8.random(in: .min ... .max, using: &hasard) })
        return Self(id: id, cle: cle)
    }
}

/// Un seul appareil autorisé à la fois. Cette clé reste dans le Trousseau local.
struct TrousseauJumelage {
    private let trousseau: Trousseau
    private let reference = "jumelage"

    init(service: String = "io.github.crocdeine.teloche.telecommande") {
        trousseau = Trousseau(service: service)
    }

    func lire() throws -> JumelageTelecommande? {
        guard let donnees = try trousseau.lireDonnees(reference: reference) else { return nil }
        let jumelage = try JSONDecoder().decode(JumelageTelecommande.self, from: donnees)
        guard jumelage.cle.count == JumelageTelecommande.tailleCle else { throw CocoaError(.coderReadCorrupt) }
        return jumelage
    }

    func enregistrer(_ jumelage: JumelageTelecommande) throws {
        try trousseau.enregistrer(JSONEncoder().encode(jumelage), reference: reference)
    }

    func effacer() throws {
        try trousseau.effacer(reference: reference)
    }
}
