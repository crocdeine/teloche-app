// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Stations américaines. Un indicatif identifie l'émetteur, pas tous ses programmes.
use super::{Decision, Pays, Statut};

/// Réseau et éventuelle fiche nationale de remplacement. Ne jamais substituer
/// la version nationale d'un grand réseau à une station locale non identifiée.
fn annonces(nom: &str) -> Vec<(&'static str, Option<&'static str>)> {
    let mut reseaux = Vec::new();
    let mut mots = nom.split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '+' | '&'))
        .filter(|m| !m.is_empty()).peekable();
    while let Some(mot) = mots.next() {
        let suivant = mots.peek().copied().unwrap_or("");
        let base = mot.trim_end_matches(|c: char| c.is_ascii_digit());
        let reseau = match (base, suivant) {
            ("ABC", _) => ("ABC", None),
            ("NBC", _) => ("NBC", None),
            ("CBS", _) => ("CBS", None),
            ("FOX", _) => ("FOX", None),
            ("CW" | "THECW", _) => ("CW", None),
            ("MY" | "MYTV" | "MYNET" | "MYNETWORK" | "MYNETWORKTV" | "MNT", _) => ("MY", None),
            ("PBS", "KIDS") => ("PBSKIDS", Some("PBSKids.us")),
            ("PBS", "ENCORE") => ("AUTRE", None),
            ("PBS", _) => ("PBS", None),
            ("TELEMUNDO", _) => ("TELEMUNDO", None),
            ("UNIVISION", _) => ("UNIVISION", None),
            ("UNIMAS", _) => ("UNIMAS", None),
            ("METV", "TOONS") => ("METVTOONS", Some("MeTVToons.us")),
            ("METV+", _) | ("METV", "PLUS" | "+") => ("METV+", Some("MeTVPlus.us")),
            ("METV", _) | ("ME", "TV") => ("METV", Some("MeTV.us")),
            ("START", "TV") | ("STARTTV", _) => ("STARTTV", Some("StartTV.us")),
            ("GRIT", _) => ("GRIT", Some("Grit.us")),
            ("COZI" | "COZITV", _) => ("COZI", Some("CoziTV.us")),
            ("COMET", _) => ("COMET", Some("Comet.us")),
            ("LAFF" | "LAFFTV", _) => ("LAFF", Some("LaffTV.us")),
            ("BOUNCE" | "BOUNCETV", _) => ("BOUNCE", Some("BounceTV.us")),
            ("ANTENNA", "TV") => ("ANTENNA", Some("AntennaTV.us")),
            ("COURT", "TV") => ("COURT", Some("CourtTV.us")),
            ("CATCHY", "COMEDY") => ("CATCHY", Some("CatchyComedy.us")),
            ("DABL", _) => ("DABL", Some("Dabl.us")),
            ("H&I", _) | ("HEROES", "AND" | "&") => ("H&I", Some("HeroesandIcons.us")),
            ("CHARGE", _) => ("CHARGE", Some("Charge.us")),
            ("GETTV", _) | ("GET", "TV") => ("GETTV", Some("getTV.us")),
            ("ION", "MYSTERY") => ("IONMYSTERY", Some("IONMystery.us")),
            ("ION", "PLUS") => ("IONPLUS", Some("IONPlus.us")),
            ("ION", _) => ("ION", Some("IonTelevision.us")),
            ("TRUE", "CRIME") | ("TRUECRIMENETWORK", _) | ("REWIND" | "TBD" | "MOVIES"
                | "QUEST" | "CREATE" | "DECADES" | "ROAR", _) => ("AUTRE", None),
            _ => continue,
        };
        if !reseaux.contains(&reseau) {
            reseaux.push(reseau);
        }
    }
    reseaux
}

fn sous_canal(nom: &str) -> bool {
    let secondaire = |s: &str| s.parse::<u32>().is_ok_and(|n| n > 1);
    nom.split(|c: char| !c.is_ascii_alphanumeric() && c != '.').any(|m| {
        m.split_once('.').is_some_and(|(a, b)| a.parse::<u16>().is_ok() && secondaire(b))
            || ["DT", "LD", "CD", "D"].iter().any(|p| m.strip_prefix(p).is_some_and(secondaire))
    })
}

/// Anciennes affiliations du canal principal. Une diffusion toujours présente
/// sur un sous-canal du même indicatif rend le libellé sans suffixe ambigu.
fn anciens(code: &str) -> &'static [(&'static str, Statut)] {
    use Statut::{AVerifier, Auto};
    match code {
        "WPLG" => &[("ABC", Auto)],
        "KTEN" | "WGXA" => &[("ABC", AVerifier)],
        "KCOY" | "KGBT" | "KIDK" | "KMEG" | "KRQE" | "KTVA" | "WANF" | "WIAT"
        | "WJTV" | "WSPA" | "WTVH" => &[("CBS", Auto)],
        "KBJR" | "WBBJ" => &[("CBS", AVerifier)],
        "KMAX" | "KMYS" | "KOCB" | "KPYX" | "KSTW" | "WCCB" | "WCIU" | "WGNT"
        | "WNAB" | "WPSG" | "WSFL" | "WTOG" | "WUAB" | "WUPA" | "WYCW" => &[("CW", Auto)],
        "WMYD" => &[("CW", Auto), ("MY", Auto)],
        "KAEF" | "KCBA" | "KFXA" | "KTTW" | "WRGT" | "WTTE" | "WVAH" => &[("FOX", Auto)],
        "WEVV" => &[("FOX", AVerifier)],
        "KQCA" | "WBFS" | "WMYA" | "WMYT" | "WPNT" | "WSBK" => &[("MY", Auto)],
        "WFTC" => &[("MY", AVerifier)],
        "WGBC" => &[("NBC", AVerifier)],
        "WSRE" => &[("PBS", Auto)],
        "KTAS" => &[("TELEMUNDO", Auto)],
        "WOTF" => &[("UNIMAS", Auto)],
        "WVEN" => &[("UNIMAS", AVerifier)],
        "KEYU" | "KUNS" | "WLII" => &[("UNIVISION", Auto)],
        _ => &[],
    }
}

/// Une marque d’antenne confirmée peut citer l'exploitant. Sa seule
/// participation au capital ne suffit pas à reconnaître la station.
fn marque(code: &str, reseau: &str, nom: &str) -> bool {
    let compact = || nom.split_whitespace().collect::<String>();
    match (code, reseau) {
        ("KCAL" | "WLNY", "CBS") => {
            let canal = nom.split_once("CBS").map(|(_, suite)| suite
                .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
                .split(|c: char| !c.is_ascii_digit()).next().unwrap_or("").trim_start_matches('0'));
            matches!((code, canal), ("KCAL", Some("9")) | ("WLNY", Some("" | "10" | "55")))
        }
        ("KUTP", "FOX") => compact().contains("FOX10XTRA"),
        ("KZJO", "FOX") => compact().contains("FOX13+"),
        ("WDCA", "FOX") => compact().contains("FOX5+"),
        _ => false,
    }
}

/// « AR KATV ABC 7 A3 HD HOUSTON », « CA: LOS ANGELES: UNIVISION 34 KMEX » : État (ou « US ») en tête, un seul indicatif
/// connu, et le réseau annoncé est bien son réseau principal. La ville, celle du relais, ne compte pas.
pub(super) fn par_etat(nom: &str, us: &Pays) -> Option<String> {
    const ETATS: &str = " US AL AK AZ AR CA CO CT DE DC FL GA HI ID IL IN IA KS KY LA ME MD MA MI MN MS MO MT NE NV NH NJ NM NY NC ND OH OK OR PA RI SC SD TN TX UT VT VA WA WV WI WY ";
    let haut = crate::nettoyage::simplifier(nom);
    let mut mots = haut.split(|c: char| !c.is_ascii_alphanumeric()).filter(|m| !m.is_empty());
    let etat = mots.next().map(|m| if m == "USA" { "US" } else { m })?;
    if !ETATS.contains(&format!(" {etat} ")) || sous_canal(&haut) {
        return None;
    }
    let mut stations = mots.filter(|m| (3..=4).contains(&m.len())).filter_map(|m| {
        let reseau = principal(m)?;
        let (id, statut) = us.noms.get(m)?;
        // Deux licences sous le même indicatif (KGKC et KGKC-LD) : les alias vérifiés décident.
        let fiches = ["", "tv", "dt", "ld", "cd"].iter()
            .filter(|x| us.ids.contains_key(&format!("{}{x}.us", m.to_lowercase()))).count();
        (*statut == Statut::Auto && id.starts_with(m) && fiches == 1).then_some((id, reseau))
    });
    let (id, reseau) = stations.next()?;
    let annonces = annonces(&haut);
    // « PA | Philadelphia | PBS Kids WHYY » : le canal enfants de la station, pas son canal principal.
    if let [("PBSKIDS", Some(national))] = annonces.as_slice() {
        return us.ids.get(&national.to_lowercase()).cloned();
    }
    (stations.next().is_none() && matches!(annonces.as_slice(), [(r, _)] if *r == reseau)).then(|| id.clone())
}

/// « US CBS 18 (WLFI-DT2) Lafayette » : l'indicatif et le réseau, à n'importe quelle place. Un réseau secondaire a sa
/// propre fiche « WLFI-CBS.us » ; sans elle, seul le réseau principal désigne la station.
pub(super) fn par_reseau(nom: &str, us: &Pays) -> Option<String> {
    let haut = crate::nettoyage::simplifier(nom);
    let annonces = annonces(&haut);
    let [(reseau, national)] = annonces.as_slice() else { return None };
    let sans_canal = |m: &str| m.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches("DT").to_owned();
    let mut trouves: Vec<String> = haut.split(|c: char| !c.is_ascii_alphanumeric())
        .map(|m| if m.len() > 5 { sans_canal(m) } else { m.to_owned() })
        .filter(|m| (3..=4).contains(&m.len()) && m.starts_with(['K', 'W']))
        .filter_map(|m| {
            if let Some(id) = us.ids.get(&format!("{m}-{reseau}.us").to_lowercase()) {
                return Some(id.clone());
            }
            let principal = principal(&m)?;
            if let Some(n) = national.filter(|_| principal != *reseau) {
                return us.ids.get(&n.to_lowercase()).cloned();
            }
            let (id, statut) = us.noms.get(&m)?;
            let sien = principal == *reseau || anciens(&m).iter().any(|(a, s)| a == reseau && *s == Statut::Auto);
            (sien && !sous_canal(&haut) && *statut == Statut::Auto && id.starts_with(&m)).then(|| id.clone())
        }).collect();
    trouves.dedup();
    (trouves.len() == 1).then(|| trouves.remove(0))
}

/// Appliquer le même contrôle aux alias exacts et au repli canadien.
pub(super) fn verifier(nom: &str, us: &Pays, id: &str, statut: Statut) -> Decision {
    let normale = || Decision { chaine: Some(id.to_owned()), statut, score: 1.0 };
    let Some(code) = id.strip_suffix(".us").filter(|c| c.starts_with(['W', 'K']) && c.is_ascii()) else {
        return normale();
    };
    let code = ["TV", "DT", "LD", "CD"].iter()
        .find_map(|suffixe| code.strip_suffix(suffixe).filter(|c| c.len() >= 3))
        .unwrap_or(code);
    if !(3..=4).contains(&code.len()) || !code.bytes().all(|c| c.is_ascii_uppercase()) {
        return normale();
    }
    let haut = crate::nettoyage::simplifier(nom);
    let reseaux = annonces(&haut);
    if !sous_canal(&haut) {
        if reseaux.is_empty() || reseaux.iter().any(|(r, _)| principal(code) == Some(*r)) {
            return normale();
        }
        // Un nom historique ne départage pas deux réseaux contradictoires.
        if let [(r, _)] = reseaux.as_slice() {
            if marque(code, r, &haut) {
                return normale();
            }
            // Un indicatif court peut coexister avec une autre station (WANF et WANF-LD).
            if let Some((_, confiance)) = anciens(code).iter().find(|(a, _)| a == r)
                && us.noms.get(code).is_none_or(|(station, _)| station == id)
                && !["LD", "CD", "TV", "DT"].iter().any(|suffixe| {
                    haut.contains(&format!("{code}-{suffixe}"))
                        && us.noms.get(&format!("{code}{suffixe}")).is_some_and(|(autre, _)| autre != id)
                })
            {
                return match confiance {
                    Statut::AVerifier => Decision { chaine: Some(id.to_owned()), statut: Statut::AVerifier, score: 1.0 },
                    _ => normale(),
                };
            }
        }
    }
    let national = match reseaux.as_slice() {
        [(_, Some(n))] => us.ids.get(&n.to_lowercase()),
        _ => None,
    };
    match national {
        Some(id) => Decision { chaine: Some(id.clone()), statut: Statut::Auto, score: 1.0 },
        None => Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 },
    }
}

// Canal principal seulement.
// Le compilateur signale tout indicatif présent dans deux branches.
#[deny(unreachable_patterns)]
fn principal(code: &str) -> Option<&'static str> {
    Some(match code {
        // Stations du lot 3 des États-Unis.
        "KTGF" => "NBC",
        "KVIQ" => "CBS",
        "KFFX" => "FOX",
        "KSKN" | "WECX" => "CW",
        "WQMC" => "TELEMUNDO",
        "WSTE" => "UNIVISION",
        "KAFT" | "KAID" | "KAWB" | "KBHE" | "KBIN" | "KBME" | "KCDT" | "KETZ" | "KFME" | "KHNE" | "KIPT" | "KISU" | "KLTM" | "KOED"
        | "KOZJ" | "KQET" | "KSIN" | "KSMN" | "KSYS" | "KUFM" | "KUSD" | "KWSU" | "KXNE" | "KYIN" | "KYVE" | "WAIQ" | "WCMV" | "WETK"
        | "WFPT" | "WFSG" | "WHA" | "WHLA" | "WHRM" | "WHTJ" | "WITV" | "WJWJ" | "WKAS" | "WKOH" | "WKOP" | "WKPC" | "WKPD" | "WLPB"
        | "WMAW" | "WMEB" | "WMPB" | "WMPN" | "WNJS" | "WNPB" | "WNTV" | "WQEC" | "WRLK" | "WSBE" | "WSKA" | "WSWP" | "WUND"
        | "WUNF" | "WUNJ" | "WUNK" | "WUNL" | "WUNU" | "WUSI" | "WVPT" => "PBS",
        // Stations du lot 2 des États-Unis.
        "KHGI" | "KTXE" | "KHBB" | "KWNB" | "KHOG" => "ABC",
        "WIS" | "WXII" | "WLBT" | "KOB" | "KTFT" | "WVNC" => "NBC",
        "WPKD" => "CW",
        "WBOC" => "CBS",
        "WUTB" => "MY",
        "WDMR" => "TELEMUNDO",
        "KLRA" | "WSDW" | "WXTL" | "WHTX" | "KUKC" | "WXOH" => "UNIVISION",
        "KQED" | "WJPM" | "KBTC" | "WIPB" | "WKLE" | "WUNC" | "WPNE" | "WBIQ" | "WEDH" | "WEIU"
        | "KLRU" | "WVPB" | "KCWC" | "WEDW" | "WNJN" | "KETS" | "WMUM" | "KQIN" | "KLPB" | "KLTL"
        | "WGBY" | "WMAO" | "KEPB" | "WNGH" | "KDIN" | "KOOD" | "KTCA" | "KUON" | "KUSM" | "WETP"
        | "WNJT" | "WMPT" => "PBS",
        "KAAL" | "KABC" | "KAEF" | "KAIT" | "KAKE" | "KAMC" | "KAPP" | "KATC" | "KATN" | "KATU"
        | "KATV" | "KAVU" | "KBMT" | "KBMY" | "KCAU" | "KCRG" | "KDNL" | "KDRV" | "KERO" | "KESQ"
        | "KETV" | "KEYT" | "KEZI" | "KFBB" | "KFSN" | "KGO" | "KGTV" | "KGUN" | "KHBS" | "KIFI"
        | "KIII" | "KITV" | "KIVI" | "KJCT" | "KJUD" | "KKTQ" | "KLAX" | "KLBY" | "KLKN" | "KLTV"
        | "KMBC" | "KMGH" | "KMID" | "KMIZ" | "KNXV" | "KOAT" | "KOCO" | "KODE" | "KOHD" | "KOLO"
        | "KOMO" | "KOTA" | "KPOB" | "KQTV" | "KRCR" | "KRDO" | "KRGV" | "KRHD" | "KSAT" | "KSAW"
        | "KSFY" | "KSPR" | "KSTP" | "KSVI" | "KSWO" | "KTBS" | "KTKA" | "KTMF" | "KTNV" | "KTRE"
        | "KTRK" | "KTUL" | "KTVO" | "KTVX" | "KTWO" | "KTXS" | "KVEW" | "KVIA" | "KVII" | "KVUE"
        | "KWYB" | "KXLY" | "KXTV" | "KXXV" | "KYUR" | "WAAY" | "WABC" | "WABG" | "WAMS" | "WAOW"
        | "WAPT" | "WATE" | "WATM" | "WATN" | "WAWV" | "WBAY" | "WBBJ" | "WBKO" | "WBMA" | "WBND"
        | "WBRZ" | "WBUP" | "WCHS" | "WCJB" | "WCPO" | "WCTI" | "WCVB" | "WDAY" | "WDAZ" | "WDFL"
        | "WDHN" | "WDIO" | "WEAR" | "WEHT" | "WENY" | "WEWS" | "WFAA" | "WFTS" | "WFTV" | "WGGB"
        | "WGNO" | "WGTU" | "WHAM" | "WHAS" | "WHSV" | "WHTM" | "WICD" | "WICS" | "WISN" | "WIVT"
        | "WJBF" | "WJCL" | "WJET" | "WJLA" | "WJRT" | "WJXX" | "WKBW" | "WKEF" | "WKOW" | "WKRN"
        | "WLAJ" | "WLNE" | "WLOS" | "WLOX" | "WLS" | "WMAR" | "WMBB" | "WMDT" | "WMTW" | "WMUR"
        | "WNCF" | "WNEP" | "WOAY" | "WOHL" | "WOI" | "WOLO" | "WORA" | "WOTV" | "WPBF" | "WPBY"
        | "WPDE" | "WPNM" | "WPTA" | "WPVI" | "WQAD" | "WQOW" | "WRIC" | "WRTV" | "WSB" | "WSET"
        | "WSIL" | "WSOC" | "WSYR" | "WSYX" | "WTAE" | "WTEN" | "WTNH" | "WTOK" | "WTVC" | "WTVD"
        | "WTVG" | "WTVM" | "WTVO" | "WTVQ" | "WTXL" | "WUTR" | "WVAW" | "WVEC" | "WVII" | "WVNY"
        | "WWAY" | "WWSB" | "WWTI" | "WXLV" | "WXOW" | "WXYZ" | "WYTV" | "WZVN" | "WZZM" => "ABC",
        "WOCV" => "CATCHY",
        "KAUZ" | "KBAK" | "KBIM" | "KBNZ" | "KBOI" | "KBSD" | "KBSH" | "KBSL" | "KBTX" | "KBZK"
        | "KCBS" | "KCCI" | "KCJO" | "KCLO" | "KCNC" | "KCTV" | "KDBC" | "KDKA" | "KELO" | "KENS"
        | "KEPR" | "KEYC" | "KEYE" | "KFDA" | "KFDM" | "KFMB" | "KFSM" | "KFVS" | "KGAN" | "KGMB"
        | "KGPE" | "KGWC" | "KGWN" | "KHOU" | "KHQA" | "KHSL" | "KIMA" | "KIMT" | "KION" | "KIRO"
        | "KKTV" | "KLAS" | "KLBK" | "KLEW" | "KLFY" | "KLST" | "KMOV" | "KMTV" | "KMVT" | "KNOE"
        | "KNPL" | "KOAM" | "KOIN" | "KOLD" | "KOLN" | "KOLR" | "KOSA" | "KOTV" | "KOVR" | "KPAX"
        | "KPHO" | "KPIX" | "KPSP" | "KRCG" | "KREM" | "KREX" | "KREZ" | "KRTV" | "KSLA" | "KSWL"
        | "KTAB" | "KTHV" | "KTVL" | "KTVN" | "KTVQ" | "KTVT" | "KUTV" | "KVAL" | "KWCH" | "KWTV"
        | "KWTX" | "KXDF" | "KXII" | "KXJB" | "KXLF" | "KXLH" | "KXMC" | "KXTS" | "KYLX" | "KYTX"
        | "KYW" | "KZTV" | "WABI" | "WAFB" | "WAGM" | "WAKA" | "WANE" | "WBBM" | "WBKB" | "WBNG"
        | "WBNS" | "WBTV" | "WBTW" | "WBZ" | "WCAV" | "WCAX" | "WCBI" | "WCBS" | "WCCO" | "WCIA"
        | "WCSC" | "WCTV" | "WDBJ" | "WDEF" | "WDJT" | "WDTV" | "WECP" | "WEVV" | "WFMY" | "WFOR"
        | "WFRV" | "WFSB" | "WGFL" | "WGME" | "WHBF" | "WHIO" | "WHLT" | "WHNT" | "WHP" | "WIBW"
        | "WIFR" | "WINK" | "WISC" | "WIVB" | "WIYE" | "WJAX" | "WJHL" | "WJZ" | "WKBN" | "WKBT"
        | "WKMG" | "WKOF" | "WKRC" | "WKRG" | "WKYT" | "WLFI" | "WLKY" | "WLNS" | "WLTX" | "WMAZ"
        | "WMBD" | "WMDN" | "WNCN" | "WNCT" | "WNEM" | "WOIO" | "WOWK" | "WPEC" | "WPRI" | "WRBL"
        | "WRDW" | "WREG" | "WRGB" | "WROC" | "WSAW" | "WSBT" | "WSEE" | "WSHM" | "WSWG" | "WTAJ"
        | "WTHI" | "WTKR" | "WTOC" | "WTOL" | "WTRF" | "WTSP" | "WTTV" | "WTVF" | "WTVR" | "WTVY"
        | "WUPA" | "WUSA" | "WVLT" | "WVNS" | "WWJ" | "WWL" | "WWMT" | "WWNY" | "WWTV" | "WXVT"
        | "WYMT" | "WYOU" => "CBS",
        "KASN" | "KAUT" | "KAZT" | "KCBA" | "KCWE" | "KCWH" | "KCWI" | "KCWO" | "KCWQ" | "KCWT"
        | "KDAF" | "KDLH" | "KECA" | "KFRE" | "KGCW" | "KIAH" | "KLCW" | "KNCT" | "KNHL" | "KNVA"
        | "KPLR" | "KPXJ" | "KQCA" | "KQCW" | "KRCW" | "KRON" | "KSCW" | "KTLA" | "KUCW" | "KUNS"
        | "KUSI" | "KVCW" | "KWBQ" | "KWGN" | "KXMA" | "KXMB" | "KXMD" | "KXTU" | "KYCW" | "KYUU"
        | "WBDT" | "WBFS" | "WBKI" | "WBKP" | "WBMM" | "WBNX" | "WBRL" | "WBSF" | "WBUI" | "WBXX"
        | "WCCT" | "WCWF" | "WCWG" | "WCWJ" | "WCWN" | "WCWW" | "WDBB" | "WDCW" | "WFLI" | "WFNA"
        | "WGCW" | "WGN" | "WHDF" | "WISE" | "WISH" | "WJTV" | "WKBD" | "WKCF" | "WLFL" | "WLMT"
        | "WLOV" | "WLVI" | "WMYT" | "WNLO" | "WNNE" | "WNOL" | "WNUV" | "WPCH" | "WPHL" | "WPIX"
        | "WPNT" | "WPXT" | "WQCW" | "WSLN" | "WSPA" | "WSWB" | "WTLF" | "WTTA" | "WTTO" | "WTVW"
        | "WTVX" | "WUCW" | "WUPV" | "WVTV" | "WWCW" | "WWHO" | "WXCW" | "WYOW" => "CW",
        "KABB" | "KADN" | "KARD" | "KAYU" | "KBFX" | "KBSI" | "KBVU" | "KCIT" | "KCPQ" | "KCVU"
        | "KCYU" | "KDFW" | "KDFX" | "KDSM" | "KDVR" | "KECY" | "KEVN" | "KFJX" | "KFNB" | "KFNE"
        | "KFOX" | "KFQX" | "KFTA" | "KFXK" | "KFXL" | "KFXO" | "KFXV" | "KHMT" | "KHON" | "KIDY"
        | "KIIT" | "KJNB" | "KJNE" | "KJTL" | "KJTV" | "KKFX" | "KLJB" | "KLRT" | "KLSR" | "KLWY"
        | "KMBH" | "KMPH" | "KMSB" | "KMSP" | "KMSS" | "KMVU" | "KNIN" | "KNPN" | "KOKH" | "KOKI"
        | "KPEJ" | "KPTH" | "KPTM" | "KPTV" | "KQDS" | "KQFX" | "KRBK" | "KRIV" | "KRQE" | "KRXI"
        | "KSAS" | "KSAZ" | "KSCC" | "KSTU" | "KSVT" | "KSWB" | "KTBC" | "KTBY" | "KTMJ" | "KTTV"
        | "KTVI" | "KTVU" | "KTXL" | "KVCT" | "KVHP" | "KVRR" | "KVVU" | "KWKT" | "KXFX" | "KXLT"
        | "KXOF" | "KXPI" | "KXRM" | "KXVA" | "KYOU" | "WACH" | "WAGA" | "WALA" | "WBFF" | "WBRC"
        | "WCOV" | "WDAF" | "WDBD" | "WDFX" | "WDKY" | "WDRB" | "WEMT" | "WFFF" | "WFFT" | "WFLD"
        | "WFLX" | "WFOX" | "WFQX" | "WFTC" | "WFTX" | "WFVX" | "WFXB" | "WFXG" | "WFXL" | "WFXP"
        | "WFXR" | "WFXT" | "WFXV" | "WGBC" | "WGHP" | "WGMB" | "WGXA" | "WHBQ" | "WHNS" | "WHPM"
        | "WICZ" | "WITI" | "WJBK" | "WJKT" | "WJW" | "WJZY" | "WLAX" | "WLUK" | "WMSN" | "WNAC"
        | "WNTZ" | "WNYF" | "WNYW" | "WOFL" | "WOGX" | "WOLF" | "WOVA" | "WPBI" | "WPFO" | "WPGH"
        | "WPGX" | "WPMT" | "WQRF" | "WRAZ" | "WRLH" | "WRSP" | "WSFX" | "WSMH" | "WSVF" | "WSVN"
        | "WSYM" | "WSYT" | "WTAT" | "WTGS" | "WTIC" | "WTNZ" | "WTTG" | "WTVT" | "WTXF" | "WUHF"
        | "WUPW" | "WUTV" | "WVBT" | "WVFX" | "WVUE" | "WWCP" | "WXIN" | "WXIX" | "WXMI" | "WXTX"
        | "WXXA" | "WXXV" | "WYDC" | "WYDO" | "WYFX" | "WYZZ" | "WZAW" | "WZDX" | "WZTV" => "FOX",
        "KPXE" | "WBPX" => "ION",
        "KAZA" | "KCSG" | "KFFV" | "KHME" | "KIDK" | "KINV" | "KJJC" | "KLBB" | "KLMV" | "KLWB"
        | "KMBY" | "KMEE" | "KMLU" | "KMYA" | "KNLC" | "KREG" | "KXMP" | "KYAZ" | "WALV" | "WAPK"
        | "WBBZ" | "WBGR" | "WBME" | "WDME" | "WDPN" | "WGTA" | "WGWG" | "WHCT" | "WJFB" | "WJLP"
        | "WMEI" | "WPGA" | "WTBL" | "WWME" | "WZMQ" => "METV",
        "KHTV" => "METV+",
        "KAAP" | "KARZ" | "KASY" | "KBVO" | "KCOP" | "KCPN" | "KCWX" | "KDFI" | "KEVU" | "KFXF"
        | "KGBT" | "KGJT" | "KHII" | "KICU" | "KJBO" | "KMSG" | "KMYL" | "KMYT" | "KMYU" | "KNSN"
        | "KNXT" | "KOZL" | "KPDX" | "KPSE" | "KRDK" | "KRVU" | "KSBI" | "KSHV" | "KSMO" | "KTPN"
        | "KTVD" | "KTXH" | "KUTP" | "KWBH" | "KWWT" | "KWYF" | "KXNW" | "KYLE" | "KZJO" | "WABM"
        | "WADL" | "WATL" | "WBGT" | "WBXH" | "WCIV" | "WCIX" | "WCTX" | "WDCA" | "WDKA" | "WFGX"
        | "WFXU" | "WJKP" | "WKTC" | "WLOO" | "WMNT" | "WMYS" | "WMYV" | "WNDY" | "WNYA" | "WNYO"
        | "WPNY" | "WPWR" | "WQMY" | "WRBW" | "WRDC" | "WSNN" | "WSST" | "WSTR" | "WTCN" | "WTVZ"
        | "WUAB" | "WUPL" | "WUXP" | "WWOR" | "WXSP" | "WYCI" | "WZBJ" => "MY",
        "KAGS" | "KALB" | "KAMR" | "KARE" | "KARK" | "KATH" | "KBJR" | "KCBD" | "KCEN" | "KCRA"
        | "KCWY" | "KDLT" | "KECI" | "KETK" | "KFDX" | "KFOR" | "KFYR" | "KGET" | "KGNS" | "KGW"
        | "KHNL" | "KHQ" | "KIEM" | "KING" | "KJRH" | "KKCO" | "KLAF" | "KMIR" | "KMNF" | "KMOL"
        | "KMOT" | "KMTR" | "KNAZ" | "KNBC" | "KNBN" | "KNDO" | "KNDU" | "KNEP" | "KNOP" | "KNPG"
        | "KNSD" | "KNTV" | "KNVN" | "KNWA" | "KOAA" | "KOBF" | "KOBI" | "KOBR" | "KOMU" | "KOTI"
        | "KPLC" | "KPNX" | "KPRC" | "KPVI" | "KQCD" | "KRBC" | "KRIS" | "KRNV" | "KSAN" | "KSBW"
        | "KSBY" | "KSDK" | "KSEE" | "KSHB" | "KSIX" | "KSL" | "KSNB" | "KSNC" | "KSNF" | "KSNG"
        | "KSNK" | "KSNL" | "KSNT" | "KSNV" | "KSNW" | "KTAL" | "KTEN" | "KTIV" | "KTSM" | "KTTC"
        | "KTUU" | "KTVB" | "KTVE" | "KTVF" | "KTVH" | "KTVM" | "KTVZ" | "KUBD" | "KULR" | "KUMV"
        | "KUSA" | "KVEO" | "KVLY" | "KVOA" | "KWES" | "KWQC" | "KWWL" | "KXAN" | "KXAS" | "KYMA"
        | "KYTV" | "WAFF" | "WAGT" | "WALB" | "WAND" | "WAVE" | "WAVY" | "WBAL" | "WBBH" | "WBGH"
        | "WBIR" | "WBOY" | "WBRE" | "WBTS" | "WCAU" | "WCBD" | "WCMH" | "WCNC" | "WCSH" | "WCYB"
        | "WDAM" | "WDIV" | "WDSU" | "WDTN" | "WEAU" | "WECT" | "WEEK" | "WESH" | "WETM" | "WEYI"
        | "WFIE" | "WFLA" | "WFMJ" | "WGAL" | "WGBA" | "WGEM" | "WGRZ" | "WHEC" | "WHIZ" | "WHO"
        | "WICU" | "WILX" | "WITN" | "WJAC" | "WJAR" | "WJFW" | "WJHG" | "WKTV" | "WKYC" | "WLBZ"
        | "WLEX" | "WLIO" | "WLTZ" | "WLUC" | "WLWT" | "WMAQ" | "WMBF" | "WMC" | "WMGT" | "WMTV"
        | "WNBC" | "WNBD" | "WNBJ" | "WNBW" | "WNDU" | "WNKY" | "WNWO" | "WNYT" | "WOAI" | "WOOD"
        | "WOWT" | "WPBN" | "WPMI" | "WPSD" | "WPTV" | "WPTZ" | "WPXI" | "WRAL" | "WRC" | "WRCB"
        | "WRDE" | "WREX" | "WRGX" | "WSAV" | "WSAZ" | "WSFA" | "WSLS" | "WSMV" | "WSTM" | "WSVW"
        | "WTAP" | "WTHR" | "WTLV" | "WTMJ" | "WTOV" | "WTVA" | "WTVJ" | "WTWC" | "WTWO" | "WVIR"
        | "WVIT" | "WVLA" | "WVTM" | "WVVA" | "WWBT" | "WWLP" | "WWPI" | "WXIA" | "WYFF" => "NBC",
        "KACV" | "KAET" | "KAKM" | "KAMU" | "KAWE" | "KBDI" | "KCET" | "KCOS" | "KCPT" | "KCTS"
        | "KEDT" | "KEET" | "KENW" | "KERA" | "KETA" | "KETC" | "KGTF" | "KHET" | "KIXE" | "KLCS"
        | "KLRN" | "KLVX" | "KMOS" | "KNMD" | "KNME" | "KNPB" | "KOCE" | "KOPB" | "KOZK" | "KPBS"
        | "KPBT" | "KPTS" | "KRCB" | "KRMA" | "KRWG" | "KSMQ" | "KSPS" | "KTNW" | "KTTZ" | "KTWU"
        | "KUAC" | "KUAT" | "KUED" | "KUHT" | "KVCR" | "KVIE" | "KVPT" | "KWCM" | "WABE" | "WBGU"
        | "WBRA" | "WCBB" | "WCET" | "WCFE" | "WCMU" | "WCNY" | "WCTE" | "WCVE" | "WDCQ" | "WDSE"
        | "WEAO" | "WEDQ" | "WEDU" | "WENH" | "WETA" | "WFSU" | "WFWA" | "WFYI" | "WGBH" | "WGCU"
        | "WGTE" | "WGTV" | "WGVU" | "WHRO" | "WHUT" | "WHYY" | "WILL" | "WITF" | "WJCT" | "WKAR"
        | "WKNO" | "WKYU" | "WLIW" | "WLJT" | "WLRN" | "WLVT" | "WMHT" | "WMVS" | "WMVT" | "WNED"
        | "WNEO" | "WNET" | "WNIN" | "WNIT" | "WNMU" | "WNPT" | "WOSU" | "WOUB" | "WPBS" | "WPBT"
        | "WPPT" | "WPSU" | "WPTO" | "WPVD" | "WQED" | "WQLN" | "WQPT" | "WSEC" | "WSIU" | "WSKG"
        | "WTCI" | "WTIU" | "WTJX" | "WTTW" | "WTVI" | "WTVP" | "WTVS" | "WUCF" | "WUFT" | "WVIA"
        | "WVIZ" | "WVUT" | "WXEL" | "WXGA" | "WXXI" | "WYES" | "WYIN" => "PBS",
        "KASA" | "KBLR" | "KCOY" | "KCSO" | "KDEN" | "KESE" | "KEYU" | "KFDY" | "KFVE" | "KGKC"
        | "KGLA" | "KHRR" | "KJNK" | "KJWY" | "KKEY" | "KKJB" | "KKYK" | "KMUM" | "KMUV" | "KNSO"
        | "KOHA" | "KQRE" | "KSTS" | "KTAZ" | "KTDO" | "KTLE" | "KTLM" | "KTMD" | "KTMW" | "KTUZ"
        | "KUAN" | "KULX" | "KUNA" | "KVDA" | "KVEA" | "KVTX" | "KXNU" | "KXNV" | "KXTQ" | "KXTX"
        | "WBGS" | "WBQC" | "WDKT" | "WDNI" | "WKAQ" | "WKTB" | "WNEU" | "WNJU" | "WQWQ" | "WRDM"
        | "WRIW" | "WRMD" | "WRTD" | "WSCV" | "WSNS" | "WTBM" | "WTCL" | "WTME" | "WTMO" | "WTNX"
        | "WWDT" | "WWSI" | "WXIV" | "WYCN" | "WYTU" | "WYYW" | "WZDC" | "WZTD" => "TELEMUNDO",
        "KAJB" | "KANG" | "KBTF" | "KCRP" | "KDJT" | "KDTF" | "KELV" | "KETF" | "KEVC" | "KFPH"
        | "KFSF" | "KFTH" | "KFTR" | "KFTU" | "KGHB" | "KKTF" | "KNIC" | "KRNS" | "KSTR" | "KTFD"
        | "KTFF" | "KTFK" | "KTFN" | "KTFO" | "KTFQ" | "KTFV" | "KTSB" | "WAMI" | "WFPA" | "WFUT"
        | "WRCF" | "WTNC" | "WUTF" | "WUTH" | "WXFT" => "UNIMAS",
        "KABE" | "KAKW" | "KBNT" | "KCEC" | "KDCU" | "KDTV" | "KEUS" | "KEUV" | "KEVA" | "KFTV"
        | "KINC" | "KINT" | "KLDO" | "KLUZ" | "KMEX" | "KNVO" | "KORO" | "KPMR" | "KREN" | "KSMS"
        | "KTVW" | "KUCO" | "KUNU" | "KUNW" | "KUOK" | "KUPB" | "KUTH" | "KUTU" | "KUVE" | "KUVN"
        | "KUVS" | "KVER" | "KVOS" | "KVSN" | "KVYE" | "KWEX" | "KWNL" | "KXLN" | "WFDC" | "WGBO"
        | "WHMB" | "WHME" | "WLLC" | "WLTV" | "WQHS" | "WUMN" | "WUNI" | "WUVC" | "WUVF" | "WUVG"
        | "WUVN" | "WUVP" | "WVEA" | "WVEN" | "WXBU" | "WXTV" => "UNIVISION",
        _ => return None,
    })
}
