// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tout dernier recours : la chaîne d'un pays voisin (« [EXYU] JUGOTON », « ASIA| SPORTS » : DD Sports), ou de ce pays
//! derrière une étiquette de rayon (« Jawy ★ AL HAYAT », « Per- AYENEH TV », « ARENA SPORT 5 FHD HR »).
//! Le nom doit être exact, et porté par une seule fiche au monde sauf si la ligne nomme le pays.
use super::etiquettes::{FINS, QUALITES, tete};
use super::{Associateur, Decision, Statut};
use crate::nettoyage::{Cle, cle, simplifier};
use crate::rubrique::{PAYS_DU_DICTIONNAIRE, pays, pays_abrege, zone};

/// Pays dont les listes se mélangent.
struct Voisinage {
    /// Mots d'un groupe qui la désignent, avant le code du pays (« BH BOSNIA » n'est pas Bahreïn).
    mots: &'static [&'static str],
    pays: &'static [&'static str],
    /// Étiquettes propres à ces listes et le pays qu'elles nomment (vide : une langue ou un rayon).
    etiquettes: &'static [(&'static str, &'static str)],
}

/// Le premier dont un mot est dans le groupe : « |EX| GEORGIA » avant « |EX| SPORT », « IS ICELAND » avant « IS| HOT BOXES » (Israël).
const VOISINAGES: &[Voisinage] = &[
    Voisinage { mots: &["RUSSIA", "RUSSIAN", "BEELINE", "GEORGIA"], pays: &["RU", "UA", "BY", "KZ", "UZ", "AZ", "GE", "AM", "TJ", "TM", "LV", "LT", "EE"], etiquettes: &[] },
    Voisinage { mots: &["SCANDINAVIA", "NORDIC", "ICELAND"], pays: &["SE", "NO", "DK", "FI", "IS"], etiquettes: &[("SW", "SE")] },
    Voisinage {
        mots: &["EXYU", "EX", "BLN", "BLNSP", "SERBIA", "SRBIJA", "SERBIJA", "SERBIJACRNA", "CROATIA", "HRVATSKA", "BOSNA", "BOSNIA", "BOSNIAQUE", "SLOVENIA", "SLOVENIJA", "MONTENEGRO", "CRNOGORSKI", "MACEDONIA", "MAKEDONIJA"],
        pays: &["RS", "HR", "BA", "SI", "ME", "MK", "EXYU"],
        etiquettes: &[("BH", "BA"), ("BIH", "BA"), ("SL", "SI"), ("SLO", "SI"), ("SLOV", "SI"), ("SR", "RS"), ("SRB", "RS"), ("CG", "ME"), ("MAK", "MK"), ("SP", ""), ("EX-YU", "")],
    },
    Voisinage { mots: &["ALBANIA", "ALB", "SHQIP", "KOSOVO", "KOSOVE", "KOSOVA"], pays: &["AL", "MK", "EXYU"], etiquettes: &[("KO", ""), ("XK", ""), ("KS", "")] },
    Voisinage { mots: &["KURD", "KURDI", "KURDISH", "KURDISTAN", "IRAN", "PERSIAN", "FARSI", "AFGHANISTAN", "AFGHAN"], pays: &["IR", "AFG", "KU", "AR", "IQ"], etiquettes: &[("PER", "IR"), ("AFG", "AFG"), ("KD", "KU"), ("AF", "AFG")] },
    Voisinage {
        mots: &["CHINA", "HONGKONG", "TAIWAN", "KOREA", "SKOREA", "KOREAN", "JAPAN", "THAILAND", "VIETNAM", "INDONESIA", "MALAYSIA", "PHILIPPINES", "FILIPINO", "SINGAPORE", "VIDIO", "ASTRO"],
        pays: &["CN", "HK", "TW", "SG", "MY", "ID", "TH", "PH", "KR", "JP", "VN", "KH"],
        etiquettes: &[("VIN", "VN"), ("VT", "VN"), ("SK", "KR"), ("SKR", "KR"), ("THA", "TH"), ("PHI", "PH")],
    },
    Voisinage {
        mots: &["ARAB", "ARABIC", "ARABE", "KSA", "SAUDI", "PALESTINE", "PALASTIN", "SHAHID", "STC", "JAWWY", "EGYPT", "ALGERIA", "MOROCCO", "TUNISIA", "LEBANON", "SYRIA"],
        pays: &["AR", "AE", "SA", "EG", "LB", "IQ", "MA", "KU"],
        etiquettes: &[("JAWY", ""), ("SHAHID", ""), ("CHRIST", ""), ("CHRISTIAN", ""), ("SH", ""), ("SD", "SA"), ("PA", "PS"), ("PS", "PS"), ("QA", "QA"), ("KW", "KW"), ("OM", "OM"), ("BH", "BH"), ("JO", "JO"), ("SY", "SY"), ("YE", "YE"), ("LY", "LY"), ("TN", "TN"), ("DZ", "DZ"), ("UA", "AE"), ("EN", "")],
    },
    Voisinage {
        mots: &["SINHALA", "SRILANKA", "LANKA", "HINDI", "INDIA", "INDIAN", "TAMIL", "TELUGU", "KANNADA", "MALAYALAM", "MARATHI", "GUJARATI", "PUNJABI", "BANGLA", "BENGALI", "BANGLADESH", "PAKISTAN", "URDU", "NEPAL", "NEPALI", "CRICKET", "ASIA"],
        pays: &["IN", "PK", "BD", "LK", "NP", "UK"],
        etiquettes: &[("SRI", "LK"), ("SIN", "LK"), ("BAN", "BD"), ("BJ", ""), ("BD", ""), ("SP", ""), ("EN", ""), ("ENG", ""), ("CA", ""), ("KN", ""), ("MAL", ""), ("ML", ""), ("MR", ""), ("GU", ""), ("PB", ""), ("HI", ""), ("TA", ""), ("TE", "")],
    },
    Voisinage { mots: &["JOYN", "MAGENTA", "MYSPORTS", "GERMANY", "DEUTSCHLAND", "SCHWEIZ"], pays: &["DE", "AT", "CH"], etiquettes: &[("JOYN", "DE"), ("SW", "CH")] },
    Voisinage { mots: &["VLAANDEREN", "VLAAMS", "BELGIE", "NEDERLAND"], pays: &["NL", "BE"], etiquettes: &[("VL", ""), ("VLAANDEREN", ""), ("WALLONIE", ""), ("WA", "")] },
    Voisinage { mots: &["SKYLINK", "CZECH", "SLOVAKIA"], pays: &["CZ", "SK"], etiquettes: &[("SKY", "")] },
    Voisinage { mots: &["CYPRUS", "GREECE"], pays: &["GR", "CY"], etiquettes: &[] },
    Voisinage { mots: &["HEBREW", "ISRAEL", "ISL", "IS"], pays: &["IL"], etiquettes: &[("HE", "IL"), ("IS", "IL"), ("ISL", "IL")] },
    Voisinage { mots: &["AFRICA", "AFR", "AFRIQUE", "DSTV", "AZAM"], pays: &["AF", "ZA"], etiquettes: &[] },
    Voisinage { mots: &["LATINO", "LATIN"], pays: &["LAT", "CL", "CO", "PE", "UY", "EC", "VE", "DO", "CU", "PA", "BO", "PY", "HN", "GT", "CR", "SV", "NI", "PR", "MX", "ARG", "US"], etiquettes: &[] },
    Voisinage { mots: &[], pays: &["HU", "RO"], etiquettes: &[] },
    Voisinage { mots: &[], pays: &["AU", "NZ"], etiquettes: &[] },
    Voisinage { mots: &[], pays: &["UK", "IE", "MT"], etiquettes: &[("IN", ""), ("IN-UK", "")] },
    Voisinage { mots: &[], pays: &["TR"], etiquettes: &[] },
    Voisinage { mots: &[], pays: &["BG"], etiquettes: &[("BU", "BG")] },
    Voisinage { mots: &[], pays: &["US"], etiquettes: &[("SP", ""), ("KIDS", "")] },
];

/// Rayons qui mêlent le monde entier (« UHD CHANNELS », « WORLD CRICKET ») : `pays` vide, tous les pays y sont admis.
const MONDE: Voisinage = Voisinage {
    mots: &["UHD", "ULTRA", "4K", "CRICKET", "HORSE"],
    pays: &[],
    etiquettes: &[("FHD", ""), ("HD", ""), ("PSL", ""), ("WC", ""), ("CR", ""), ("CRB", ""), ("BAB", ""), ("HR", ""), ("HORSE", ""), ("VIP", ""), ("SPORTS", ""), ("SP", ""), ("UHD", ""), ("4K", ""), ("4K/UHD", ""), ("ES", "ES"), ("RU", "RU"), ("CA", "CA")],
};

/// Mentions entre parenthèses qui désignent un autre signal que la chaîne nationale (les villes turques et iraniennes, non).
const AUTRES_SIGNAUX: &[&str] = &["EUROPE", "EUROPA", "AVRUPA", "WORLD", "INTERNATIONAL", "ENGLISH", "ARABIC", "PLUS", "SPORT", "KIDS", "RADIO", "AMERICA"];

/// « Per- AYENEH TV », « Jawy ★ AL HAYAT », « Beeline| X » : l'étiquette en minuscules, que `tete` ne lit pas.
fn tete_souple(s: &str) -> Option<(String, &str)> {
    if let Some((mot, suite)) = tete(s) {
        return Some((mot.to_owned(), suite));
    }
    let nu = s.trim_start_matches(['(', '[', '|', ' ']);
    let fin = nu.find(|c: char| !c.is_ascii_alphabetic())?;
    let (mot, suite) = nu.split_at(fin);
    let suite = suite.strip_prefix("- ").or_else(|| suite.trim_start().strip_prefix(['★', '┃', '▎', '|']))?;
    (2..=9).contains(&mot.len()).then(|| (mot.to_uppercase(), suite.trim_start()))
}

pub(super) fn repli(nom: &str, groupe: Option<&str>, a: &Associateur) -> Option<Decision> {
    // Antilles, Réunion et Afrique francophone : jamais la fiche d'une autre région.
    if zone(nom, groupe, &a.regles) == Some("Caraïbes") || a.regles.outre_mer(nom).is_some() {
        return None;
    }
    let g = simplifier(groupe?);
    let mots: Vec<&str> = g.split(|c: char| !c.is_alphanumeric()).filter(|m| !m.is_empty()).collect();
    if mots.iter().any(|m| ["REUNION", "ANTILLES", "CARAIBES", "CARIBBEAN", "CARRIBEAN"].contains(m)) {
        return None;
    }
    let code = pays("", groupe, &a.regles).or_else(|| pays(nom, None, &a.regles));
    // Un pays latin précis garde ses propres règles (`etiquettes::repli`) : ses voisins ont trop d'homonymes.
    let monde = pays("", groupe, &a.regles).is_none() && zone(nom, groupe, &a.regles).is_none() && !mots.contains(&"KIDS") && mots.iter().any(|m| MONDE.mots.contains(m));
    let v = monde.then_some(&MONDE).or_else(|| VOISINAGES.iter().find(|v| mots.iter().any(|m| v.mots.contains(m)))
        .filter(|v| !v.pays.contains(&"LAT") || code.as_deref().is_none_or(|c| c == "LAT")))
        .or_else(|| VOISINAGES.iter().find(|v| code.as_deref().is_some_and(|c| c != "LAT" && v.pays.first() != Some(&"LAT") && v.pays.contains(&c))))?;
    // Pays nommé par une étiquette ou une mention ; `Err` : un pays étranger à ces listes.
    let lire = |m: &str| -> Result<Option<String>, ()> {
        if let Some((_, p)) = v.etiquettes.iter().find(|(e, _)| *e == m) {
            return Ok((!p.is_empty()).then(|| (*p).to_owned()));
        }
        if v.mots.contains(&m) {
            return Ok(None);
        }
        match pays_abrege(m, groupe).map(str::to_owned).or_else(|| pays(&format!("{m}| X"), None, &a.regles)) {
            Some(c) if monde || v.pays.contains(&c.as_str()) => Ok(Some(c)),
            Some(_) => Err(()),
            None => Ok(None),
        }
    };
    let propre: String = nom.chars().map(|c| match c {
        '⁺' => '+',
        '¹' | '²' | '³' | 'ᴬ'..='ᵪ' | 'ʰ' | 'ʳ' | 'ʷ' | 'ᶜ'..='ᶿ' | 'ⱽ' | '⁰'..='₟' | '◉' | '✪' | '●' | '✦' => ' ',
        c => c,
    }).collect();
    // « |8K| BLUE SPORT 1 |CH| », « 4K: DECASA » : la définition en tête, qui commence par un chiffre.
    let mut s = propre.trim();
    if monde && let Some(suite) = ["4K", "8K", "8ᴋ", "16K"].iter().find_map(|q| s.trim_start_matches('|').strip_prefix(q)?.trim_start().strip_prefix(['|', ':'])) {
        s = suite.trim_start();
    }
    let mut nomme = None;
    while let Some((mot, suite)) = tete_souple(s) {
        let lu = lire(&mot).ok()?;
        // Dans un rayon mondial, seule une étiquette connue s'efface : « PRIME: » est une plateforme.
        if monde && lu.is_none() && !v.mots.contains(&mot.as_str()) && !v.etiquettes.iter().any(|(e, _)| *e == mot) {
            return None;
        }
        nomme = lu.or(nomme);
        s = suite;
    }
    loop {
        s = s.trim_end().trim_end_matches(['-', '|']).trim_end();
        if let Some(base) = QUALITES.iter().find_map(|q| s.strip_suffix(q)?.strip_suffix(' ')) {
            s = base;
            continue;
        }
        if let Some((debut, mention)) = s.strip_suffix([')', ']']).and_then(|t| t.rfind(['(', '[']).map(|i| (&t[..i], t[i + 1..].trim()))) {
            let haut = mention.to_uppercase();
            // « AKSU TV (KAHRAMANMARAS) » : la ville de la chaîne, dans les listes turques et iraniennes.
            let ville = code.as_deref().is_some_and(|c| ["TR", "IR"].contains(&c)) && haut.chars().count() >= 4 && haut.chars().all(char::is_alphabetic) && !AUTRES_SIGNAUX.contains(&haut.as_str());
            match lire(&haut).ok()? {
                Some(p) => nomme = Some(p),
                None if ville || FINS.contains(&haut.as_str()) || v.mots.contains(&haut.as_str()) || v.etiquettes.iter().any(|(e, _)| *e == haut) => {}
                None => return None,
            }
            s = debut;
            continue;
        }
        // « ARENA SPORT 10 UHD HR », « AGRO TV FHD RS », « SPORT KLUB 1 HD |HR| ».
        if let Some((debut, fin)) = s.rsplit_once([' ', '|'])
            && fin.len() == 2 && fin.chars().all(|c| c.is_ascii_uppercase()) && !["ID", "TV"].contains(&fin)
            && let Some(p) = lire(fin).ok()?
        {
            let avant = debut.trim_end().trim_end_matches(['-', '|']).trim_end();
            if avant.len() < debut.len() || debut.ends_with('|') || QUALITES.iter().any(|q| avant.ends_with(&format!(" {q}"))) {
                nomme = Some(p);
                s = avant;
                continue;
            }
        }
        break;
    }
    // « Disney+ USA 10 » sans étiquette, dans une liste américaine : le canal d'une plateforme, déjà écarté plus haut.
    if v.pays.first() == Some(&"US") && s == propre.trim() {
        return None;
    }
    let Cle::Nom(k) = cle(s, &a.sans_refus) else { return None };
    if k.len() < 3 {
        return None;
    }
    if monde && k.len() < 6 && nomme.is_none() {
        return None;
    }
    let sur = |id: &str| Some(Decision { chaine: Some(id.to_owned()), statut: Statut::Auto, score: 1.0 });
    // Le pays que la ligne nomme, puis celui du groupe.
    for p in nomme.iter().chain(code.iter().filter(|_| !monde).filter(|c| nomme.is_none() && v.pays.contains(&c.as_str()))) {
        if let Some((id, statut)) = a.autres.get(p).and_then(|d| d.noms.get(&k)) {
            return if *statut == Statut::Auto { sur(id) } else { None };
        }
    }
    // Un seul porteur au monde, et il est de ces listes. Un nom court ou presque tout en chiffres n'identifie personne.
    // « AL THANYA » veut dire « la deuxième » : chaque pays arabe a la sienne.
    let rang = ["ALOULA", "ALAOULA", "ALTHANYA", "ALTHANIA", "ALTHANIYA", "ALTHALITHA"].contains(&k.as_str());
    if rang || k.chars().filter(|c| c.is_alphabetic()).count() < 4 || k.strip_prefix("CANAL").is_some_and(|x| x.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    // « SY - FREE TV », « AR| AL THANYA » en Algérie, « 8 Канал HD BY » : la ligne ou son groupe nomme un pays, et la chaîne
    // d'un voisin arabe, ou un simple numéro, n'est alors qu'une homonyme.
    let sans_numero: String = k.chars().filter(|c| !c.is_ascii_digit()).collect();
    let numero = ["CHANNEL", "KANAL", "КАНАЛ", "TV", "ТВ"].contains(&sans_numero.as_str());
    let precis = nomme.as_deref().into_iter().chain(code.as_deref()).find(|c| *c != "AR");
    let homonyme = |p: &str| (v.pays.first() == Some(&"AR") || numero) && p != "AR" && precis.is_some_and(|n| n != p);
    // Une fiche partagée a plusieurs pays porteurs : un seul qui convient suffit, quel que soit l'ordre de lecture.
    let porteurs: Vec<_> = a.autres.iter().map(|(p, d)| (p.as_str(), &d.noms)).chain([(PAYS_DU_DICTIONNAIRE, &a.noms)])
        .filter_map(|(p, noms)| noms.get(&k).map(|f| (p, f))).collect();
    let (_, (id, _)) = porteurs.first()?;
    (porteurs.iter().all(|(_, (autre, statut))| autre == id && *statut == Statut::Auto)
        && porteurs.iter().any(|(p, _)| (monde || v.pays.contains(p)) && !homonyme(p))).then(|| sur(id))?
}
