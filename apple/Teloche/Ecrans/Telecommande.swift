// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

#if os(macOS)
struct TelecommandeMac: View {
    let hote: HoteTelecommande
    let commander: (CommandeTelecommande) -> Void
    @Environment(\.dismiss) private var fermer
    @State private var confirmerOubli = false

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Télécommande").font(.title2)
            if hote.etat == .arrete {
                Button("Activer la télécommande") { hote.demarrer(commander: commander) }
            }
            switch hote.etat {
            case .arrete: EmptyView()
            case .demarrage: ProgressView("Démarrage…")
            case .disponible:
                if let code = hote.code {
                    Text("Sur l’iPhone, ouvrez Téloche → Réglages → Télécommande. Scannez le QR code ou saisissez le code affiché.")
                    if let codeQR = hote.codeQR { QRJumelageMac(code: codeQR) }
                    Text(codeGroupe(code)).font(.title2.monospaced()).privacySensitive()
                } else {
                    Text("Ouvrez la télécommande dans Téloche sur l’iPhone mémorisé pour le reconnecter.")
                }
            case .demande:
                Text("Un iPhone demande à se jumeler. Voulez-vous autoriser la télécommande ?")
                HStack {
                    Button("Autoriser l’iPhone") { hote.autoriser() }
                        .boutonPrincipal()
                    Button("Refuser", role: .cancel) { hote.refuser() }
                }
            case .enregistrement: ProgressView("Enregistrement du jumelage…")
            case .associe:
                Label("iPhone connecté", systemImage: "iphone")
            }
            if let message = hote.message { Text(message).foregroundStyle(.secondary) }
            if hote.iphoneMemorise {
                Button("Oublier cet iPhone", role: .destructive) { confirmerOubli = true }
            }
            HStack {
                if hote.etat != .arrete {
                    Button("Désactiver la télécommande") { hote.arreter() }
                }
                Spacer()
                Button("Fermer") { fermer() }
            }
        }
        .padding(24)
        .frame(width: 440)
        .task { await hote.verifierJumelage() }
        .confirmationDialog("Oublier cet iPhone ?", isPresented: $confirmerOubli, titleVisibility: .visible) {
            Button("Oublier cet iPhone", role: .destructive) { hote.oublier() }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text("Il faudra jumeler l’iPhone de nouveau pour utiliser la télécommande.")
        }
    }

    private func codeGroupe(_ code: String) -> String {
        let caracteres = Array(code)
        return stride(from: 0, to: caracteres.count, by: 4)
            .map { String(caracteres[$0..<min($0 + 4, caracteres.count)]) }
            .joined(separator: " ")
    }
}
#elseif os(iOS)
struct TelecommandeIPhone: View {
    @State private var client = ClientTelecommande()
    @State private var macChoisi: ClientTelecommande.Mac?
    @State private var code = ""
    @State private var afficherScanner = false
    @State private var erreurScanner = false

    var body: some View {
        List {
            switch client.etat {
            case .recherche:
                Section {
                    if ScanQRJumelage.prisEnCharge, client.macs.contains(where: { $0.annonce.demandeCode }) {
                        Button("Scanner le QR code", systemImage: "qrcode.viewfinder") {
                            if ScanQRJumelage.disponible { afficherScanner = true }
                            else { erreurScanner = true }
                        }
                    }
                    if client.macs.isEmpty {
                        Text("Aucun Mac trouvé").foregroundStyle(.secondary)
                        if client.message != nil { Button("Relancer la recherche") { client.relancerRecherche() } }
                    } else {
                        Picker("Mac", selection: $macChoisi) {
                            Text("Choisir").tag(nil as ClientTelecommande.Mac?)
                            ForEach(client.macs) { mac in Text(mac.nom).tag(Optional(mac)) }
                        }
                        if let macChoisi {
                            if client.connait(macChoisi) {
                                Button("Se reconnecter") { client.reconnecter(macChoisi) }
                            } else if macChoisi.annonce.demandeCode {
                                SecureField("Code affiché sur le Mac", text: $code)
                                    .textInputAutocapitalization(.characters)
                                    .autocorrectionDisabled()
                                Button("Se connecter") {
                                    client.connecter(macChoisi, code: code)
                                    code = ""
                                }
                                .disabled(TelecommandeReseau.normaliser(code) == nil)
                            } else {
                                Text("Jumelez cet iPhone après avoir choisi « Oublier cet iPhone » sur le Mac.")
                            }
                        }
                    }
                } footer: {
                    Text("Sur le Mac, ouvrez Télécommande dans Téloche et activez-la. Reliez les deux appareils au même réseau Wi-Fi.")
                }
            case .connexion, .autorisation:
                ProgressView(client.etat == .connexion ? "Connexion au Mac…" : "Autorisez l’iPhone sur le Mac…")
                Button("Annuler", role: .cancel) { client.deconnecter() }
            case .associe:
                Section(client.mac?.nom ?? "Mac") {
                    switch client.lecture.etat {
                    case .indisponible:
                        Text("Aucune chaîne en cours de lecture").foregroundStyle(.secondary)
                    case .lecture:
                        Button("Pause", systemImage: "pause.fill") { client.envoyer(.pause) }
                    case .pause:
                        Button("Lecture", systemImage: "play.fill") { client.envoyer(.lecture) }
                    }
                    Button("Chaîne précédente", systemImage: "chevron.up") { client.envoyer(.precedente) }
                    Button("Chaîne suivante", systemImage: "chevron.down") { client.envoyer(.suivante) }
                }
                Section("Favoris du Mac") {
                    if client.favoris.isEmpty {
                        Text("Aucun favori disponible").foregroundStyle(.secondary)
                    }
                    ForEach(client.favoris) { favori in
                        let enCours = client.lecture.chaine == favori.id
                        Button { client.envoyer(.favori(favori.id)) } label: {
                            HStack {
                                Text(favori.nom)
                                Spacer()
                                if enCours { Image(systemName: "checkmark").accessibilityHidden(true) }
                            }
                        }
                        .accessibilityAddTraits(enCours ? .isSelected : [])
                    }
                }
                Button("Déconnecter", role: .destructive) { client.deconnecter() }
            }
            if let message = client.message { Text(message).foregroundStyle(.secondary) }
        }
        .navigationTitle("Télécommande")
        .sheet(isPresented: $afficherScanner) {
            NavigationStack {
                ScanQRJumelage { jumelage in
                    afficherScanner = false
                    client.connecter(codeQR: jumelage)
                } indisponible: {
                    afficherScanner = false
                    erreurScanner = true
                }
                .navigationTitle("Scanner le QR code")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Annuler") { afficherScanner = false } }
                }
            }
        }
        .alert("Appareil photo indisponible", isPresented: $erreurScanner) {
            Button("OK", role: .cancel) {}
        } message: {
            Text("Vous pouvez saisir le code affiché sur le Mac.")
        }
        .task { client.chercher() }
        .onChange(of: client.macs) {
            if let macChoisi, !client.macs.contains(macChoisi) { self.macChoisi = nil }
            if macChoisi == nil, client.macs.count == 1 { macChoisi = client.macs.first }
        }
        .onChange(of: macChoisi) { code = "" }
        .onDisappear { client.arreter() }
    }
}
#endif
