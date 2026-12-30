// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Versions d'un même film (qualités, langues) réunies en une seule entrée. Le fournisseur ne donne l'identifiant TMDB que dans la fiche (0,4 % des films
//! dans la liste) : on regroupe d'abord par titre nettoyé + année, puis par TMDB quand on le connaît.

use crate::Erreur;
use crate::api::Coeur;
use crate::films::Film;
use crate::nettoyage::simplifier;
use rusqlite::params;
use std::collections::HashMap;

/// Ce que le nom et la catégorie disent d'un film.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Description {
    /// Titre plié sans préfixe, qualité ni article, puis `|année` (« MATRIX|1999 »).
    pub groupe: String,
    /// Code de langue (« FR », « EN »), « VOSTFR » ou « MULTI ».
    pub langue: Option<String>,
    /// Qualité annoncée par le nom ou la catégorie (« 4K », « 1080p », « 720p ») : jamais mesurée.
    pub qualite: Option<String>,
    /// Titre à afficher, tel qu'écrit dans le nom, sans préfixe, numéro, année ni mentions de fin
    /// (« EN-Crappy Birthday to You-2026 » → « Crappy Birthday to You »).
    pub titre: String,
    /// Année lue dans le nom.
    pub annee: Option<u32>,
    /// Rayon à plusieurs langues (« IN », « SC »…) quand la langue reste inconnue : TMDB tranchera.
    pub region: Option<&'static str>,
}

const ARTICLES: &[&str] = &["THE", "LE", "LA", "LES", "L", "DER", "DIE", "DAS", "EL", "IL"];
const MOTS_QUALITE: &[(&str, &str)] =
    &[("4K", "4K"), ("4KL", "4K"), ("UHD", "4K"), ("2160P", "4K"), ("3840P", "4K"), ("FHD", "1080p"), ("1080P", "1080p"), ("720P", "720p")];
const MOTS_NEUTRES: &[&str] = &["HD", "SD", "MULTI", "VOSTFR", "VF", "VO"];

fn mots(s: &str) -> Vec<&str> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|m| !m.is_empty()).collect()
}

fn est_annee(m: &str) -> Option<u32> {
    m.parse().ok().filter(|a| (1900..=2100).contains(a))
}

/// Mots du nom d'origine avec leur place, et leur forme pliée (même découpage que `mots`).
fn mots_places(nom: &str) -> Vec<(String, usize, usize)> {
    let mut l = Vec::new();
    let mut debut = None;
    for (i, c) in nom.char_indices().chain(std::iter::once((nom.len(), ' '))) {
        match (c.is_alphanumeric(), debut) {
            (true, None) => debut = Some(i),
            (false, Some(d)) => {
                l.extend(mots(&simplifier(&nom[d..i])).into_iter().map(|m| (m.to_string(), d, i)));
                debut = None;
            }
            _ => {}
        }
    }
    l
}

/// Préfixe court « 4K-FR - », « EN-TOP - », « FR -UHD » : ses morceaux, puis le reste du nom.
/// « EN-Crappy Birthday » (code collé au titre) : le code en majuscules seul.
fn prefixe<'a>(s: &'a str, nom: &str) -> (Vec<&'a str>, &'a str) {
    let s = s.trim();
    // Tête « 4K-ES-HDR », « DE-[4K] », séparée du titre par « - » ou collée (« FR-- Terre »).
    let fin = s.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '[' | ']'))).unwrap_or(s.len());
    let (tete, reste) = (s[..fin].trim_end_matches('-'), s[fin..].trim_start());
    let morceaux: Vec<&str> = tete.split('-').map(|m| m.trim_matches(['[', ']'])).collect();
    let separe = s[..fin].ends_with('-') && tete.len() < fin;
    if tete.is_empty() || tete.len() > 12 || morceaux.iter().any(|m| m.is_empty() || m.len() > 5) || !(separe || reste.starts_with('-')) {
        // Code de deux majuscules collé au titre : « EN-Crappy », pas « X-Men » ni « Ex-Machina ».
        let n = nom.trim().as_bytes();
        if n.len() > 3 && n[..2].iter().all(u8::is_ascii_uppercase) && n[2] == b'-' && (n[3].is_ascii_uppercase() || n[3].is_ascii_digit()) {
            return (vec![&s[..2]], &s[2..]);
        }
        return (Vec::new(), s);
    }
    (morceaux, if separe { &s[fin..] } else { &reste[1..] })
}

pub fn decrire(nom: &str, categorie: Option<&str>) -> Description {
    let s = simplifier(nom);
    // La catégorie commence parfois par le nom d'un fournisseur (« Xyz 4k ║ FR - FILMS ») : on l'ignore.
    let cat = categorie.map(|c| simplifier(crate::rubrique::sans_etiquette(c))).unwrap_or_default();
    let (pref, reste) = prefixe(&s, nom);
    let colle = pref.len() == 1 && reste.starts_with('-');
    let places = mots_places(nom);
    // Position de chaque mot du titre dans le nom d'origine (pour le titre affiché).
    let mut titre: Vec<&str> = mots(reste);
    let mut ou: Vec<usize> = (places.len().saturating_sub(titre.len())..places.len()).collect();
    if ou.len() != titre.len() || ou.iter().zip(&titre).any(|(&i, m)| places[i].0 != *m) {
        ou.clear(); // découpage différent (rare) : titre affiché = nom entier
    }
    let mut enlever = |i: usize| {
        if !ou.is_empty() {
            ou.remove(i);
        }
    };
    // « FR -UHD Matrix » : le mot collé au tiret est une étiquette. « NL - NL THE MATRIX » : code répété.
    let mut etiquettes: Vec<&str> = pref.clone();
    if !colle && !reste.starts_with(' ') && !titre.is_empty() && !pref.is_empty() {
        etiquettes.push(titre.remove(0));
        enlever(0);
    }
    if titre.len() > 1 && pref.contains(&titre[0]) {
        titre.remove(0);
        enlever(0);
    }
    // Numéro de classement « 16. The Matrix », « 95.The.Hunt » ; pas « 100 Streets » ni « 12.12 ».
    let classement = ou.first().is_some_and(|&i| nom[places[i].2..].strip_prefix('.').is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_digit())));
    if classement && titre.len() > 1 && titre[0].chars().all(|c| c.is_ascii_digit()) && est_annee(titre[0]).is_none() {
        titre.remove(0);
        ou.remove(0);
    }
    // L'année est le dernier mot-année après le premier mot ; ce qui la suit (« _de », « 4K ») tombe.
    let annee = (1..titre.len()).rev().find(|&i| est_annee(titre[i]).is_some());
    let suite: Vec<&str> = annee.map(|i| titre.split_off(i)).unwrap_or_default();
    if let Some(i) = annee.filter(|_| !ou.is_empty()) {
        ou.truncate(i);
    }
    let tous: Vec<&str> = etiquettes.iter().chain(&titre).chain(&suite).copied().chain(mots(&cat)).collect();
    let qualite = tous.iter().find_map(|m| MOTS_QUALITE.iter().find(|(k, _)| k == m).map(|(_, q)| q.to_string()));
    let mention = |m: &str| MOTS_QUALITE.iter().any(|(k, _)| *k == m) || MOTS_NEUTRES.contains(&m);
    // Titre affiché : du premier au dernier mot gardé, mentions de qualité en bord retirées.
    while ou.len() > 1 && mention(&places[ou[ou.len() - 1]].0) {
        ou.pop();
    }
    while ou.len() > 1 && mention(&places[ou[0]].0) {
        ou.remove(0);
    }
    let affiche = match (ou.first(), ou.last()) {
        (Some(&a), Some(&b)) => {
            // Parenthèse ouverte dans le titre gardé (« Skyfall (James_Bond) (2012) ») : on va jusqu'à sa fermante.
            let mut fin = places[b].2;
            if nom[places[a].1..fin].matches(['(', '[']).count() > nom[places[a].1..fin].matches([')', ']']).count() {
                fin = nom[fin..].find([')', ']']).map_or(fin, |i| fin + i + 1);
            }
            nom[places[a].1..fin].to_string()
        }
        _ => nom.trim().to_string(),
    }
    .replace('_', " ")
    .trim_end_matches([' ', '(', '[', '-'])
    .to_string();
    titre.retain(|m| !mention(m));
    if titre.len() > 1 && ARTICLES.contains(&titre[0]) {
        titre.remove(0);
    }
    let dans_nom = |mot: &str| mots(&s).contains(&mot) || mots(&cat).contains(&mot);
    let dans_titre = |liste: &[&str]| liste.iter().any(|m| mots(&s).contains(m));
    let langue = if dans_nom("VOSTFR") || dans_nom("SUBFRENCH") {
        Some("VOSTFR")
    } else if dans_titre(&["MULTI"]) {
        Some("MULTI")
    } else if dans_titre(&["VFQ"]) {
        Some("FR-CA")
    } else if dans_titre(&["VFF", "TRUEFRENCH", "VOF", "VFI", "VF", "VF2"]) {
        Some("FR")
    } else {
        pref.iter().rev().find_map(|m| langue_du_code(m)).or_else(|| langue_categorie(&cat))
    }
    .map(str::to_string);
    let region = if langue.is_some() {
        None
    } else {
        pref.iter().find_map(|m| region_du_code(m)).or_else(|| mots(&cat).first().copied().and_then(region_du_code))
    };
    let an = suite.first().copied();
    Description { groupe: format!("{}|{}", titre.join(" "), an.unwrap_or("")), langue, qualite, titre: affiche, annee: an.and_then(est_annee), region }
}

/// « FR - FILMS », « |FR| ULTRA », « VOD - OTHERS [FR] » : code de deux lettres en tête ou entre crochets.
pub(crate) fn langue_categorie(cat: &str) -> Option<&'static str> {
    let crochet = cat.split('[').nth(1).and_then(|r| r.split(']').next());
    crochet.and_then(langue_du_code).or_else(|| mots(cat).first().copied().and_then(langue_du_code))
}

/// Rayons à plusieurs langues : (code, pays où le film doit avoir été produit, langues d'origine
/// admises). Vide pour les pays = langue d'origine suffit (« AS », toute l'Asie).
const REGIONS: [(&str, &[&str], &[&str]); 7] = [
    ("IN", &["IN"], &["HI", "TA", "TE", "ML", "BN", "PA", "MR", "KN", "GU"]),
    ("PK", &["PK"], &["UR", "PA"]),
    ("PH", &["PH"], &["TL"]),
    ("SC", &["SE", "DK", "NO", "FI", "IS"], &["SV", "DA", "NO", "NB", "FI", "IS"]),
    ("AS", &[], &["JA", "KO", "ZH", "CN", "TH", "VI", "ID", "MS", "TL"]),
    ("EX", &["RS", "HR", "BA", "ME", "MK", "SI"], &["SR", "HR", "BS", "SL", "MK"]),
    ("CA", &["CA"], &["FR"]),
];

/// « fr », « en », « FR » → « FR+EN » : codes à deux lettres seulement, sans doublon, dans l'ordre.
fn langues_lues(langues: &[String]) -> String {
    let mut l: Vec<String> = Vec::new();
    for c in langues.iter().map(|c| c.trim().to_ascii_uppercase()).filter(|c| c.len() == 2 && c.chars().all(|x| x.is_ascii_alphabetic())) {
        if !l.contains(&c) {
            l.push(c);
        }
    }
    l.join("+")
}

fn region_du_code(code: &str) -> Option<&'static str> {
    REGIONS.iter().find(|r| r.0 == code).map(|r| r.0)
}

/// Langue d'une version d'un rayon à plusieurs langues, d'après TMDB : seulement si la langue
/// d'origine du film est une langue du rayon et, s'il y a lieu, qu'il vient d'un pays du rayon
/// (« IN » + film tamoul indien → tamoul ; « IN » + film américain → toujours inconnue).
pub fn langue_de_region(region: &str, langue_originale: &str, pays: &[String]) -> Option<String> {
    let (_, chez, langues) = REGIONS.iter().find(|r| r.0 == region)?;
    let l = langue_originale.to_ascii_uppercase();
    let du_pays = chez.is_empty() || pays.iter().any(|p| chez.contains(&p.to_ascii_uppercase().as_str()));
    (langues.contains(&l.as_str()) && du_pays).then(|| if region == "CA" { "FR-CA".to_string() } else { l })
}

/// Langue d'un code de deux lettres en tête du nom ou de la catégorie, d'après une **liste fermée** : beaucoup de codes sont
/// des pays ou des rayons (« IN » Inde, pas indonésien ; « NF » Netflix ; « SC » pays nordiques).
/// Un code absent de la liste ou ambigu ne donne aucune langue : mieux vaut rien qu'une langue fausse.
fn langue_du_code(code: &str) -> Option<&'static str> {
    // Codes de langue ISO 639-1 vus chez les fournisseurs, qui ne désignent pas un autre pays.
    const LANGUES: [&str; 18] = ["EN", "FR", "DE", "NL", "AR", "ES", "PT", "IT", "TR", "RU", "PL", "KU", "RO", "SO", "BG", "IS", "NO", "MT"];
    if let Some(l) = LANGUES.iter().find(|l| **l == code) {
        return Some(l);
    }
    // Codes de pays ou de région à langue unique (vérifiés sur les catégories : « IR - PERSIAN »…).
    Some(match code {
        "GR" => "EL",
        "IR" => "FA",
        "AL" => "SQ",
        "DK" => "DA",
        "IL" => "HE",
        "JP" => "JA",
        "SE" => "SV",
        "BR" => "PT-BR",
        "QC" => "FR-CA",
        "BN" => "BN",
        "LA" => "ES-419",
        // IN, PK, PH, SC, AS, AF, CA, EX (plusieurs langues) ; NF, VP (plateformes) ; MV, GP…
        _ => return None,
    })
}

/// Complète les films lus : groupe, langue, qualité ; un titre sans année rejoint la seule année
/// connue pour ce titre ; le représentant de chaque groupe (en français d'abord, puis le plus récent)
/// est marqué `principal`, avec le nombre de versions.
pub(crate) fn regrouper(films: &[Film]) -> Vec<(Description, bool, u32)> {
    let mut d: Vec<Description> = films.iter().map(|f| decrire(&f.titre, f.categorie.as_deref())).collect();
    let mut annees: HashMap<String, Vec<String>> = HashMap::new();
    for x in &d {
        let (t, a) = x.groupe.split_once('|').unwrap_or((&x.groupe, ""));
        let l = annees.entry(t.to_string()).or_default();
        if !a.is_empty() && !l.iter().any(|y| y == a) {
            l.push(a.to_string());
        }
    }
    for x in &mut d {
        if let Some(t) = x.groupe.strip_suffix('|') {
            if let Some([seule]) = annees.get(t).map(Vec::as_slice) {
                x.groupe = format!("{t}|{seule}");
            }
        }
    }
    // Limite : français préféré en dur ; une langue préférée en réglage si l'app s'ouvre à d'autres.
    let rang = |i: usize| (d[i].langue.as_deref() != Some("FR"), std::cmp::Reverse(films[i].ajoute_le));
    let mut meilleur: HashMap<&str, (usize, u32)> = HashMap::new();
    for i in 0..d.len() {
        let e = meilleur.entry(d[i].groupe.as_str()).or_insert((i, 0));
        e.1 += 1;
        if rang(i) < rang(e.0) {
            e.0 = i;
        }
    }
    let choix: HashMap<String, (usize, u32)> = meilleur.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    d.into_iter()
        .enumerate()
        .map(|(i, x)| {
            let (p, n) = choix[&x.groupe];
            (x, p == i, n)
        })
        .collect()
}

/// Une version d'un film, pour les deux listes « Qualité » et « Audio » de la fiche.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct VersionFilm {
    pub source: i64,
    pub vod_id: i64,
    pub langue: Option<String>,
    /// Mesurée à la lecture si on l'a déjà lue, sinon annoncée par le nom (voir `qualite_mesuree`).
    pub qualite: Option<String>,
    /// Langue lue dans les pistes audio du fichier pendant une lecture (« FR », ou « FR+EN »).
    pub langue_verifiee: bool,
    pub qualite_mesuree: bool,
}

/// « 4K », « 1080p », « 720p », « SD » d'après la hauteur de l'image mesurée.
pub fn qualite_de_hauteur(hauteur: u32) -> &'static str {
    match hauteur {
        h if h >= 1800 => "4K",
        h if h >= 1000 => "1080p",
        h if h >= 700 => "720p",
        _ => "SD",
    }
}

/// Versions du film : même groupe, ou même identifiant TMDB connu. Français d'abord, meilleure qualité ensuite.
pub fn versions(base: &crate::base::Base, source: i64, vod_id: i64, langue_originale: Option<&str>, pays: &[String]) -> Result<Vec<VersionFilm>, Erreur> {
    let mut req = base.cnx.prepare(
        "WITH moi AS (SELECT f.groupe, coalesce(f.tmdb, t.tmdb, r.tmdb) AS tmdb FROM film f
                      LEFT JOIN film_tmdb t ON t.source = f.source AND t.vod_id = f.vod_id
                      LEFT JOIN film_reconnu r ON r.groupe = f.groupe WHERE f.source = ?1 AND f.vod_id = ?2)
         SELECT f.source, f.vod_id, f.langue, f.qualite, q.hauteur, f.region, a.langues FROM film f JOIN source s ON s.id = f.source
         LEFT JOIN film_audio a ON a.source = f.source AND a.vod_id = f.vod_id
         LEFT JOIN film_tmdb t ON t.source = f.source AND t.vod_id = f.vod_id
         LEFT JOIN film_qualite q ON q.source = f.source AND q.vod_id = f.vod_id
         LEFT JOIN film_reconnu r ON r.groupe = f.groupe, moi
         WHERE s.active = 1 AND (f.groupe = moi.groupe OR coalesce(f.tmdb, t.tmdb, r.tmdb) = moi.tmdb)",
    )?;
    let mut l: Vec<VersionFilm> = req
        .query_map(params![source, vod_id], |r| {
            let hauteur: Option<u32> = r.get(4)?;
            let audio: Option<String> = r.get(6)?;
            Ok(VersionFilm {
                source: r.get(0)?,
                vod_id: r.get(1)?,
                langue_verifiee: audio.is_some(),
                langue: audio.or(r.get::<_, Option<String>>(2)?).or_else(|| {
                    let region: Option<String> = r.get(5).ok().flatten();
                    langue_de_region(&region?, langue_originale?, pays)
                }),
                qualite: hauteur.map(|h| qualite_de_hauteur(h).to_string()).or(r.get(3)?),
                qualite_mesuree: hauteur.is_some(),
            })
        })?
        .collect::<Result<_, _>>()?;
    let ordre_q = |q: &Option<String>| ["4K", "1080p", "720p", "SD"].iter().position(|x| Some(*x) == q.as_deref()).unwrap_or(9);
    l.sort_by_key(|v| (v.langue.as_deref() != Some("FR"), v.langue.clone(), ordre_q(&v.qualite), v.vod_id));
    Ok(l)
}

#[uniffi::export]
impl Coeur {
    /// Versions d'un film (qualités, langues) pour les listes de la fiche. `langue_originale` et
    /// `pays` (TMDB, gardés en mémoire seulement) donnent la langue des versions d'un rayon à
    /// plusieurs langues quand ils concordent.
    pub fn versions_film(&self, source: i64, vod_id: i64, langue_originale: Option<String>, pays: Vec<String>) -> Result<Vec<VersionFilm>, Erreur> {
        versions(&self.base.lock().unwrap(), source, vod_id, langue_originale.as_deref(), &pays)
    }

    /// Langues des pistes audio lues par le lecteur (« fr », « en ») : la langue de cette version
    /// devient vérifiée (« FR », ou « FR+EN » pour plusieurs pistes). Codes inconnus ignorés.
    pub fn noter_langues_film(&self, source: i64, vod_id: i64, langues: Vec<String>) -> Result<(), Erreur> {
        let langues = langues_lues(&langues);
        if langues.is_empty() {
            return Ok(());
        }
        self.base.lock().unwrap().cnx.execute(
            "INSERT INTO film_audio (source, vod_id, langues) VALUES (?1, ?2, ?3)
             ON CONFLICT (source, vod_id) DO UPDATE SET langues = ?3",
            params![source, vod_id, langues],
        )?;
        Ok(())
    }

    /// Hauteur de l'image mesurée par le lecteur : la qualité de cette version devient mesurée.
    pub fn noter_qualite_film(&self, source: i64, vod_id: i64, hauteur: u32) -> Result<(), Erreur> {
        if hauteur == 0 {
            return Ok(());
        }
        self.base.lock().unwrap().cnx.execute(
            "INSERT INTO film_qualite (source, vod_id, hauteur) VALUES (?1, ?2, ?3)
             ON CONFLICT (source, vod_id) DO UPDATE SET hauteur = ?3",
            params![source, vod_id, hauteur],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(nom: &str, cat: &str) -> (String, Option<String>, Option<String>) {
        let x = decrire(nom, Some(cat));
        (x.groupe, x.langue, x.qualite)
    }
    fn o(s: &str) -> Option<String> {
        Some(s.to_string())
    }

    #[test]
    fn noms_reels_de_fournisseurs() {
        assert_eq!(d("4K-FR - Matrix (1999)", "Xyz 4k ║ FR - FILMS EN SAGA ⁴ᴷ ³⁸⁴⁰ᴾ"), ("MATRIX|1999".into(), o("FR"), o("4K")));
        assert_eq!(d("FR - The Matrix - 1999", "Xyz ║ |FR| ✪ SAGA"), ("MATRIX|1999".into(), o("FR"), None));
        assert_eq!(d("FR -uhd Matrix", "Xyz ║ |FR| ✪ ULTRA ᵁᴴᴰ"), ("MATRIX|".into(), o("FR"), o("4K")));
        assert_eq!(d("EN-TOP - 16. The Matrix (1999)", "Xyz ║ EN - IMDB TOP 250"), ("MATRIX|1999".into(), o("EN"), None));
        assert_eq!(d("NL - NL THE MATRIX 4K  (1999)", "x"), ("MATRIX|1999".into(), o("NL"), o("4K")));
        assert_eq!(d("DE - The Matrix Reloaded (2003)_de", "x"), ("MATRIX RELOADED|2003".into(), o("DE"), None));
        assert_eq!(d("The Matrix Reloaded (2003)", "Xyz ║ VOD - COLLECTION [DE]"), ("MATRIX RELOADED|2003".into(), o("DE"), None));
        assert_eq!(d("IN-EN - The Matrix Resurrections (2021)", "x"), ("MATRIX RESURRECTIONS|2021".into(), o("EN"), None));
        assert_eq!(d("FR - L'Été dernier (2023) VOSTFR", "x"), ("ETE DERNIER|2023".into(), o("VOSTFR"), None));
    }

    #[test]
    fn codes_de_pays_et_de_rayon() {
        let l = |nom: &str, cat: &str| decrire(nom, Some(cat)).langue;
        // Pays : la langue du pays, jamais le code lu comme une langue (GR n'est pas une langue).
        assert_eq!(l("GR - Sidelined 2 (2025)", "Xyz ║ GR - NEW RELEASE"), o("EL"));
        assert_eq!(l("IR - Red Sonja (2025)", "Xyz ║ IR - PERSIAN MOVIES"), o("FA"));
        assert_eq!(l("QC - Les vieux chums (2021)", "x"), o("FR-CA"));
        assert_eq!(l("LA - Terrifier (2018)", "Xyz ║ LA - PELÍCULAS"), o("ES-419"));
        // Régions à plusieurs langues et plateformes : aucune langue (pas indonésien, sarde, tagalog…).
        for nom in ["IN - Pistol (2026)", "SC - Rammstein (2020)", "NF - The Rip (2026)", "PH - Saving Cherry (2026)", "AS - Wild Mountain Inn (2026)", "VP - Beau Is Afraid (2023)", "CA - 9 (2016)"] {
            assert_eq!(l(nom, "x"), None, "{nom}");
        }
        // Code combiné : la partie langue l'emporte ; « NF-DO » ne donne rien.
        assert_eq!(l("AF-FR - YOMI (2019)", "x"), o("FR"));
        assert_eq!(l("IN-EN - Matrix (2021)", "x"), o("EN"));
        assert_eq!(l("NF-DO - The Rip (2026)", "x"), None);
        // Étiquettes françaises.
        assert_eq!(l("Matrix (1999) VFQ", "x"), o("FR-CA"));
        assert_eq!(l("Matrix (1999) TRUEFRENCH", "x"), o("FR"));
        assert_eq!(l("Matrix (1999) MULTI", "x"), o("MULTI"));
        assert_eq!(l("EN - Matrix (1999) SUBFRENCH", "x"), o("VOSTFR"));
        assert_eq!(l("The French Dispatch (2021)", "x"), None, "« French » du titre n'est pas une étiquette");
        assert_eq!(decrire("IN - Pistol (2026)", None).region, Some("IN"));
        assert_eq!(decrire("PK - Jatt (1988)", Some("Xyz ║ PK - PAKISTANI MOVIES")).region, Some("PK"));
        assert_eq!(decrire("NF - The Rip (2026)", None).region, None, "plateforme : rien à trancher");
        assert_eq!(decrire("IN-EN - Matrix (2021)", None).region, None, "langue déjà connue");
    }

    #[test]
    fn langues_des_pistes() {
        let s = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(langues_lues(&s(&["fr", "en", "FR", "und", ""])), "FR+EN");
        assert_eq!(langues_lues(&s(&["qad"])), "", "code inconnu ignoré");
    }

    #[test]
    fn tmdb_tranche_les_rayons() {
        let p = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(langue_de_region("IN", "ta", &p(&["IN"])), o("TA"), "film tamoul indien");
        assert_eq!(langue_de_region("IN", "en", &p(&["US"])), None, "film américain dans le rayon Inde");
        assert_eq!(langue_de_region("IN", "hi", &p(&["US"])), None, "pays qui ne concorde pas");
        assert_eq!(langue_de_region("SC", "sv", &p(&["SE"])), o("SV"));
        assert_eq!(langue_de_region("AS", "ko", &p(&["KR"])), o("KO"));
        assert_eq!(langue_de_region("CA", "fr", &p(&["CA"])), o("FR-CA"));
        assert_eq!(langue_de_region("CA", "en", &p(&["CA"])), None, "anglais ou doublage québécois : on ne sait pas");
        assert_eq!(langue_de_region("NF", "en", &p(&["US"])), None);
    }

    #[test]
    fn titres_affiches() {
        let t = |nom: &str| { let x = decrire(nom, Some("x")); (x.titre, x.annee) };
        assert_eq!(t("EN-Crappy Birthday to You-2026"), ("Crappy Birthday to You".into(), Some(2026)));
        assert_eq!(decrire("EN-Crappy Birthday to You-2026", None).langue, o("EN"));
        assert_eq!(t("EN - A View to a Kill (James_Bond) (1985)"), ("A View to a Kill (James Bond)".into(), Some(1985)));
        assert_eq!(t("FR - Matrix (VOSTFR) (1999)").0, "Matrix", "mention retirée sans parenthèse orpheline");
        assert_eq!(t("4K-FR - Matrix (1999)"), ("Matrix".into(), Some(1999)));
        assert_eq!(t("EN-TOP - 16. The Matrix (1999)"), ("The Matrix".into(), Some(1999)));
        assert_eq!(t("IT - 100 Streets (2016)"), ("100 Streets".into(), Some(2016)), "un nombre du titre reste");
        assert_eq!(t("IR - 12.12: The Day (2023)"), ("12.12: The Day".into(), Some(2023)));
        assert_eq!(t("EN-TOP - 95.The.Hunt.2012").1, Some(2012));
        assert_eq!(t("FR -uhd Matrix").0, "Matrix");
        assert_eq!(t("FR - L'Été dernier (2023) VOSTFR").0, "L'Été dernier");
        assert_eq!(t("DE - The Matrix Reloaded (2003)_de").0, "The Matrix Reloaded");
        assert_eq!(t("Spider-Man: No Way Home (2021) 4K").0, "Spider-Man: No Way Home");
        assert_eq!(t("X-Men (2000)").0, "X-Men");
        assert_eq!(t("1917 (2019)"), ("1917".into(), Some(2019)));
        assert_eq!(t("2012"), ("2012".into(), None));
        assert_eq!(t("4K-ES-HDR - Unas vacaciones (2024)").0, "Unas vacaciones");
        assert_eq!(t("DE-[4K] - Xanadu (1980)").0, "Xanadu");
        assert_eq!(t("FR-- Terre de sang (2025) MULTI"), ("Terre de sang".into(), Some(2025)));
    }

    #[test]
    fn titres_pieges() {
        assert_eq!(d("1917 (2019)", "x").0, "1917|2019", "titre-nombre gardé, année à la fin");
        assert_eq!(d("2012", "x").0, "2012|", "un titre seul n'est pas une année");
        assert_eq!(d("Spider-Man - No Way Home (2021)", "x").0, "SPIDER MAN NO WAY HOME|2021", "pas un préfixe");
        assert_eq!(d("X-Men (2000)", "x").0, "X MEN|2000");
        assert_eq!(d("A Glitch in the Matrix (2021)", "x").0, "A GLITCH IN THE MATRIX|2021", "« A » n'est pas retiré");
    }

    fn film(vod_id: i64, titre: &str, cat: &str, ajoute_le: i64) -> Film {
        Film {
            source: 1,
            vod_id,
            titre: titre.into(),
            categorie: Some(cat.into()),
            genre: None,
            plateforme: None,
            affiche: None,
            note: None,
            annee: None,
            ajoute_le: Some(ajoute_le),
            extension: None,
            langue: None,
            qualite: None,
            tmdb: None,
            versions: 1,
        }
    }

    #[test]
    fn regroupement_et_representant() {
        let f = vec![
            film(1, "EN - The Matrix (1999)", "x", 30),
            film(2, "4K-FR - Matrix (1999)", "x", 10),
            film(3, "FR -uhd Matrix", "x", 20),
            film(4, "FR - Matrix Reloaded (2003)", "x", 5),
            film(5, "FR - Dune (1984)", "x", 1),
            film(6, "FR - Dune (2021)", "x", 1),
            film(7, "FR - Dune", "x", 1),
        ];
        let r = regrouper(&f);
        assert_eq!(r[2].0.groupe, "MATRIX|1999", "sans année : rejoint la seule année connue");
        assert_eq!(r[6].0.groupe, "DUNE|", "deux années possibles : reste à part");
        assert_eq!((r[0].1, r[1].1, r[2].1), (false, false, true), "français d'abord, puis le plus récent");
        assert_eq!(r[2].2, 3);
        assert!(r[3].1 && r[3].2 == 1);
    }

    #[test]
    fn versions_en_base() {
        let mut b = crate::base::Base::en_memoire().unwrap();
        b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a')").unwrap();
        let f = vec![
            film(1, "EN - The Matrix (1999)", "x", 30),
            film(2, "4K-FR - Matrix (1999)", "x", 10),
            film(3, "FR - Matrix (1999)", "x", 20),
            film(4, "PL - Matrix Zmartwychwstania (2021)", "x", 1),
            film(5, "FR - Matrix Resurrections (2021)", "x", 1),
        ];
        crate::films::enregistrer_films(&mut b, 1, &f).unwrap();
        let liste = crate::films::films(&b, &crate::films::FiltreFilms::Nouveautes, 10).unwrap();
        assert_eq!(liste.iter().map(|f| (f.vod_id, f.versions)).collect::<Vec<_>>(), [(3, 3), (5, 1), (4, 1)], "une entrée par film (titres différents : à part tant que TMDB est inconnu)");
        // Même identifiant TMDB (appris par la fiche) : les deux titres se rejoignent.
        b.cnx.execute_batch("INSERT INTO film_tmdb VALUES (1, 4, 624860), (1, 5, 624860); INSERT INTO film_qualite VALUES (1, 3, 1080)").unwrap();
        let v = versions(&b, 1, 5, None, &[]).unwrap();
        assert_eq!(v.iter().map(|v| v.vod_id).collect::<Vec<_>>(), [5, 4]);
        let v = versions(&b, 1, 1, None, &[]).unwrap();
        assert_eq!(
            v.iter().map(|v| (v.vod_id, v.langue.as_deref(), v.qualite.as_deref(), v.qualite_mesuree)).collect::<Vec<_>>(),
            [(2, Some("FR"), Some("4K"), false), (3, Some("FR"), Some("1080p"), true), (1, Some("EN"), None, false)]
        );
    }
}
