// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import CoreSpotlight
import SwiftUI
#if os(iOS)
import AVFoundation
#endif

@main
struct TelocheApp: App {
    @Environment(\.scenePhase) private var phase
    private static let sousTest = ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] != nil
    private static let spotlight = SpotlightFavoris()
    @State private var etat: Result<(Modele, SeanceLecture, GuideTV), Error> = Result {
        // Les tests de migration ne doivent jamais ouvrir les listes du profil personnel.
        let dossier = Self.sousTest ? FileManager.default.temporaryDirectory.appending(path: "teloche-hote-\(UUID())") : Modele.dossierParDefaut()
        let modele = try Modele(dossier: dossier)
        let seance = SeanceLecture(modele: modele)
        if !Self.sousTest { seance.mesures.demarrer() }
        return (modele, seance, GuideTV(modele: modele))
    }

    init() {
        Rappels.partage.installer()
        #if os(iOS)
        // Le son de la télé passe même quand l'iPhone est en mode silencieux.
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .moviePlayback)
        #endif
    }

    var body: some Scene {
        #if os(macOS)
        Window("Téloche", id: "principale") { principale }
            .commands { CommandesLecture(seance: try? etat.get().1) }
        // Films et épisodes : une vraie fenêtre, seule à pouvoir passer en plein écran.
        Window("Lecteur", id: FenetreVideo.id) {
            if case .success(let (modele, seance, guide)) = etat {
                FenetreVideo().environment(modele).environment(seance).environment(guide)
                    .preferredColorScheme(.dark).tint(Jetons.Couleur.accent)
            }
        }
        .windowStyle(.hiddenTitleBar)
        .defaultSize(width: 1120, height: 630)
        .commandsRemoved() // ne s'ouvre que depuis une fiche
        Settings {
            if case .success(let (modele, seance, guide)) = etat {
                EcranReglages().environment(modele).environment(seance).environment(guide)
                    .preferredColorScheme(.dark).tint(Jetons.Couleur.accent)
            }
        }
        #else
        WindowGroup { principale }
        #endif
    }

    @ViewBuilder private var principale: some View {
            switch etat {
            case .success(let (modele, seance, guide)):
                let favoris = FavoriSpotlight.disponibles(dans: modele.chaines)
                ContentView(favoris: favoris)
                    .environment(modele)
                    .environment(seance)
                    .environment(guide)
                    // Thème sombre seulement, un seul accent (design system) : les composants natifs suivent.
                    .preferredColorScheme(.dark)
                    .tint(Jetons.Couleur.accent)
                    .onChange(of: seance.video.etat, initial: true) { _, etat in
                        modele.etatLectureLogos = etat
                    }
                    .onChange(of: favoris, initial: true) { _, favoris in
                        if !Self.sousTest { Self.spotlight.actualiser(favoris) }
                    }
                    .onChange(of: phase) { _, phase in
                        if phase == .active, !Self.sousTest { Self.spotlight.actualiser(favoris) }
                        #if os(iOS)
                        if phase == .active { seance.reprendreHandoffSiPossible(guideEnActualisation: guide.actualisation) }
                        #endif
                    }
                    .onContinueUserActivity(CSSearchableItemActionType) { activite in
                        guard let id = SpotlightFavoris.identifiant(de: activite) else { return }
                        do { try seance.lireFavoriDepuisSpotlight(id) }
                        catch ErreurLectureFavori.lectureImpossible where modele.message != nil {} // Le lecteur a déjà expliqué l’erreur.
                        catch { modele.message = Modele.texte(error) }
                    }
                    #if os(iOS)
                    .onContinueUserActivity(HandoffChaine.type) { activite in
                        seance.continuerHandoff(activite, guideEnActualisation: guide.actualisation)
                    }
                    .onChange(of: guide.actualisation || !modele.enActualisation.isEmpty) { _, enCours in
                        if !enCours, phase == .active { seance.reprendreHandoffSiPossible(guideEnActualisation: false) }
                    }
                    #endif
                    // Limite : un rappel touché pendant que l'app démarre peut être perdu (ouvrir pas encore branché).
                    .onAppear {
                        Rappels.partage.ouvrir = { id in
                            if let c = modele.chaines.first(where: { $0.id == id }) { seance.choisir(c) }
                        }
                    }
                    #if os(macOS)
                    .frame(minWidth: 620, minHeight: 520)
                    #endif
            case .failure(let erreur):
                ContentUnavailableView("Ouverture impossible", systemImage: "exclamationmark.triangle",
                                       description: Text(Modele.texte(erreur)))
            }
    }
}
