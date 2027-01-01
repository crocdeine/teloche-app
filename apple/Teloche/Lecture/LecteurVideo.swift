// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation

/// Moteur vidéo vu par l'application, pour pouvoir le remplacer.
/// Étape 0b : seulement la mesure ; lecture, arrêt et état viendront à l'étape 3.
@MainActor
protocol LecteurVideo {
    /// Ouvre le flux sans image ni son, relève ses propriétés, puis le ferme.
    /// Jamais plus long que `delai` pour obtenir les propriétés.
    /// `agent` : identifiant de lecteur imposé par la source (user-agent), sinon celui de VLC.
    /// `radio` : le son suffit, l'absence d'image n'est pas un échec.
    func mesurer(_ adresse: URL, delai: Duration, agent: String?, radio: Bool) async -> Releve
}
