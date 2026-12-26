// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#if os(macOS)
import SwiftUI

/// Lecteur de la fenêtre de devant, pour le menu « Lecture ».
struct LecteurDevant {
    let video: LecteurVLC
    let pip: FenetrePiP
    /// Télé affichée en grand : zapping, « Autre flux » et touche espace. `nil` pour un film, ou derrière une grille.
    var tele: SeanceLecture?
}

extension FocusedValues {
    @Entry var lecteurDevant: LecteurDevant?
}

/// Menu « Lecture » de la barre de menus. Les boutons des fenêtres portent les mêmes raccourcis.
struct CommandesLecture: Commands {
    let seance: SeanceLecture?

    var body: some Commands {
        CommandMenu(String(localized: "lecture.menu", defaultValue: "Lecture")) { MenuLecture(seance: seance) }
    }
}

private struct MenuLecture: View {
    let seance: SeanceLecture?
    @FocusedValue(\.lecteurDevant) private var devant

    var body: some View {
        let video = devant?.video
        let tele = devant?.tele
        let enCours = switch video?.etat { case .chargement, .lecture, .pause: true; default: false }
        Button(video?.etat == .pause ? "Lecture" : "Pause") { video?.basculerPause() }
            // Derrière une grille, la touche espace reste au bouton sélectionné ; le film a la sienne dans sa fenêtre.
            .keyboardShortcut(tele == nil ? nil : KeyboardShortcut(.space, modifiers: []))
            .disabled(!enCours)
        Divider()
        Group {
            Button("Chaîne précédente") { tele?.zapper(-1) }
                .keyboardShortcut(.upArrow, modifiers: .command)
            Button("Chaîne suivante") { tele?.zapper(1) }
                .keyboardShortcut(.downArrow, modifiers: .command)
        }
        .disabled(tele == nil)
        Button("Autre flux") { tele?.autreFlux() }
            .keyboardShortcut("r", modifiers: [.command, .option])
            .disabled(tele?.peutChangerDeFlux != true)
        Divider()
        // Volume et plein écran toujours actifs : macOS ne met pas toujours le menu à jour avant qu'on l'ouvre,
        // et ces raccourcis n'ont pas de bouton pour les porter.
        let son = video ?? seance?.video
        Button("Augmenter le volume") { son?.changerVolume(0.1) }
            .keyboardShortcut(.upArrow, modifiers: [.command, .option])
        Button("Diminuer le volume") { son?.changerVolume(-0.1) }
            .keyboardShortcut(.downArrow, modifiers: [.command, .option])
        Button(son?.muet == true ? "Remettre le son" : "Couper le son") { son?.muet.toggle() }
        Divider()
        Button(devant?.pip.actif == true ? "Quitter le lecteur PiP" : "Lecteur PiP") { if let devant { devant.pip.basculer(devant.video) } }
            .keyboardShortcut("p", modifiers: [.command, .option])
            .disabled(!enCours)
        Button("Plein écran") { NSApp.keyWindow?.toggleFullScreen(nil) }
            .keyboardShortcut("f", modifiers: [.command, .control])
    }
}
#endif
