// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

struct CodeQRJumelage: Equatable {
    private static let prefixe = "teloche-jumelage"
    let id: UUID
    let code: String

    init(id: UUID, code: String) {
        self.id = id
        self.code = code
    }

    init?(texte: String) {
        guard texte.utf8.count <= 80 else { return nil }
        let champs = texte.split(separator: ":", omittingEmptySubsequences: false)
        guard champs.count == 3, champs[0] == Self.prefixe,
              let id = UUID(uuidString: String(champs[1])),
              let code = TelecommandeReseau.normaliser(String(champs[2])) else { return nil }
        self.init(id: id, code: code)
    }

    var texte: String { "\(Self.prefixe):\(id.uuidString):\(code)" }
}
