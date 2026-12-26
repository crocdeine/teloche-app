// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

enum HandoffChaine {
    static let type = "io.github.crocdeine.teloche.continuer-chaine"
    private static let cleChaine = "chaine"

    static func activite(chaine: String) -> NSUserActivity {
        let activite = NSUserActivity(activityType: type)
        activite.title = String(localized: "Continuer dans Téloche")
        activite.userInfo = [cleChaine: chaine]
        activite.requiredUserInfoKeys = [cleChaine]
        activite.isEligibleForHandoff = true
        return activite
    }

    static func identifiant(de activite: NSUserActivity) -> String? {
        guard activite.activityType == type,
              let id = activite.userInfo?[cleChaine] as? String, !id.isEmpty else { return nil }
        return id
    }
}
