// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Commandes posées sur l'image (télé, films, épisodes) : effacées après quelques secondes sans geste,
/// jamais avec VoiceOver ni pendant qu'un menu est ouvert.
@MainActor
enum CommandesLecteur {
    static let delai: Duration = .seconds(4)

    /// Attend le moment d'effacer ; `false` si la tâche est annulée (nouveau geste).
    static func inactives(vocal: Bool) async -> Bool {
        repeat {
            do { try await Task.sleep(for: delai) } catch { return false }
        } while vocal || menuOuvert
        return true
    }

    /// Menu ouvert, ou curseur tenu sur Mac.
    // Limite : SwiftUI ne dit pas qu'un menu est ouvert ; sur iPhone on le reconnaît au nom de sa vue.
    // Si ce nom change, le menu de la barre du haut se referme avec elle, comme avant.
    static var menuOuvert: Bool {
        #if os(macOS)
        RunLoop.main.currentMode == .eventTracking
        #else
        UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
            .flatMap(\.subviews).contains { String(describing: type(of: $0)).contains("ContextMenu") }
        #endif
    }
}

extension View {
    func commandesVisibles(_ visibles: Bool) -> some View {
        opacity(visibles ? 1 : 0).allowsHitTesting(visibles).accessibilityHidden(!visibles)
    }
}
