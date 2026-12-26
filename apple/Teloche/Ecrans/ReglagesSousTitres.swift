// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

extension Trousseau {
    /// Clé OpenSubtitles de l'utilisateur : au Trousseau de l'appareil, hors sauvegarde, jamais affichée.
    static let openSubtitles = Trousseau(service: "teloche-opensubtitles")
    static var cleOpenSubtitles: String? { openSubtitles.cle }

    /// Clé enregistrée par `SaisieCle`.
    var cle: String? { (try? lireDonnees(reference: "cle")).flatMap { String(data: $0, encoding: .utf8) } }
}

/// Saisie d'une clé gardée au Trousseau : enregistrée ou à coller, jamais réaffichée.
struct SaisieCle: View {
    let nom: String
    let trousseau: Trousseau
    @Binding var presente: Bool
    @State private var cle = ""
    @State private var erreur = false

    private var texte: String { cle.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        Group {
            if presente {
                LabeledContent(nom, value: String(localized: "Enregistrée"))
                Button("Supprimer la clé", role: .destructive, action: supprimer)
            } else {
                // Champ et bouton sur deux lignes : dans un formulaire Mac, un champ dans un HStack
                // peut se réduire à rien et rendre la saisie impossible.
                SecureField(nom, text: $cle, prompt: Text("Collez votre clé ici"))
                Button("Enregistrer la clé", action: enregistrer).disabled(texte.isEmpty)
            }
        }
        .alert("Trousseau inaccessible", isPresented: $erreur) { Button("OK") {} }
    }

    private func enregistrer() {
        do {
            try trousseau.enregistrer(Data(texte.utf8), reference: "cle")
            (cle, presente) = ("", true)
        } catch { erreur = true }
    }

    private func supprimer() {
        do { try trousseau.effacer(reference: "cle"); presente = false } catch { erreur = true }
    }
}

/// Réglages › Sous-titres : clé OpenSubtitles et langue à rechercher. La langue ne sert qu'à la
/// recherche : elle n'active aucune piste d'office.
struct ReglagesSousTitres: View {
    @Environment(Modele.self) private var modele
    @State private var presente = Trousseau.cleOpenSubtitles != nil
    @State private var langue = "fr"

    /// Codes du service (portugais et chinois ont deux variantes).
    static let langues = ["fr", "en", "es", "de", "it", "pt-pt", "pt-br", "nl", "ar", "tr", "pl", "ro", "el", "ru", "uk", "sv", "da", "no", "fi", "he", "hi", "ja", "ko", "zh-cn", "zh-tw"]

    nonisolated static func nom(_ code: String) -> String {
        let id = switch code { case "zh-cn": "zh-Hans"; case "zh-tw": "zh-Hant"; default: code }
        guard let nom = Locale.current.localizedString(forIdentifier: id) else { return code }
        return nom.prefix(1).uppercased() + nom.dropFirst()
    }

    /// Langue réglée, sinon celle de l'appareil, sinon l'anglais.
    static func langue(_ modele: Modele) -> String {
        if let l = try? modele.coeur.langueSousTitres() { return l }
        let appareil = Locale.current.language.languageCode?.identifier ?? "en"
        return langues.contains(appareil) ? appareil : langues.first { $0.hasPrefix(appareil) } ?? "en"
    }

    var body: some View {
        Form {
            Section {
                Picker("Langue à rechercher", selection: $langue) {
                    ForEach(Self.langues, id: \.self) { Text(Self.nom($0)).tag($0) }
                }
            } footer: {
                Text("Pendant un film ou un épisode : Pistes › Chercher des sous-titres. Cette langue ne sert qu’à la recherche, elle n’active aucun sous-titre d’office.")
                    .font(.footnote).foregroundStyle(.secondary)
            }
            Section {
                SaisieCle(nom: String(localized: "Clé OpenSubtitles"), trousseau: .openSubtitles, presente: $presente)
            } footer: {
                Text("Compte gratuit sur opensubtitles.com, puis Profil › API consumers : créez une clé en cochant les téléchargements anonymes. Elle reste dans le Trousseau de cet appareil et n’entre pas dans la sauvegarde. Le service limite le nombre de téléchargements par jour.")
                    .font(.footnote).foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .onAppear { langue = Self.langue(modele) }
        .onChange(of: langue) { _, l in
            if l != Self.langue(modele) { modele.faire { try modele.coeur.reglerLangueSousTitres(langue: l) } }
        }
    }
}

/// Section « Séries » de Réglages › Lecture.
struct ReglagesSeries: View {
    @Environment(Modele.self) private var modele
    @State private var enchainer = true
    @State private var cacher = false
    @State private var passer = true

    var body: some View {
        Section {
            Toggle("Enchaîner les épisodes", isOn: $enchainer)
            Toggle("Cacher les images et résumés non vus", isOn: $cacher)
            Toggle("Proposer de passer l’intro et le générique", isOn: $passer)
        } header: {
            Text("Séries")
        } footer: {
            Text("Enchaîner : l’épisode suivant part tout seul après dix secondes, que vous pouvez annuler ; après trois épisodes sans un geste, Téloche demande si vous êtes toujours là. Cacher : l’image d’un épisode non vu est floutée et son résumé masqué, le titre reste lisible. Passer : un bouton apparaît quand TheIntroDB, un service collaboratif, connaît l’épisode ; Téloche lui envoie le numéro de la série et de l’épisode et la durée du fichier, jamais votre source ni votre compte.")
                .font(.footnote).foregroundStyle(.secondary)
        }
        .onAppear {
            enchainer = (try? modele.coeur.enchainerEpisodes()) ?? true
            cacher = (try? modele.coeur.antiDivulgachage()) ?? false
            passer = (try? modele.coeur.passerIntro()) ?? true
        }
        .onChange(of: enchainer) { _, v in modele.faire { try modele.coeur.reglerEnchainerEpisodes(actif: v) } }
        .onChange(of: passer) { _, v in modele.faire { try modele.coeur.reglerPasserIntro(actif: v) } }
        .onChange(of: cacher) { _, v in modele.suivre { try $0.reglerAntiDivulgachage(actif: v) } }
    }
}
