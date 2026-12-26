// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import SwiftUI
import ImageIO

extension View {
    /// Taille minimale d'une feuille, sur Mac seulement : l'iPhone (environ 400 points de large) impose la
    /// sienne, et un minimum plus grand couperait le titre et les boutons.
    @ViewBuilder func tailleMinimaleMac(largeur: CGFloat, hauteur: CGFloat) -> some View {
        #if os(macOS)
        frame(minWidth: largeur, minHeight: hauteur)
        #else
        self
        #endif
    }

    /// Petit titre centré dans la barre sur iPhone ; sans effet sur Mac.
    @ViewBuilder func titreCompact() -> some View {
        #if os(iOS)
        navigationBarTitleDisplayMode(.inline)
        #else
        self
        #endif
    }
}

/// Badge de qualité mesurée (SD, HD, FHD, UHD) ; « non mesurée » en gris. Jamais tiré du nom.
struct BadgeQualite: View {
    let qualite: Qualite?

    var body: some View {
        Text(qualite?.libelle ?? String(localized: "non mesurée"))
            .font(.footnote.weight(qualite == nil ? .regular : .semibold))
            .foregroundStyle(qualite == nil ? Jetons.Couleur.texteSecondaire : Jetons.Couleur.texte)
            .padding(.horizontal, Jetons.Espace.s)
            .padding(.vertical, 2)
            .background(Jetons.Couleur.surfaceElevee, in: .rect(cornerRadius: Jetons.Rayon.petit))
            .fixedSize()
            .accessibilityLabel(qualite.map { "Qualité \($0.libelle)" } ?? "Qualité non mesurée")
    }
}

/// Alerte d'un flux (historique des 7 derniers jours) : « instable » ou « écran noir ».
struct BadgeAlerte: View {
    let alerte: AlerteFlux

    var body: some View {
        Label(alerte.libelle, systemImage: alerte == .ecranNoir ? "rectangle.slash" : "wifi.exclamationmark")
            .font(.caption.bold())
            .foregroundStyle(alerte == .ecranNoir ? Jetons.Couleur.erreur : Jetons.Couleur.alerte)
            .help(alerte.explication)
    }
}

extension AlerteFlux {
    var libelle: String {
        switch self {
        case .instable: String(localized: "Instable")
        case .ecranNoir: String(localized: "Écran noir")
        }
    }

    var explication: String {
        switch self {
        case .instable: String(localized: "Coupures ou chargements répétés ces 7 derniers jours : le secours l'évite.")
        case .ecranNoir: String(localized: "Image noire ou figée plusieurs fois ces 7 derniers jours : le secours l'évite.")
        }
    }
}

/// Logo de chaîne : choix de la chaîne, pack, fournisseur ou une bulle neutre avec l'abréviation.
struct LogoChaine: View {
    @Environment(Modele.self) private var modele
    let chaine: ChaineListe
    var taille: CGFloat = 32
    @ScaledMetric private var echelle: CGFloat = 1

    var body: some View {
        Group {
            if let image = Self.image(modele.logo(de: chaine.id), version: modele.versionLogos) {
                image.resizable().scaledToFit()
            } else {
                Circle().fill(Jetons.Couleur.surfaceElevee)
                    .overlay {
                        Text(Self.abreviation(chaine.nom))
                            .font(.system(size: taille * echelle * 0.32, weight: .semibold))
                            .foregroundStyle(Jetons.Couleur.texte)
                            .minimumScaleFactor(0.5)
                    }
            }
        }
        .frame(width: taille * echelle, height: taille * echelle)
        .modifier(ChargementLogo(id: chaine.id))
        .accessibilityHidden(true) // le nom de la chaîne est lu à côté
    }

    /// « France 2 » → F2, « TF1 » → TF1, « Arte » → ART, « La Chaîne parlementaire » → LCP.
    static func abreviation(_ nom: String) -> String {
        let mots = nom.split(whereSeparator: { !$0.isLetter && !$0.isNumber })
        let texte: String = if mots.count <= 1 {
            String(mots.first?.prefix(3) ?? "")
        } else {
            String(mots.map { $0.allSatisfy(\.isNumber) ? String($0) : String($0.prefix(1)) }.joined().prefix(3))
        }
        return texte.isEmpty ? "?" : texte.uppercased()
    }

    // Les listes et l’aperçu d’un grand pack ne doivent pas retenir les originaux.
    @MainActor private static let cache: NSCache<NSString, CGImage> = {
        let cache = NSCache<NSString, CGImage>()
        cache.totalCostLimit = 24 * 1024 * 1024
        return cache
    }()

    @MainActor static func image(_ url: URL?, version: Int) -> Image? {
        cgImage(url, version: version).map { Image(decorative: $0, scale: 1) }
    }

    /// Vignette du logo ; `pixels` plus grand pour le grand logo fondu des tuiles.
    @MainActor static func cgImage(_ url: URL?, version: Int, pixels: Int = 192) -> CGImage? {
        guard let url else { return nil }
        let cle = "\(version):\(pixels):\(url.path)" as NSString
        if let image = cache.object(forKey: cle) { return image }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: pixels
        ]
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { return nil }
        cache.setObject(image, forKey: cle, cost: image.bytesPerRow * image.height)
        return image
    }

    /// Teinte et saturation dominantes : moyenne des pixels opaques assez vifs ; nil si le logo est gris
    /// (noir, blanc, argent) : la tuile reste alors grise.
    static func teinte(_ image: CGImage) -> (teinte: Double, saturation: Double)? {
        let cote = 24
        var octets = [UInt8](repeating: 0, count: cote * cote * 4)
        let dessine: Bool = octets.withUnsafeMutableBytes { tampon in
            guard let contexte = CGContext(data: tampon.baseAddress, width: cote, height: cote, bitsPerComponent: 8,
                                           bytesPerRow: cote * 4, space: CGColorSpaceCreateDeviceRGB(),
                                           bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
            contexte.draw(image, in: CGRect(x: 0, y: 0, width: cote, height: cote))
            return true
        }
        guard dessine else { return nil }
        var somme = (r: 0.0, v: 0.0, b: 0.0), nombre = 0.0
        for i in stride(from: 0, to: octets.count, by: 4) where octets[i + 3] > 200 {
            let (r, v, b) = (Double(octets[i]) / 255, Double(octets[i + 1]) / 255, Double(octets[i + 2]) / 255)
            let haut = max(r, v, b), bas = min(r, v, b)
            guard haut > 0.24, (haut - bas) / haut > 0.35 else { continue }
            somme = (somme.r + r, somme.v + v, somme.b + b)
            nombre += 1
        }
        guard nombre > 0 else { return nil }
        let (r, v, b) = (somme.r / nombre, somme.v / nombre, somme.b / nombre)
        let haut = max(r, v, b), ecart = haut - min(r, v, b)
        guard ecart > 0 else { return nil }
        var h = haut == r ? (v - b) / ecart : haut == v ? 2 + (b - r) / ecart : 4 + (r - v) / ecart
        h = (h / 6).truncatingRemainder(dividingBy: 1)
        return (h < 0 ? h + 1 : h, ecart / haut)
    }
}

/// Fond des tuiles du Salon et de la Mosaïque (variante B) :
/// la tuile prend la couleur du logo, plus sombre à gauche pour le texte, et le grand logo net se fond vers la gauche.
/// Sans logo, ou avec un logo gris, la tuile reste dans le gris des jetons.
struct FondLogoChaine: View {
    @Environment(Modele.self) private var modele
    let chaine: ChaineListe
    let rayon: CGFloat

    var body: some View {
        let image = LogoChaine.cgImage(modele.logo(de: chaine.id), version: modele.versionLogos, pixels: 384)
        let teinte = image.flatMap(LogoChaine.teinte)
        ZStack {
            if let teinte {
                let s = min(teinte.saturation, 0.75)
                LinearGradient(colors: [Color(hue: teinte.teinte, saturation: s, brightness: 0.24),
                                        Color(hue: teinte.teinte, saturation: s, brightness: 0.5)],
                               startPoint: .leading, endPoint: .trailing)
            } else {
                Jetons.Couleur.surfaceElevee
            }
            if let image {
                GeometryReader { cadre in
                    Image(decorative: image, scale: 1).resizable().scaledToFit()
                        .frame(width: cadre.size.width * 0.5, height: cadre.size.height * 1.15)
                        .mask(LinearGradient(stops: [.init(color: .clear, location: 0.05), .init(color: .black, location: 0.65)],
                                             startPoint: .leading, endPoint: .trailing))
                        .position(x: cadre.size.width * 0.81, y: cadre.size.height / 2)
                }
            }
        }
        .clipShape(.rect(cornerRadius: rayon))
        // Sans le petit logo, c'est le fond qui demande le chargement du logo de la chaîne.
        .modifier(ChargementLogo(id: chaine.id))
        .accessibilityHidden(true)
    }
}

/// « Ma source — Téléchargement des chaînes · 9 Mo   3/7 » au-dessus d'une barre d'étapes.
struct LigneAvancement: View {
    let nom: String
    let avancement: Avancement?

    var body: some View {
        VStack(alignment: .leading, spacing: Jetons.Espace.xs) {
            HStack(spacing: Jetons.Espace.s) {
                Text(nom).fontWeight(.semibold)
                Text(avancement.map(Modele.texte) ?? String(localized: "Préparation…"))
                    .foregroundStyle(Jetons.Couleur.texteSecondaire)
                Spacer(minLength: 0)
                if let a = avancement {
                    Text("\(a.numero)/\(a.total)").monospacedDigit().foregroundStyle(Jetons.Couleur.texteSecondaire)
                }
            }
            .font(.footnote)
            .lineLimit(1)
            if let a = avancement {
                ProgressView(value: Double(a.numero), total: Double(a.total))
            } else {
                ProgressView().progressViewStyle(.linear)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// Bandeau discret sous la liste pendant une actualisation : la liste reste utilisable,
/// la nouvelle remplace l'ancienne d'un coup à la fin.
struct BandeauActualisation: View {
    @Environment(Modele.self) private var modele
    @Environment(GuideTV.self) private var guide

    var body: some View {
        if !modele.enActualisation.isEmpty || guide.actualisation {
            VStack(alignment: .leading, spacing: Jetons.Espace.s) {
                ForEach(modele.sources.filter { modele.enActualisation.contains($0.id) }, id: \.id) { s in
                    LigneAvancement(nom: s.nom, avancement: modele.avancements[s.id])
                }
                if guide.actualisation { LigneAvancement(nom: guide.titreEtape, avancement: guide.etape?.avancement) }
            }
            .padding(.horizontal, Jetons.Espace.m)
            .padding(.vertical, Jetons.Espace.s)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(.bar)
            .accessibilityElement(children: .combine)
        }
    }
}
