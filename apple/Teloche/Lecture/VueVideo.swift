// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI
#if os(macOS)
import VLCKit
#else
import MobileVLCKit // même API 3.7 sur iPhone
#endif

/// Place la vue vidéo de VLC dans l'interface SwiftUI.
#if os(macOS)
struct VueVideo: NSViewRepresentable {
    let lecteur: LecteurVLC
    let pip: FenetrePiP

    /// Un support plutôt que la vue VLC elle-même : le lecteur PiP l'emprunte puis la rend.
    func makeNSView(context: Context) -> NSView {
        let support = NSView()
        pip.support = support
        if !pip.actif {
            lecteur.vue.frame = support.bounds
            lecteur.vue.autoresizingMask = [.width, .height]
            support.addSubview(lecteur.vue)
        }
        return support
    }
    func updateNSView(_ vue: NSView, context: Context) {}
}
#else
struct VueVideo: UIViewRepresentable {
    let lecteur: LecteurVLC

    func makeUIView(context: Context) -> UIView { lecteur.vue }
    func updateUIView(_ vue: UIView, context: Context) {}
}
#endif
