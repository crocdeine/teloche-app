// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Nom d'une série chez le fournisseur → titre propre, année, langue et groupe des versions. Les séries portent, en plus du préfixe des films (« FR - »), des codes à la fin
//! (« Dallas-fr », « Lupin_eng », « Wednesday (2022) VOST ») et le pays d'origine entre parenthèses
//! (« (US) », qui n'est pas une langue). On les retire ici, puis `decrire` (films) fait le reste.

use crate::nettoyage::simplifier;
use crate::versions_films::{Description, decrire, langue_categorie};
use std::collections::HashMap;

/// Langue inconnue malgré la catégorie : sous-titrée (« ESUB ») ou marque de plateforme (« VP »).
const INCONNUE: &str = "?";
/// Codes de fin et langue qu'ils donnent. « VOST » : VOSTFR dans un rayon français, sinon inconnue.
const FINS: &[(&str, &str)] = &[
    ("FR", "FR"), ("8FR", "FR"), ("ENG", "EN"), ("8ENG", "EN"), ("EN", "EN"), ("DE", "DE"), ("NL", "NL"), ("QB", "FR-CA"),
    ("VOST", "VOST"), ("AS", "VOST"), ("VOSTFR", "VOSTFR"), ("SUBFR", "VOSTFR"), ("MULTI", "MULTI"), ("MUTLI", "MULTI"),
    ("ESUB", INCONNUE), ("MSUB", INCONNUE), ("SUB", INCONNUE), ("SUBS", INCONNUE), ("SUBBED", INCONNUE), ("TB", INCONNUE), ("VP", INCONNUE), ("AP", INCONNUE),
    ("JN", ""), ("SD", ""), ("HD", ""),
];
const QUALITES: &[&str] = &["4K", "UHD", "FHD", "1080P", "720P"];

fn annee(s: &str) -> Option<u32> {
    s.get(..4)?.parse().ok().filter(|a| (1900..=2100).contains(a))
}

/// Ce que dit une parenthèse : `None` si elle fait partie du titre (« (presque) »).
enum Parenthese {
    Annee(u32),
    Langue(&'static str),
    Pays,
}

fn parenthese(contenu: &str) -> Option<Parenthese> {
    let c = contenu.trim();
    // « 2008 », « 2006-2023 », « 1987–1993 » : la première année.
    if let Some(a) = annee(c).filter(|_| c.chars().all(|x| x.is_ascii_digit() || " -–".contains(x))) {
        return Some(Parenthese::Annee(a));
    }
    if c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase()) {
        return Some(Parenthese::Pays);
    }
    let s = simplifier(c);
    let m: Vec<&str> = s.split(|x: char| !x.is_alphanumeric()).filter(|x| !x.is_empty()).collect();
    match m.as_slice() {
        ["VOSTFR"] => Some(Parenthese::Langue("VOSTFR")),
        ["VOST"] => Some(Parenthese::Langue("VOST")),
        ["MULTI"] => Some(Parenthese::Langue("MULTI")),
        // « Ger Sub », « MULTI-SUBS » : langue des sous-titres, pas du son.
        [.., "SUB" | "SUBS" | "SUBBED"] => Some(Parenthese::Langue(INCONNUE)),
        _ => None,
    }
}

/// Dernier mot du nom, s'il s'agit d'un code de fin ou d'une qualité : (reste du nom, code).
fn fin(nom: &str) -> Option<(&str, String)> {
    // « _eng-S », « Multi-s » : langue des sous-titres.
    if let Some((avant, l)) = nom.strip_suffix(['S', 's']).and_then(|n| n.strip_suffix('-')).and_then(|n| n.rsplit_once([' ', '_'])) {
        let avant = avant.trim_end_matches([' ', '-', '_']);
        if !avant.is_empty() && ["ENG", "FR", "DE", "NL", "MULTI"].contains(&l.to_ascii_uppercase().as_str()) {
            return Some((avant, "SUBS".into()));
        }
    }
    let i = nom.rfind(|c: char| !c.is_ascii_alphanumeric()).map(|i| i + nom[i..].chars().next().map_or(1, char::len_utf8))?;
    let (reste, mot) = nom.split_at(i);
    let code = mot.to_ascii_uppercase();
    let colle = reste.ends_with(['-', '_']);
    // Après une espace, un mot du titre est possible (« Peau de ») : majuscules, ou après « ) ».
    let sur = colle || reste.trim_end().ends_with([')', ']']) || (code != "AS" && mot == code) || code == "SUBBED";
    let connu = QUALITES.contains(&code.as_str()) || FINS.iter().any(|f| f.0 == code);
    let reste = reste.trim_end_matches([' ', '-', '_', '.']);
    (sur && connu && !reste.is_empty()).then_some((reste, code))
}

fn latine(c: char) -> bool {
    c.is_alphabetic() && (c < '\u{250}' || ('\u{1E00}'..'\u{1F00}').contains(&c))
}

/// « Modern Family משפחה מודרנית » → « Modern Family » : titre latin suivi du même titre dans un
/// autre alphabet (hébreu, arabe, cyrillique, grec). Un titre qui mêle les deux, ou précédé d'un simple
/// code (« FR - Дом »), reste entier ; les écritures d'Asie aussi (« DNA 러버 » est un seul titre).
fn sans_autre_alphabet(titre: &str) -> &str {
    let Some(i) = titre.find(|c: char| c.is_alphabetic() && !latine(c)) else { return titre };
    let (avant, apres) = titre.split_at(i);
    let garde = avant.trim_end_matches([' ', '-', '–', '|', '/', ':', '(', '[']);
    let mot = garde.trim_matches(|c: char| !c.is_alphanumeric());
    let code = mot.len() <= 5 && !mot.contains(' ') && mot == mot.to_uppercase() && avant.contains(['-', '|', '║', ':']);
    let separe = avant.ends_with([' ', '(', '[', '-', '|', '/']) && apres.starts_with(|c: char| c < '\u{780}');
    let latin = mot.chars().count() >= 2 && mot.chars().all(|c| !c.is_alphanumeric() || c.is_ascii_digit() || latine(c));
    if separe && latin && !code && !apres.chars().any(latine) { garde } else { titre }
}

/// Titre propre, année (`sortie` du fournisseur, sauf si le nom en donne une autre), langue et groupe.
pub fn decrire_serie(nom: &str, categorie: Option<&str>, sortie: Option<u32>) -> Description {
    let mut langues: Vec<&str> = Vec::new();
    let mut qualite = String::new();
    let mut reste = nom.trim();
    while let Some((avant, code)) = fin(reste) {
        match FINS.iter().find(|f| f.0 == code) {
            Some((_, l)) => langues.push(l),
            None => qualite = format!(" {code}"),
        }
        reste = avant;
    }
    let (mut titre, mut du_nom) = (String::new(), None);
    let mut suite = reste;
    while let Some(i) = suite.find(['(', '[']) {
        let Some(j) = suite[i..].find([')', ']']).map(|j| i + j) else { break };
        titre.push_str(&suite[..i]);
        match parenthese(&suite[i + 1..j]) {
            Some(Parenthese::Annee(a)) => du_nom = du_nom.or(Some(a)),
            Some(Parenthese::Langue(l)) => langues.push(l),
            Some(Parenthese::Pays) => {}
            None => titre.push_str(&suite[i..=j]),
        }
        suite = &suite[j + 1..];
    }
    titre.push_str(suite);
    // « Top Chef -2026- ».
    if let Some(i) = titre.find(" -").filter(|_| du_nom.is_none()) {
        let a = titre[i + 2..].trim_end_matches(['-', ' ']);
        if let Some(an) = annee(a).filter(|_| a.len() == 4) {
            du_nom = Some(an);
            titre.truncate(i);
        }
    }
    let mut titre = titre.split_whitespace().collect::<Vec<_>>().join(" ");
    titre.truncate(sans_autre_alphabet(&titre).len());
    if !titre.contains(' ') {
        titre = titre.replace('.', " "); // « Küresel.Tehdit.Kovid »
    }
    if titre.trim_matches(['-', '.', ' ']).is_empty() {
        titre = nom.trim().to_string();
    }
    // La sortie du fournisseur suit TMDB ; un écart de plus d'un an trahit une erreur : le nom l'emporte.
    let an = match (du_nom, sortie) {
        (Some(n), Some(s)) if n.abs_diff(s) > 1 => Some(n),
        (n, s) => s.or(n),
    };
    let mut d = decrire(&format!("{titre}{qualite}{}", an.map(|a| format!(" ({a})")).unwrap_or_default()), categorie);
    // MULTI d'abord (« … MULTI-fr »), puis le code le plus à droite.
    if let Some(l) = langues.iter().find(|l| **l == "MULTI").or_else(|| langues.iter().find(|l| !l.is_empty())) {
        d.langue = match *l {
            "VOST" if categorie.map(simplifier).and_then(|c| langue_categorie(c.rsplit('║').next().unwrap_or(""))) == Some("FR") => Some("VOSTFR".into()),
            "VOST" | INCONNUE => None,
            l => Some(l.into()),
        };
        d.region = None;
    }
    d
}

/// Acteurs pliés d'une distribution « A, B, C » (rien si vide).
pub(crate) fn acteurs(distribution: &str) -> Vec<String> {
    distribution.split([',', '،', '、']).map(crate::films::cle).filter(|a| a.len() > 3).collect()
}

/// Groupes définitifs d'une liste. Une série sans année rejoint la seule année connue pour son
/// titre. Même titre et même année mais aucun acteur commun (*The Diplomat* 2023, britannique et
/// américaine) : groupes séparés, le moins fourni prenant le nom d'un acteur (« DIPLOMAT|2023|… »).
pub(crate) fn grouper(series: &mut [(Description, Vec<String>)]) {
    let mut annees: HashMap<String, Vec<String>> = HashMap::new();
    for (d, _) in series.iter() {
        if let Some((t, a)) = d.groupe.split_once('|').filter(|(_, a)| !a.is_empty()) {
            let l = annees.entry(t.to_string()).or_default();
            if !l.iter().any(|x| x == a) {
                l.push(a.to_string());
            }
        }
    }
    let mut groupes: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, (d, _)) in series.iter_mut().enumerate() {
        if let Some([seule]) = d.groupe.strip_suffix('|').and_then(|t| annees.get(t)).map(Vec::as_slice) {
            d.groupe.push_str(seule);
        }
        groupes.entry(d.groupe.clone()).or_default().push(i);
    }
    for l in groupes.into_values().filter(|l| l.len() > 1) {
        // Troupes : entrées reliées par au moins un acteur commun.
        let mut troupes: Vec<(Vec<&String>, Vec<usize>)> = Vec::new();
        for &i in l.iter().filter(|&&i| !series[i].1.is_empty()) {
            let (mut noms, mut membres) = (series[i].1.iter().collect::<Vec<_>>(), vec![i]);
            troupes.retain_mut(|t| {
                let commun = t.0.iter().any(|a| noms.contains(a));
                if commun {
                    noms.append(&mut t.0);
                    membres.append(&mut t.1);
                }
                !commun
            });
            troupes.push((noms, membres));
        }
        // La mieux fournie garde le groupe ; à égalité, le premier acteur dans l'ordre alphabétique.
        let nom = |t: &(Vec<&String>, Vec<usize>)| t.0.iter().min().map(|a| a.to_string()).unwrap_or_default();
        troupes.sort_by_key(|t| (std::cmp::Reverse(t.1.len()), nom(t)));
        let a_part: Vec<(String, Vec<usize>)> = troupes.iter().skip(1).map(|t| (nom(t), t.1.clone())).collect();
        for (acteur, membres) in a_part {
            for i in membres {
                series[i].0.groupe.push_str(&format!("|{acteur}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(nom: &str, sortie: u32) -> (String, String, Option<String>) {
        let d = decrire_serie(nom, None, Some(sortie).filter(|&a| a > 0));
        (d.groupe, d.titre, d.langue)
    }
    fn attendu(groupe: &str, titre: &str, langue: Option<&str>) -> (String, String, Option<String>) {
        (groupe.into(), titre.into(), langue.map(str::to_string))
    }

    #[test]
    fn codes_de_fin_et_pays() {
        for (nom, langue) in [
            ("FR - Dallas", Some("FR")), ("Dallas-fr", Some("FR")), ("Dallas--fr", Some("FR")), ("Dallas_eng", Some("EN")), ("Dallas (1978) FR", Some("FR")),
            ("FR - Dallas (1978) (US)", Some("FR")), ("Dallas MULTI-fr", Some("MULTI")), ("Dallas (US)_fr SD", Some("FR")), ("Dallas (1978)8ENG", Some("EN")),
            ("Dallas_qb", Some("FR-CA")), ("Dallas (1978) -MULTI", Some("MULTI")), ("DE - Dallas (1978) (JP) (Ger Sub)", None),
            ("EN - Dallas (MULTI-SUBS) (1978) (IN)", None), ("Dallas VP", None), ("Dallas (VOSTFR)", Some("VOSTFR")),
        ] {
            assert_eq!(d(nom, 1978), attendu("DALLAS|1978", "Dallas", langue), "{nom}");
        }
    }

    #[test]
    fn titres_gardes_entiers() {
        assert_eq!(d("90 DAY FIANCE_nl", 2014).1, "90 DAY FIANCE");
        assert_eq!(d("EN - 3 Body Problem (2024) (US)", 2024).1, "3 Body Problem");
        assert_eq!(d("FR - 9-1-1 (US)", 2018).1, "9-1-1");
        assert_eq!(d("FR - Paris Police 1905", 2022), attendu("PARIS POLICE 1905|2022", "Paris Police 1905", Some("FR")));
        assert_eq!(d("1923-eng", 2022), attendu("1923|2022", "1923", Some("EN")));
        assert_eq!(d("FR - Keep Sweet : Prie et tais-toi", 2022).1, "Keep Sweet : Prie et tais-toi");
        assert_eq!(d("HPI (presque) (2021)", 2021).1, "HPI (presque)");
        assert_eq!(d("Küresel.Tehdit.Kovid-19 TB", 2020).1, "Küresel Tehdit Kovid-19");
        assert_eq!(d("EN - Criminal: UK", 2019).1, "Criminal: UK");
    }

    #[test]
    fn autre_alphabet_et_sous_titres() {
        assert_eq!(d("Modern Family משפחה מודרנית", 2009), attendu("MODERN FAMILY|2009", "Modern Family", None));
        assert_eq!(d("HE - Doctor Who (דוקטור הו) (2024)", 2024).0, "DOCTOR WHO|2024");
        assert_eq!(d("24 עשרים וארבע", 2001).1, "24");
        assert_eq!(d("Pokémon - Покемон", 1997).1, "Pokémon");
        assert_eq!(d("DNA 러버 (2024)", 2024).1, "DNA 러버");
        assert!(d("AR-DZ: (٧ ارواح) 7 ارواح", 2020).1.contains("ارواح"));
        assert_eq!(d("Дом", 2020).1, "Дом");
        assert!(d("FR - Дом", 2020).1.contains("Дом"), "le code n'est pas un titre");
        assert!(d("100万の命", 2020).1.contains('命'), "un seul titre");
        assert_eq!(d("Love Я Us", 2020).1, "Love Я Us");
        assert_eq!(d("Minimum Wage subbed", 2026), attendu("MINIMUM WAGE|2026", "Minimum Wage", None));
        assert_eq!(d("EN - Call Me Bae  eng-S", 2024).0, "CALL ME BAE|2024");
        assert_eq!(d("Call Me Bae (2024)_eng-S", 2024).0, "CALL ME BAE|2024");
        assert_eq!(d("Ted Lasso (2020) Multi-s", 2020), attendu("TED LASSO|2020", "Ted Lasso", None));
        assert_eq!(d("Mr. Bean (1990) (subbed)", 1990).1, "Mr. Bean");
        assert_eq!(d("Vitamin-S", 2024).1, "Vitamin-S");
    }

    #[test]
    fn annees() {
        assert_eq!(d("Dallas-fr", 2012).0, "DALLAS|2012", "deux époques, deux séries");
        assert_eq!(d("EN - A Different World (1987–1993)", 1987).0, "DIFFERENT WORLD|1987".to_string().replace("DIFFERENT", "A DIFFERENT"));
        assert_eq!(d("EN - Lost (2005)", 2004).0, "LOST|2004", "un an d'écart : la sortie, plus précise");
        assert_eq!(d("Top Chef -2026-", 2006), attendu("TOP CHEF|2026", "Top Chef", None), "écart plus grand : le nom");
        assert_eq!(d("FR - Lost", 0).0, "LOST|");
    }

    #[test]
    fn qualite_et_rayons() {
        let x = decrire_serie("Neagley (2026) 4K_de", Some("XX ║ |DE| ✪ SERIES"), None);
        assert_eq!((x.titre.as_str(), x.qualite.as_deref(), x.langue.as_deref()), ("Neagley", Some("4K"), Some("DE")));
        let l = |nom, cat| decrire_serie(nom, Some(cat), Some(2020)).langue;
        assert_eq!(l("Hyena_as", "XX ║ |FR| ✪ ASIATIQUES VOST").as_deref(), Some("VOSTFR"));
        assert_eq!(l("Hyena VOST", "XX ║ |EN| ✪ ANIMES"), None);
        assert_eq!(l("Fi (2017) ESUB", "XX ║ |EN| ✪ TURKISH"), None, "sous-titres anglais : son inconnu");
        assert_eq!(l("Fi (2017)", "XX ║ |FR| ✪ SERIES").as_deref(), Some("FR"));
    }

    #[test]
    fn groupes_separes_sans_acteur_commun() {
        let e = |nom: &str, sortie: Option<u32>, qui: &str| (decrire_serie(nom, None, sortie), acteurs(qui));
        let mut l = [
            e("EN - The Diplomat (2023) (US)", Some(2023), "Keri Russell, Rufus Sewell"),
            e("The Diplomat_fr", Some(2023), "Rufus Sewell, David Gyasi"),
            e("EN - The Diplomat (GB)", Some(2023), "Sophie Rundle, Danny Sapani"),
            e("NL - The Diplomat", None, ""),
            e("FR - Dallas", Some(1978), "Larry Hagman"),
            e("Dallas-fr", Some(2012), "Larry Hagman"),
            e("Dallas-DE", None, ""),
        ];
        grouper(&mut l);
        assert_eq!(
            l.iter().map(|x| x.0.groupe.as_str()).collect::<Vec<_>>(),
            ["DIPLOMAT|2023", "DIPLOMAT|2023", "DIPLOMAT|2023|DANNYSAPANI", "DIPLOMAT|2023", "DALLAS|1978", "DALLAS|2012", "DALLAS|"]
        );
    }
}
