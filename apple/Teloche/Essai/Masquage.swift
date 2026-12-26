// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

/// Remplace l'utilisateur et le mot de passe d'une adresse de flux par
/// `{utilisateur}` et `{mot_de_passe}`. À appeler avant tout
/// affichage ou journal. Masquer trop vaut mieux que pas assez.
nonisolated func masquer(_ adresse: String) -> String {
    let regles: [(String, String)] = [
        // http://utilisateur:motdepasse@serveur/…
        (#"://[^/@]+:[^/@]+@"#, "://{utilisateur}:{mot_de_passe}@"),
        // …?username=…&password=… (et variantes)
        (#"(?i)([?&](?:username|user|login)=)[^&]*"#, "$1{utilisateur}"),
        (#"(?i)([?&](?:password|pass|pwd|token)=)[^&]*"#, "$1{mot_de_passe}"),
        // Xtream : …/live/utilisateur/motdepasse/123.ts (aussi movie, series, timeshift),
        // même derrière un chemin, en majuscules, ou avec # ? dans le mot de passe.
        (#"(?i)(/(?:live|movie|series|timeshift)/)[^/]+/[^/]+/"#, "$1{utilisateur}/{mot_de_passe}/"),
        // Xtream court : /utilisateur/motdepasse/123
        (#"^([A-Za-z][A-Za-z0-9+.-]*://[^/]+/)[^/?#]+/[^/?#]+/([^/?#]+)((?:[?#].*)?)$"#, "$1{utilisateur}/{mot_de_passe}/$2$3"),
    ]
    var texte = adresse
    for (motif, remplacement) in regles {
        let regex = try! NSRegularExpression(pattern: motif)
        texte = regex.stringByReplacingMatches(
            in: texte, range: NSRange(texte.startIndex..., in: texte), withTemplate: remplacement)
    }
    return texte
}
