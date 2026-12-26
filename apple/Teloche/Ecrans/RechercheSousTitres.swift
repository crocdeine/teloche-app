// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Recherche de sous-titres sur OpenSubtitles pendant la lecture. Chercher est illimité ; télécharger
/// est compté par le service, donc jamais sans un geste.
struct RechercheSousTitres: View {
    let contenu: ContenuVideo
    let tmdb: Int64?
    let video: LecteurVLC
    @Environment(Modele.self) private var modele
    @Environment(\.dismiss) private var fermer
    @State private var resultats: [SousTitre] = []
    @State private var charge = false
    @State private var enCours: Int64?
    @State private var message: String?
    @State private var restants: UInt32?
    @State private var langue = "fr"

    /// Fichiers reçus : dans les caches, le système peut les effacer s'il manque de place.
    private static let dossier = URL.cachesDirectory.appending(path: "sous-titres", directoryHint: .isDirectory)

    var body: some View {
        NavigationStack {
            List {
                if let message { Text(message).foregroundStyle(Jetons.Couleur.alerte) }
                if let restants { Text("Encore \(Int(restants)) téléchargements possibles aujourd’hui.") }
                ForEach(resultats, id: \.fichier) { s in
                    Button { Task { await prendre(s) } } label: { LigneSousTitre(sousTitre: s, enCours: enCours == s.fichier) }
                        .buttonStyle(.plain)
                        .disabled(enCours != nil)
                }
            }
            .overlay {
                if !charge {
                    ProgressView()
                } else if resultats.isEmpty, message == nil {
                    ContentUnavailableView("Aucun sous-titre", systemImage: "captions.bubble",
                        description: Text("Rien en \(ReglagesSousTitres.nom(langue).lowercased()) sur OpenSubtitles. La langue se change dans Réglages › Sous-titres."))
                }
            }
            .navigationTitle("Sous-titres · \(ReglagesSousTitres.nom(langue))")
            .toolbar { Button("Fermer") { fermer() } }
        }
        #if os(macOS)
        .frame(minWidth: 520, minHeight: 400)
        #else
        .presentationDetents([.medium, .large])
        #endif
        .task { await chercher() }
    }

    private func chercher() async {
        defer { charge = true }
        langue = ReglagesSousTitres.langue(modele)
        guard let cle = Trousseau.cleOpenSubtitles else {
            message = String(localized: "Ajoutez d’abord votre clé OpenSubtitles dans Réglages › Sous-titres.")
            return
        }
        guard let tmdb else {
            message = String(localized: "Titre pas encore reconnu sur TMDB : la recherche de sous-titres a besoin de son numéro.")
            return
        }
        do {
            resultats = switch contenu {
            case .film: try await modele.coeur.sousTitresFilm(tmdb: tmdb, langue: langue, cle: cle)
            case .episode(_, let e): try await modele.coeur.sousTitresEpisode(tmdb: tmdb, saison: e.saison, numero: e.numero, langue: langue, cle: cle)
            }
        } catch { message = Self.texte(error) }
    }

    private func prendre(_ s: SousTitre) async {
        guard let cle = Trousseau.cleOpenSubtitles else { return }
        (enCours, message) = (s.fichier, nil)
        defer { enCours = nil }
        do {
            let recu = try await modele.coeur.telechargerSousTitre(fichier: s.fichier, cle: cle, dossier: Self.dossier.path(percentEncoded: false))
            restants = recu.restants
            guard let chemin = recu.chemin else {
                message = Self.quota(retour: recu.retour)
                return
            }
            if video.ajouterSousTitres(URL(filePath: chemin)) { fermer() } else { message = String(localized: "Le lecteur n’a pas pu ouvrir ce fichier. Essayez une autre version.") }
        } catch { message = Self.texte(error) }
    }

    /// « Plus de téléchargement aujourd'hui, retour à 01:00. »
    nonisolated static func quota(retour: String?) -> String {
        let date = retour.flatMap { try? Date($0, strategy: Date.ISO8601FormatStyle(includingFractionalSeconds: true)) }
            ?? retour.flatMap { try? Date($0, strategy: .iso8601) }
        return date.map { String(localized: "Plus de téléchargement possible pour l’instant, retour \($0.formatted(date: .abbreviated, time: .shortened)).") }
            ?? String(localized: "Plus de téléchargement possible pour l’instant.")
    }

    private static func texte(_ e: Error) -> String {
        switch e {
        case Erreur.IdentifiantsRefuses: String(localized: "OpenSubtitles refuse la clé : vérifiez-la dans Réglages › Sous-titres.")
        case Erreur.LimiteAtteinte: String(localized: "OpenSubtitles demande de patienter. Réessayez dans une minute.")
        default: Modele.texte(e)
        }
    }
}

private struct LigneSousTitre: View {
    let sousTitre: SousTitre
    let enCours: Bool

    private var details: String {
        [String(localized: "\(Int(sousTitre.telechargements)) téléchargements"),
         sousTitre.malentendants ? String(localized: "malentendants") : nil,
         sousTitre.automatique ? String(localized: "traduction automatique") : nil].compactMap { $0 }.joined(separator: " · ")
    }

    var body: some View {
        HStack {
            VStack(alignment: .leading) {
                Text(sousTitre.version.isEmpty ? String(localized: "Version non précisée") : sousTitre.version).lineLimit(2)
                Text(details).font(.caption).foregroundStyle(.secondary)
            }
            Spacer()
            if enCours { ProgressView().controlSize(.small) } else { Image(systemName: "arrow.down.circle").accessibilityHidden(true) }
        }
        .contentShape(.rect)
    }
}
