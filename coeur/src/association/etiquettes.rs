// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Listes étrangères, dernier recours : l'opérateur ou le rayon devant le nom (« MEO: SIC », « M+| Telecinco »),
//! ou derrière (« ESPN [PLAY+] »), dans un groupe qui nomme un pays. Le reste doit être un nom exact de ce pays.
use super::etrangeres::{ETRANGERES, LATINES, PARTAGEES};
use super::{Associateur, Decision, Regles, Statut};
use crate::nettoyage::{Cle, cle, simplifier};
use std::collections::HashMap;
use crate::rubrique::{LATINS, PAYS_DU_DICTIONNAIRE, pays, pays_abrege, zone};

/// Mentions de fin sans rapport avec l'identité de la chaîne. Toute autre mention (ville, décalage) fait renoncer.
pub(super) const FINS: &[&str] = &[
    "PLAY+", "PLAY", "PRIME", "ES-C", "ES-AV", "PL-VIP", "NL-CW", "VO", "VD", "V+", "D+", "M+", "C+", "TF", "KO", "SAT", "WOW", "JOYN",
    "PRIMEHOME", "TRUE", "TRUEVISION", "MULTI-LANGUAGE", "NUR WÄHREND DER LIVE SPIELE", "ASTRO", "DSTV", "BBCI", "ORANGE", "MOBIL", "NA", "SUB", "MULTI-SUB", "OVERLAY-SUB", "DVB-SUB", "MULTI-AUDIO", "IT-EN", "EN-IT",
    "1080P", "720P", "BK", "BK1", "BK2", "BK3", "BACK-UP", "BACKUP", "B1", "B2", "SOLO EVENTOS", "SPIELZEIT", "MAC ZAMANI", "MATCH TIME", "EVENT ONLY",
    "LIVE EVENT", "LIVE-EVENT", "LIVEEVEENT", "LIVE ONLY", "EXCLUSIVE", "ONLY 4K DEVICE", "HYPER HD", "NOT 24/7",
    "B", "C", "D", "F", "H", "P", "S",
];

/// Qualités de fin, à retirer pour atteindre la mention qui les précède.
pub(super) const QUALITES: &[&str] = &["RAW", "HD", "FHD", "UHD", "SD", "4K", "8K", "HEVC", "VIP", "LQ"];

/// Langue d'une étiquette indienne : « [TAM] COLORS » est Colors Tamil, pas la chaîne hindi du même nom.
const LANGUES: &[(&str, &str)] = &[
    ("TAM", "TAMIL"), ("KAN", "KANNADA"), ("TLG", "TELUGU"), ("TELEGU", "TELUGU"), ("BGL", "BANGLA"), ("MAL", "MALAYALAM"), ("MLY", "MALAYALAM"),
    ("MRT", "MARATHI"), ("PJB", "PUNJABI"), ("GJR", "GUJARATI"), ("IN-TM", "TAMIL"), ("IN-TG", "TELUGU"), ("IN-KN", "KANNADA"), ("IN-MAR", "MARATHI"),
];

/// Langues régionales écrites en toutes lettres dans un nom ou un groupe.
const REGIONALES: &[&str] = &["TAMIL", "TELUGU", "KANNADA", "MALAYALAM", "MARATHI", "GUJARATI", "BANGLA", "BENGALI", "PUNJABI", "BHOJPURI", "ODIA"];

/// Chaînes indiennes déclinées par langue, avec celle de l'édition principale : sans fiche pour la langue du rayon, on renonce plutôt que de donner l'édition principale.
const DECLINEES: &[(&str, &str)] = &[("Colors.in", "HINDI"), ("RajMusix.in", "TAMIL"), ("StarSports1.in", "ENGLISH"), ("News24.in", "HINDI"), ("BTVNews.in", "KANNADA")];

/// « |TAMIL| COLORS » est Colors Tamil : l'édition de la langue nommée remplace l'édition principale.
pub(super) fn edition_indienne(nom: &str, groupe: Option<&str>, d: Decision, a: &Associateur) -> Decision {
    let Some(id) = d.chaine.as_deref().filter(|c| c.ends_with(".in")) else { return d };
    let texte = format!("{nom} {}", groupe.unwrap_or("")).to_uppercase();
    let mut langues = texte.split(|c: char| !(c.is_alphanumeric() || c == '-'))
        .filter_map(|m| REGIONALES.iter().find(|l| **l == m).or_else(|| LANGUES.iter().find(|(e, _)| *e == m).map(|(_, l)| l)));
    let (Some(langue), Some(inde)) = (langues.next(), a.autres.get("IN")) else { return d };
    // Un nom qui porte une autre langue que celle du rayon (« NTV NEWS » en bengali n'est pas NTV Telugu).
    let marque = id.to_uppercase();
    if REGIONALES.iter().any(|l| marque.contains(l)) && !langues.clone().chain([langue]).any(|l| marque.contains(l)) {
        return Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 };
    }
    let edition = inde.noms.iter().filter(|(k, f)| f.0 == id && !k.contains(langue)).find_map(|(k, _)| {
        inde.noms.get(&format!("{}{langue}", k.strip_suffix("TV").unwrap_or(k)))
    });
    match edition {
        Some((id, statut)) => Decision { chaine: Some(id.clone()), statut: *statut, score: 1.0 },
        None if DECLINEES.iter().any(|(c, l)| *c == id && l != langue) => Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 },
        None => d,
    }
}

/// Le nom restant porte la marque d'un autre pays : « HR-FERNSEHEN » (la Hesse, pas BR), « SKY SPORTS FORMULA 1 HD IT ».
/// « Discovery ID » n'est pas l'Indonésie, « BR Fernsehen » pas le Brésil.
fn marque_etrangere(s: &str, code: &str, r: &Regles) -> bool {
    let haut = s.to_uppercase();
    let mot = |m: &str| m.len() == 2 && autre_pays(m, code, None, r);
    let tete = haut.split([' ', '-']).next().is_some_and(|m| m == "HR" && code == "DE");
    let fin = haut.split_whitespace().last().is_some_and(|m| m != "ID" && !haut.ends_with(" 9 VE") && mot(m)) && haut.contains(' ');
    tete || fin
}

/// Pays dont les listes arabes mêlent les chaînes (« |AR| ✪ IRAQ », « JO: ROYA »), le monde arabe d'abord.
pub(super) const ARABES: &[&str] = &["AR", "AE", "SA", "EG", "LB", "IQ", "MA", "QA", "KW", "OM", "BH", "PS", "JO", "SY", "YE", "LY", "SD", "TN", "DZ"];

/// Pays d'ex-Yougoslavie : les chaînes régionales (« SLO ★ BOOMERANG ») ont leur fiche dans « EXYU ».
const YOUGOSLAVES: &[&str] = &["SI", "HR", "RS", "BA", "ME", "MK"];

/// Débuts de noms de pays que `rubrique::pays` ne lit pas dans un groupe (« AR| ALGERIA », « AR- EGYPTE »).
const NOMS_ARABES: &[(&str, &str)] = &[("ALG", "DZ"), ("TUNIS", "TN"), ("EGY", "EG"), ("LEB", "LB"), ("LIBAN", "LB")];

/// Étiquettes de rayon ou de bouquet qui ressemblent à un pays dans une liste arabe (« CH » : chrétiennes, « SH » : Shahid).
const RAYONS_ARABES: &[&str] = &["BE", "CH", "SH", "MY", "CR"];

/// « BEIN SPORTS 2 EN 4K », « beIN XTRA 03 720 » : la version et le numéro dans l'ordre des fiches ; `None` si un mot est inconnu.
fn bein_sports(s: &str) -> Option<String> {
    let haut = s.to_uppercase().replace("BEINSPORT", "BEIN SPORT");
    let mut mots = haut.split(|c: char| !c.is_alphanumeric()).filter(|m| !m.is_empty());
    if mots.next()? != "BEIN" {
        return None;
    }
    let (mut sport, mut version, mut numero) = (false, "", None);
    for m in mots {
        match m {
            "SPORT" | "SPORTS" => sport = true,
            "EN" | "ENGLISH" if version.is_empty() => version = "EN",
            "FR" | "FRENCH" | "FRANCE" if version.is_empty() => version = "FR",
            "XTRA" | "XSTRA" if version.is_empty() => version = "XTRA",
            "MAX" | "AFC" if version.is_empty() => version = if m == "MAX" { "MAX" } else { "AFC" },
            "480" | "720" | "1080" | "LOW" | "LQ" => {}
            _ if QUALITES.contains(&m) => {}
            _ if m.len() <= 2 && numero.is_none() => numero = Some(m.parse::<u8>().ok().filter(|n| (1..=9).contains(n))?),
            _ => return None,
        }
    }
    let n = numero?;
    if !sport && version.is_empty() {
        return None;
    }
    Some(if version == "AFC" && n == 1 { "BEINSPORTSAFC".to_owned() } else { format!("BEINSPORTS{version}{n}") })
}

/// L'étiquette de tête et la suite : « MEO: X », « (HU) (TTV) X », « [IS] X », « PAK - X », « DE: |MAGENTA| X ».
pub(super) fn tete(s: &str) -> Option<(&str, &str)> {
    let nu = s.trim_start_matches(['(', '[', '|', ' ']);
    let fin = nu.find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, '+' | '-' | '&' | '.')))?;
    let (mot, suite) = nu.split_at(fin);
    let (mot, suite) = match mot.strip_suffix('-') {
        Some(m) if suite.starts_with(' ') => (m, suite),
        _ => {
            let apres = suite.trim_start();
            (mot, apres.strip_prefix(['|', ':', '┃', '▎', '★', ')', ']']).or_else(|| suite.strip_prefix(" - "))?)
        }
    };
    ((1..=10).contains(&mot.len()) && (["4K", "8K"].contains(&mot) || mot.starts_with(|c: char| c.is_ascii_uppercase()))).then(|| (mot, suite.trim_start()))
}

/// Une étiquette qui nomme un autre pays que celui du groupe interdit de conclure.
/// « (PL) (MG) » est Magenta, « (ES) (VF) » Vodafone ; « [CR] » dans un groupe CROATIA est la Croatie.
fn autre_pays(mot: &str, code: &str, groupe: Option<&str>, r: &Regles) -> bool {
    let arabe = ARABES.contains(&code);
    mot.split('-').filter(|m| !["MG", "VF"].contains(m) && pays_abrege(m, groupe) != Some(code)).any(|m| {
        // « (AR) Claro TNT », « LAT - C5N » dans un groupe argentin.
        pays(&format!("{m}| X"), None, r).is_some_and(|c| c != code && !(code == "ARG" && m == "AR") && !(c == "LAT" && LATINS.contains(&code)) && !(arabe && (ARABES.contains(&c.as_str()) || RAYONS_ARABES.contains(&m))))
    })
}

/// « HR-FERNSEHEN », « DE| HR HD », « DE| BR HD » : les chaînes de la Hesse et de la Bavière, que le nettoyage lirait « Croatie » et « Brésil ».
pub(super) fn hesse(nom: &str, groupe: Option<&str>, a: &Associateur) -> Option<&'static str> {
    let haut = nom.to_uppercase().replace('-', " ");
    let mots: Vec<_> = haut.split(|c: char| !c.is_alphanumeric()).filter(|m| !["", "DE", "SD", "HD", "FHD", "UHD", "4K", "HEVC", "RAW"].contains(m)).collect();
    let id = match mots[..] {
        ["BR"] => "BRFernsehen.de",
        ["HR"] => "hrfernsehen.de",
        _ if haut.split_once("HR FERNSEHEN").is_some_and(|(avant, _)| !avant.ends_with(char::is_alphanumeric)) => "hrfernsehen.de",
        _ => return None,
    };
    pays("", groupe, &a.regles).is_some_and(|c| ["DE", "AT", "CH"].contains(&c.as_str())).then_some(id)
}

/// Pays et bouquets d'Afrique lus en étiquette ou dans un groupe, et le nom du pays que portent les fiches (« NTV Kenya »).
const AFRICAINS: &[(&str, &str)] = &[
    ("AF", ""), ("AFR", ""), ("AFRICA", ""), ("AFRIQUE", ""), ("DSTV", ""), ("C+AF", ""), ("AZ", ""), ("VIP", ""), ("MUS", ""), ("MUSIC", ""),
    ("CANAL+", ""), ("SA", ""), ("ZA", ""), ("SAF", ""), ("AZAM", ""), ("ZW", ""), ("ZIMBABWE", ""), ("SN", "SENEGAL"), ("SEN", "SENEGAL"), ("SENEGAL", "SENEGAL"),
    ("NG", "NIGERIA"), ("NIG", "NIGERIA"), ("NIGERIA", "NIGERIA"), ("GH", "GHANA"), ("GHA", "GHANA"), ("GHANA", "GHANA"),
    ("KE", "KENYA"), ("KEN", "KENYA"), ("KENYA", "KENYA"), ("UG", "UGANDA"), ("UGA", "UGANDA"), ("UGANDA", "UGANDA"),
    ("TZ", "TANZANIA"), ("TNZ", "TANZANIA"), ("TANZANIA", "TANZANIA"), ("SO", "SOMALIA"), ("SOM", "SOMALIA"), ("SOMALIA", "SOMALIA"),
    ("ET", "ETHIOPIA"), ("ETH", "ETHIOPIA"), ("ETHIOPIA", "ETHIOPIA"), ("CM", "CAMEROUN"), ("CAM", "CAMEROUN"), ("CAMEROON", "CAMEROUN"),
    ("CAMEROUN", "CAMEROUN"), ("ML", "MALI"), ("MALI", "MALI"), ("CG", "CONGO"), ("CONGO", "CONGO"), ("BENIN", "BENIN"), ("TOGO", "TOGO"),
    ("GABON", "GABON"), ("BURKINAFASO", "BURKINA"), ("BURKINA", "BURKINA"), ("COTEDIVOIRE", ""), ("COITED", ""), ("RWANDA", "RWANDA"),
    ("SIERRALEONE", ""), ("DJIBOUTI", "DJIBOUTI"), ("MOZ", "MOZAMBIQUE"), ("MOZAMBIQUE", "MOZAMBIQUE"), ("GAMBIA", "GAMBIA"), ("GUINEE", "GUINEE"),
    ("BJ", "BENIN"), ("BF", "BURKINA"), ("BKF", "BURKINA"), ("GN", "GUINEE"), ("GUI", "GUINEE"), ("RW", "RWANDA"), ("RWA", "RWANDA"), ("MZ", "MOZAMBIQUE"), ("GA", "GABON"), ("GB", "GABON"),
    ("TG", "TOGO"), ("TOG", "TOGO"), ("GM", "GAMBIA"), ("GAM", "GAMBIA"), ("KN", "KENYA"), ("CD", "CONGO"), ("TD", ""), ("CV", ""), ("CABO", ""), ("CAPEVERDE", ""), ("AO", ""), ("ANG", ""), ("ZM", ""), ("GEN", ""), ("CON", "CONGO"), ("ERI", ""),
];

/// « |SN| ASFIYAHI TV », « NG - SS BLITZ FHD », « GHANA - GTV » : listes africaines, dont les étiquettes changent d'un groupe à l'autre.
/// Seulement les fiches d'Afrique et d'Afrique du Sud : jamais l'édition de métropole.
fn africain(nom: &str, groupe: Option<&str>, a: &Associateur) -> Option<Decision> {
    let connu = |m: &str| AFRICAINS.iter().find(|(e, _)| *e == m).map(|(_, p)| *p);
    let g = simplifier(groupe?);
    let mots = || g.split(|c: char| !(c.is_alphanumeric() || c == '+')).filter(|m| !m.is_empty());
    let premier = mots().next()?;
    let afrique = mots().any(|m| ["AFR", "AFRICA", "AFRIQUE", "DSTV", "SOMALIA", "SENEGAL", "NIGERIA", "ETHIOPIA"].contains(&m)) || premier == "AF";
    if !afrique || mots().any(|m| ["ARAB", "REUNION", "ANTILLES", "CARAIBES", "AFGHANISTAN", "AFGHAN"].contains(&m)) {
        return None;
    }
    let propre = simplifier(nom).replace('\u{25C9}', " ");
    let mut s = propre.trim();
    let (mut pays_nomme, mut marque) = ("", "");
    loop {
        let nu = s.trim_start_matches(['(', '[', '|', ' ']);
        let fin = nu.find(|c: char| !(c.is_ascii_alphanumeric() || c == '+')).unwrap_or(nu.len());
        let (mot, suite) = nu.split_at(fin);
        let apres = suite.trim_start();
        let Some(p) = connu(mot).filter(|_| apres.starts_with(['|', ':', '┃', '▎', '★', ')', ']', '-'])) else { break };
        if !p.is_empty() {
            pays_nomme = p;
        }
        // « AZAM | KTN NEWS » est KTN News, « AZAM | SPORTS 1 » est Azam Sports 1.
        if mot == "AZAM" {
            marque = "AZAM";
        }
        s = apres.trim_start_matches(|c: char| !(c.is_alphanumeric()));
    }
    if pays_nomme.is_empty() {
        pays_nomme = mots().filter_map(connu).find(|p| !p.is_empty()).unwrap_or("");
    }
    while let Some((debut, mention)) = s.strip_suffix([')', ']']).and_then(|t| t.rsplit_once(['(', '['])) {
        connu(mention.trim())?;
        s = debut.trim_end();
    }
    let long;
    if let Some(sport) = s.strip_prefix("SS ") {
        long = format!("SUPERSPORT {sport}");
        s = &long;
    }
    let Cle::Nom(k) = cle(s, &a.sans_refus) else { return None };
    let court = k.strip_suffix("TV").unwrap_or(&k);
    for essai in [format!("{marque}{k}{}", if marque.is_empty() { pays_nomme } else { "" }), format!("{k}{pays_nomme}"), format!("{court}TV{pays_nomme}"), format!("{court}{pays_nomme}"), k.clone(), format!("{court}TV"), court.to_owned()] {
        let mut vus = ["AF", "ZA"].iter().filter_map(|p| a.autres.get(*p)?.noms.get(&essai));
        if essai.len() >= 3 && let Some((id, statut)) = vus.next() {
            return (*statut == Statut::Auto && vus.all(|(autre, _)| autre == id)).then(|| Decision { chaine: Some(id.clone()), statut: Statut::Auto, score: 1.0 });
        }
    }
    None
}

/// Étiquette d'un opérateur ou d'un sous-bouquet en tête, et le pays qui la remplace.
const OPERATEURS: &[(&str, &str)] = &[
    ("AR-SP| ART ", "AR"), ("AR-SP| UAE ", "AR"), ("AR-SP| KSA ", "AR"), ("AR-SP| IRAQ ", "AR"), ("AR-SP| OMAN ", "AR"), ("AR-SP| BAHR ", "AR"),
    ("AR-SP| KUW ", "AR"), ("AR-SP| JOR ", "AR"), ("AR-SP| TUN ", "AR"), ("AR-SP| PALES ", "AR"), ("AR-SP| LBY ", "AR"), ("AR-SP| DZ ", "AR"), ("AR-SP| EGY ", "AR"),
    ("AR-KIDS| ", "AR"), ("SG (SH) ", "SG"), ("US (IN) ", "IN"), ("US (FR) ", "US"), ("US US ", "US"), ("CA (PH) ", "PH"), ("CA FR: ", "CA"),
    ("CA-F | ", "CA"), ("|CA-FR| ", "CA"), ("CA[FR] ", "CA"), ("BE-VIP: ", "BE"), ("IN-NEWS| ", "IN"), ("IN-NEWS | ", "IN"), ("IN-MAR | ", "IN"), ("IN-PUNJ | ", "IN"),
    ("UK-NEWS | ", "UK"), ("UK-NOWTV| ", "UK"), ("UK-BBCI| ", "UK"), ("ES-C| ", "ES"), ("CAR-AMP| ", "CAR"), ("|PK-UK| ", "PK"), ("|IN-UK| ", "IN"),
    ("IN|UK - ", "IN"), ("PK★UK ★ ", "PK"), ("IN★UK ★ ", "IN"), ("MK: RS - ", "MK"), ("[CR] ZA ", "ZA"), ("PT (VF) ", "PT"),
    ("FR (C+FR) ", "FR"), ("JOYN DE:", "DE"), ("VIP PT |", "PT"), ("VIP RU |", "RU"), ("SR|", "SRB"),
    ("AR_NS|", "AR"), ("AR_SP|", "AR"), ("AR-SP|", "AR"), ("US (ARABIC)", "AR"), ("KURD DVB-T┃", "KURD"), ("CINE Y SERIE |", "LAT"),
    ("[WOWTV AT]", "AT"), ("[WOWTV DE]", "DE"), ("NOWTV ", "DE"), ("CHL ", "CL"), ("(AR) CLARO ", "ARG"),
    ("(PY) CLARO ", "PY"), ("(DGO) (ARGENTINA) ", "ARG"), ("[NOWTV IT] ", "IT"), ("LEBANON ", "LB"),
    ("AF (AZ) ", "AF"), ("AF ZW ", "AF"), ("AF ZA ", "AF"), ("AF UG ", "AF"), ("AF TZ ", "AF"), ("AF GH ", "AF"),
    ("US (CN) ", "CN"), ("US (MANDARIN) ", "CN"), ("US (TAIWANESE) ", "TW"), ("US (URDU) ", "PK"), ("US (TAMIL) ", "IN"), ("US (BANGLA) ", "BD"),
    ("US ASIAN (HINDI) ", "IN"), ("US ASIAN ", "IN"),
];

/// « (PT) (Meo) CNN » → « PT| CNN », « Claro (EC) AXN » → « EC| AXN », « Carib (AMP) TLC » → « CAR| TLC ».
/// Étiquettes qui nomment un pays à leur façon, en tête (« MXC| ») ou à la fin (« [JOYN] »).
const ETIQUETTES: &[(&str, &str)] = &[
    ("JOYN", "DE"), ("ENGLISH", "UK"), ("EN", "UK"), ("NOWTV", "UK"), ("CG", "ME"), ("MO", "ME"), ("MNG", "ME"), ("MNE", "ME"),
    ("BH", "BA"), ("BIH", "BA"), ("SR", "RS"), ("SRB", "RS"), ("SL", "SI"), ("SLO", "SI"), ("HAITI", "HT"), ("DOMINICAN", "DO"),
    ("DOM", "DO"), ("MXC", "MX"), ("SLV", "SV"), ("NIC", "NI"), ("SKYGO", "DE"), ("PER", "PE"), ("COL", "CO"), ("CHI", "CL"), ("CHL", "CL"), ("HOND", "HN"),
    ("LAM", "LAT"), ("LATIN", "LAT"), ("YP", "IN"), ("US-P", "US"), ("NPL", "NP"), ("TRK", "TR"), ("UKR", "UA"),
    ("THAI", "TH"), ("V+", "ID"), ("KD", "KURD"),
    ("PERU", "PE"), ("PERÚ", "PE"), ("ECUADOR", "EC"), ("ECU", "EC"), ("PANAMA", "PA"), ("PN", "PA"), ("CRI", "CR"), ("PAR", "PY"), ("RDOM", "DO"), ("HAI", "HT"),
    ("SRI LANKA", "LK"), ("VENEZUELA", "VE"), ("CUBA", "CU"), ("VIETNAM", "VN"), ("LUX", "LU"),
    ("COSTA RICA", "CR"), ("COSAT RICA", "CR"), ("NOW", "DE"), ("C+", "AF"),
    ("AFR", "AF"), ("NIG", "AF"), ("GHA", "AF"), ("TOG", "AF"), ("GEN", "AF"), ("MOZ", "AF"), ("UGA", "AF"), ("ETHO", "AF"), ("CMR", "AF"), ("SEN", "AF"), ("CIV", "AF"),
];
/// Dernier mot des bouquets de l'ex-Yougoslavie et d'Afrique (« Da Vinci RS »), ou d'un seul groupe (« |UZ| Jibek Joly KG »).
const FINALES: &[(&str, &str, &str)] = &[
    (" RS", "", "RS"), (" MNE", "", "ME"), (" HR", "", "HR"), (" TZ", "", "AF"), (" BA", "|EX|", "BA"), (" DOC", "|EX|", "RS"),
    (" KG", "UZBERKISTAN", "KG"), (" TJ", "UZBERKISTAN", "TJ"), (" UZ", "UZBERKISTAN", "UZ"),
];
/// Source du flux ou horaire, en fin de nom : la chaîne reste la même.
const MENTIONS_FINALES: &[&str] = &[" SD S1", " SD S2", " SD S3", " HD S1", " HD S2", " HD S3", "(NUR WÄHREND DER LIVE SPIELE)", "[LIVE ON MATCHES]",
    "(MATCH TIME)", "(ONLY MATCH TIME)", "- ONLY MATCH TIME", "[MULTI-AUDIO]", " 50 FPS HD", " 50 FPS FHD", " 1080", " 720", "[NUR WÄHREND DER LIVE SPIELE]", " OPC. 1", " OPC. 2", " OPC. 3", " SDT", " (BK)", " (13)", " ⱽ", " ◉", " (Ex-Yu)", " NA)"];
/// Opérateurs écrits entre l'étiquette du pays et la chaîne (« IL| PARTNER TV BABY »).
const APRES_PAYS: &[(&str, &[&str])] = &[
    ("IL", &["PARTNER TV ", "CELLCOM TV ", "CELLCOM ", "SCREEN TV ", "YES + ", "YES ", "FREE ", "HOT "]), ("PT", &["(VF) "]), ("AU", &["9NOW "]), ("ES", &["DIRECTO "]),
];
/// Groupes dont le nom désigne le pays, quand leur étiquette dit autre chose (« CR| HAITI ») ou rien (« CELLCOM TV BOXES »).
const GROUPES: &[(&str, &str)] = &[
    ("HAITI", "HT"), ("COSTA RICA", "CR"), ("PARAGUAY", "PY"), ("CELLCOM TV", "IL"), ("PARTNER TV", "IL"), ("SCREEN TV", "IL"), ("YES BOXES", "IL"), ("MONTENEGRO", "ME"), ("MAGHR", "AR"),
];

/// Étiquettes qui ne désignent un pays que dans leur groupe (« AU » dans « EU | AUSTRIA », « K- » dans « KU- KURD »).
const LISTES: &[(&str, &str, &str)] = &[
    ("AU", "AUSTRIA", "AT"), ("EXYU", "EXYU", "RS"), ("BLNSP", "SPORTS", "RS"), ("MAX", "SPORTS RAW", "HR"), ("PINKOVI", "PINKOVI", "RS"),
    ("IS", "ISRAEL", "IL"), ("IS", "BOXES", "IL"), ("HE", "|ISL|", "IL"), ("VIP", "|ISL|", "IL"), ("TV", "HEBREW", "IL"), ("ENG", "|AS| ENGLISH", "IN"), ("ENGLISH", "ASIA", "IN"), ("KO", "KOSOV", "AL"),
    ("SPORTS", "AS| SPORTS", "IN"), ("SPORTS", "ASIA| SPORTS", "IN"), ("SPORTS", "ASIA | SPORTS", "IN"), ("SP", "AS| ✪ SPORTS", "IN"), ("SP", "ASIA | SPORTS", "IN"),
    ("SP", "USA SPORTS", "CA"), ("KIDS", "USA KIDS", "CA"), ("HORSE", "HORSE RACING", "CA"), ("CI", "IVORY COAST", "AF"), ("GENERAL", "AFR", "AF"), ("AFRICANS", "DSTV", "AF"),
    ("SO", "SOLO", "AR"), ("BEE", "SOLO", "AR"), ("BEE", "AL KASS", "AR"), ("NM", "THMANYAH", "SA"), ("MR", "MAURITANIA", "AR"), ("BA", "BAHRAIN", "AR"),
    ("TWN", "TAIWAN", "TW"), ("TWN", "ASIA", "TW"), ("TN", "TAIWAN", "TW"), ("PR", "PERU", "PE"), ("DCR", "DOMINICANA", "DO"), ("ELS", "EL SALVADOR", "SV"),
    ("GU", "GUJARAT", "IN"), ("ISL", "ISLAND", "IS"), ("MYS", "SPORTS", "MY"), ("FR", "MYSPORTS", "CH"), ("SW", "SWEDEN", "SE"), ("BLUE", "SPORT", "CH"), ("FL", "SPORT", "FI"),
    ("PLAY", "CZ| PLAY", "CZ"), ("GOLD", "ALBANIA", "AL"), ("GOLD", "DENMARK", "DK"), ("GOLD", "IRAN", "IR"), ("MEO", "PT", "PT"), ("VO", "PT| VODAFONE", "PT"), ("HUB", "STAR HUB", "SG"),
    ("KURD", "KURD", "KU"), ("AZ", "AZAM", "AF"), ("SKY", "SKYLINK", "CZ"), ("SC", "SCANDINAVIAN", "SE"), ("ONE", "DIRECT ONE", "HU"), ("SAT", "FOCUS SAT", "RO"),
    ("MT", "MAURITANIA", "AR"), ("PA", "PALASTIN", "AR"), ("TK", "TAJIKISTAN", "TJ"), ("STC", "STC", "AR"), ("EGY", "EGYPTE", "AR"), ("TUN", "TNISIA", "AR"), ("EGYPT", "EGYPT", "AR"), ("ALG", "ALGERIA", "AR"),
    ("PLAY+", "CANAL+ ONLINE UNTERH", "AT"), ("PLAY+", "CANAL+ ONLINE VERMAAK", "NL"), ("TY", "TIVIFY", "ES"), ("GO", "ORANGE", "ES"), ("SLOV", "SLOVENIA", "SI"),
    ("T2", "TELE2", "NL"), ("FR", "SUISSES", "CH"),
    ("SA", "DSTV", "ZA"), ("SA", "SOUTH AFRICA", "ZA"), ("PER", "IRAN", "IR"), ("CR", "CHRISTIAN", "AR"), ("CR", "CRICKET", ""), ("CR", "|BLN|", "HR"), ("CR", "[EXSP]", "HR"), ("HR", "HORSE RACING", ""),
    ("EG", "CRNA GORA", "ME"), ("EG", "MONTENEGRO", "ME"), ("HU", "STAR HUB", "SG"), ("CUR", "NEDERLAND", "CAR"), ("BANGLA-UK", "BANGLA", "BD"), ("BGL", "BANGLA", "BD"), ("SF", "WORLD LIVE SPORTS", "ZA"), ("SP", "SPORTS RAW UHD", "ES"),
];

/// Pays qu'une étiquette désigne dans ce groupe, déjà en majuscules (`""` : aucun).
pub(crate) fn de_liste(mot: &str, groupe: &str) -> Option<&'static str> {
    LISTES.iter().find(|(e, dans, _)| *e == mot && groupe.contains(dans)).map(|(.., p)| *p)
}
/// Étiquettes en toutes lettres ou sans séparateur, en tête : le groupe confirme.
const TETES: &[(&str, &str, &str)] = &[
    ("◉: ", "KASS", "AR"),
    ("VIP: ", "FRANCE", "FR"),
    ("S KOREAN- ", "ASIAN", "KR"), ("CHINA- ", "ASIAN", "CN"), ("MY ", "MALAYSIA", "MY"), ("PER-", "IRAN", "IR"), ("PER: ", "IRAN", "IR"), ("K-", "KURD", "KU"),
    ("BLUE SPORT", "BLUE SPORT", "CH"), ("HK NOW SPORTS", "CHINESE", "HK"), ("SRI LANKA | ", "SRI LANKA", "LK"), ("VENEZUELA | ", "VENEZUELA", "VE"), ("EL SALVADOR | ", "SALVADOR", "SV"),
    ("VIP DE | ", "GERMANY", "DE"), ("VIP DE: ", "GERMANY", "DE"), ("AF: VIP ", "AFRICA", "AF"), ("PUERTO RICO | ", "LATINO", "PR"),
    ("AFRICANS - ", "DSTV", "AF"), ("VTM GO+┃ ", "VTM GO", "BE"), ("DARYA AFG┃ ", "DARYA", "AFG"), ("ES TI| ", "TIVI", "ES"), ("ES TI ★ ", "TIVIFY", "ES"), ("CHRIST- ", "CHRISTIAN", "AR"),
    ("EL SALVADOR ★ ", "SALVADOR", "SV"),
    ("DOCU- ", "EX-YU", "RS"), ("FILMSKI- ", "EX-YU", "RS"), ("MUSIC- ", "EX-YU", "RS"), ("KIDS- ", "EX-YU", "RS"), ("SPORTS- ", "EX-YU", "RS"), ("EX YU: ", "SCANDINAVIA", "HR"),
    ("LATIN ", "PUERTO RICO", "PR"), ("LATVIJAS- ", "BALTIC", "LV"), ("LITUANIA- ", "BALTIC", "LT"), ("INT: ", "WI INTERNATIONAL", "TM"), ("VIP TR - ", "TURKISH", "TR"),
    ("SRILANKA ", "SRILANKA", "LK"), ("SRI - ", "SRILANKA", "LK"), ("SRI: ", "SINHALA", "LK"), ("SL- ", "ASIAN", "LK"), ("HK NOW PREMIER", "CHINESE", "HK"),
    ("SPORTS: HK ", "ASIA| SPORTS", "HK"), ("SPORTS: MY ", "ASIA| SPORTS", "MY"), ("AE-", "BETTING", "AE"), ("UK-", "BETTING", "UK"), ("US-", "BETTING", "US"),
];

/// Le pays et la chaîne quand l'étiquette ou le groupe les nomme à leur façon.
fn pays_a_sa_facon(nom: &str, groupe: Option<&str>) -> Option<(String, String)> {
    let table = |m: &str| ETIQUETTES.iter().find(|(e, _)| *e == m).map(|(_, p)| (*p).to_owned());
    let haut = nom.to_uppercase();
    // Certains groupes séparent leurs mots par des espaces insécables.
    let g = groupe.unwrap_or("").to_uppercase().replace('\u{a0}', " ");
    if let Some((e, _, p)) = TETES.iter().find(|(e, dans, _)| haut.starts_with(e) && g.contains(dans)) {
        // « BLUE SPORT 4 » : l'étiquette est aussi le nom de la chaîne.
        let r = if e.ends_with([' ', '-']) { nom.get(e.len()..)? } else { nom.strip_prefix("HK ").unwrap_or(nom) };
        return Some(((*p).to_owned(), r.trim_start().to_owned()));
    }
    // Côté wallon, les chaînes sont en français (« BE- DISNEY JUNIOR (Wa) »).
    if let Some((_, r)) = nom.strip_suffix("(Wa)").and_then(tete).filter(|(m, _)| *m == "BE") {
        return Some(("FR".to_owned(), r.trim_end().to_owned()));
    }
    let fin = nom.trim_end().strip_suffix(']').and_then(|n| n.rsplit_once('[')).map(|(d, e)| (e, d.trim_end()));
    if let Some((r, p)) = tete(nom).into_iter().chain(fin)
        .find_map(|(m, r)| de_liste(m, &g).filter(|p| !p.is_empty()).map(|p| (r, p)))
    {
        return Some((p.to_owned(), r.to_owned()));
    }
    // « GOBX: MBC 1 », « BE: GOBX MBC 1 » : un bouquet arabe.
    if let Some((_, r)) = haut.split_once("GOBX") {
        return Some(("AR".into(), r.trim_start_matches([':', ' ']).split(" [").next()?.to_owned()));
    }
    // « UK| BEIN SPORTS 1 4K EN », « beIN SPORTS 7 (G) » : les canaux du Moyen-Orient, seuls à porter ces versions et ces numéros.
    let bein = g.contains("| BEIN M");
    if (haut.contains("BEIN SPORT") || g.contains("| BEIN MAX") && haut.starts_with("BEIN MAX")) && (bein || haut.starts_with("UK") || haut.starts_with("QA") || haut.contains("[UK]") || haut.contains("[QA]")) {
        let r = tete(&haut).map_or(haut.as_str(), |(_, r)| r).split(['(', '[']).next()?;
        return Some(("AR".into(), bein_sports(r)?));
    }
    // « |Peru| Global », « Costa Rica | FUTV » : le nom du pays en toutes lettres.
    if let Some((e, _)) = haut.trim_start_matches('|').split_once('|')
        && let Some(p) = table(e.trim()).filter(|_| e.trim().len() > 3 && e.trim() != "JOYN")
    {
        return Some((p, nom.trim_start_matches('|').split_once('|')?.1.trim_matches(['|', ' ']).to_owned()));
    }
    let tete_lue = tete(nom);
    if let Some((e, r)) = tete_lue
        && let Some(p) = table(e)
    {
        // Joyn existe aussi en Autriche.
        let autriche = e == "JOYN" && groupe.is_some_and(|g| g.starts_with("AT") || g.to_uppercase().contains("AUSTRIA"));
        return Some((if autriche { "AT".into() } else { p }, sans_ville(r)));
    }
    let par_groupe = groupe.filter(|_| !nom.starts_with('(')).map(|_| g.clone()).and_then(|g| GROUPES.iter().find(|(m, _)| g.contains(m)).map(|(_, p)| *p));
    if let Some((debut, e)) = nom.strip_suffix([']', '}']).and_then(|n| n.rsplit_once('['))
        && let Some(p) = par_groupe.map(str::to_owned).or_else(|| table(e))
    {
        return Some((p, tete(debut).map_or(debut, |(_, r)| r).trim_end().to_owned()));
    }
    if let Some(p) = par_groupe {
        return Some((p.to_owned(), tete_lue.map_or(nom, |(_, r)| r).to_owned()));
    }
    let sans_etiquette = tete_lue.is_none_or(|(e, _)| ["EXYU", "SP", "AF"].contains(&e));
    if let Some((n, p)) = FINALES.iter().find_map(|(f, dans, p)| if dans.is_empty() { sans_etiquette } else { g.contains(dans) }.then(|| Some((nom.strip_suffix(f)?, *p)))?) {
        return Some((p.to_owned(), tete(n).map_or(n, |(_, r)| r).to_owned()));
    }
    None
}

fn autre_ecriture(nom: &str, groupe: Option<&str>) -> Option<(String, String)> {
    let trouve = pays_a_sa_facon(nom, groupe);
    let change = trouve.is_some();
    let (pays, lu) = trouve.or_else(|| tete(nom).map(|(e, r)| (e.to_owned(), r.to_owned())))?;
    let mut r = MENTIONS_FINALES.iter().find_map(|m| lu.strip_suffix(m)).unwrap_or(&lu).trim_end();
    if let Some((_, offres)) = APRES_PAYS.iter().find(|(p, _)| *p == pays) {
        r = offres.iter().find_map(|o| r.get(..o.len()).filter(|d| d.eq_ignore_ascii_case(o)).map(|_| r[o.len()..].trim_start())).unwrap_or(r);
    }
    if !change && r == lu {
        return None;
    }
    // « YES 11 », « CELLCOM TV 13 », « YES CH 12 FHD » : le numéro est le nom de la chaîne en Israël.
    if pays == "IL"
        && let [n] = r.split_whitespace().filter(|m| !QUALITES.contains(m) && !m.eq_ignore_ascii_case("CH")).collect::<Vec<_>>()[..]
        && n.chars().all(|c| c.is_ascii_digit())
    {
        return Some((pays, format!("CHANNEL {n}")));
    }
    Some((pays, if r.starts_with('9') { sans_ville(r) } else { r.to_owned() }))
}

/// « ABC (SALTILLO) » → « ABC » : la même chaîne, relayée dans une ville.
fn sans_ville(r: &str) -> String {
    r.strip_suffix(')').and_then(|n| n.rsplit_once(" (")).map_or(r, |(n, _)| n).to_owned()
}

pub(super) fn sans_operateur(nom: &str, groupe: Option<&str>) -> Option<String> {
    let nom = nom.trim();
    if let Some((pays, reste)) = autre_ecriture(nom, groupe).filter(|(_, r)| !r.is_empty()) {
        // Déjà sous cette forme : rien à relire, sinon l'appelant tournerait sans fin.
        return Some(format!("{pays}| {reste}")).filter(|n| n != nom);
    }
    let sans = |p: &str| nom.get(..p.len()).filter(|d| d.eq_ignore_ascii_case(p)).map(|_| nom[p.len()..].trim_start());
    let entre = |s: &str| -> Option<(String, String)> {
        let (dedans, suite) = s.strip_prefix('(')?.split_once(')')?;
        dedans.chars().all(|c| c.is_ascii_alphanumeric() || c == '+').then(|| (dedans.to_ascii_uppercase(), suite.trim_start().to_owned()))
    };
    let deux = |c: &str| c.len() == 2 && c.chars().all(|x| x.is_ascii_uppercase());
    let (pays, reste) = if let Some((p, r)) = OPERATEURS.iter().find_map(|(e, p)| sans(e).map(|r| (*p, r))) {
        (p.to_owned(), if nom.starts_with("US Asian") { sans_ville(r) } else { r.to_owned() })
    } else if let Some(r) = nom.strip_suffix(" (ZTV) (EC)") {
        ("EC".to_owned(), r.to_owned())
    } else if let Some(r) = sans("(CLARO)").or_else(|| sans("CLARO ")) {
        entre(r).filter(|(c, _)| deux(c))?
    } else if let Some(r) = sans("CARIB ") {
        ("CAR".to_owned(), entre(r).map_or_else(|| r.to_owned(), |(_, s)| s))
    } else if let Some(r) = sans("LA:").filter(|_| groupe.is_some_and(|g| g.starts_with("LA"))) {
        ("LAT".to_owned(), r.to_owned())
    } else {
        let (pays, suite) = entre(nom).filter(|(c, _)| deux(c))?;
        let (operateur, reste) = entre(&suite)?;
        // « (MX) (IZ) CBS (Victoria) » : la même chaîne, relayée dans une ville.
        let reste = if pays == "MX" { sans_ville(&reste) } else { reste };
        (operateur.len() <= 5).then_some((pays, reste))?
    };
    (!reste.is_empty()).then(|| format!("{pays}| {reste}"))
}

#[cfg(test)]
mod tests_operateurs {
    use super::sans_operateur;

    #[test]
    fn etiquette_d_operateur_remplacee_par_le_pays() {
        for (nom, groupe, attendu) in [
            ("(PT) (Meo)  CNN", "EU- PT MEO", Some("PT| CNN")),
            ("(Claro) (CO) ESPN 2", "LA- COLOMBIA (claro)", Some("CO| ESPN 2")),
            ("Claro (EC) AXN", "LA- ECUADOR (claro)", Some("EC| AXN")),
            ("(AR) Claro TN", "Argentina", Some("ARG| TN")),
            ("Carib (AMP) TLC", "INT | Caribbean", Some("CAR| TLC")),
            ("Carib JNN", "INT | Caribbean", Some("CAR| JNN")),
            ("LA: HBO 2", "LA| GENERAL", Some("LAT| HBO 2")),
            ("LA: HBO 2", "US| LOCAL", None),
            ("(US) ESPN", "US", None),
            ("Claro Sports", "LAT", None),
            ("PT| CNN", "PT", None),
            ("MXC| ABC (SALTILLO)", "MX", Some("MX| ABC")),
            ("WELT  RAW [JOYN]", "DE", Some("DE| WELT  RAW")),
            ("JOYN| ORF 1", "AT| JOYN", Some("AT| ORF 1")),
            ("Da Vinci RS", "EXYU", Some("RS| Da Vinci")),
            ("DE| WDR HR", "DE", None),
            ("AR| BEIN SPORTS 1 SD S2", "AR", Some("AR| BEIN SPORTS 1")),
            ("IL| PARTNER TV BABY", "IL", Some("IL| BABY")),
            ("AU| 9NOW 9GEM (VIC)", "AU", Some("AU| 9GEM")),
            ("CELLCOM TV 13 [IS]", "ISRAEL | CELLCOM TV BOXES", Some("IL| CHANNEL 13")),
            ("|Peru| Global", "|LAT|  ✪ PERU", Some("PE| Global")),
            ("CR| TELE GINEN", "CR| HAITI", Some("HT| TELE GINEN")),
            ("BE: GOBX MBC 1", "BEE| GOBOX", Some("AR| MBC 1")),
            ("UK| BEIN SPORTS 1 4K EN (MATCH TIME)", "UK| BEIN SPORTS", Some("AR| BEINSPORTSEN1")),
            ("(MX) (IZ) CBS (Victoria)", "LA- MEXICO (IZZI)", Some("MX| CBS")),
            ("(MX) (Prime) N+", "LA- MEXICO (Prime)", Some("MX| N+")),
            ("(PY) Claro ABC", "LA- PARAGUAY (CLARO)", Some("PY| ABC")),
            ("PY| ABC", "LA- PARAGUAY (CLARO)", None),
            ("NHK (ZTV) (EC)", "LA- ECUADOR", Some("EC| NHK")),
            ("AU - ORF2W HD", "EU | AUSTRIA", Some("AT| ORF2W HD")),
            ("TV TEUTA [KO]", "KOSOVO | KOSOVË", Some("AL| TV TEUTA")),
            ("DISNEY JUNIOR FHD (Wa)", "EU- BE KINDEREN", None),
            ("BE| DISNEY JUNIOR (Wa)", "EU- BE KINDEREN", Some("FR| DISNEY JUNIOR")),
            ("S Korean- Arte", "AS- ASIAN All In", Some("KR| Arte")),
            ("US Asian Sun TV (Tamil)", "US | Asian", Some("IN| Sun TV")),
        ] {
            assert_eq!(sans_operateur(nom, Some(groupe)).as_deref(), attendu, "{nom}");
        }
    }
}

pub(super) fn repli(nom: &str, groupe: Option<&str>, a: &Associateur) -> Option<Decision> {
    if let Some(d) = africain(nom, groupe, a) {
        return Some(d);
    }
    // « ASIA| BANGLA » : le Bangladesh et l'Inde partagent la langue ; on cherche dans les deux.
    let bangla = groupe.is_some_and(|g| g.to_uppercase().split(|c: char| !c.is_alphanumeric()).any(|m| ["BANGLA", "BENGALI", "BANGLADESH"].contains(&m)));
    let code = pays("", groupe, &a.regles)
        .or_else(|| bangla.then(|| "BD".to_owned()))
        // Bouquet de YuppTV (« YP: 9XM ») : chaînes indiennes.
        .or_else(|| groupe?.to_uppercase().contains("YUPP").then(|| "IN".to_owned()))
        // Groupe sans pays (« Uncategorized ») : celui que porte le nom (« ES: AXN WHITE HEVC »).
        .or_else(|| pays(nom, None, &a.regles).filter(|c| !ARABES.contains(&c.as_str())))
        // Aucun pays lisible (« VIP - SKY SPORTS F1 4K ») : les noms vérifiés un à un, qui ne désignent qu'une chaîne.
        .unwrap_or_else(|| "MONDE".to_owned());
    // « UY - AXN » dans « AM | LATINO » : le pays du nom précise la zone.
    let code = if code == "LAT" { pays(nom, None, &a.regles).filter(|c| LATINS.contains(&c.as_str())).unwrap_or(code) } else { code };
    let latin = LATINS.contains(&code.as_str());
    if code == "US" || zone(nom, groupe, &a.regles).is_some() || a.regles.outre_mer(nom).is_some() {
        return None;
    }
    let arabe = ARABES.contains(&code.as_str());
    let table = |p: &str| if p == PAYS_DU_DICTIONNAIRE { Some(&a.noms) } else { a.autres.get(p).map(|d| &d.noms) };
    let aucune = HashMap::new();
    let fiches = table(&code).or_else(|| arabe.then(|| table("AR"))?).or((code == "MONDE").then_some(&aucune))?;
    // Lettres en exposant (« ᴿᴬᵂ », « ⱽᴵᴾ ») et puces : décor. « ⁺ » fait partie du nom (Canal⁺).
    let mut avant = ' ';
    let propre: String = nom.chars().map(|c| match (std::mem::replace(&mut avant, c), c) {
        (_, '⁺') => '+',
        // « ³⁸⁴⁰ᴾ » : le « ³ » d'une définition n'est pas un numéro.
        (' ', '¹' | '²' | '³') => ' ',
        (_, 'ᴬ'..='ᵪ' | 'ʰ' | 'ʳ' | 'ʷ' | 'ᶜ'..='ᶿ' | 'ⱽ' | '⁰'..='₟' | 'ⓧ' | '◉' | '✪' | '●' | '✦') => ' ',
        (_, c) => c,
    }).collect();
    // « CAR - AWE | ᴴᴰ » : la barre qui précédait la qualité.
    let mut s = propre.trim().trim_end_matches('|').trim_end();
    let (mut langue, mut derniere, mut etiquettes) = (None, "", Vec::new());
    let mut retire = propre.trim() != nom.trim();
    // « ES (TY) Estepona TV », « ES TI| la 1 » : le pays du groupe, puis l'étiquette du service.
    if let Some(suite) = s.strip_prefix(code.as_str()).and_then(|r| r.strip_prefix(' '))
        && tete(suite).is_some()
    {
        s = suite;
    }
    // « RD CDN [HD] », « CH  CDO Premium HD » : le pays sans séparateur.
    if let Some(suite) = [("DO", "RD "), ("CL", "CH ")].iter().find(|(c, _)| *c == code).and_then(|(_, p)| s.strip_prefix(p)) {
        s = suite.trim_start();
        retire = true;
    }
    // « UK: RAP - DIRECT » (rayon MC Video), « MC-RAP », « MC MUSIC RAP » : Music Choice Video.
    let genre = |g: &str| format!("Music Choice Video {}", g.trim());
    let mut musique = String::new();
    if code == "UK" && let Some((_, g)) = s.strip_suffix("- DIRECT").and_then(|x| x.split_once(':')) {
        musique = genre(g);
    }
    while let Some((mot, suite)) = tete(s).filter(|_| musique.is_empty()) {
        if autre_pays(mot, &code, groupe, &a.regles) {
            return None;
        }
        langue = langue.or(LANGUES.iter().find(|(m, _)| code == "IN" && *m == mot).map(|(_, l)| *l));
        derniere = mot;
        etiquettes.push(mot);
        s = suite;
        retire = true;
    }
    // « (AR) Claro TNT » : l'opérateur sans séparateur des listes argentines.
    if code == "ARG" && let Some(suite) = s.strip_prefix("Claro ") {
        s = suite.trim_start();
        retire = true;
    }
    if code == "UK" && let Some(g) = s.strip_prefix("MC MUSIC ").or_else(|| s.strip_prefix("MC-")) {
        musique = genre(g);
    }
    if !musique.is_empty() {
        s = &musique;
        retire = true;
    }
    // « VIX  Bandamax » : la chaîne dans l'offre ViX.
    let vix = s.strip_prefix("VIX ").filter(|_| code == "ES");
    retire |= vix.is_some();
    loop {
        if let Some(base) = QUALITES.iter().find_map(|q| s.strip_suffix(q)?.strip_suffix(' ')) {
            s = base.trim_end();
            continue;
        }
        let Some((debut, mention)) = s.strip_suffix([')', ']']).and_then(|t| t.rfind(['(', '[']).map(|i| (&t[..i], t[i + 1..].trim()))) else { break };
        let haut = mention.to_uppercase();
        let lu = pays(&format!("{haut}| X"), None, &a.regles);
        // « DRAMA AL BADAWYA [KW] » dans « ARAB | KUWAIT ».
        let du_lieu = lu.as_deref().is_some_and(|c| c == code || latin && c == "LAT" || arabe && haut != "SD" && ARABES.contains(&c));
        if !FINS.contains(&haut.as_str()) && !(latin && QUALITES.contains(&haut.as_str())) && !du_lieu && pays_abrege(&haut, groupe) != Some(&code) {
            return None;
        }
        s = debut.trim_end();
        retire = true;
    }
    let sur = |id: &str| Some(Decision { chaine: Some(id.to_owned()), statut: Statut::Auto, score: 1.0 });
    if arabe && let Some(k) = bein_sports(s) {
        let (id, statut) = table("AR")?.get(&k)?;
        return if *statut == Statut::Auto { sur(id) } else { None };
    }
    // Après beIN : « BEIN SPORTS 2 EN » finit par une version, pas par un pays.
    let yougoslave = YOUGOSLAVES.contains(&code.as_str());
    // La Syrie, l'Algérie… n'ont pas de dictionnaire à elles : leurs chaînes étrangères sont celles du monde arabe.
    let liste = if arabe && table(&code).is_none() { "AR" } else { &code };
    let propres = ETRANGERES.iter().find(|(p, _)| *p == liste).map(|(_, l)| *l);
    // Sans étiquette, les fiches du pays ont déjà répondu : restent ses chaînes étrangères (« NOW 70's » dans un groupe français).
    let nu = !(retire || arabe || latin || yougoslave);
    if nu && propres.is_none() || marque_etrangere(s, &code, &a.regles) {
        return None;
    }
    let Cle::Nom(k) = cle(s, &a.sans_refus) else { return None };
    let nue = k.strip_suffix("TV").unwrap_or(&k);
    if langue.is_some_and(|l| ["COLORS", "NEWS24"].contains(&nue) || (!k.contains(l) && fiches.contains_key(&format!("{nue}{l}")))) {
        return None;
    }
    // « OSN: ONE » est OSN One, pas ON E : l'étiquette qui est aussi une marque passe d'abord avec le nom.
    let entier = match cle(&format!("{derniere} {s}"), &a.sans_refus) { Cle::Nom(e) if !derniere.is_empty() => fiches.get(&e), _ => None };
    // « |LBN| ONE » : la chaîne libanaise One, pas ON E d'Égypte.
    // « CH| AL HAYAT » : la chaîne chrétienne, pas l'égyptienne.
    if arabe && k.starts_with("ALHAYAT") && ["CH", "CR"].contains(&derniere) {
        return None;
    }
    if arabe && entier.is_none() && k == "ONE" && s.to_uppercase().contains("ONE") {
        return None;
    }
    if let Some((id, statut)) = entier.or_else(|| fiches.get(&k)).filter(|(id, _)| code != "BE" || super::version_flamande_admise(id, nom, groupe)) {
        return if !nu && k.len() >= 3 && *statut == Statut::Auto { sur(id) } else { None };
    }
    if latin && k.len() >= 3 && let Some((id, statut)) = table("LAT").and_then(|t| t.get(&k)) {
        return if *statut == Statut::Auto { sur(id) } else { None };
    }
    if yougoslave && k.len() >= 3 && let Some((id, statut)) = table("EXYU").and_then(|t| t.get(&k)) {
        return if *statut == Statut::Auto { sur(id) } else { None };
    }
    // Chaîne étrangère vérifiée dans les listes de ce pays (« ES| EURONEWS », « NL| ZDF »).
    if propres.is_some() || latin {
        let mut noms = vec![k.clone()];
        if let Some(Cle::Nom(v)) = vix.map(|v| cle(v.trim(), &a.sans_refus)) {
            noms.push(v);
        }
        // Dans les listes d'un pays latin, une chaîne d'un voisin n'est souvent qu'une homonyme (« CL ▎VTV » n'est pas l'uruguayenne) ;
        // dans une liste générale, « CANAL 5 » existe dans plusieurs pays.
        let voisine = |id: &str| latin && !["LAT", "CAR"].contains(&code.as_str()) && [".cl", ".co", ".pe", ".uy", ".ec", ".ve", ".do", ".cu", ".pa", ".bo", ".py", ".hn", ".gt", ".sv", ".ni", ".pr", ".car"].iter().any(|x| id.ends_with(x));
        // « CO| CANAL 2 » : un numéro ne nomme une chaîne que dans son pays, sauf Canal 26 d'Argentine, repris chez ses voisins.
        let numero = |n: &str| latin && n.strip_prefix("CANAL").is_some_and(|x| x.chars().all(|c| c.is_ascii_digit()) && (x != "26" || code == "MX"));
        for n in noms.iter().filter(|n| n.len() >= 2 && !numero(n)) {
            // « CNN » seul est l'américaine : CNN Chile et CNN Portugal ne le portent que chez elles.
            // De même « Multimedios » est la mexicaine, sauf au Costa Rica.
            let ici = |id: &str| [("CNN", "CNN.us"), ("MULTIMEDIOS", "Multimedios.mx")].iter().all(|(nom, seule)| n != nom || id == *seule || n == "CNN" && id == "CNN.fr");
            // Une chaîne partagée entre pays cède la place à celle qui porte ce nom en propre (« France 24 », « Al Jazeera »).
            let connues = |admises: &'static [&'static str]| {
                let mut v: Vec<_> = a.autres.values().map(|p| &p.noms).chain([&a.noms]).filter_map(|t| t.get(n)).filter(|(id, st)| *st == Statut::Auto && admises.contains(&id.as_str()) && ici(id)).collect();
                if v.iter().any(|(id, _)| !PARTAGEES.contains(&id.as_str())) {
                    v.retain(|(id, _)| !PARTAGEES.contains(&id.as_str()));
                }
                v.into_iter()
            };
            // Vérifiée dans ce pays précis : ses homonymes d'ailleurs ne comptent pas.
            let mut vus = connues(propres.unwrap_or(&[]));
            if let Some((id, _)) = vus.next() {
                return if vus.all(|(autre, _)| autre == id) { sur(id) } else { None };
            }
            if !latin || n.len() < 3 {
                continue;
            }
            let homonymes = LATINS.iter().filter_map(|p| table(p)?.get(n)).map(|(id, _)| id).filter(|id| ici(id));
            let homonymes: std::collections::HashSet<_> = homonymes.collect();
            let mut vus = connues(LATINES);
            if let Some((id, _)) = vus.next() {
                return if !voisine(id) && homonymes.iter().all(|h| *h == id) && vus.all(|(autre, _)| autre == id) { sur(id) } else { None };
            }
        }
    }
    if bangla && k.len() >= 3 && let Some((id, statut)) = table(if code == "BD" { "IN" } else { "BD" }).and_then(|t| t.get(&k)) {
        return if *statut == Statut::Auto { sur(id) } else { None };
    }
    // Listes arabes : la fiche peut être au monde arabe ou dans un seul des pays arabes.
    if !arabe || k.len() < 3 {
        return None;
    }
    // Si la ligne nomme un pays, une chaîne d'un autre pays n'est qu'une homonyme (« DZ ★ AL HAYAT TV » n'est pas l'égyptienne).
    let nommes: Vec<String> = format!("{code} {}", groupe.unwrap_or(""))
        .split(|c: char| !c.is_alphanumeric())
        .chain(etiquettes.iter().copied())
        .filter_map(|m| {
            let m = m.to_uppercase();
            NOMS_ARABES.iter().find(|(n, _)| m.starts_with(n)).map(|(_, p)| (*p).to_owned()).or_else(|| pays(&format!("{m}| X"), None, &a.regles))
        })
        .filter(|p| p != "AR" && ARABES.contains(&p.as_str()))
        .collect();
    let mut trouves = ARABES.iter().filter(|p| **p != code).filter_map(|p| Some((*p, table(p)?.get(&k)?)));
    let (premier, (id, statut)) = trouves.next()?;
    ((premier == "AR" || trouves.next().is_none() && nommes.iter().all(|n| n == premier)) && *statut == Statut::Auto).then(|| sur(id))?
}
