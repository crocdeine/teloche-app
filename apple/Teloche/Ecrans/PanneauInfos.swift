// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI

/// Panneau d'informations : les variantes de la chaîne, classées, avec leur mesure.
struct PanneauInfos: View {
    @Environment(SeanceLecture.self) private var seance
    @Environment(GuideTV.self) private var guide
    @State private var grille: ChaineListe?
    /// Mac : bouton de fermeture dans le panneau, car celui de la barre passe dans « » » quand la place manque.
    var fermer: (() -> Void)?

    var body: some View {
        List {
            if let c = seance.chaine {
                Section("Variantes de \(c.nom)") {
                    ForEach(seance.variantes, id: \.id) { v in
                        CarteVariante(variante: v, enLecture: v.id == seance.variante) { seance.lireVariante(v.id) }
                    }
                    Button("Analyser maintenant") { Task { await seance.mesures.analyser(chaine: c.id) } }
                    // Sur iPhone, ce panneau recouvre l'écran : l'avancement s'affiche ici, pas en alerte.
                    if let a = seance.mesures.analyse, a.chaine == c.id, let texte = seance.mesures.texteAnalyse {
                        Text(texte)
                            .font(.caption).foregroundStyle(.secondary)
                    }
                }
            }
            if let c = seance.chaine {
                Section("Guide") {
                    if let e = guide.enCours[c.id], e.enCours != nil || e.suivant != nil {
                        if let p = e.enCours { LigneProgramme(programme: p) }
                        if let p = e.suivant { LigneProgramme(programme: p, resume: false) }
                    } else {
                        Text("Pas de programme pour cette chaîne.").foregroundStyle(.secondary)
                    }
                    Button("Tous les programmes…") { grille = c }
                }
            }
        }
        .overlay {
            if seance.chaine == nil { ContentUnavailableView("Aucune chaîne en cours", systemImage: "play.tv") }
        }
        .safeAreaInset(edge: .top, spacing: 0) {
            if let fermer { EntetePanneau(titre: String(localized: "Infos"), fermer: fermer) }
        }
        .sheet(item: $grille) { GrilleChaine(chaine: $0) }
    }

    /// « 1920×1080 · 50 i/s · H.264 · 6,4 Mb/s · Dolby 5.1 », « En file de mesure » sinon.
    static func detail(_ v: VarianteLecture) -> String {
        guard let h = v.hauteur else { return String(localized: "En file de mesure") }
        let debit = v.debitKbps.map { (Double($0) / 1000).formatted(.number.precision(.fractionLength(1))) + " Mb/s" }
        return [v.largeur.map { "\($0)×\(h)" } ?? "\(h)p", v.imagesS.map { String(localized: "\(Int($0.rounded())) i/s") },
                v.codecVideo.map(codec), debit, son(v)].compactMap { $0 }.joined(separator: " · ")
    }

    /// Nom court du codec vidéo donné par VLC.
    static func codec(_ nom: String) -> String {
        let n = nom.uppercased()
        if n.contains("HEVC") || n.contains("265") { return "HEVC" }
        if n.contains("264") || n.contains("AVC") { return "H.264" }
        if n.contains("MPEG-2") || n.contains("MP2V") { return "MPEG-2" }
        return String(nom.split(separator: " ").first ?? "")
    }

    /// « Mesurée il y a 2 minutes » d'après la date UTC du cœur.
    static func date(_ texte: String?, maintenant: Date = .now) -> String? {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "UTC")
        f.dateFormat = "yyyy-MM-dd HH:mm:ss"
        guard let texte, let d = f.date(from: texte) else { return nil }
        guard maintenant.timeIntervalSince(d) >= 60 else { return String(localized: "Mesurée à l’instant") }
        let r = RelativeDateTimeFormatter()
        r.locale = .current
        return String(localized: "Mesurée \(r.localizedString(for: d, relativeTo: maintenant))")
    }

    /// « FHD (1080p50) · Dolby 5.1 » ou « Non mesurée » : jamais tiré du nom.
    static func mesure(_ v: VarianteLecture) -> String {
        guard let q = v.qualite, let h = v.hauteur else { return String(localized: "Non mesurée") }
        let ips = v.imagesS.map { "\(Int($0.rounded()))" } ?? ""
        return (["\(q.libelle) (\(h)p\(ips))"] + [son(v)].compactMap { $0 }).joined(separator: " · ")
    }

    /// « Son bas », « Stéréo », « 5.1 », « Dolby 5.1 »… ; `nil` si le son n'a pas été mesuré.
    static func son(_ v: VarianteLecture) -> String? {
        guard let niveau = v.son else { return nil }
        if niveau == .mauvais { return String(localized: "Son bas") }
        let canaux: String? = switch v.canauxAudio ?? 2 {
        case 8...: "7.1"
        case 6...: "5.1"
        default: nil
        }
        let codec = v.codecAudio?.uppercased() ?? ""
        let dolby = ["AC3", "AC-3", "A52", "EAC3", "E-AC3"].contains { codec.contains($0) }
        guard let canaux else { return dolby ? String(localized: "Dolby stéréo") : String(localized: "Stéréo") }
        return dolby ? "Dolby \(canaux)" : canaux
    }
}

/// Titre et croix en haut d'un panneau posé à côté de l'image (Mac).
struct EntetePanneau: View {
    let titre: String
    let fermer: () -> Void

    var body: some View {
        HStack {
            Text(titre).font(.headline).accessibilityAddTraits(.isHeader)
            Spacer()
            Button(action: fermer) {
                Image(systemName: "xmark").frame(width: 28, height: 28).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .foregroundStyle(.secondary)
            .accessibilityLabel("Fermer « \(titre) »")
            .help("Fermer")
        }
        .padding(.horizontal, Jetons.Espace.m)
        .padding(.vertical, Jetons.Espace.s)
        .background(.bar)
    }
}

/// Carte d'une variante : source, badge mesuré, détail, date ; fond surface élevée en lecture.
private struct CarteVariante: View {
    let variante: VarianteLecture
    let enLecture: Bool
    let lire: () -> Void

    var body: some View {
        let v = variante
        Button(action: lire) {
            VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
                HStack {
                    Text(v.nomSource).font(.headline).lineLimit(1)
                    Spacer()
                    BadgeQualite(qualite: v.qualite)
                }
                if v.horsLigne {
                    Text("Hors ligne").font(.caption.bold()).foregroundStyle(Jetons.Couleur.erreur)
                } else {
                    if let a = v.alerte { BadgeAlerte(alerte: a) }
                    Text(PanneauInfos.detail(v)).font(.caption.monospacedDigit()).foregroundStyle(.secondary).lineLimit(2)
                }
                let date = [PanneauInfos.date(v.mesureeLe), enLecture ? String(localized: "en lecture") : nil].compactMap { $0 }
                if !date.isEmpty { Text(date.joined(separator: " · ")).font(.caption2).foregroundStyle(.secondary) }
            }
            .padding(Jetons.Espace.s)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(enLecture ? Jetons.Couleur.surfaceElevee : .clear, in: .rect(cornerRadius: Jetons.Rayon.moyen))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .help(v.nomBrut)
        .accessibilityHint(enLecture ? "En lecture" : "Lire cette variante")
    }
}
