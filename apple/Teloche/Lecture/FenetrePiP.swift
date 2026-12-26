// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(macOS)
import AppKit
import SwiftUI

/// Lecteur PiP du Mac : la vue vidéo de VLC passe dans une petite fenêtre
/// toujours au premier plan, sur tous les bureaux, puis revient dans la grande. Même lecteur, même
/// connexion : pas de coupure. L'image dans l'image du système n'est pas possible avec VLCKit 3
/// (il ne fournit pas d'images à AVKit) ; à revoir avec VLCKit 4.
@MainActor @Observable
final class FenetrePiP: NSObject, NSWindowDelegate {
    private(set) var actif = false
    /// Vue de la grande fenêtre qui accueille la vidéo (`VueVideo`).
    @ObservationIgnored weak var support: NSView?
    @ObservationIgnored private var fenetre: NSPanel?
    @ObservationIgnored private weak var video: NSView?

    static let tailleInitiale = NSSize(width: 480, height: 270)
    static let marge: CGFloat = 24

    /// Coin bas droit de l'écran visible (sous le Dock et la barre des menus exclus).
    static func cadre(dans ecran: NSRect, taille: NSSize = tailleInitiale) -> NSRect {
        NSRect(x: ecran.maxX - taille.width - marge, y: ecran.minY + marge, width: taille.width, height: taille.height)
    }

    func ouvrir(_ lecteur: LecteurVLC) {
        guard !actif else { return fenetre?.orderFront(nil) ?? () }
        let ecran = NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let f = NSPanel(contentRect: Self.cadre(dans: ecran),
                        styleMask: [.titled, .closable, .resizable, .fullSizeContentView, .nonactivatingPanel],
                        backing: .buffered, defer: false)
        f.title = "Téloche"
        f.titlebarAppearsTransparent = true
        f.titleVisibility = .hidden
        f.isMovableByWindowBackground = true
        f.level = .floating
        f.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        f.hidesOnDeactivate = false
        f.contentAspectRatio = Self.tailleInitiale
        f.minSize = NSSize(width: 240, height: 135)
        f.backgroundColor = .black
        f.isReleasedWhenClosed = false
        f.delegate = self
        let contenu = NSView()
        video = lecteur.vue
        placer(lecteur.vue, dans: contenu)
        let survol = NSHostingView(rootView: CommandesPiP(video: lecteur, pip: self))
        placer(survol, dans: contenu)
        f.contentView = contenu
        fenetre = f
        actif = true
        f.orderFront(nil)
    }

    func basculer(_ lecteur: LecteurVLC) { if actif { fermer() } else { ouvrir(lecteur) } }

    /// Ramène la vidéo dans la grande fenêtre.
    func fermer() {
        fenetre?.close() // → windowWillClose
    }

    func windowWillClose(_ notification: Notification) {
        guard let f = fenetre else { return }
        fenetre = nil
        actif = false
        if let video, let support { placer(video, dans: support) }
        f.delegate = nil
    }

    private func placer(_ vue: NSView, dans parent: NSView) {
        vue.removeFromSuperview()
        vue.frame = parent.bounds
        vue.autoresizingMask = [.width, .height]
        parent.addSubview(vue)
    }
}

/// À la place de l'image tant qu'elle est dans la petite fenêtre.
struct LectureEnPiP: View {
    let pip: FenetrePiP

    var body: some View {
        ContentUnavailableView {
            Label("Lecture dans le lecteur PiP", systemImage: "pip")
        } actions: {
            Button("Revenir ici") { pip.fermer() }
        }
        .foregroundStyle(Jetons.Couleur.texteSecondaire)
    }
}

/// Commandes du lecteur PiP : apparaissent au survol.
struct CommandesPiP: View {
    let video: LecteurVLC
    let pip: FenetrePiP
    @State private var survol = false

    var body: some View {
        ZStack {
            Color.clear.contentShape(Rectangle())
            if survol {
                HStack(spacing: 18) {
                    Button(video.etat == .pause ? "Lecture" : "Pause",
                           systemImage: video.etat == .pause ? "play.fill" : "pause.fill") { video.basculerPause() }
                    Button(video.muet ? "Remettre le son" : "Couper le son",
                           systemImage: video.muet ? "speaker.slash.fill" : "speaker.wave.2.fill") { video.muet.toggle() }
                    Button("Revenir dans la grande fenêtre", systemImage: "pip.exit") { pip.fermer() }
                }
                .labelStyle(.iconOnly)
                .buttonStyle(.borderless)
                .font(.title2)
                .padding(10)
                .background(.ultraThinMaterial, in: Capsule())
                .transition(.opacity)
            }
        }
        .onHover { survol = $0 }
        .animation(.easeOut(duration: 0.15), value: survol)
    }
}
#endif
