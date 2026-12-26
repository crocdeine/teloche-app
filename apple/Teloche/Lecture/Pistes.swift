// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import Foundation
#if os(macOS)
import VLCKit
#else
import MobileVLCKit // même API 3.7 sur iPhone
#endif

/// Lecture défensive de `VLCMedia.tracksInformation` (tableau de dictionnaires).
struct Pistes {
    var largeur = 0
    var hauteur = 0
    var imagesParSeconde: Double?
    var codecVideo: String?
    var codecAudio: String?
    var nombreAudio = 0
    var canauxAudio: Int?
    var frequenceAudio: Int?
    /// Langues des pistes audio, en code à deux lettres (« fr », « en ») ; sans les pistes « und ».
    var languesAudio: [String] = []

    init() {}

    /// Code de langue d'une piste (« fre », « fra », « fr ») en deux lettres ; nil si inconnu.
    static func langue(_ code: String) -> String? {
        // Codes ISO 639-2 « bibliographiques » que Foundation ne connaît pas.
        let biblio = ["fre": "fra", "ger": "deu", "dut": "nld", "chi": "zho", "cze": "ces", "gre": "ell", "per": "fas",
                      "alb": "sqi", "arm": "hye", "baq": "eus", "bur": "mya", "geo": "kat", "ice": "isl", "mac": "mkd",
                      "may": "msa", "rum": "ron", "slo": "slk", "tib": "bod", "wel": "cym"]
        let c = code.trimmingCharacters(in: .whitespaces).lowercased()
        let deux = Locale.Language(identifier: biblio[c] ?? c).languageCode?.identifier(.alpha2)
        return deux.flatMap { $0.count == 2 ? $0 : nil }
    }

    init(_ infos: [Any]) {
        for case let piste as [String: Any] in infos {
            let type = piste[VLCMediaTracksInformationType] as? String
            let fourcc = (piste[VLCMediaTracksInformationCodec] as? NSNumber)?.uint32Value
            let codec = fourcc.map { VLCMedia.codecName(forFourCC: $0, trackType: type ?? "") }
            if type == VLCMediaTracksInformationTypeVideo, hauteur == 0 {
                largeur = (piste[VLCMediaTracksInformationVideoWidth] as? NSNumber)?.intValue ?? 0
                hauteur = (piste[VLCMediaTracksInformationVideoHeight] as? NSNumber)?.intValue ?? 0
                let num = (piste[VLCMediaTracksInformationFrameRate] as? NSNumber)?.doubleValue ?? 0
                let den = (piste[VLCMediaTracksInformationFrameRateDenominator] as? NSNumber)?.doubleValue ?? 0
                imagesParSeconde = den > 0 && num > 0 ? num / den : nil
                codecVideo = codec
            } else if type == VLCMediaTracksInformationTypeAudio {
                nombreAudio += 1
                if let l = (piste[VLCMediaTracksInformationLanguage] as? String).flatMap(Self.langue), !languesAudio.contains(l) {
                    languesAudio.append(l)
                }
                if codecAudio == nil {
                    codecAudio = codec
                    canauxAudio = (piste[VLCMediaTracksInformationAudioChannelsNumber] as? NSNumber)?.intValue
                    frequenceAudio = (piste[VLCMediaTracksInformationAudioRate] as? NSNumber)?.intValue
                }
            }
        }
    }
}
