// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Rubriques : un flux qu'aucune chaîne du dictionnaire ne reconnaît reste visible, rangé
//! d'après son pays (« Autre FR », « Autre DE »…), ou en « Flux en continu » ou « Événements PPV »
//! d'après les motifs des règles, quel que soit son pays (sous-catégorie : « Flux en continu › Suède »).
//! Ces deux rubriques forment le faux pays « Thématiques et PPV » (`THEMATIQUES`), affiché ou non
//! comme un pays (décidé le 2026-12-13).
//! Deux flux de même nom nettoyé et de même rubrique forment une seule ligne ; jamais une chaîne.

use crate::association::titre_de_rubrique;
use crate::nettoyage::{cle, est_separateur, simplifier, Cle, Regles};
use std::collections::{HashMap, HashSet};

pub const FLUX: &str = "Flux en continu";
pub const OUTRE_MER: &str = "Outre-mer";
/// Radios françaises ; ailleurs, le code du pays suit (« Radio BE »).
pub const RADIO: &str = "Radio";
/// Faux pays à part, donc masqué tant qu'on ne le coche pas.
pub const ADULTES: &str = "Adultes";
pub const CODE_ADULTES: &str = "ADULTES";
pub const CANADA: &str = "Canada";
pub const EVENEMENTS: &str = "Événements PPV";
/// Code du faux pays qui regroupe les flux en continu et les événements PPV de tous les pays.
pub const THEMATIQUES: &str = "THEMES";

/// Noms relus un par un qui ne sont pas des chaînes : boucles, événements, radios, titres de liste.
const NOMS_RELUS: &str = include_str!("../../donnees/noms-thematiques.json");

/// Nom d'un pays pour une sous-catégorie : celui de son dictionnaire (« Royaume-Uni »), sinon son code.
fn nom_pays(code: &str) -> String {
    use std::sync::OnceLock;
    static NOMS: OnceLock<Vec<(String, String)>> = OnceLock::new();
    let noms = NOMS.get_or_init(|| {
        let mut v: Vec<(String, String)> = crate::dictionnaire::AUTRES_PAYS
            .iter()
            .filter_map(|(c, j)| serde_json::from_str::<serde_json::Value>(j).ok().and_then(|d| d["nom"].as_str().map(|n| ((*c).to_owned(), n.to_owned()))))
            .collect();
        v.push((PAYS_DU_DICTIONNAIRE.to_owned(), "France".to_owned()));
        v
    });
    noms.iter().find(|(c, _)| c == code).map_or_else(|| code.to_owned(), |(_, n)| n.clone())
}
/// Pays du dictionnaire chargé (ses préfixes acceptés).
// Limite : un seul dictionnaire (France) ; un code par dictionnaire quand d'autres pays arriveront.
pub const PAYS_DU_DICTIONNAIRE: &str = "FR";

/// Codes pays reconnus en tête de nom ou de groupe (ISO 3166, plus UK et EN des listes IPTV).
const CODES: &str = "AD AE AF AL AM AO AR AT AU AZ BA BB BD BE BF BG BH BI BJ BO BR BY CA CD CF CG CH CI CL CM CN CO CR CU CV CY CZ \
DE DJ DK DO DZ EC EE EG EN ES FI FR GE GH GM GN GR GT HK HN HR HT HU ID IE IL IN IQ IR IS IT JM JO JP KE KG KH KM KR KW KZ \
LB LK LT LU LV LY MA MD ME MK ML MR MT MX MY MZ NE NG NI NL NO NP NZ OM PA PE PH PK PL PR PS PT PY QA RO RS RU RW SA SD \
SE SG SI SK SN SO SV SY TD TG TH TJ TM TN TR TW TZ UA UG UK US UY UZ VE VN YE ZA ZM ZW EXYU KU ARG CAR LAT AFG";

/// Variantes de codes et noms de pays vers le code affiché.
const EQUIVALENTS: &[(&str, &str)] = &[
    ("GB", "UK"), ("GBR", "UK"), ("FRA", "FR"), ("FRANCE", "FR"), ("FRENCH", "FR"), ("GER", "DE"), ("DEU", "DE"),
    ("ITA", "IT"), ("ESP", "ES"), ("POR", "PT"), ("USA", "US"), ("NED", "NL"), ("NLD", "NL"), ("BEL", "BE"),
    ("SUI", "CH"), ("SW", "SE"), ("SH", "CH"), ("SWE", "SE"), ("SWEDEN", "SE"), ("SVERIGE", "SE"), ("SCHWEIZ", "CH"), ("SWISS", "CH"), ("SUISSE", "CH"), ("SWITZERLAND", "CH"),
    ("BELGIQUE", "BE"), ("BELGIUM", "BE"), ("BELGIE", "BE"), ("TUR", "TR"), ("POL", "PL"), ("ALB", "AL"), ("RUS", "RU"), ("IND", "IN"), ("NIG", "NG"), ("CAN", "CA"), ("CAFR", "CA"), ("CANADA", "CA"), ("NOR", "NO"), ("KURD", "KU"), ("KRD", "KU"), ("KURDISTAN", "KU"), ("AFGHANISTAN", "AFG"), ("CHL", "CL"), ("CHILE", "CL"), ("COL", "CO"), ("COLOMBIA", "CO"), ("IRL", "IE"), ("IRELAND", "IE"), ("MLT", "MT"), ("MALTA", "MT"), ("UKR", "UA"), ("UKRAINE", "UA"), ("PER", "PE"), ("PERU", "PE"), ("ARM", "AM"), ("ARMENIA", "AM"), ("IRAQ", "IQ"), ("URU", "UY"), ("URUGUAY", "UY"), ("SVK", "SK"), ("LITHUANIA", "LT"), ("LATVIA", "LV"), ("EST", "EE"), ("ESTONIA", "EE"), ("KSA", "SA"), ("ISR", "IL"), ("SAF", "ZA"), ("SLOV", "SI"), ("THAI", "TH"), ("RDOM", "DO"), ("DOMR", "DO"), ("BIH", "BA"),
    // Noms anglais des pays (« INT | Spain », « EU | NETHERLANDS »).
    ("SPAIN", "ES"), ("NETHERLANDS", "NL"), ("NETHERLAND", "NL"), ("DUTCH", "NL"), ("GERMANY", "DE"), ("DEUTSCHLAND", "DE"), ("ITALY", "IT"), ("PORTUGAL", "PT"), ("POLAND", "PL"), ("POLISH", "PL"), ("ROMANIA", "RO"), ("TURKEY", "TR"), ("GREECE", "GR"), ("BRAZIL", "BR"), ("BRASIL", "BR"), ("MEXICO", "MX"), ("DENMARK", "DK"), ("NORWAY", "NO"), ("FINLAND", "FI"), ("HUNGARY", "HU"), ("RUSSIA", "RU"), ("ALBANIA", "AL"), ("BULGARIA", "BG"), ("SERBIA", "RS"), ("CROATIA", "HR"), ("CZECH", "CZ"), ("KURDISH", "KU"), ("TELEGU", "IN"), ("INDIAN", "IN"), ("INR", "IN"),
    // Rayons par langue des listes d'Asie (« ASIA| KANNADA ») : l'Inde. Bengali et ourdou sont partagés avec ses voisins.
    ("INDIA", "IN"), ("HINDI", "IN"), ("TAMIL", "IN"), ("TELUGU", "IN"), ("KANNADA", "IN"), ("MALAYALAM", "IN"), ("MARATHI", "IN"), ("GUJARATI", "IN"), ("PUNJABI", "IN"), ("BHOJPURI", "IN"), ("ODIA", "IN"),
     ("UAE", "AE"), ("ECU", "EC"), ("ARAB", "AR"), ("ARABES", "AR"), ("ECUADOR", "EC"), ("VENEZUELA", "VE"), ("AZE", "AZ"), ("LBN", "LB"), ("ARGENTINA", "ARG"), ("CARIB", "CAR"), ("CARIBBEAN", "CAR"), ("LATIN", "LAT"), ("LATINO", "LAT"), ("LAM", "LAT"), ("INDIA", "IN"), ("HINDI", "IN"), ("TAMIL", "IN"), ("TELUGU", "IN"), ("MALAYALAM", "IN"), ("MARATHI", "IN"), ("GUJARATI", "IN"), ("PUNJABI", "IN"), ("KANNADA", "IN"), ("PAKISTAN", "PK"), ("ISRAEL", "IL"), ("DSTV", "ZA"), ("AUS", "AU"), ("AUSTRIA", "AT"), ("AUSTRALIA", "AU"), ("SRB", "RS"), ("CRO", "HR"), ("HRV", "HR"), ("ROU", "RO"), ("BUL", "BG"), ("HUN", "HU"), ("CZE", "CZ"), ("GRE", "GR"), ("DEN", "DK"), ("DNK", "DK"), ("FIN", "FI"),
];

/// Codes à deux sens, que le groupe ou le mot suivant départage : « CG » (Congo, ou Crna Gora), « SO » (Somalie, ou le bouquet Solo),
/// « BH » (Bahreïn, ou la Bosnie de « BOSNIAQUE (BOSNA HERCEGOVINA) »).
const AMBIGUS: &[&str] = &["SW", "SH", "AUS", "VN", "CG", "SO", "BH"];

/// États américains dont le code est aussi celui d'un pays : « CO KUSA NBC 9 », « GA (D) » dans un groupe américain.
const ETATS: &[&str] = &["AL", "AR", "AZ", "CA", "CO", "DE", "GA", "ID", "IL", "IN", "LA", "MA", "MD", "ME", "MN", "MO", "MS", "MT", "NE", "PA", "SD", "TN", "VA"];

/// Pays sans dictionnaire à eux : leurs lignes vont avec celles du dictionnaire qui porte leurs chaînes.
const SANS_DICTIONNAIRE: &[(&str, &str)] = &[
    ("AR", "BH DZ JO KW LY MR OM PS QA SD SY TN YE"),
    ("AF", "AO BF BI BJ CD CF CG CI CM CV DJ GH GM GN KE KM ML MZ NE NG RW SN SO TD TG TZ UG ZM ZW"),
    ("CAR", "BB JM"),
    ("UK", "EN"),
    ("RO", "MD"),
    ("CA", "QC"),
];

/// Code du dictionnaire qui porte les chaînes d'un pays : « DZ » → AR ; un pays qui a le sien garde son code.
pub(crate) fn code_du_dictionnaire(pays: &str) -> &str {
    SANS_DICTIONNAIRE.iter().find(|(_, l)| l.split(' ').any(|c| c == pays)).map_or(pays, |(d, _)| d)
}

/// Marques de zone qui précèdent parfois le pays dans un groupe (`EU | FR | Sport`).
const ZONES: &[&str] = &["EU", "INT", "WORLD", "VIP", "AS", "ASIA", "BLN"];

/// Noms lus dans un groupe seulement : en tête d'un nom, « Dominican (NY) vs STAC » est une équipe.
const PAYS_DE_GROUPE: &[(&str, &str)] = &[
    ("PANAMA", "PA"), ("DOMINICAN", "DO"), ("DOMINICANA", "DO"), ("R-DOMINICAN", "DO"), ("CUBA", "CU"), ("BOLIVIA", "BO"), ("PARAGUAY", "PY"), ("HONDURAS", "HN"), ("GUATEMALA", "GT"), ("VENEZULA", "VE"), ("EQUATOR", "EC"), ("CHILI", "CL"), ("CARRIBEAN", "CAR"), ("CARIBBIEAN", "CAR"),
    ("SLOVENIA", "SI"), ("SLOVAKIA", "SK"), ("BOSNIA", "BA"), ("MONTENEGRO", "ME"), ("MACEDONIA", "MK"), ("CYPRUS", "CY"), ("MOROCCO", "MA"), ("IRAN", "IR"), ("VIETNAM", "VN"), ("THAILAND", "TH"),
    ("INDONESIA", "ID"), ("MALAYSIA", "MY"), ("PHILIPPINES", "PH"), ("SINGAPORE", "SG"), ("CHINA", "CN"), ("JAPAN", "JP"), ("KOREA", "KR"), ("HONGKONG", "HK"), ("AZERBAIJAN", "AZ"), ("GEORGIA", "GE"),
    ("KAZAKHSTAN", "KZ"), ("UZBEKISTAN", "UZ"), ("BANGLADESH", "BD"), ("NEPAL", "NP"), ("LANKA", "LK"), ("HUNGARIA", "HU"), ("HRVATSKA", "HR"), ("SRBIJA", "RS"), ("POLSKA", "PL"), ("ESPANA", "ES"),
    ("CONGO", "CD"), ("HEBREW", "IL"), ("LUXEMBOURG", "LU"), ("ICELAND", "IS"), ("BELARUS", "BY"), ("NICARAGUA", "NI"), ("SALVADOR", "SV"),
    ("PUERTO", "PR"), ("INDONESIAN", "ID"), ("TURKMENISTAN", "TM"), ("TAJIKISTAN", "TJ"), ("KYRGYZSTAN", "KG"), ("TAIWAN", "TW"), ("SRILANKA", "LK"), ("SINHALA", "LK"), ("KOSOVO", "AL"), ("TURKISH", "TR"),
    ("PORTUGUESE", "PT"), ("BOSNIAQUE", "BA"), ("BOSNA", "BA"), ("NEDERLAND", "NL"),
];

/// Rayons lus avant leur étiquette, qui dit autre chose (« SK| SOUTH KOREA », « SA SOUTH AMERICA »). `""` : aucun pays.
const RAYONS_D_ABORD: &[(&str, &str)] = &[
    (" SOUTH KOREA ", "KR"), (" SOUTH AFRICA ", "ZA"), (" SOUTH AMERICA ", "LAT"), (" AZAM NETWORK ", "AF"), (" CR CRICKET ", ""), (" HR HORSE RACING ", ""),
];
/// Rayons qui nomment leur pays à leur façon (« |ISL| ✪ KIDS », « EX-YU- DOCU »), quand rien d'autre n'a répondu.
const RAYONS: &[(&str, &str)] = &[
    (" AFR ", "AF"), (" SOMALIA ", "AF"), (" ISLAND ", "IS"), (" ISL ", "IL"), (" EX ", "EXYU"), (" EXSP ", "EXYU"), (" BLN ", "EXYU"), (" LA GENERAL ", "LAT"), (" WI INTERNATIONAL ", "TM"),
    (" ANTILLEN ", "CAR"), (" CHINESE SPORT ", "HK"), (" SCANDINAVIAN ", "SE"), (" EZIDXAN ", "KU"), (" EU IT ", "IT"), (" BEIN MEDIA ", "AR"), (" BEIN MAX ", "AR"),
    (" ASIA SPORTS ", "IN"), (" AS SPORTS ", "IN"), (" ASIA ENGLISH ", "IN"), (" AS ENGLISH ", "IN"), (" BEE STAR ON ", "IN"), (" BEE STARZPLAY ", "IN"), (" YUPP ", "IN"), (" ASSAM ", "IN"),
    (" BANGLA ", "BD"), (" BENGALI ", "BD"),
];

/// Le rayon dont les mots se suivent dans un groupe déjà simplifié.
fn rayon(g: &str, table: &[(&str, &'static str)]) -> Option<&'static str> {
    let mut mots = String::from(" ");
    for m in g.split(|c: char| !c.is_alphanumeric()).filter(|m| !m.is_empty()) {
        mots.push_str(m);
        mots.push(' ');
    }
    table.iter().find(|(m, _)| mots.contains(m)).map(|(_, p)| *p)
}

/// Étiquette qui n'a pas son sens habituel dans ce groupe (« SA » chez DSTV est l'Afrique du Sud) : le pays qu'elle y désigne, `""` pour aucun.
fn selon_groupe(mot: &str, groupe: Option<&str>) -> Option<&'static str> {
    if [PAYS_DU_DICTIONNAIRE, "EXYU"].contains(&mot) || SENS_UNIQUE.contains(&mot) { None } else { crate::association::de_liste(mot, &groupe?.to_uppercase()) }
}

/// Codes qui n'abrègent jamais un autre pays : « DE » reste l'Allemagne (« DE| RTL » dans une liste du DENMARK), « CA » le Canada (« CA (Carib) FEVA »),
/// « RS » la Serbie (« RS: Prva Life » dans une liste RUSSIA). « AU » (Autriche) et « PR » (Pérou) : le jeu réel attend
/// « aucune chaîne » pour ces lignes.
const SENS_UNIQUE: &[&str] = &["DE", "CA", "RS", "AU", "PR"];

/// Certaines listes mettent une étiquette, souvent leur nom, devant chaque groupe (« Étiquette ║ PT| PORTUGAL ») : seul ce qui suit compte.
pub(crate) fn sans_etiquette(groupe: &str) -> &str {
    groupe.rsplit('║').next().unwrap_or(groupe).trim_start()
}

/// Pays écrit en toutes lettres dans le groupe et dont `mot` est l'abréviation : « [CR] CROATIA », « IS| ISRAEL VIP »,
/// « [SE] SERBIA ». Les listes n'emploient pas toujours le code officiel (CR est le Costa Rica) : le nom l'emporte.
pub(crate) fn pays_abrege(mot: &str, groupe: Option<&str>) -> Option<&'static str> {
    if !(2..=3).contains(&mot.len()) || SENS_UNIQUE.contains(&mot) {
        return None;
    }
    simplifier(groupe?).split(|c: char| !c.is_alphanumeric()).filter(|m| m.len() >= 4 && m.chars().next() == mot.chars().next()).find_map(|m| {
        let mut lettres = m.chars();
        mot.chars().all(|c| lettres.any(|l| l == c)).then(|| nom_complet(m))?
    })
}

/// Code d'un pays écrit en toutes lettres.
fn nom_complet(mot: &str) -> Option<&'static str> {
    EQUIVALENTS.iter().chain(PAYS_DE_GROUPE).find(|(v, _)| v.len() >= 4 && *v == mot).map(|(_, c)| *c)
}

/// Premier mot d'un groupe d'Amérique : une zone (« AM| CHILE », « LAT| PERU », « |SA| LATINO ») ou un code mal choisi
/// (« CL COLOMBIA », « VN VENEZUELA »). Un pays d'Amérique latine en toutes lettres juste après l'emporte.
const ZONES_AMERIQUE: &[&str] = &["AM", "LAT", "LATINO", "LATIN", "LA", "SA", "AMERICA", "CH", "CI", "CL", "VN", "AG", "EC", "CHI"];

/// Pays et zones d'Amérique latine et des Caraïbes.
pub(crate) const LATINS: &[&str] = &["LAT", "CAR", "CL", "CO", "PE", "UY", "EC", "VE", "DO", "CU", "PA", "BO", "PY", "HN", "GT", "CR", "SV", "NI", "PR", "MX", "ARG", "BR"];

fn code_pays(mot: &str, r: &Regles) -> Option<String> {
    if r.est_accepte(mot) {
        return Some(PAYS_DU_DICTIONNAIRE.into());
    }
    if let Some((_, c)) = EQUIVALENTS.iter().find(|(v, _)| *v == mot) {
        return Some((*c).into());
    }
    CODES.split_whitespace().any(|c| c == mot).then(|| mot.to_owned())
}

/// Pays en tête d'un nom (`FR | X`, `[DE] X`, `FR-CAR| X`, `FR X` pour un code des règles),
/// et la suite du nom.
fn en_tete<'a>(s: &'a str, r: &Regles) -> Option<(String, &'a str)> {
    let t = s.trim_start_matches(|c: char| !c.is_alphanumeric());
    // Le tiret peut coller le préfixe au service (« CA-DAZN 1 »).
    if let Some(reste) = t.strip_prefix("CA-") {
        return Some(("CA".into(), reste.trim_start()));
    }
    let fin = t.find(|c: char| !(c.is_ascii_alphabetic() || c == '-')).unwrap_or(t.len());
    let mot = t[..fin].trim_end_matches('-');
    let reste = &t[fin..];
    let apres = reste.trim_start();
    // « AT&T » n'est pas une étiquette de l'Autriche.
    let separe = apres.starts_with(est_separateur) && !reste.starts_with('&') || t[..fin].ends_with('-');
    // « AL » sans séparateur est l'article arabe (« Al Jazeera »), pas l'Albanie.
    let code_des_regles = mot.len() == 2 && !crate::nettoyage::PAS_PAYS_SANS_SEPARATEUR.contains(&mot) && (r.est_accepte(mot) || r.est_refuse(mot)) && reste.starts_with(char::is_whitespace);
    if mot.is_empty() || !(separe || code_des_regles) {
        return None;
    }
    let code = code_pays(mot, r).or_else(|| mot.split('-').next().and_then(|m| code_pays(m, r)))?;
    Some((code, apres.trim_start_matches(|c: char| est_separateur(c) || c.is_whitespace())))
}

/// Pays d'un flux : en tête du nom, entre parenthèses ou crochets à la fin du nom, sinon dans
/// les deux premiers mots du groupe (le second seulement après une zone : `EU | FR`).
pub fn pays(nom: &str, groupe: Option<&str>, r: &Regles) -> Option<String> {
    let n = simplifier(nom);
    if let Some((c, _)) = en_tete(&n, r) {
        // « (AR) Claro TNT » dans un groupe argentin : AR est l'Argentine, pas l'arabe.
        if c == "AR" && du_groupe(groupe, r).as_deref() == Some("ARG") {
            return Some("ARG".to_owned());
        }
        // « LAT - CANAL 10 » dans « |AM| URUGUAY » : la zone en tête, le pays dans le groupe.
        if c == "LAT" && let Some(g) = du_groupe(groupe, r).filter(|g| LATINS.contains(&g.as_str())) {
            return Some(g);
        }
        // « SW » (Suède le plus souvent, Suisse parfois) et « SH » (Suisse, ou Shahid) : le groupe tranche s'il nomme un pays.
        let debut = n.trim_start_matches(|c: char| !c.is_alphanumeric());
        let mot = debut.split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or_default();
        if let Some(p) = selon_groupe(mot, groupe) {
            return if p.is_empty() { du_groupe(groupe, r) } else { Some(p.to_owned()) };
        }
        // Un indicatif de station (« KUSA ») ou la marque « (D) » suit le code d'un État ; « MT | Missoula | CBS KPAX » dans une liste locale.
        if ETATS.contains(&mot) && du_groupe(groupe, r).as_deref() == Some("US") {
            let suivant = debut[mot.len()..].split_whitespace().next().unwrap_or_default();
            if suivant == "(D)" || suivant == "|" && simplifier(groupe?).contains("LOCAL") || matches!(suivant.len(), 3..=4) && suivant.starts_with(['K', 'W']) && mot != "IN" {
                return Some("US".to_owned());
            }
        }
        if let Some(g) = pays_abrege(mot, groupe).or_else(|| (mot == "SO" && simplifier(groupe?).contains("SOLO")).then_some("AR")) {
            return Some(g.to_owned());
        }
        return if AMBIGUS.contains(&mot) { du_groupe(groupe, r).or(Some(c)) } else { Some(c) };
    }
    let t = n.trim_end();
    if let Some(debut) = t.strip_suffix([')', ']']).and_then(|x| x.rfind(['(', '['])) {
        let mot = t[debut + 1..t.len() - 1].trim();
        if let Some(p) = selon_groupe(mot, groupe) {
            return if p.is_empty() { du_groupe(groupe, r) } else { Some(p.to_owned()) };
        }
        if let Some(c) = pays_abrege(mot, groupe).map(str::to_owned).or_else(|| code_pays(mot, r)) {
            // « WAPA HD [LAT] » dans « LATINO | PUERTO RICO ».
            if c == "LAT" && let Some(g) = du_groupe(groupe, r).filter(|g| LATINS.contains(&g.as_str())) {
                return Some(g);
            }
            return if AMBIGUS.contains(&mot) { du_groupe(groupe, r).or(Some(c)) } else { Some(c) };
        }
    }
    let p = du_groupe(groupe, r)?;
    // « Pink Action FHD RS » dans « |EX| ✪ SERBIJA » : le dernier mot précise le pays.
    if p == "EXYU" && let Some((_, c)) = t.rsplit_once(' ').and_then(|(_, m)| [("RS", "RS"), ("HR", "HR"), ("MNE", "ME")].into_iter().find(|(f, _)| *f == m)) {
        return Some(c.to_owned());
    }
    Some(p)
}

/// Zone française d'un groupe : `Caraïbes` (bouquet des Antilles, rangé en outre-mer)
/// ou `AF` (Canal+ Afrique), pour une ligne de France ou sans pays. Ces lignes ne prennent jamais la fiche de métropole.
pub fn zone(nom: &str, groupe: Option<&str>, r: &Regles) -> Option<&'static str> {
    let g = simplifier(groupe?);
    if !pays(nom, groupe, r).is_none_or(|p| p == PAYS_DU_DICTIONNAIRE) {
        return None;
    }
    if r.caraibes_groupes.iter().any(|m| g.contains(m.as_str())) {
        Some("Caraïbes")
    } else if r.afrique_groupes.iter().any(|m| g.contains(m.as_str())) {
        Some("AF")
    } else {
        None
    }
}

fn du_groupe(groupe: Option<&str>, r: &Regles) -> Option<String> {
    let g = simplifier(groupe?);
    if g.contains("ARGENTIN") {
        return Some("ARG".to_owned());
    }
    if let Some(p) = rayon(&g, RAYONS_D_ABORD) {
        return (!p.is_empty()).then(|| p.to_owned());
    }
    pays_du_groupe(&g, groupe, r).or_else(|| rayon(&g, RAYONS).map(str::to_owned))
}

fn pays_du_groupe(g: &str, groupe: Option<&str>, r: &Regles) -> Option<String> {
    // « EST EU- SLOVENIA » : l'Europe de l'Est, pas l'Estonie.
    let g = g.strip_prefix("EST EU").unwrap_or(g);
    let mut mots = g.split(|c: char| !(c.is_alphanumeric() || c == '-')).map(|m| m.trim_matches('-')).filter(|m| !m.is_empty());
    let premier = mots.next()?;
    // « SK: France », « UK| UKRAINE HD » : le pays en toutes lettres l'emporte sur le code qui le précède.
    if premier.len() <= 3 && let Some(c) = mots.clone().next().and_then(nom_complet) {
        return Some(c.to_owned());
    }
    if let Some(c) = pays_abrege(premier, groupe) {
        return Some(c.to_owned());
    }
    if AMBIGUS.contains(&premier) {
        // « [SW] SWISS FHD », « SW | DAZN SWITZERLAND » : un nom de pays en toutes lettres plus loin précise.
        if let Some(c) = mots.clone().filter(|m| m.len() >= 4).find_map(|m| code_pays(m, r)) {
            return Some(c);
        }
    }
    let nomme = |m: &str| PAYS_DE_GROUPE.iter().find(|(v, _)| *v == m).map(|(_, c)| (*c).to_owned()).or_else(|| code_pays(m, r));
    // « LA- R-DOMINICAN », « LAT| R. DOMINICANA » : le pays est au premier ou au second mot qui suit.
    if ZONES_AMERIQUE.contains(&premier)
        && let Some(c) = mots.clone().take(2).filter(|m| m.len() >= 4).filter_map(nomme).find(|c| LATINS.contains(&c.as_str()))
    {
        return Some(c);
    }
    // « EU | EXYU CROATIA », « ASIA | VISION+ INDONESIA » : le pays en toutes lettres un peu plus loin.
    let suivant = |mots: &mut dyn Iterator<Item = &str>| mots.take(3).find_map(nom_complet).map(str::to_owned);
    match nomme(premier) {
        Some(c) if c == "EXYU" => suivant(&mut mots).or(Some(c)),
        Some(c) => Some(c),
        None if ZONES.contains(&premier) => {
            let second = mots.next()?;
            match nomme(second) {
                Some(c) if c != "EXYU" => Some(c),
                autre => suivant(&mut mots).or(autre),
            }
        }
        // « ENGLISH UK | PRIME », « ENGLISH US | NHL », « ENGLISH | IRELAND ».
        None if premier == "ENGLISH" => mots.next().filter(|m| ["UK", "US", "IRELAND"].contains(m)).and_then(nomme),
        None => None,
    }
}

/// Nom montré : sans pays en tête ni en fin, sans mentions de qualité ou techniques (`FR | MGG TV FHD` → `MGG TV`).
pub fn nom_affiche(nom: &str, r: &Regles) -> String {
    let n = simplifier(nom);
    // On travaille sur le texte d'origine (casse et accents) ; le préfixe est repéré sur sa forme simplifiée.
    let debut = match en_tete(&n, r) {
        Some((_, suite)) => nom.chars().count() - suite.chars().count(),
        None => 0,
    };
    let reste: String = nom.chars().skip(debut).collect();
    let mut mots: Vec<&str> = reste
        .split_whitespace()
        .filter(|m| {
            let s: String = simplifier(m).chars().filter(|c| c.is_alphanumeric()).collect();
            !s.is_empty() && !r.bruit.contains(&s)
        })
        .collect();
    if mots.last().is_some_and(|m| m.starts_with(['(', '[']) && pays(m, None, r).is_some()) {
        mots.pop();
    }
    let texte = mots.join(" ");
    let propre = texte.trim_matches(|c: char| est_separateur(c) && c != '!' && c != '+' && c != ')' || c.is_whitespace());
    if propre.is_empty() { nom.trim().to_owned() } else { propre.to_owned() }
}

/// Le nom finit par une fréquence de la bande FM (« RYTHMOS 94.9 »).
fn frequence_fm(n: &str) -> bool {
    n.split_whitespace().last().filter(|m| m.contains('.')).and_then(|m| m.parse::<f32>().ok()).is_some_and(|f| (87.5..=108.0).contains(&f))
}

/// Rubrique d'un flux non reconnu, et l'identifiant de sa ligne ; `None` s'il ne doit pas être montré.
pub struct Classeur {
    regles: Regles,
    /// Règles où tout pays est accepté : la clé ne dépend pas du pays, la rubrique le porte.
    sans_refus: Regles,
    ignores: HashSet<String>,
    /// Clé d'un nom relu (`NOMS_RELUS`) et la liste qui le porte.
    relus: HashMap<String, String>,
}

pub struct Rubrique {
    pub id: String,
    pub categorie: String,
    pub nom: String,
    /// Place parmi les rubriques : flux, événements, outre-mer, pays du dictionnaire, autres pays, pays inconnu.
    pub ordre: i64,
}

impl Classeur {
    pub fn new(regles: Regles) -> Classeur {
        let mut sans_refus = regles.clone();
        sans_refus.pays_acceptes.append(&mut sans_refus.pays_refuses);
        let ignores = regles.ignores_noms.iter().filter_map(|n| match cle(n, &regles) { Cle::Nom(k) => Some(k), _ => None }).collect();
        let relus = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(NOMS_RELUS).expect("noms-thematiques.json").into_iter()
            .flat_map(|(liste, noms)| noms.as_array().cloned().unwrap_or_default().into_iter().map(move |n| (liste.clone(), n)))
            .filter_map(|(liste, n)| match cle(n.as_str()?, &sans_refus) { Cle::Nom(k) => Some((k, liste)), _ => None })
            .collect();
        Classeur { regles, sans_refus, ignores, relus }
    }

    /// Nom qui ne désigne aucune chaîne : « TX (D) », « LIVE 3 », « KIDS MOVIES 2 »,
    /// une marque inconnue suivie d'un genre, ou un titre d'émission en arabe. `n` est déjà simplifié.
    fn vague(&self, n: &str, pays: Option<&str>) -> Option<(&'static str, i64)> {
        let r = &self.regles;
        // Deux mots qui n'en font qu'un : « SCI-FI 2 » (« FI » seul est un mot de nom, « Hi Fi »).
        let n = &[("SCI-FI", "SCIFI"), ("SCI FI", "SCIFI"), ("STAND-UP", "STANDUP"), ("STAND UP", "STANDUP"), ("POP UP", "POPUP")].iter().fold(n.to_owned(), |n, (a, b)| n.replace(a, b));
        let mut suite = en_tete(n, r).map_or(n.as_str(), |(_, s)| s).trim_end();
        if pays == Some("US") && n.trim_start().get(2..).is_some_and(|s| s.starts_with(" (D)")) {
            return Some((EVENEMENTS, 2));
        }
        // La marque de source ou de pays à la fin : « LIVE 2 (A) », « FOOTBALL 9 FHD [ES] ».
        while let Some((debut, _)) = suite.strip_suffix([')', ']']).and_then(|s| s.rsplit_once(['(', '['])).filter(|(d, m)| !d.trim().is_empty() && m.len() <= 3) {
            suite = debut.trim_end();
        }
        let mots: Vec<&str> = suite.split(|c: char| !(c.is_alphanumeric() || matches!(c, '+' | '&'))).filter(|m| !m.is_empty() && !r.bruit.iter().any(|b| b == m)).collect();
        let chiffres = |m: &str| m.chars().all(|c| c.is_ascii_digit());
        // « … MOVIES 10 EN » : la langue derrière le numéro.
        let mots = match mots.split_last() {
            Some((l, debut)) if ["EN", "ENG", "AR", "FR", "IN", "IND", "ES", "TR"].contains(l) && debut.last().is_some_and(|m| chiffres(m)) => debut.to_vec(),
            _ => mots,
        };
        let noms: Vec<&str> = mots.iter().copied().filter(|m| !chiffres(m)).collect();
        // Les listes arabes écrivent les chaînes en lettres latines ; en arabe, ce sont des titres et des artistes.
        if !noms.is_empty() && noms.iter().all(|m| m.chars().all(|c| matches!(c, '\u{600}'..='\u{6ff}'))) && !suite.contains("قنا") {
            return Some((FLUX, 1));
        }
        let dans = |l: &[String], m: &str| l.iter().any(|x| x == m);
        let (flux, evenement) = (|m: &str| dans(&r.flux_vagues, m), |m: &str| dans(&r.evenements_vagues, m));
        if !noms.is_empty() && noms.iter().all(|m| flux(m) || evenement(m)) {
            return Some(if noms.iter().any(|m| flux(m)) { (FLUX, 1) } else { (EVENEMENTS, 2) });
        }
        let connus = noms.iter().rev().take_while(|m| dans(&r.flux_genres, m)).count();
        let rayon = mots.len() >= 3 && chiffres(mots[mots.len() - 1]) && dans(&r.flux_catalogues, mots[mots.len() - 2]);
        (connus > 0 || rayon).then_some((FLUX, 1))
    }

    pub fn classer(&self, nom: &str, groupe: Option<&str>) -> Option<Rubrique> {
        let (r, groupe) = (&self.regles, groupe.map(sans_etiquette));
        let n = simplifier(nom);
        if titre_de_rubrique(nom) || r.ignores_motifs.iter().any(|m| n.contains(m.as_str())) {
            return None;
        }
        let Cle::Nom(k) = cle(nom, &self.sans_refus) else { return None };
        let g = groupe.map(simplifier).unwrap_or_default();
        if r.adultes_groupes.iter().any(|m| g.contains(m.as_str())) {
            return Some(Rubrique { id: format!("~{ADULTES}~{k}"), nom: nom_affiche(nom, r), categorie: ADULTES.to_owned(), ordre: 7 });
        }
        if let Some((cat, suite)) = r.outre_mer(nom) {
            // Une seule catégorie « Outre-mer » ; le territoire va dans le nom (« TF1 (Réunion) »).
            let nom = format!("{} ({cat})", nom_affiche(suite, r));
            return Some(Rubrique { id: format!("~{OUTRE_MER}~{cat}~{k}"), nom, categorie: OUTRE_MER.to_owned(), ordre: 3 });
        }
        let zone = zone(nom, groupe, r);
        if zone == Some("Caraïbes") {
            let nom = format!("{} (Caraïbes)", nom_affiche(nom, r));
            return Some(Rubrique { id: format!("~{OUTRE_MER}~Caraïbes~{k}"), nom, categorie: OUTRE_MER.to_owned(), ordre: 3 });
        }
        // Un groupe québécois l'emporte sur un préfixe `FR` : chaîne canadienne de langue française.
        let quebec = r.canada_groupes.iter().any(|m| g.contains(m.as_str()));
        let pays = if quebec { Some("CA".to_owned()) } else if let Some(z) = zone { Some(z.to_owned()) } else { pays(nom, groupe, r) };
        let pays = pays.map(|p| code_du_dictionnaire(&p).to_owned());
        let dans = |noms: &[String], groupes: &[String]| noms.iter().any(|m| n.contains(m.as_str())) || groupes.iter().any(|m| g.contains(m.as_str()));
        let mot = |mots: &[String]| n.split(|c: char| !c.is_alphanumeric()).any(|m| mots.iter().any(|x| x == m));
        let francais = pays.as_deref().is_none_or(|p| p == PAYS_DU_DICTIONNAIRE);
        let relu = self.relus.get(&k).map_or("", String::as_str);
        if relu == "titres" || francais && self.ignores.contains(&k) {
            return None;
        }
        // Flux en continu et événements : tous pays, rangés par pays d'origine.
        let theme = if relu == "flux" {
            Some((FLUX, 1))
        } else if relu == "evenements" {
            Some((EVENEMENTS, 2))
        } else if dans(&r.flux_noms, &r.flux_groupes) {
            Some((FLUX, 1))
        } else if mot(&r.evenements_mots) || dans(&r.evenements_noms, &r.evenements_groupes) {
            Some((EVENEMENTS, 2))
        } else {
            self.vague(&n, pays.as_deref())
        };
        // Radios de tous les pays ; les motifs de noms (« NOSTALGIE ») ne valent que pour la France, et une télé de radio reste une télé.
        let radio = relu == "radios" || mot(&r.radios_mots) && (francais || !n.contains("TV")) || frequence_fm(&n)
            || dans(if francais { &r.radios_noms } else { &[] }, &r.radios_groupes)
            || { let ligne = format!("{g} > {n}"); r.radios_partout.iter().any(|m| ligne.contains(m.as_str())) };
        let (categorie, ordre) = if let (Some((t, o)), false) = (theme, radio) {
            match pays.as_deref() {
                Some(p) => (format!("{t} › {}", nom_pays(p)), o),
                None => (t.to_owned(), o),
            }
        } else if radio {
            // Sans pays : inconnu, sauf le nom d'une radio française (« NOSTALGIE »).
            match pays.as_deref().unwrap_or(if dans(&r.radios_noms, &[]) { PAYS_DU_DICTIONNAIRE } else { crate::pays::PAYS_INCONNU }) {
                PAYS_DU_DICTIONNAIRE => (RADIO.to_owned(), 3),
                p => (format!("{RADIO} {p}"), 3),
            }
        } else if francais {
            match &pays {
                Some(p) => (format!("Autre {p}"), 4),
                None => ("Autre".to_owned(), 6),
            }
        } else if quebec {
            // Pas de sous-catégories dans la liste : « Canada › Québec » se range comme une catégorie à part.
            (format!("{CANADA} › Québec"), 5)
        } else if pays.as_deref() == Some("CA") {
            (CANADA.to_owned(), 5)
        } else {
            (format!("Autre {}", pays.unwrap()), 5)
        };
        Some(Rubrique { id: format!("~{categorie}~{k}"), nom: nom_affiche(nom, r), categorie, ordre })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classeur() -> Classeur {
        let d: serde_json::Value = serde_json::from_str(include_str!("../../donnees/dictionnaires/france.json")).unwrap();
        Classeur::new(Regles::depuis_json(&d["regles"]))
    }

    fn rub(nom: &str, groupe: Option<&str>) -> Option<(String, String)> {
        classeur().classer(nom, groupe).map(|r| (r.categorie, r.nom))
    }

    fn cat(nom: &str, groupe: Option<&str>) -> Option<String> {
        rub(nom, groupe).map(|r| r.0)
    }

    #[test]
    fn adultes_par_le_groupe_seulement() {
        assert_eq!(cat("+18 | Dark X", Some("XXX | Adults")).as_deref(), Some(ADULTES));
        assert_eq!(cat("24/7 XXX FM Therapy 1", Some("Foradults")).as_deref(), Some(ADULTES));
        assert_ne!(cat("US Stingray Pop Adult", Some("US | Music")).as_deref(), Some(ADULTES));
        assert_ne!(cat("24/7 SEX EDUCATION", Some("24/7 COMEDY VIP")).as_deref(), Some(ADULTES));
    }

    #[test]
    fn pays_par_le_nom_puis_par_le_groupe() {
        let r = &classeur().regles;
        assert_eq!(pays("FR| MGG TV", None, r).as_deref(), Some("FR"));
        assert_eq!(pays("|DE| Sport1 HD", None, r).as_deref(), Some("DE"));
        assert_eq!(pays("FR-REU - KOLO TV HD", None, r).as_deref(), Some("FR"));
        assert_eq!(pays("CAFR - RDS", None, r).as_deref(), Some("CA"));
        assert_eq!(pays("CA-DAZN 1", None, r).as_deref(), Some("CA"));
        assert_eq!(pays("[UK] Sky News", None, r).as_deref(), Some("UK"));
        assert_eq!(pays("UK: Sky News", None, r).as_deref(), Some("UK"));
        assert_eq!(pays("LES SIMPSONS 1 FHD [FR]", None, r).as_deref(), Some("FR"));
        assert_eq!(pays("Sky News", Some("|EU| FRANCE CARRIBEAN"), r).as_deref(), Some("FR"));
        assert_eq!(pays("Sky News", Some("INT | France"), r).as_deref(), Some("FR"));
        assert_eq!(pays("Sky News", Some("FR TV HD (France)"), r).as_deref(), Some("FR"));
        assert_eq!(pays("Sky News", Some("[AF] NIGERIA"), r).as_deref(), Some("AF"));
        // Un code maison : le nom du pays écrit dans le groupe l'emporte.
        for (nom, groupe, code) in [("[CR] HRT 2", "[CR] CROATIA", "HR"), ("CR| TELETICA", "CR| COSTA RICA", "CR"), ("IR| RTE ONE", "IR| IRELAND", "IE"),
            ("IR| IRIB 3", "IR| IRAN", "IR"), ("YES SPORT 1 [IS]", "ISRAEL | YES BOXES", "IL"), ("Kanal A", "EST EU- SLOVENIA", "SI"), ("ETV", "EST| ESTONIA", "EE"),
            ("KOMPAS TV", "ASIA | VISION+ INDONESIA", "ID"), ("TVN24", "EU- PL Magenta", "PL"), ("RTV 1", "EU | EXYU BOSNIA", "BA"), ("DE| RTL", "EU | DENMARK", "DE"),
            ("AR| MBC 1", "AR | ARABIC", "AR"), ("US| CNN", "US | LATIN", "US")] {
            assert_eq!(pays(nom, Some(groupe), r).as_deref(), Some(code), "{nom} dans {groupe}");
        }
    }

    #[test]
    fn un_mot_ordinaire_n_est_pas_un_pays() {
        let r = &classeur().regles;
        assert_eq!(pays("TV PEYI", None, r), None, "TV (Tuvalu) n'est pas pris sans séparateur");
        assert_eq!(pays("MY ZEN NATURE", None, r), None);
        assert_eq!(pays("RMC SPORT", Some("SPORT DE COMBAT"), r), None, "DE en second mot sans zone devant");
        assert_eq!(pays("TF1 | Séries", None, r), None);
    }

    #[test]
    fn autre_par_pays() {
        assert_eq!(rub("FR| MGG TV FHD", None), Some(("Autre FR".into(), "MGG TV".into())));
        assert_eq!(cat("|DE| Sport1 HD", None).as_deref(), Some("Autre DE"));
        assert_eq!(cat("Sky News", Some("UK | NEWS")).as_deref(), Some("Autre UK"));
        assert_eq!(cat("Sans pays", None).as_deref(), Some("Autre"));
    }

    #[test]
    fn variantes_continu() {
        for marque in ["24 - 7", "24-7", "24 / 7", "24H/7"] {
            assert_eq!(cat(&format!("DE | {marque} Série"), None).as_deref(), Some("Flux en continu › Allemagne"));
            assert_eq!(cat("DE | Série", Some(marque)).as_deref(), Some("Flux en continu › Allemagne"));
        }
        assert_ne!(cat("News 24x7", None).as_deref(), Some(FLUX));
    }

    /// Les canaux numérotés d'un catalogue à la demande sont des flux, pas le sport en direct.
    #[test]
    fn catalogues_numerotes_en_continu() {
        for nom in ["HBO MAX ON-DEMAND 15 HD", "HBOMAX ORIGINAL 11", "PARAMOUNT+ ON-DEMAND 5", "PEACOCK SERIES 7", "APPLE TV+ SERIES 10"] {
            assert_eq!(cat(&format!("US| {nom}"), None).as_deref(), Some("Flux en continu › États-Unis"), "{nom}");
        }
        for nom in ["US: PEACOCK 3", "US| HBO MAX", "US| PARAMOUNT+ 44"] {
            assert!(!cat(nom, None).is_some_and(|c| c.starts_with(FLUX)), "{nom}");
        }
    }

    #[test]
    fn ppv_en_toutes_lettres() {
        assert_eq!(cat("DE | Pay Per View 2", None).as_deref(), Some("Événements PPV › Allemagne"));
        assert_eq!(cat("Match 2", Some("Pay Per View")).as_deref(), Some(EVENEMENTS));
        assert_eq!(cat("24/7 Série", Some("Pay Per View")).as_deref(), Some(FLUX));
    }

    #[test]
    fn flux_et_evenements_de_tous_les_pays() {
        assert_eq!(cat("FR: LUXPLAY ACTION 1 ᴿᴬᵂ", Some("FR| LUXPLAY ᴿᴬᵂ")).as_deref(), Some("Flux en continu › France"));
        assert_eq!(cat("FR | 24/7 Les Simpson", None).as_deref(), Some("Flux en continu › France"));
        assert_eq!(cat("24/7 Les Simpson", None).as_deref(), Some(FLUX), "sans pays : pas de sous-catégorie");
        assert_eq!(cat("FR | UFC 300 PPV", None).as_deref(), Some("Événements PPV › France"));
        assert_eq!(cat("FR | Match 3", Some("FR | EVENTS")).as_deref(), Some("Événements PPV › France"));
        assert_eq!(cat("DE | UFC 300 PPV", None).as_deref(), Some("Événements PPV › Allemagne"));
        assert_eq!(cat("|UK| SKY STORE PREMIERE 21", None).as_deref(), Some("Flux en continu › Royaume-Uni"));
        assert_eq!(cat("NBA | Los Angeles Lakers SD", Some("US| NBA LEAGUE PASS")).as_deref(), Some("Événements PPV › États-Unis"));
        assert_eq!(cat("|UK| EFL-L2 REPLAY 12", None).as_deref(), Some("Événements PPV › Royaume-Uni"));
        assert_eq!(cat(":MAX SE  17", None).as_deref(), Some(EVENEMENTS), "pays au milieu du nom : non lu");
        assert_eq!(cat("|DE| Sport1 HD", None).as_deref(), Some("Autre DE"), "sans motif : rubrique du pays");
        assert_eq!(cat("|AR| BEIN NBA", None).as_deref(), Some("Événements PPV › Monde arabe"), "nom du dictionnaire du pays");
        assert_eq!(cat("|AD| 24/7 FRIENDS", None).as_deref(), Some("Flux en continu › AD"), "pays sans dictionnaire : son code");
    }

    #[test]
    fn ignores_seulement_pour_le_pays_du_dictionnaire() {
        assert_eq!(cat("FR | ##### SPORT #####", None), None, "ligne de décor");
        assert_eq!(cat("FR | C8", None), None, "chaîne fermée");
        assert_eq!(cat("UK | AB3", None).as_deref(), Some("Autre UK"));
        assert_eq!(cat("FR | HD", None), None, "rien d'utile");
    }

    #[test]
    fn versions_d_outre_mer_dans_leur_categorie() {
        assert_eq!(rub("FR-CAR| Tf1", None), Some(("Outre-mer".into(), "Tf1 (Caraïbes)".into())));
        assert_eq!(rub("C+ CAR| TF1 ᴴᴰ", None), Some(("Outre-mer".into(), "TF1 (Caraïbes)".into())));
        assert_eq!(rub("C+ RÉU- FRANCE 2 HD", None), Some(("Outre-mer".into(), "FRANCE 2 (Réunion)".into())));
        assert_eq!(rub("FR-REU - KANAL AUSTRAL TV HD", None), Some(("Outre-mer".into(), "KANAL AUSTRAL TV (Réunion)".into())));
        assert_ne!(cat("CAR - BLOOMBERG | ᴴᴰ", Some("|LAT| ✪ CARRIBEAN")).as_deref(), Some("Outre-mer"), "Caraïbes anglophones");
        let c = classeur();
        assert_eq!(c.classer("FR-CAR| Tf1", None).unwrap().id, c.classer("C+ CAR| TF1 ᴴᴰ", None).unwrap().id, "une seule ligne TF1 Caraïbes");
        assert_ne!(c.classer("FR-CAR| Tf1", None).unwrap().id, c.classer("FR-REU| Tf1", None).unwrap().id, "TF1 Réunion à part");
    }

    #[test]
    fn radios_et_quebec() {
        assert_eq!(cat("|FR| France Bleu Alsace", None).as_deref(), Some("Radio"));
        assert_eq!(cat("FR| CHERIE FM", None).as_deref(), Some("Radio"));
        assert_eq!(cat("FR| FILM COMICS", None).as_deref(), Some("Autre FR"), "FM n'est pas dans FILM");
        assert_eq!(cat("|FR| LCN", Some("|CA| ✪ QUEBEC")).as_deref(), Some("Canada › Québec"));
        assert_eq!(cat("CA| CBC News", None).as_deref(), Some("Canada"));
    }

    #[test]
    fn boucles_evenements_et_titres_entre_tirets() {
        assert_eq!(cat("HR| -- FILMSKI --", None), None);
        assert!(!titre_de_rubrique("UK: CNN -- HD"));
        assert!(cat("US: CHRISTMAS MOVIES 3", None).unwrap().starts_with("Flux"));
        assert!(cat("DK: TV2 PLAY 4", None).unwrap().starts_with("Événements"));
    }

    #[test]
    fn radios_de_tous_les_pays_et_titres() {
        for (nom, groupe, attendu) in [
            ("RYTHMOS 94.9", "GR| GENERAL", "Radio GR"), ("BBC RADIO CYMRU 2", "UK| BBCI", "Radio UK"), ("NL| AMSTERDAM FM", "NL| MUZIEK", "Radio NL"),
            ("FR| RADIO XQZ", "FR| RADIO", "Radio"), ("NOSTALGIE", "MUSIQUE", "Radio"), ("RADIO XQZ", "MUSIQUE", "Radio ?"),
        ] {
            assert_eq!(cat(nom, Some(groupe)).as_deref(), Some(attendu), "{nom}");
        }
        assert_eq!(cat("BE ▎ JOE EASY", Some("Uncategorized")).as_deref(), Some("Radio BE"), "motif « GROUPE > NOM »");
        assert_ne!(cat("BE ▎ JOE EASY", Some("BE| GENERAL")).as_deref(), Some("Radio BE"), "hors de ce groupe");
        assert_eq!(cat("GR| SPORT FM TV", None).as_deref(), Some("Autre GR"), "télé d'une radio");
        assert_eq!(cat("DE| SENDER 24.7", None).as_deref(), Some("Autre DE"), "hors de la bande FM");
        for titre in ["☰☰☰☰ UK┃ SKY SPORTS HD ☰☰☰☰", "▀▄ IT ▀▄ BAMBINI ▄▀▄", "PT | ========== Filmes =========="] {
            assert_eq!(cat(titre, None), None, "{titre}");
        }
    }

    #[test]
    fn un_code_a_deux_sens_suit_son_groupe() {
        for (nom, groupe, attendu) in [
            ("CO KZZZ NBC 9 A3 HD", "US| TV CITY RAW", "Autre US"),
            ("GA (D) RAW", "US| NBC", "Événements PPV › États-Unis"),
            ("CO | MACHIN", "US| LATINO", "Autre CO"),
            ("AT&T: MACHIN", "US| AT&T RAW", "Autre US"),
            ("CG: MACHIN TV", "EXYU| MONTENEGRO", "Autre ME"),
            ("|CG| MACHIN TV", "AF| CONGO", "Autre AF"),
            ("SO - MACHIN 1", "BEE| SOLO SPORT", "Autre AR"),
            ("|SO| MACHIN TV", "AF| SOMALIA", "Autre AF"),
            ("KW: MACHIN TV", "ARAB| KUWAIT", "Autre AR"),
        ] {
            assert_eq!(cat(nom, Some(groupe)).as_deref(), Some(attendu), "{nom}");
        }
    }

    #[test]
    fn un_nom_passe_partout_ne_designe_aucune_chaine() {
        for (nom, groupe, attendu) in [
            ("TX (D) ᴿᴬᵂ", "US| NBC ᴴᴰ/ᴿᴬᵂ ⁶⁰ᶠᵖˢ", "Événements PPV › États-Unis"),
            ("LIVE 3", "SPORTS", "Événements PPV"),
            ("FOOTBALL 9 FHD [ES]", "ES| X", "Événements PPV › Espagne"),
            ("DE: KIDS MOVIES 2", "DE| X", "Flux en continu › Allemagne"),
            ("DE: MACHIN THRILLER HD", "DE| X", "Flux en continu › Allemagne"),
            ("DE: MACHIN MOVIES 12", "DE| X", "Flux en continu › Allemagne"),
            ("AR ★ منال العالم 2", "AR| X", "Flux en continu › Monde arabe"),
            // Une vraie chaîne inconnue du dictionnaire reste dans son pays.
            ("DE: MACHIN MOVIES", "DE| X", "Autre DE"),
            ("DE: A+ SPORT", "DE| X", "Autre DE"),
            ("AR: قناة الواحة", "AR| X", "Autre AR"),
        ] {
            assert_eq!(cat(nom, Some(groupe)).as_deref(), Some(attendu), "{nom}");
        }
    }

    #[test]
    fn le_groupe_departage_les_codes_a_deux_sens() {
        for (nom, groupe, attendu) in [
            ("BH| MACHIN", "BOSNIAQUE (BOSNA HERCEGOVINA)", "Autre BA"),
            ("Per- Machin", "AS- IRAN", "Autre IR"),
            ("MACHIN RS", "|EX|  ✪ SERBIJA", "Autre RS"),
            ("|EXYU| MACHIN", "EXYU| X", "Autre EXYU"),
        ] {
            assert_eq!(cat(nom, Some(groupe)).as_deref(), Some(attendu), "{nom} / {groupe}");
        }
    }

    #[test]
    fn meme_nom_nettoye_meme_ligne() {
        let c = classeur();
        let a = c.classer("FR| MGG TV FHD", None).unwrap();
        let b = c.classer("|FR| MGG TV HD", Some("FR | GÉNÉRAL")).unwrap();
        assert_eq!(a.id, b.id);
        assert_ne!(a.id, c.classer("DE| MGG TV", None).unwrap().id, "un autre pays, une autre ligne");
    }
}
