// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

extension ContenuVideo: Identifiable { var id: String { cle } }

extension View {
    /// Ouvre le lecteur des films et des épisodes : plein écran sur iPhone, sa propre fenêtre sur Mac
    /// (un panneau attaché ne peut pas passer en plein écran). `fin` : lecteur refermé.
    func lecteurVideo(_ contenu: Binding<ContenuVideo?>, tmdb: Int64?, fin: @escaping () -> Void = {}) -> some View {
        #if os(macOS)
        modifier(OuvreFenetreVideo(contenu: contenu, tmdb: tmdb, fin: fin))
        #else
        fullScreenCover(item: contenu, onDismiss: fin) { LectureVideo(contenu: $0, tmdb: tmdb) }
        #endif
    }
}

#if os(macOS)
struct VideoMac: Identifiable {
    let id = UUID()
    let contenu: ContenuVideo
    let tmdb: Int64?
}

private struct OuvreFenetreVideo: ViewModifier {
    @Binding var contenu: ContenuVideo?
    let tmdb: Int64?
    let fin: () -> Void
    @Environment(SeanceLecture.self) private var seance
    @Environment(\.openWindow) private var ouvrir
    @State private var demande: UUID?

    func body(content: Content) -> some View {
        content
            .onChange(of: contenu?.cle) {
                guard let contenu else { return }
                seance.fermerVideoMac?() // un autre film rend d'abord sa connexion
                let video = VideoMac(contenu: contenu, tmdb: tmdb)
                demande = video.id
                seance.videoMac = video
                ouvrir(id: FenetreVideo.id)
            }
            .onChange(of: seance.videoMac?.id) { _, id in
                guard let demande, id != demande else { return }
                self.demande = nil
                contenu = nil
                fin()
            }
    }
}

/// Fenêtre du lecteur : redimensionnable, plein écran du système.
struct FenetreVideo: View {
    static let id = "lecteur-video"
    @Environment(SeanceLecture.self) private var seance
    @Environment(\.dismissWindow) private var fermer

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            if let video = seance.videoMac {
                LectureVideo(contenu: video.contenu, tmdb: video.tmdb).id(video.id)
            }
        }
        .frame(minWidth: 720, minHeight: 405)
        // Aussi au lancement, si macOS a rouvert une fenêtre vide.
        .onChange(of: seance.videoMac == nil, initial: true) { _, vide in
            if vide { fermer(id: Self.id) }
        }
    }
}

/// Fenêtre qui contient la vue : autorise le plein écran et prévient à la fermeture.
struct AccesFenetre: NSViewRepresentable {
    let surFermeture: () -> Void

    final class Vue: NSView {
        var surFermeture: () -> Void = {}
        private var suivis: [NSObjectProtocol] = []

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            for suivi in suivis { NotificationCenter.default.removeObserver(suivi) }
            suivis = []
            guard let window else { return }
            autoriserPleinEcran()
            suivis = [
                NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: window, queue: .main) { [weak self] _ in
                    MainActor.assumeIsolated { self?.surFermeture() }
                },
                // SwiftUI retire l'autorisation à chaque entrée et sortie : la bascule suivante restait sans effet.
                NotificationCenter.default.addObserver(forName: NSWindow.didUpdateNotification, object: window, queue: .main) { [weak self] _ in
                    MainActor.assumeIsolated { self?.autoriserPleinEcran() }
                },
            ]
        }

        private func autoriserPleinEcran() {
            guard let window, !window.collectionBehavior.contains(.fullScreenPrimary) else { return }
            window.collectionBehavior.insert(.fullScreenPrimary)
        }
    }

    func makeNSView(context: Context) -> Vue { Vue() }
    func updateNSView(_ vue: Vue, context: Context) { vue.surFermeture = surFermeture }
}
#endif
