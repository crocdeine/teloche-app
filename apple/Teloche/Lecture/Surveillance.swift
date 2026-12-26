// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import CoreGraphics
import Foundation
import ImageIO

/// Décide si le flux en cours est en panne, à partir de relevés réguliers.
/// Jamais sur une coupure brève : chaque règle demande une durée continue.
/// Bascule automatique seulement pour une panne avérée de l'image ou du flux ;
/// son coupé, son haché ou décalé et buffering sont une simple `gene` : le lecteur met en avant le
/// bouton « Autre flux », sans jamais changer de flux tout seul (aucun faux positif toléré).
nonisolated struct Surveillance: Sendable {
    /// Réglages (écran noir : 15 s).
    var sansDonnees: Duration = .seconds(10)
    var figee: Duration = .seconds(10)
    var noir: Duration = .seconds(15)
    /// Buffering : la vidéo prend plus de `attenteMax` de retard sur l'heure
    /// réelle dans la fenêtre (10 % d'une minute). VLC 3 ne signale pas la reprise après un chargement :
    /// on compare donc son horloge de lecture à l'horloge réelle.
    var attenteMax: Duration = .seconds(6)
    var fenetreAttente: Duration = .seconds(60)
    /// Même capture d'une fois sur l'autre (image renvoyée sans fin) alors que les données arrivent.
    var captureFigee: Duration = .seconds(30)
    /// Le son arrivait puis plus rien, alors que l'image continue.
    var sansSon: Duration = .seconds(10)
    /// Noir ou figé plus court que la bascule : compté dans le bilan à partir de cette durée.
    var incidentImage: Duration = .seconds(4)
    /// Son haché ou désynchronisé : plus de `incidentsSonMax` incidents signalés par VLC dans la fenêtre.
    var incidentsSonMax = 10
    var fenetreSon: Duration = .seconds(60)
    /// Radio : l'image est fixe ou noire par nature, on ne la juge pas.
    var imageFixe = false

    /// Pour le bilan : secondes d'écran noir ou figé (séquences de plus de `incidentImage`)
    /// et secondes sans aucune donnée reçue, même quand elles ne font pas basculer.
    private(set) var noirCumule: Duration = .zero
    private(set) var sansDonneesCumule: Duration = .zero
    private(set) var incidentsSonCumules = 0
    private var incidentsSon: [Duration] = []
    private var incidentDepuis: Duration?
    private var identiqueDepuis: Duration?
    private var dernier: Duration?
    private var audio: Int?
    private var audioDepuis: Duration = .zero
    /// Un flux sans aucune piste son n'est pas « coupé » : on ne juge qu'après avoir entendu du son.
    private var sonEntendu = false

    private var octets: Int?
    private var octetsDepuis: Duration = .zero
    private var images: Int?
    private var imagesDepuis: Duration = .zero
    private var noirDepuis: Duration?
    /// Retard pris par la vidéo à chaque relevé (instant, retard), dans la fenêtre.
    private var attentes: [(Duration, Duration)] = []
    private var lu: Duration?
    /// Retards signés : l'écart entre deux relevés varie un peu (± 0,2 s), il se compense.
    private var attenteSignee: Duration = .zero
    /// Gêne en cours (« son coupé », « buffering », « son haché ») ; `nil` dès qu'elle cesse.
    private(set) var gene: String?
    /// Pour le bilan : temps total passé à attendre (buffering), même sans bascule.
    var attenteCumulee: Duration { max(.zero, attenteSignee) }

    /// VLC vient de signaler un son joué en retard ou en avance (trou comblé par du silence, rattrapage).
    mutating func incidentSon(a t: Duration) {
        incidentsSon.append(t)
        incidentsSonCumules += 1
    }

    /// Après une pause voulue : on repart de zéro, sauf les cumuls du bilan.
    mutating func reprendre() {
        finirIncident(a: dernier ?? .zero)
        audio = nil; sonEntendu = false
        octets = nil; images = nil; noirDepuis = nil; identiqueDepuis = nil; dernier = nil; attentes = []; lu = nil; incidentsSon = []
        gene = nil
    }

    /// Secondes d'écran noir ou figé, séquence en cours comprise.
    func noirTotal(a t: Duration) -> Duration {
        guard let d = incidentDepuis, t - d >= incidentImage else { return noirCumule }
        return noirCumule + (t - d)
    }

    private mutating func finirIncident(a t: Duration) {
        noirCumule = noirTotal(a: t)
        incidentDepuis = nil
    }

    /// Relevé à l'instant `t` (depuis la première image) ; renvoie la raison d'une panne avérée
    /// (et met `gene` à jour).
    /// `noire` : `nil` si la capture d'image n'est pas disponible (ne compte ni pour ni contre).
    /// `identique` : la capture est la même que la précédente ; `nil` si l'une manque.
    /// `audio` : blocs de son décodés depuis le début ; `nil` si inconnu.
    /// `lu` : position de lecture de la vidéo (horloge de VLC) ; `nil` si inconnue.
    mutating func examiner(a t: Duration, octets: Int, images: Int, noire: Bool?, identique: Bool? = nil,
                           audio: Int? = nil, lu: Duration? = nil) -> String? {
        if let lu, let avant = self.lu, let d = dernier {
            let ecart = t - d, avance = lu - avant
            // Saut de l'horloge (changement de programme, reprise du flux) : relevé ignoré.
            if avance >= .zero, avance <= ecart + .seconds(5) {
                attentes.append((t, ecart - avance))
                attenteSignee += ecart - avance
            }
        }
        if lu != nil { self.lu = lu }
        if let audio, audio != self.audio {
            if self.audio != nil { sonEntendu = true }
            self.audio = audio
            audioDepuis = t
        }
        if let d = dernier, octets == self.octets { sansDonneesCumule += t - d }
        dernier = t
        if octets != self.octets { self.octets = octets; octetsDepuis = t }
        if images != self.images { self.images = images; imagesDepuis = t }
        if imageFixe {
            imagesDepuis = t
        } else {
            switch noire {
            case true: noirDepuis = noirDepuis ?? t
            case false: noirDepuis = nil
            case nil: break
            }
            switch identique {
            case true: identiqueDepuis = identiqueDepuis ?? t
            case false: identiqueDepuis = nil
            case nil: break
            }
            if noirDepuis != nil || identiqueDepuis != nil {
                incidentDepuis = incidentDepuis ?? min(noirDepuis ?? t, identiqueDepuis ?? t)
            } else if noire != nil || identique != nil {
                finirIncident(a: t)
            }
        }
        attentes.removeAll { t - $0.0 > fenetreAttente }
        incidentsSon.removeAll { t - $0 > fenetreSon }

        if t - octetsDepuis >= sansDonnees { return "plus de données" }
        if t - imagesDepuis >= figee { return "image figée" }
        if let debut = noirDepuis, t - debut >= noir { return "écran noir" }
        if let debut = identiqueDepuis, t - debut >= captureFigee { return "image figée" }
        gene = if sonEntendu, t - audioDepuis >= sansSon { "son coupé" }
            else if attentes.reduce(Duration.zero, { $0 + $1.1 }) > attenteMax { "buffering" }
            else if incidentsSon.count > incidentsSonMax { "son haché" }
            else { nil }
        return nil
    }
}

/// Une image est « noire » si elle est sombre **et** uniforme (pas une scène de nuit).
nonisolated enum ImageNoire {
    /// Niveaux de gris 0-255 d'une petite capture (32 × 18).
    /// Noire si au moins 96 % des pixels sont sombres (principe du filtre `blackdetect` de FFmpeg,
    /// LGPL, seuils seulement) : le logo incrusté d'une chaîne en panne ne cache plus l'écran noir.
    static func estNoire(_ gris: [UInt8]) -> Bool {
        guard !gris.isEmpty else { return false }
        let sombres = gris.count { $0 < 32 }
        return Double(sombres) >= 0.96 * Double(gris.count)
    }

    /// Deux captures quasi identiques (écart moyen sous un demi-niveau de gris) : image figée.
    /// Une vraie image, même calme, bouge toujours un peu (bruit, compression, incrustations).
    static func identiques(_ a: [UInt8], _ b: [UInt8]) -> Bool {
        guard a.count == b.count, !a.isEmpty else { return false }
        let ecart = zip(a, b).reduce(0.0) { $0 + abs(Double($1.0) - Double($1.1)) }
        return ecart / Double(a.count) < 0.5
    }

    /// Lit une capture PNG en niveaux de gris 32 × 18 ; `nil` si le fichier manque ou est illisible.
    static func lire(_ fichier: URL) -> [UInt8]? {
        guard let source = CGImageSourceCreateWithURL(fichier as CFURL, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else { return nil }
        let (l, h) = (32, 18)
        var pixels = [UInt8](repeating: 0, count: l * h)
        let dessine = pixels.withUnsafeMutableBytes { tampon -> Bool in
            guard let ctx = CGContext(data: tampon.baseAddress, width: l, height: h, bitsPerComponent: 8, bytesPerRow: l,
                                      space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return false }
            ctx.draw(image, in: CGRect(x: 0, y: 0, width: l, height: h))
            return true
        }
        return dessine ? pixels : nil
    }
}

/// Bandes noires autour de l'image utile (« Ajuster automatiquement »), lues sur les
/// petites captures de la surveillance (32 × 18, niveaux de gris).
nonisolated enum Cadre {
    struct Bandes: Equatable { var haut = 0, bas = 0, gauche = 0, droite = 0 } // en lignes / colonnes de 32 × 18

    /// Bandes présentes sur les 3 dernières captures, à l'identique ; `nil` s'il n'y en a pas (rien
    /// à recadrer) ou si l'image est entièrement noire. Un seul pixel clair suffit à garder une ligne.
    static func bandes(_ captures: [[UInt8]], largeur l: Int = 32, hauteur h: Int = 18) -> Bandes? {
        guard captures.count >= 3, captures.allSatisfy({ $0.count == l * h }) else { return nil }
        let sombre = { (i: Int) in captures.allSatisfy { $0[i] < 24 } }
        let ligne = { (y: Int) in (0..<l).allSatisfy { sombre(y * l + $0) } }
        let colonne = { (x: Int) in (0..<h).allSatisfy { sombre($0 * l + x) } }
        var b = Bandes()
        while b.haut < h / 2, ligne(b.haut) { b.haut += 1 }
        while b.bas < h / 2, ligne(h - 1 - b.bas) { b.bas += 1 }
        while b.gauche < l / 2, colonne(b.gauche) { b.gauche += 1 }
        while b.droite < l / 2, colonne(l - 1 - b.droite) { b.droite += 1 }
        if b == Bandes() || b.haut == h / 2 || b.gauche == l / 2 { return nil }
        return b
    }

    /// Géométrie de recadrage VLC « LxH+X+Y » en pixels de la vidéo.
    static func geometrie(_ b: Bandes, video: CGSize, largeur l: Int = 32, hauteur h: Int = 18) -> String? {
        guard video.width > 0, video.height > 0 else { return nil }
        let px = video.width / CGFloat(l), py = video.height / CGFloat(h)
        let x = Int(CGFloat(b.gauche) * px), y = Int(CGFloat(b.haut) * py)
        let w = Int(video.width) - x - Int(CGFloat(b.droite) * px), hh = Int(video.height) - y - Int(CGFloat(b.bas) * py)
        return "\(w)x\(hh)+\(x)+\(y)"
    }
}
