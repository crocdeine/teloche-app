// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Association d'une variante à une chaîne.
//! Règle d'or : une fausse association est pire qu'une association manquée.

mod amerique;
mod etrangeres;
mod etiquettes;
mod mexique;
mod stations;
mod voisins;

pub(crate) use etiquettes::de_liste;

use crate::Erreur;
use crate::base::Base;
use crate::dictionnaire::noms_connus;
use crate::nettoyage::{Cle, Regles, cle, ressemblance};
use crate::rubrique::Classeur;
use rusqlite::params;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Statut {
    Auto,
    AVerifier,
    Manuel,
    NonAssociee,
    Ignoree,
}

impl Statut {
    pub fn as_str(self) -> &'static str {
        match self {
            Statut::Auto => "auto",
            Statut::AVerifier => "a_verifier",
            Statut::Manuel => "manuel",
            Statut::NonAssociee => "non_associee",
            Statut::Ignoree => "ignoree",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub chaine: Option<String>,
    pub statut: Statut,
    pub score: f64,
}

pub struct Associateur {
    regles: Regles,
    /// Clé nettoyée → (chaîne, statut `Auto` ou `AVerifier`).
    noms: HashMap<String, (String, Statut)>,
    /// Clés utilisables pour confirmer un identifiant de guide.
    cles_par_id: HashMap<String, Vec<String>>,
    /// `tvg-id` en minuscules → chaîne.
    ids: HashMap<String, String>,
    /// Chaînes du bouquet outre-mer : seules chaînes qu'un nom à préfixe d'outre-mer peut désigner.
    outre_mer: std::collections::HashSet<String>,
    /// Clés des noms regroupées par leurs nombres (la ressemblance exige les mêmes), avec leurs
    /// octets triés pour écarter vite un candidat trop éloigné (24 s → voir `approximatif`).
    par_nombres: HashMap<Vec<String>, Vec<(String, Vec<u8>)>>,
    /// Chaînes françaises à abonnement (Canal+, beIN, DAZN…) : leur version étrangère a un autre contenu,
    /// une ligne d'un autre pays ne les désigne jamais.
    abonnements: std::collections::HashSet<String>,
    /// Autres pays (« BE ») : clé → chaîne et `tvg-id` en minuscules → chaîne, de leur seul dictionnaire.
    autres: HashMap<String, Pays>,
    /// Règles où tout préfixe de pays est retiré : la clé d'un autre pays ne dépend pas du préfixe.
    sans_refus: Regles,
    /// Chaînes étrangères vérifiées dans les listes américaines (`amerique.rs`).
    confirmees_us: HashMap<String, String>,
}

#[derive(Default)]
struct Pays {
    /// Clé → (chaîne, statut). Un ancien nom est aussi sûr que le nom actuel.
    noms: HashMap<String, (String, Statut)>,
    ids: HashMap<String, String>,
    stations_abregees: HashMap<String, String>,
}

/// Hors du pays, préférer une édition internationale unique. Sans elle,
/// deux réseaux homonymes restent indécidables.
fn reseau_international<'a>(
    candidats: impl Iterator<Item = (&'a Pays, &'a (String, Statut))>,
    autoriser_locale: bool,
) -> Option<&'a (String, Statut)> {
    let mut edition = None;
    let mut locale = None;
    let mut nombre = 0;
    for (pays, fiche) in candidats {
        nombre += 1;
        locale = Some(fiche);
        let id = format!("{}@Internacional", fiche.0);
        if let Some(f) = pays.noms.values().find(|f| f.0 == id && f.1 == Statut::Auto) {
            if edition.is_some() {
                return None;
            }
            edition = Some(f);
        }
    }
    edition.or(locale.filter(|_| nombre == 1 && autoriser_locale))
}

/// Mentions de la liste canadienne, avant le nettoyage qui efface les codes
/// de pays. Conserver la langue pour distinguer les éditions.
fn libelle_canadien(nom: &str) -> (&str, Option<&str>) {
    let mut texte = nom.trim();
    let mut mention = None;
    // Les marques techniques se superposent, parfois sans espace (« HD(R) »).
    loop {
        if let Some(base) = texte.strip_suffix("(R)") {
            texte = base.trim_end();
            continue;
        }
        let Some((reste, fin)) = texte.rsplit_once(' ') else { break };
        match fin {
            "SOURCE" | "HD" | "FHD" | "UHD" | "HD2" | "[BACK-UP]" | "BLACKOUT" => {}
            n if n.parse::<u16>().is_ok() && reste.ends_with(" BLACKOUT") => {}
            "BACKUP" | "(D)" | "(HX)" | "(LQ)" | "(E)" | "(B)" => {}
            "[CAFR]" | "(FR)" | "[FR]" => mention = Some("FR"),
            "(EN)" | "[EN]" | "(PK)" | "(IN)" | "(AR)" | "(GR)" | "(PT)" | "(IT)" | "(PH)" | "(RU)" | "(CAR)" => {
                mention = Some(&fin[1..fin.len() - 1]);
            }
            _ => break,
        }
        texte = reste.trim_end();
    }
    let bord = |c: char| !c.is_alphanumeric() && !matches!(c, '(' | '[' | '+');
    texte = texte.trim_start_matches(bord);
    for prefixe in ["CAFR", "CAF", "(CA)", "[CA]", "CA-P|", "CA-F", "CA"] {
        if let Some(reste) = texte.strip_prefix(prefixe)
            && !reste.starts_with(char::is_alphanumeric)
        {
            if matches!(prefixe, "CAFR" | "CAF") {
                mention = Some("FR");
            }
            texte = reste.trim_start_matches(bord);
            break;
        }
    }
    for tag in ["EW", "(HI)", "(PA)", "(TA)", "(PL)", "(CITY)", "(GLB)", "(ZH)", "(GR)", "(ES)", "(IT)", "(LATIN)", "(ASIAN)", "(CARIB)", "(PH)", "(PT)", "(PK)", "(IN)", "(AR)", "(RU)", "(CAR)", "(AF)", "(FR)", "[FR]", "(EN)", "[EN]", "FR", "EN"] {
        if let Some(reste) = texte.strip_prefix(tag)
            && !reste.starts_with(char::is_alphanumeric)
        {
            mention = Some(tag.trim_matches(['(', ')', '[', ']']));
            texte = reste.trim_start_matches(bord);
            break;
        }
    }
    (texte, mention)
}

fn canal_en_attente(nom: &str) -> Option<&str> {
    let debut = nom.trim_start_matches(['-', ' ']);
    let message = "NO EVENT STREAMING";
    if debut.get(..message.len()).is_some_and(|m| m.eq_ignore_ascii_case(message))
        || debut.split_once('|').is_some_and(|(etat, _)| {
            ["NEXT", "ENDED"].iter().any(|e| etat.trim().eq_ignore_ascii_case(e))
        })
    {
        return Some(nom.rsplit_once('|')?.1.trim());
    }
    None
}

/// Services sportifs américains avec abréviation, numéro précédé de zéros
/// ou titre avant le service. Ne jamais inventer un canal absent du dictionnaire.
fn sport_us(nom: &str, groupe: Option<&str>, regles: &Regles, us: &Pays) -> Option<Decision> {
    let sans_bg = nom.replacen("[BG]", "BG", 1);
    let debut = || sans_bg.trim().trim_start_matches(':').split(['|', ':', '[']).find(|s| !matches!(s.trim(), "" | "US" | "USA"));
    match nom.rsplit_once(':') {
        // Horaire du match en fin de titre (« BTN+ 1 HD : PENN @ UCLA – 9:50 PM ») : le service est alors en tête.
        Some((titre, fin)) if !titre.contains('|') && titre.contains('@') && titre.contains(':') =>
            service_us(fin, true, groupe, regles, us).or_else(|| service_us(debut()?, false, groupe, regles, us)),
        _ => service_us(debut()?, false, groupe, regles, us),
    }
}

fn service_us(canal: &str, horaire: bool, groupe: Option<&str>, regles: &Regles, us: &Pays) -> Option<Decision> {
    let canal = canal.trim();
    let canal = canal.strip_suffix("(D)").or_else(|| canal.strip_suffix("(d)")).unwrap_or(canal);
    let Cle::Nom(k) = cle(canal, regles) else { return None };
    let k = k.strip_prefix("USA").unwrap_or(&k);
    let service = k.trim_end_matches(|c: char| c.is_ascii_digit());
    let numero = k[service.len()..].parse::<u32>().ok()?;
    let prefixe = match service {
        "FLSP" | "FLO" | "FLOFLSP" | "FLOSPORTS" => "FloSports",
        "NFLGAMEPASS" => "DAZNNFLGamePass",
        "VIXDEPORTES" | "VIX+DEPORTES" => "ViXPremiumDeportes",
        "P+US" | "PARAMOUNT" | "PARAMOUNT+SPORT" => "ParamountPlusSport",
        "MILB" | "MILBTV" => "MiLBTV",
        "BTN+" | "B1G+" => "B1GPlus",
        "APPLEMLS" => "MLSSeasonPass",
        "FITETV" | "TRILLER" | "TRILLERTV" | "TRILLERTVBG" => "TrillerTV",
        "DIRTVISION" => "DIRTVision",
        "FLORACING" => "FloRacing",
        "SEC+" => "SECNetworkPlus",
        "FLOCOLLEGE" => "FloCollege",
        "FOXONE" => "FOXOne",
        "DISNEY+USA" | "PARAMOUNT+" => {
            let sportif = groupe.is_some_and(|g| g.to_ascii_uppercase()
                .split(|c: char| !c.is_ascii_alphabetic())
                .any(|m| matches!(m, "SPORT" | "SPORTS" | "PPV" | "EVENT" | "EVENTS")));
            if !sportif && !horaire {
                return Some(Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 });
            }
            if service == "DISNEY+USA" { "DisneyPlusUSA" } else { "ParamountPlusSport" }
        }
        _ => return None,
    };
    let id = us.ids.get(&format!("{prefixe}{numero}.us").to_lowercase())?;
    Some(Decision { chaine: Some(id.clone()), statut: Statut::Auto, score: 1.0 })
}

fn segment_numerote<'a>(
    segment: &str,
    groupe: Option<&str>,
    regles: &Regles,
    noms: &'a HashMap<String, (String, Statut)>,
) -> Option<&'a (String, Statut)> {
    let segment = segment.trim().strip_suffix("(D)").or_else(|| segment.trim().strip_suffix("(d)")).unwrap_or(segment);
    let Cle::Nom(k) = cle(segment, regles) else { return None };
    let service = k.trim_end_matches(|c: char| c.is_ascii_digit());
    if !service.contains(char::is_alphabetic) {
        return None;
    }
    let numero = k[service.len()..].parse::<u32>().ok()?;
    let trouver = |prefixe: &str| {
        let fiche = noms.get(&format!("{prefixe}{numero}"))?;
        (fiche.1 == Statut::Auto && noms.iter().any(|(autre, (id, statut))| {
            *statut == Statut::Auto && id != &fiche.0
                && autre.strip_prefix(prefixe).is_some_and(|n| n.parse::<u32>().is_ok_and(|i| i != numero))
        })).then_some(fiche)
    };
    // « FOX 2 [SAN FRANCISCO] » est une station locale, pas Fox Sports 2 :
    // le service « …SPORTS » n'est déduit que dans un groupe sportif.
    let sportif = groupe.is_some_and(|g| ["SPORT", "PPV", "EVENT"].iter().any(|m| g.to_ascii_uppercase().contains(m)));
    trouver(service).or_else(|| {
        let base = service.strip_suffix("PPV")?;
        trouver(base).or_else(|| trouver(&format!("{base}TV")))
    }).or_else(|| sportif.then(|| trouver(&format!("{service}SPORTS")))?)
}

/// Un titre de programme peut suivre le canal. Exiger une série de fiches
/// distinctes, pas seulement une chaîne dont le nom finit par un chiffre.
fn canal_numerote<'a>(
    nom: &str,
    groupe: Option<&str>,
    regles: &Regles,
    noms: &'a HashMap<String, (String, Statut)>,
) -> Option<&'a (String, Statut)> {
    let chercher = |segment: &str| segment_numerote(segment, groupe, regles, noms);
    if let Some(dernier) = canal_en_attente(nom) {
        return chercher(dernier);
    }
    if let Some((canal, titre)) = nom.split_once(" - ")
        && (titre.contains(" @ ") || titre.contains(" vs ") || titre.contains(':'))
        && let Some(fiche) = chercher(canal)
    {
        return Some(fiche);
    }
    for (i, _) in nom.match_indices(['|', '[', ':']) {
        if nom[..i].contains(|c: char| c.is_ascii_digit()) && !nom[i + 1..].trim().is_empty()
            && let Some(fiche) = chercher(&nom[..i])
        {
            return Some(fiche);
        }
    }
    // Horaire du match en tête, service après le dernier deux-points.
    let (titre, canal) = nom.rsplit_once(':')?;
    (titre.contains('@') && titre.contains(':')).then(|| chercher(canal))?
}

fn nombres(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).map(str::to_owned).collect()
}

fn octets_tries(s: &str) -> Vec<u8> {
    let mut o = s.as_bytes().to_vec();
    o.sort_unstable();
    o
}

/// Octets communs aux deux textes, sans tenir compte de l'ordre : borne haute de ce que
/// `ressemblance` peut trouver (elle ne compte que des blocs dans l'ordre).
fn communs_sans_ordre(a: &[u8], b: &[u8]) -> usize {
    let (mut i, mut j, mut n) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => (i, j, n) = (i + 1, j + 1, n + 1),
        }
    }
    n
}

impl Associateur {
    /// Index des noms et `tvg-id` de toutes les chaînes chargées. Les préconfigurations passent
    /// après le dictionnaire : en cas de clé commune, elles l'emportent.
    pub fn depuis_base(base: &Base) -> Result<Associateur, Erreur> {
        let regles = crate::dictionnaire::regles(base)?;
        let mut noms: HashMap<String, (String, Statut)> = HashMap::new();
        let mut ambigus = std::collections::HashSet::new();
        let mut ids = HashMap::new();
        let mut req = base.cnx.prepare(
            "SELECT * FROM (SELECT id, nom, 'alias' AS genre, origine FROM chaine WHERE origine <> 'rubrique'
             UNION ALL SELECT chaine, texte, type, origine FROM alias)
             ORDER BY origine <> 'dictionnaire', origine, genre = 'ancien_nom'",
        )?;
        let lignes = req.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
        let mut sans_refus = regles.clone();
        sans_refus.pays_acceptes.append(&mut sans_refus.pays_refuses);
        // Le code de chaque dictionnaire étranger est un préfixe de pays (« |SK| JOJ », « |MA| 2M »), même quand
        // la France ne le refuse pas (« MA TV » est une chaîne française).
        for (code, _) in crate::dictionnaire::AUTRES_PAYS {
            // « HT » est aussi un nom de chaîne turc (« Bloomberg HT », « HT Spor »).
            if *code != "HT" && !sans_refus.pays_acceptes.iter().any(|p| p == code) {
                sans_refus.pays_acceptes.push((*code).to_owned());
            }
        }
        let mut autres: HashMap<String, Pays> = HashMap::new();
        for l in lignes {
            let (id, texte, genre, origine) = l?;
            // Chaîne d'un autre pays : index à part, jamais mêlé à celui de la France.
            if let Some(code) = origine.strip_prefix("dictionnaire:") {
                let p = autres.entry(code.to_owned()).or_default();
                p.ids.insert(id.to_lowercase(), id.clone());
                if code == "US" && genre != "ancien_nom" {
                    let mut mots = texte.split_whitespace();
                    if let (Some(station), Some(canal)) = (mots.next(), mots.next())
                        && station.len() == 4 && station.starts_with(['W', 'K'])
                        && id.starts_with(station) && canal.parse::<u16>().is_ok()
                    {
                        let ville: String = mots.filter_map(|m| m.chars().next()).collect();
                        if ville.len() >= 2 {
                            p.stations_abregees.insert(format!("{station}{canal}{ville}C"), id.clone());
                        }
                    }
                }
                if let Cle::Nom(k) = cle(&texte, &sans_refus) {
                    // Un nom actuel, lu avant, l'emporte sur un ancien nom de même clé.
                    p.noms.entry(k).or_insert((id, Statut::Auto));
                }
                continue;
            }
            ids.insert(id.to_lowercase(), id.clone());
            let Cle::Nom(k) = cle(&texte, &regles) else { continue };
            match noms.get(&k) {
                _ if ambigus.contains(&k) => {}
                Some((c, _)) if *c == id => {}
                // Deux chaînes pour une clé (règles fusionnées) : la clé ne vaut plus rien.
                Some(_) => {
                    noms.remove(&k);
                    ambigus.insert(k);
                }
                None => {
                    noms.insert(k, (id, Statut::Auto));
                }
            }
        }
        let mut req = base.cnx.prepare("SELECT id FROM chaine WHERE bouquet = 'outre-mer'")?;
        let outre_mer = req.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut req = base.cnx.prepare(&format!(
            "SELECT id FROM chaine WHERE origine = 'dictionnaire' AND (bouquet IN ({}) OR parent IN (SELECT id FROM chaine WHERE bouquet IN ({0})))",
            BOUQUETS_ABONNEMENT.iter().map(|b| format!("'{b}'")).collect::<Vec<_>>().join(",")
        ))?;
        let abonnements = req.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut par_nombres: HashMap<Vec<String>, Vec<(String, Vec<u8>)>> = HashMap::new();
        let mut cles_par_id: HashMap<String, Vec<String>> = HashMap::new();
        for (k, (id, _)) in &noms {
            cles_par_id.entry(id.clone()).or_default().push(k.clone());
            par_nombres.entry(nombres(k)).or_default().push((k.clone(), octets_tries(k)));
        }
        // Une chaîne d'un pays arabe n'a qu'une fiche, dans ce pays : le monde arabe la retrouve si ce nom n'en désigne qu'une.
        let partages: Vec<_> = etrangeres::ETRANGERES.iter().find(|(p, _)| *p == "AR").map_or(&[][..], |(_, l)| *l).to_vec();
        let mut communs: HashMap<String, Option<(String, Statut)>> = HashMap::new();
        for (k, fiche) in etiquettes::ARABES.iter().filter(|p| **p != "AR").filter_map(|p| autres.get(*p)).flat_map(|p| &p.noms) {
            if partages.contains(&fiche.0.as_str()) {
                communs.entry(k.clone()).and_modify(|v| if v.as_ref() != Some(fiche) { *v = None }).or_insert_with(|| Some(fiche.clone()));
            }
        }
        if let Some(ar) = autres.get_mut("AR") {
            for (k, fiche) in communs {
                if let Some(fiche) = fiche {
                    ar.noms.entry(k).or_insert(fiche);
                }
            }
        }
        // Une chaîne diffusée telle quelle dans plusieurs pays n'a qu'une fiche : chacun de ces pays la retrouve comme une des siennes.
        for (pays, l) in etrangeres::ETRANGERES {
            for id in l.iter().filter(|id| etrangeres::PARTAGEES.contains(id)) {
                let maison = id.rsplit('.').next().unwrap_or_default().to_uppercase();
                let surnoms = etrangeres::SURNOMS_PARTAGES.iter().filter(|(_, i)| i == id).map(|(k, _)| ((*k).to_owned(), ((*id).to_owned(), Statut::Auto)));
                let fiches: Vec<_> = autres.get(&maison).map_or(&noms, |p| &p.noms).iter().filter(|(_, (i, _))| i == id).map(|(k, f)| (k.clone(), f.clone())).chain(surnoms).collect();
                // « France 24 » reste la française là où les deux versions sont connues.
                let prise = |k: &String| autres.values().map(|p| &p.noms).chain([&noms]).filter_map(|t| t.get(k)).any(|(i, _)| i != id && l.contains(&i.as_str()));
                let fiches: Vec<_> = fiches.into_iter().filter(|(k, _)| !prise(k)).collect();
                if let Some(p) = autres.get_mut(*pays) {
                    for (k, f) in fiches {
                        p.noms.entry(k).or_insert(f);
                    }
                }
            }
        }
        let confirmees_us = amerique::index(&autres, &noms);
        Ok(Associateur { regles, noms, ids, cles_par_id, outre_mer, abonnements, par_nombres, autres, sans_refus, confirmees_us })
    }

    /// Pays de la liste (« BE| FRANCE 2 » → BE) quand la fiche est celle d'un autre pays ; `None` sinon.
    fn pays_de_diffusion(&self, chaine: &str, nom: &str, groupe: Option<&str>) -> Option<String> {
        let maison = chaine.split('@').next()?.rsplit('.').next()?;
        crate::rubrique::pays(nom, groupe.map(crate::rubrique::sans_etiquette), &self.regles)
            .filter(|p| !p.eq_ignore_ascii_case(maison) && (p == crate::rubrique::PAYS_DU_DICTIONNAIRE || self.autres.contains_key(p)))
    }

    /// Décide pour une variante : nom déjà connu, puis `tvg-id`, nom nettoyé exact, ressemblance (jamais `Auto`).
    pub fn decider(&self, nom: &str, tvg_id: Option<&str>, groupe: Option<&str>) -> Decision {
        // « beIN SP⚽RTS 1 » : le ballon remplace la lettre O.
        let ballon = (nom.contains("P⚽R") || nom.contains("p⚽r")).then(|| nom.replace('⚽', "o"));
        let nom = ballon.as_deref().unwrap_or(nom);
        let groupe = groupe.map(crate::rubrique::sans_etiquette);
        etiquettes::edition_indienne(nom, groupe, self.decider_sans_langue(nom, tvg_id, groupe), self)
    }

    fn decider_sans_langue(&self, nom: &str, tvg_id: Option<&str>, groupe: Option<&str>) -> Decision {
        // Dans une liste américaine ou du bouquet africain Azam, un nom confirmé « aucune chaîne » le reste.
        if groupe.is_some_and(|g| groupe_americain(g) || g.to_uppercase().contains("AZAM")) && matches!(noms_connus().get(nom.trim()), Some(None)) {
            return Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 };
        }
        // Listes arabes : « BEIN SPORTS 2 FR » est l'édition française, que le nettoyage prendrait pour beIN Sports 2.
        if nom.to_ascii_uppercase().contains("BEIN SPORT")
            && !titre_de_rubrique(nom)
            && let Some(d) = etiquettes::repli(nom, groupe, self)
            && d.chaine.as_deref().is_some_and(|c| c.starts_with("beINSports") && c.ends_with(".ar"))
        {
            return d;
        }
        if let Some(id) = etiquettes::hesse(nom, groupe, self) {
            return Decision { chaine: Some(id.to_owned()), statut: Statut::Auto, score: 1.0 };
        }
        let d = self.decider_directement(nom, tvg_id, groupe);
        let radio = |g: &str| g.split(|c: char| !c.is_alphanumeric()).any(|m| m.eq_ignore_ascii_case("radio") || m.eq_ignore_ascii_case("radios"));
        // Le `tvg-id` désigne une fiche et le nom, sans l'étiquette d'opérateur, est exactement le sien : deux indices d'accord.
        if d.statut == Statut::AVerifier && let Some(t) = tvg_id.filter(|t| !t.is_empty()) && !titre_de_rubrique(nom) {
            // Quand seul le `tvg-id` parlait, un nom exact l'emporte sur lui.
            let seul = d.chaine.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(t.trim()));
            if let Some(n) = etiquettes::repli(nom, groupe, self).filter(|n| seul || n.chaine == d.chaine)
                .or_else(|| seul.then(|| self.sans_etiquette_d_operateur(nom, None, groupe))?)
            {
                return n;
            }
        }
        if d.chaine.is_some() || titre_de_rubrique(nom) || groupe.is_some_and(radio) || matches!(noms_connus().get(nom.trim()), Some(None)) {
            return d;
        }
        amerique::repli(nom, groupe, self).or_else(|| etiquettes::repli(nom, groupe, self)).or_else(|| voisins::repli(nom, groupe, self))
            .or_else(|| self.sans_etiquette_d_operateur(nom, tvg_id, groupe))
            .unwrap_or(d)
    }

    fn sans_etiquette_d_operateur(&self, nom: &str, tvg_id: Option<&str>, groupe: Option<&str>) -> Option<Decision> {
        let n = etiquettes::sans_operateur(nom, groupe)?;
        let sur = |g| Some(self.decider_sans_langue(&n, tvg_id, g)).filter(|d| d.statut == Statut::Auto);
        // Le pays est relu : un groupe mal étiqueté (« AU | AUSTRIA ») ne compte plus, sauf l'outre-mer et ses règles.
        sur(groupe).or_else(|| crate::rubrique::zone(nom, groupe, &self.regles).is_none().then(|| sur(None))?)
    }

    /// Chaîne étrangère, hors États-Unis, vérifiée dans les listes de ce pays et qui porte ce nom.
    fn verifiee(&self, pays: &str, k: &str) -> bool {
        etrangeres::ETRANGERES.iter().filter(|(p, _)| *p == pays).any(|(_, l)| {
            self.autres.values().map(|p| &p.noms).chain([&self.noms]).filter_map(|t| t.get(k)).any(|(id, _)| !id.ends_with(".us") && l.contains(&id.as_str()))
        })
    }

    /// Chaîne française vérifiée dans les listes belges, sans homonyme aux Pays-Bas ni en Belgique.
    fn unique_en_belgique(&self, code: &str, id: &str, k: &Cle) -> bool {
        let Cle::Nom(k) = k else { return false };
        code == "BE"
            && etrangeres::ETRANGERES.iter().any(|(p, l)| *p == "BE" && l.contains(&id))
            && ["NL", "BE"].iter().all(|p| self.autres.get(*p).is_none_or(|t| !t.noms.contains_key(k)))
    }

    fn decider_directement(&self, nom: &str, tvg_id: Option<&str>, groupe: Option<&str>) -> Decision {
        // Une radio homonyme ne doit jamais hériter de la chaîne TV, même par nom connu.
        if groupe.is_some_and(|g| {
            g.split(|c: char| !c.is_alphanumeric()).any(|m| m.eq_ignore_ascii_case("radio") || m.eq_ignore_ascii_case("radios"))
        }) {
            return Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 };
        }
        // « ##### MOVIES ##### » : titre de rubrique, jamais une chaîne.
        if titre_de_rubrique(nom) {
            return Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 };
        }
        // « LAT - ESPN » : l'édition d'Amérique latine d'abord ; l'américaine seulement si elle n'existe pas.
        if nom.trim_start().get(..3).is_some_and(|d| d.eq_ignore_ascii_case("LAT"))
            && groupe.is_some_and(groupe_americain)
        {
            let d = self.decider(nom, None, None);
            if d.chaine.as_deref().is_some_and(|c| c.ends_with(".lat")) {
                return d;
            }
        }
        let reecrit = sans_plateforme(nom, groupe);
        let nom = reecrit.as_deref().unwrap_or(nom);
        if groupe.is_some_and(groupe_americain)
            && let Some(us) = self.autres.get("US")
            && let Some(id) = stations::par_etat(nom, us)
        {
            return Decision { chaine: Some(id), statut: Statut::Auto, score: 1.0 };
        }
        // Un nom confirmé « aucune chaîne » dans la table des noms connus le reste.
        if let Some(mx) = self.autres.get("MX")
            && !matches!(noms_connus().get(nom.trim()), Some(None))
            && let Some(d) = mexique::par_ville(nom, groupe, &self.sans_refus, mx, self.autres.get("US"))
        {
            return d;
        }
        let zone = crate::rubrique::zone(nom, groupe, &self.regles);
        // Groupe des Caraïbes françaises : comme une version d'outre-mer, seule une chaîne d'outre-mer s'y reconnaît.
        if zone == Some("Caraïbes") {
            let d = self.decider(nom, None, None);
            return match &d.chaine {
                Some(c) if self.outre_mer.contains(c) => d,
                _ => Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 },
            };
        }
        // Version d'outre-mer : seule une chaîne d'outre-mer (Guadeloupe La 1ère…) peut la reconnaître ;
        // celle d'une chaîne de métropole (TF1 Caraïbes) a sa propre catégorie (`rubrique.rs`).
        if let Some((_, suite)) = self.regles.outre_mer(nom) {
            let d = self.decider(suite, None, None);
            return match &d.chaine {
                Some(c) if self.outre_mer.contains(c) => d,
                _ => Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 },
            };
        }
        // Le pays de la liste décide : une ligne belge se cherche d'abord dans le dictionnaire
        // belge (« La Une », ou une version belge nommée : « TF1 Belgique ») ; sinon c'est une chaîne française
        // diffusée sur le réseau belge (« BE: France 5 ») : même chaîne, mais par nom exact seulement.
        if let Some((id, statut)) = groupe.and_then(|g| self.equipe_hockey(nom, g)) {
            return Decision { chaine: Some(id.clone()), statut: *statut, score: 1.0 };
        }
        let etiquette = canal_en_attente(nom).unwrap_or(nom);
        let code = match crate::rubrique::pays(etiquette, groupe, &self.regles) {
            // « |FR| TVA » dans un groupe québécois ou canadien : chaîne canadienne de langue française.
            Some(c) if c == crate::rubrique::PAYS_DU_DICTIONNAIRE && self.groupe_canadien(groupe) => Some("CA".to_owned()),
            None if zone.is_none() && nom.split_whitespace().any(|m| m.eq_ignore_ascii_case("CA"))
                && let Cle::Nom(k) = cle(nom, &self.regles)
                && let Some(base) = k.strip_suffix("CA")
                && let Some(fiche) = self.autres.get("CA").and_then(|p| p.noms.get(base)) =>
            {
                return Decision { chaine: Some(fiche.0.clone()), statut: fiche.1, score: 1.0 };
            }
            autre => zone.map(str::to_owned).or(autre),
        };
        // Des groupes sportifs indiquent la langue ou le continent avant US.
        // Limiter ce complément aux services identifiés, sans changer le pays des autres lignes.
        if (code.as_deref() == Some("US") || code.is_none() && groupe.is_some_and(|g| {
            let g = g.to_ascii_uppercase();
            let mut mots = g.split(|c: char| !c.is_ascii_alphabetic()).filter(|m| !m.is_empty());
            matches!(mots.next(), Some("ENGLISH" | "NA")) && matches!(mots.next(), Some("US" | "USA"))
        })) && let Some(us) = self.autres.get("US")
            && let Some(d) = sport_us(etiquette, groupe, &self.sans_refus, us)
        {
            return d;
        }
        // Une compétition américaine peut être retransmise par un service canadien.
        // Exiger le même sigle dans le groupe, ou le service sportif nommé en entier.
        if code.as_deref() == Some("US") && let Some(g) = groupe
            && let Some(ca) = self.autres.get("CA")
        {
            let mots = || g.split(|c: char| !c.is_alphanumeric());
            let canal = nom.split_once('|').and_then(|(ligue, canal)| {
                let sigle = ligue.trim();
                ((3..=5).contains(&sigle.len()) && sigle.chars().all(|c| c.is_ascii_uppercase())
                    && mots().any(|m| m.eq_ignore_ascii_case(sigle))).then_some(canal)
            }).or_else(|| {
                let (canal, titre) = nom.split_once(':')?;
                let reseau = canal.split_whitespace().next()?;
                (titre.trim_start().to_ascii_uppercase().starts_with("SPORTS|")
                    && g.to_ascii_uppercase().contains(&format!("{} SPORTS", reseau.to_ascii_uppercase())))
                    .then_some(canal)
            });
            if let Some(canal) = canal
                && let Some((id, statut)) = segment_numerote(canal, groupe, &self.sans_refus, &ca.noms)
                && let Cle::Nom(k) = cle(canal, &self.sans_refus)
                && self.autres.get("US").is_none_or(|us| !us.noms.contains_key(&k)
                    && segment_numerote(canal, groupe, &self.sans_refus, &us.noms).is_none())
            {
                return Decision { chaine: Some(id.clone()), statut: *statut, score: 1.0 };
            }
        }
        if (zone.is_none() || nom.split_whitespace().any(|m| m.eq_ignore_ascii_case("CANADA")))
            && code.as_deref() != Some("CA")
            && let Some((id, statut)) = self.origine_canadienne(nom, code.as_deref())
        {
            return Decision { chaine: Some(id.clone()), statut: *statut, score: 1.0 };
        }
        // Hors de toute liste nationale, deux éditions homonymes ne
        // peuvent être départagées par une simple mention de qualité.
        if code.is_none() && groupe.is_some_and(|g| !g.is_empty())
            && let Cle::Nom(k) = cle(nom, &self.regles)
            && self.noms.contains_key(&k)
            && self.autres.get("CA").is_some_and(|ca| ca.noms.contains_key(&k))
            && tvg_id.is_none_or(|t| t.is_empty() || !self.ids.contains_key(&t.to_lowercase()))
        {
            return Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 };
        }
        if let Some((code, p)) = code.and_then(|c| self.autres.get(&c).map(|p| (c, p))) {
            let k = cle(nom, &self.sans_refus);
            // Mentions entre le pays et le nom (« CA (FR) LCN », « CA-F | FOOD NETWORK ») ou après lui
            // (« FOX EAST », « W Network (FL) », « FX RAW [PRIME] ») : la clé sans elles, si une fiche la porte.
            let mut variantes = match &k {
                Cle::Nom(k) => variantes(nom, k),
                _ => Vec::new(),
            };
            // « HT| TELE KISKEYA » : « HT » n'est pas un préfixe commun (« HT Spor »), mais ici la ligne est d'Haïti.
            if code == "HT" && let Cle::Nom(k) = &k {
                variantes.extend(k.strip_prefix("HT").map(str::to_owned));
            }
            // Lettre technique isolée après le nom complet. E et W peuvent
            // signaler une édition régionale. Ne jamais retirer un numéro.
            if code == "US" && let Some((base, tag)) = nom.trim_end().strip_suffix(')').and_then(|n| n.rsplit_once(" ("))
                && tag.len() == 1 && tag.chars().all(|c| c.is_ascii_uppercase()) && !matches!(tag, "E" | "W")
                && let Cle::Nom(v) = cle(base, &self.sans_refus)
                && p.noms.contains_key(&v)
            {
                variantes.push(v);
            }
            let haut;
            let mention = if code == "CA" {
                haut = crate::nettoyage::simplifier(nom).replace("&AMP;", "&");
                self.variantes_canadiennes(&haut, p, &mut variantes)
            } else {
                None
            };
            let edition = match mention {
                Some("FR") => Some("FRANCAIS"),
                Some("EN") => Some("ANGLAIS"),
                _ => None,
            };
            let par_nom = edition.and_then(|langue| variantes.iter().find_map(|v| {
                let (parent, _) = p.noms.get(v)?;
                p.noms.get(&format!("{v}{langue}"))
                    .filter(|(id, _)| id.split_once('@').is_some_and(|(base, _)| base == parent))
            })).or_else(|| variantes.iter().find_map(|v| p.noms.get(v)))
                .or_else(|| canal_numerote(nom, groupe, &self.sans_refus, &p.noms))
                .or_else(|| self.pays_indique(mention?, &variantes))
                .or_else(|| (code == "CA" && matches!(mention, None | Some("EN" | "FR"))).then(|| {
                    variantes.iter().find_map(|v| self.repli_canadien(v, mention, groupe))
                })?)
                .or_else(|| match (code.as_str(), &k) {
                    ("CA", Cle::Nom(k)) if mention.is_none() => self.internationale(k, groupe?),
                    ("CAR", Cle::Nom(k)) if let Some(base) = k.strip_prefix("CA")
                        && nom.to_ascii_uppercase().contains(" CA ") => self.pays_indique("CAR", &[base.to_owned()]),
                    _ => None,
                });
            // La langue française seule ne tranche pas entre les versions
            // nord-américaines et françaises portant exactement le même nom.
            if mention == Some("FR") && variantes.iter().any(|v| self.noms.contains_key(v)
                && self.autres.get("US").is_some_and(|us| us.noms.contains_key(v)))
                && par_nom.is_none_or(|(id, _)| id.ends_with("Canada.ca"))
            {
                // Sauf vérifiée : l'Euronews ou le France 24 du Québec est celui de France.
                if let Some((id, _)) = variantes.iter().find_map(|v| self.noms.get(v))
                    && etrangeres::ETRANGERES.iter().any(|(p, l)| *p == "CA" && l.contains(&id.as_str()))
                {
                    return Decision { chaine: Some(id.clone()), statut: Statut::Auto, score: 1.0 };
                }
                return Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 };
            }
            if code == "US" {
                if let Some((id, statut)) = par_nom {
                    return stations::verifier(nom, p, id, *statut);
                }
                if let Some((i, sur)) = indicatif(nom)
                    && let Some((id, _)) = p.noms.get(&i)
                {
                    let statut = if sur { Statut::Auto } else { Statut::AVerifier };
                    return stations::verifier(nom, p, id, statut);
                }
            }
            // Caraïbes et Afrique : jamais la fiche de métropole.
            // « BE| WALLONIE : DISCOVERY » : la version belge à part est la flamande, réservée aux listes flamandes.
            let par_nom = par_nom.filter(|(id, _)| code != "BE" || version_flamande_admise(id, nom, groupe));
            if par_nom.is_none() && !["AF", "CAR"].contains(&code.as_str()) {
                // Les « aucune chaîne » de la table venaient de l'ancienne règle (préfixe refusé) : ignorés ici.
                let francaise = match noms_connus().get(nom.trim()) {
                    Some(Some(c)) => Some(c.clone()),
                    _ => match &k {
                        Cle::Nom(k) => self.noms.get(k).filter(|(_, s)| *s == Statut::Auto).map(|(c, _)| c.clone()),
                        _ => None,
                    },
                };
                // Une chaîne internationale d'un groupe flamand (Nickelodeon, Discovery…) est sa version
                // néerlandaise : jamais la française. Sans indice de langue : à vérifier.
                if let Some(c) = francaise.filter(|c| !self.abonnements.contains(c)) {
                    match langue(nom, groupe).or(if PAYS_FRANCOPHONES.contains(&code.as_str()) { None } else { Some(Langue::Autre) }) {
                        Some(Langue::Autre) => {}
                        Some(Langue::Francais) => return Decision { chaine: Some(c), statut: Statut::Auto, score: 1.0 },
                        // Mêmes programmes en Belgique et aucune homonyme néerlandaise (France 2, Mezzo) : la même chaîne.
                        None if self.unique_en_belgique(&code, &c, &k) => return Decision { chaine: Some(c), statut: Statut::Auto, score: 1.0 },
                        None => return Decision { chaine: Some(c), statut: Statut::AVerifier, score: 1.0 },
                    }
                }
            }
            // Limite : nom exact ou `tvg-id` seulement ; ressemblance et noms connus à ajouter si la mesure le demande.
            return match (par_nom, tvg_id.and_then(|t| p.ids.get(&t.trim().to_lowercase()))) {
                (Some((c, s)), _) => Decision { chaine: Some(c.clone()), statut: *s, score: 1.0 },
                (None, Some(c)) => Decision { chaine: Some(c.clone()), statut: Statut::AVerifier, score: 1.0 },
                // Chaîne américaine diffusée telle quelle au Canada, sans version canadienne (CNN) : l'américaine.
                (None, None) => match (code.as_str(), variantes.iter().find(|v| self.autres.get("US").is_some_and(|us| us.noms.contains_key(*v))), self.autres.get("US")) {
                    ("CA", _, Some(us)) if matches!(mention, None | Some("EN" | "FR" | "CITY" | "GLB"))
                        && let Some((c, s)) = americaine(nom, &variantes, us) => {
                        stations::verifier(nom, us, c, *s)
                    }
                    // Caraïbes anglophones : le câble reprend les chaînes américaines ; à vérifier sauf celles sans version locale.
                    ("CAR", Some(k), Some(us)) if let Some((c, s)) = us.noms.get(k) && !self.verifiee("CAR", k) => {
                        let reprise = AMERICAINES_AU_CANADA.contains(&c.as_str()) || etrangeres::LATINES.contains(&c.as_str());
                        // « CAR| DISCOVERY TURBO » : la version latine, sûre, passe avant l'américaine à vérifier.
                        let latine = self.autres.get("LAT").and_then(|l| l.noms.get(k)).filter(|(_, st)| !reprise && *st == Statut::Auto);
                        let (c, statut) = latine.map_or((c, if reprise { *s } else { Statut::AVerifier }), |(l, st)| (l, *st));
                        Decision { chaine: Some(c.clone()), statut, score: 1.0 }
                    }
                    _ => Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 },
                },
            };
        }
        let d = match noms_connus().get(nom.trim()) {
            Some(Some(c)) => Decision { chaine: Some(c.clone()), statut: Statut::Auto, score: 1.0 },
            Some(None) => return Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 },
            None => match canal_numerote(nom, groupe, &self.regles, &self.noms) {
                Some((c, s)) => Decision { chaine: Some(c.clone()), statut: *s, score: 1.0 },
                None => self.par_regles(nom, tvg_id, groupe),
            },
        };
        // Le groupe est un indice : un groupe d'un pays refusé rend le rattachement douteux.
        let groupe_etranger = groupe.is_some_and(|g| cle(g, &self.regles) == Cle::PaysRefuse);
        if d.statut == Statut::Auto && groupe_etranger {
            return Decision { statut: Statut::AVerifier, ..d };
        }
        d
    }

    /// Un groupe de langue peut diffuser une chaîne canadienne. Hors du Canada,
    /// exiger une clé entière et unique après retrait des balises géographiques.
    fn origine_canadienne(&self, nom: &str, code: Option<&str>) -> Option<&(String, Statut)> {
        let haut = nom.to_ascii_uppercase();
        let explicite = haut.split_whitespace().any(|m| m == "CANADA");
        let qualite = haut.ends_with("(1080P)") || haut.ends_with(" 4K") || haut.ends_with("/4K");
        if !explicite && haut.split_whitespace().any(|m| matches!(m, "EAST" | "WEST")) && code != Some("HK") {
            return None;
        }
        if !explicite && !qualite && code != Some("HK") {
            return None;
        }
        let ca = self.autres.get("CA")?;
        let balise = |s: &str| (2..=3).contains(&s.len()) && s.chars().all(|c| c.is_ascii_uppercase());
        let texte = haut.strip_prefix('[').and_then(|s| s.split_once(']'))
            .filter(|(tag, _)| balise(tag)).map_or(haut.as_str(), |(_, suite)| suite);
        let texte = texte.strip_suffix(']').and_then(|s| s.rsplit_once('['))
            .filter(|(_, tag)| balise(tag)).map_or(texte, |(base, _)| base);
        let texte = texte.strip_prefix("HK|").unwrap_or(texte).trim();
        let Cle::Nom(k) = cle(texte, &self.sans_refus) else { return None };
        for v in variantes(texte, &k) {
            let base = v.strip_suffix("CANADA").or_else(|| v.strip_suffix("CA")).unwrap_or(&v);
            let fiche = ca.noms.get(&v).or_else(|| ca.noms.get(base)).or_else(|| {
                qualite.then(|| ca.noms.get(&format!("{base}CANADA")).filter(|f| f.0.ends_with("4K.ca")))?
            });
            if let Some(f) = fiche && (explicite || base.len() >= 8 || f.0.ends_with("4K.ca"))
                && !self.noms.contains_key(&v)
                && !self.autres.iter().any(|(c, p)| c != "CA" && p.noms.contains_key(&v))
            {
                return Some(f);
            }
        }
        None
    }

    /// Le code final d'une équipe (LV, COL…) peut aussi désigner un pays.
    fn equipe_hockey(&self, nom: &str, groupe: &str) -> Option<&(String, Statut)> {
        let haut = groupe.to_ascii_uppercase();
        let ligues = || haut.split(|c: char| !c.is_alphanumeric());
        let amerique = haut.contains("HOCKEY LEAGUE");
        let junior = ligues().any(|m| matches!(m, "QMJHL" | "CHL" | "OHL" | "WHL"));
        let equipe = if amerique {
            nom.strip_prefix("[AM]").or_else(|| nom.strip_prefix("NA|"))?
        } else if junior || ligues().any(|m| m == "AHL") && nom.starts_with('[') {
            let (tag, suite) = nom.split_once([')', ']'])?;
            let tag = tag.strip_prefix(['(', '['])?;
            if !((junior && ligues().any(|m| m == tag))
                || (!junior && tag.len() == 2 && tag.chars().all(|c| c.is_ascii_uppercase()))) {
                return None;
            }
            suite
        } else {
            let suite = nom.strip_prefix("(AHL)").or_else(|| nom.strip_prefix("(AHL-TEAM)"))
                .or_else(|| nom.strip_prefix("AHL-TEAM|"))?;
            if !self.groupe_canadien(Some(groupe)) {
                return None;
            }
            suite
        };
        let equipe = equipe.trim();
        let sans_code = equipe.strip_suffix(']').and_then(|s| s.rsplit_once('['))
            .filter(|(_, c)| (2..=4).contains(&c.len()) && c.chars().all(|x| x.is_ascii_uppercase()))
            .map_or(equipe, |(e, _)| e);
        let Cle::Nom(k) = cle(sans_code, &self.sans_refus) else { return None };
        self.autres.get("CA")?.noms.get(&k)
            .filter(|(id, _)| (!junior && id.starts_with("AHLTV")) || ((amerique || junior) && id.starts_with("CHLTV")))
    }

    fn variantes_canadiennes<'a>(&self, haut: &'a str, p: &Pays, cles: &mut Vec<String>) -> Option<&'a str> {
        let (texte, mention) = libelle_canadien(haut);
        let texte = texte.strip_suffix("HD").filter(|base| base.len() >= 5).unwrap_or(texte);
        let texte = match texte.rsplit_once(" HD (") {
            Some((base, titre)) if titre.ends_with(" LEAGUE)") || titre.ends_with(" CUP)") => base,
            _ => texte,
        };
        if let Some((_, chaine)) = texte.split_once("24/7 ")
            && let Cle::Nom(k) = cle(&format!("CA | {chaine} 24/7"), &self.sans_refus)
            && p.noms.get(&k).is_some_and(|(id, _)| id.contains('@') && id.ends_with("247"))
        {
            cles.push(k);
        }
        // Un indice de copie ne remplace jamais un canal connu. En sport
        // seul un chiffre détaché après la qualité peut suivre le numéro.
        if let Some(base) = texte.strip_suffix(" (1)").filter(|_| mention == Some("FR"))
            && let Cle::Nom(k) = cle(base, &self.sans_refus)
            && p.noms.contains_key(&k) && !p.noms.keys().any(|v| v.strip_prefix(&k).is_some_and(|n| n.parse::<u32>().is_ok()))
        {
            cles.push(k);
        }
        if let Some((base, indice)) = texte.rsplit_once(" HD ")
            && indice.len() == 1 && indice.parse::<u8>().is_ok()
            && base.split_whitespace().any(|m| m == "SPORTS")
            && let Cle::Nom(k) = cle(base, &self.sans_refus)
            && !p.noms.contains_key(&format!("{k}{indice}"))
        {
            cles.push(k);
        }
        if texte == haut && !texte.contains(" 4K") {
            return mention;
        }
        let Cle::Nom(v) = cle(&format!("CA | {texte}"), &self.sans_refus) else { return mention };
        let formes = variantes(texte, &v);
        if texte.contains(" 4K") {
            for cle in &formes {
                let canadienne = format!("{cle}CANADA");
                if p.noms.get(&canadienne).is_some_and(|(id, _)| id.ends_with("4K.ca")) {
                    cles.insert(0, canadienne);
                }
            }
        }
        cles.extend(formes);
        if mention == Some("CITY") && let Some(ville) = v.strip_prefix("CITYNEWS") {
            cles.push(format!("CITYTV{ville}"));
        }
        if let Some((a, b)) = texte.split_once(' ') && a == b && a.len() >= 4 {
            cles.push(a.into());
        }
        if matches!(mention, Some("ASIAN" | "LATIN")) || texte.ends_with(" 4K") {
            cles.push(format!("{v}CANADA"));
        }
        if mention == Some("ASIAN") {
            // Ne compléter le nom du bouquet que pour une famille
            // déjà déclinée en plusieurs chaînes canadiennes.
            if let Some((reseau, _)) = texte.split_once(' ') {
                let debut = format!("ATN{reseau}");
                if p.noms.keys().filter(|k| k.starts_with(&debut)).take(2).count() == 2 {
                    cles.push(format!("ATN{v}"));
                }
            }
            if let Some(suite) = v.strip_prefix("CH").filter(|_| texte.starts_with("CH ")) {
                cles.push(format!("CHANNEL{suite}"));
            }
            if let Some(suite) = v.strip_prefix("CA").filter(|_| texte.starts_with("CA ")) {
                cles.push(suite.into());
            }
        }
        mention
    }

    /// Nom entier sans homonyme canadien. Une langue explicite peut
    /// distinguer un réseau américain de sa version française.
    fn repli_canadien(&self, k: &str, mention: Option<&str>, groupe: Option<&str>) -> Option<&(String, Statut)> {
        if mention == Some("FR") && (!k.ends_with("TV") || self.noms.contains_key(k)) {
            return None;
        }
        if let Some(base) = k.strip_suffix("FRANCE") {
            return self.noms.get(base).filter(|(id, _)| !self.abonnements.contains(id));
        }
        let k = k.strip_suffix("247").filter(|base| base.ends_with("NEWS")).unwrap_or(k);
        let us = self.autres.get("US")?;
        if groupe.is_some_and(|g| g.to_ascii_uppercase().contains("PLUTO")) && !k.ends_with("NEWS") {
            return None;
        }
        if let Some(f) = us.noms.get(k) {
            if let Some(ca) = self.autres.get("CA")?.noms.get(&format!("{k}CANADA"))
                && ca.0.ends_with("Canada.ca")
            {
                return Some(ca);
            }
            if mention == Some("EN") && k.len() >= 4 && self.noms.contains_key(k) && !k.contains(char::is_numeric) {
                return Some(f);
            }
        }
        if k.contains("SPORT") && k.ends_with(|c: char| c.is_ascii_digit())
            && groupe.is_some_and(|g| g.to_ascii_uppercase().contains("SPORT"))
        {
            let mut canaux = self.autres.values().filter_map(|p| p.noms.get(k));
            let fiche = canaux.next()?;
            return canaux.next().is_none().then_some(fiche);
        }
        if k.len() < 4 || k.contains(char::is_numeric) {
            return None;
        }
        let f = match (self.noms.get(k), us.noms.get(k)) {
            (Some(f), None) if !self.abonnements.contains(&f.0) => f,
            (None, Some(f)) if k.len() >= 6 => f,
            _ => return None,
        };
        // Une même marque de télévision internationale peut figurer dans
        // plusieurs pays. Refuser toute autre identité ou édition locale.
        fn marque(id: &str) -> &str {
            id.split('.').next().unwrap_or_default().trim_end_matches("Television")
        }
        let meme_marque = |autre: &(String, Statut)| k.ends_with("TV") && marque(&autre.0) == marque(&f.0);
        let reseau = k.strip_suffix("EAST").or_else(|| k.strip_suffix("WEST")).unwrap_or(k);
        self.autres.iter().all(|(code, p)| code == "US"
            || p.noms.get(k).or_else(|| p.noms.get(reseau)).is_none_or(meme_marque)).then_some(f)
    }

    /// Sans indication du pays d'origine, limiter la recherche aux groupes
    /// internationaux et aux clés entières, longues et uniques.
    fn internationale(&self, k: &str, groupe: &str) -> Option<&(String, Statut)> {
        if k.chars().count() < 5 || self.noms.contains_key(k)
            || !groupe.to_ascii_uppercase().split(|c: char| !c.is_alphanumeric())
                .any(|m| matches!(m, "FOREIGN" | "INTERNATIONAL" | "OTHER" | "OTHERS"))
        {
            return None;
        }
        let fiches = self.autres.values().filter_map(|p| Some((p, p.noms.get(k)?)));
        reseau_international(fiches, k.len() >= 6).filter(|f| !f.0.ends_with(".us"))
    }

    /// Le code entre parenthèses n'intervient qu'après les fiches canadiennes.
    fn pays_indique(&self, mention: &str, cles: &[String]) -> Option<&(String, Statut)> {
        let chercher = |code: &str| {
            let noms = match code {
                "FR" => &self.noms,
                _ => &self.autres.get(code)?.noms,
            };
            cles.iter().find_map(|k| {
                noms.get(k).or_else(|| match code {
                    "CAR" => noms.get(&format!("{k}TV")),
                    "PT" => noms.get(&format!("TV{}", k.strip_suffix("TV")?)),
                    _ => None,
                })
            })
        };
        match mention {
            "ASIAN" => match (chercher("IN"), chercher("PK")) {
                (Some(f), None) | (None, Some(f)) => Some(f),
                _ => None,
            },
            "LATIN" => {
                let candidats = ["PT", "BR", "ES", "MX", "CL"].into_iter().filter_map(|code| {
                    let p = self.autres.get(code)?;
                    chercher(code).or_else(|| cles.iter().find_map(|k| {
                        k.strip_suffix(code).and_then(|base| p.noms.get(base))
                            .or_else(|| p.noms.get(&format!("LAS{k}")))
                    })).map(|f| (p, f))
                });
                reseau_international(candidats, true)
            }
            "CARIB" => chercher("CAR"),
            // Une homonyme américaine (« CA FR┃ BET », BET France fermée en 2026) : pas de choix sûr.
            "FR" => chercher("FR").filter(|(id, _)| !self.abonnements.contains(id))
                .filter(|_| !self.autres.get("US").is_some_and(|us| cles.iter().any(|k| us.noms.contains_key(k)))),
            "PL" | "PK" | "IN" | "AR" | "GR" | "PT" | "IT" | "PH" | "RU" | "CAR" | "AF" => chercher(mention),
            _ => None,
        }
    }

    /// Groupe québécois (règle `groupes_canada`) ou dont le pays est le Canada.
    fn groupe_canadien(&self, groupe: Option<&str>) -> bool {
        let g = groupe.map(crate::nettoyage::simplifier).unwrap_or_default();
        self.regles.canada_groupes.iter().any(|m| g.contains(m.as_str())) || crate::rubrique::pays("", groupe, &self.regles).as_deref() == Some("CA")
    }

    fn par_regles(&self, nom: &str, tvg_id: Option<&str>, groupe: Option<&str>) -> Decision {
        let k = cle(nom, &self.regles);
        let par_nom = match &k {
            Cle::Nom(k) => self.noms.get(k).map(|(c, s)| Decision { chaine: Some(c.clone()), statut: *s, score: 1.0 }),
            _ => None,
        };
        // Seconde chance par nom exact uniquement. Conserver 4K (édition distincte)
        // et ne jamais confondre la mention 4K avec le numéro 4 par ressemblance.
        if par_nom.is_none() && let Cle::Nom(k) = &k {
            // Sans correspondance exacte, laisser les événements et les flux à leur rubrique.
            let r = &self.regles;
            let n = crate::nettoyage::simplifier(nom);
            let g = groupe.map(crate::nettoyage::simplifier).unwrap_or_default();
            if r.evenements_groupes.iter().chain(&r.flux_groupes).any(|m| g.contains(m.as_str()))
                || r.evenements_noms.iter().chain(&r.flux_noms).chain(&r.ignores_motifs).any(|m| n.contains(m.as_str()))
            {
                return Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 };
            }
            let sans_suffixe = k.trim_end_matches("RESOLUTIONEXCLUSIVE").trim_end_matches("EXCLUSIVE");
            let sans_suffixe = if sans_suffixe.ends_with("4K+") { &sans_suffixe[..sans_suffixe.len() - 1] } else { sans_suffixe };
            let sans_suffixe = sans_suffixe.strip_suffix("FULL").unwrap_or(sans_suffixe);
            let simple = sans_suffixe.strip_prefix("VIP").unwrap_or(sans_suffixe);
            if simple != k && let Some((c, _)) = self.noms.get(simple) {
                return Decision { chaine: Some(c.clone()), statut: Statut::AVerifier, score: 1.0 };
            }
            if simple.ends_with("4K") {
                return Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 };
            }
        }
        let par_id = tvg_id.and_then(|t| self.ids.get(&t.trim().to_lowercase()));
        match (par_id, par_nom) {
            // Le `tvg-id` et le nom désignent la même chaîne, ou le nom ne dit rien de contraire.
            (Some(c), Some(n)) if n.chaine.as_ref() == Some(c) => Decision { statut: Statut::Auto, ..n },
            // Un `tvg-id` seul ne vaut `Auto` que si le nom est vide : un nom inconnu (« TF1 BE ») le rend douteux.
            (Some(c), None) if k == Cle::Vide => Decision { chaine: Some(c.clone()), statut: Statut::Auto, score: 1.0 },
            // Indices contradictoires (souvent un `tvg-id` recopié) : le nom, plus précis, mais à vérifier.
            (Some(_), Some(n)) => Decision { statut: Statut::AVerifier, ..n },
            // Un identifiant de guide recopié ne suffit pas face à un autre nom explicite.
            (Some(c), None) if let Cle::Nom(k) = &k && k.len() >= 3 => {
                let chiffres = nombres(k);
                let compatible = self.cles_par_id.get(c).is_some_and(|cles| {
                    cles.iter().any(|alias| alias.len() >= 2 && k.contains(alias) && chiffres == nombres(alias))
                });
                if compatible {
                    Decision { chaine: Some(c.clone()), statut: Statut::AVerifier, score: 1.0 }
                } else {
                    Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 }
                }
            }
            (Some(c), None) => Decision { chaine: Some(c.clone()), statut: Statut::AVerifier, score: 1.0 },
            (None, Some(n)) => n,
            (None, None) => match &k {
                Cle::Nom(k) => self.approximatif(k),
                _ => Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 },
            },
        }
    }

    /// Ressemblance : nombres identiques exigés, seuil et écart avec le deuxième candidat.
    fn approximatif(&self, k: &str) -> Decision {
        // Bornes hautes du ratio (longueurs, puis octets communs sans ordre) : en dessous de
        // seuil − écart, un candidat ne change pas la décision, inutile de le calculer.
        let plancher = SEUIL_APPROX - ECART_APPROX;
        let ratio = |n: usize, c: &str| 2.0 * n as f64 / (c.len() + k.len()) as f64;
        let tries = octets_tries(k);
        let mut candidats: Vec<(f64, &String)> = self
            .par_nombres
            .get(&nombres(k))
            .into_iter()
            .flatten()
            .filter(|(c, _)| ratio(c.len().min(k.len()), c) >= plancher)
            .filter(|(c, t)| ratio(communs_sans_ordre(&tries, t), c) >= plancher)
            .map(|(c, _)| (ressemblance(k, c), c))
            .collect();
        candidats.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(a.1)));
        match candidats.as_slice() {
            [(s, c), reste @ ..] if *s >= SEUIL_APPROX && reste.first().is_none_or(|(s2, _)| s - s2 >= ECART_APPROX) => {
                // Un long suffixe commun (territoire, langue…) peut masquer deux marques distinctes.
                // Un « + » seul peut également désigner une autre chaîne.
                let suffixe = k.chars().rev().zip(c.chars().rev()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
                if k.replace('+', "") == c.replace('+', "")
                    || (suffixe >= 5 && suffixe < k.len().min(c.len())
                        && ressemblance(&k[..k.len() - suffixe], &c[..c.len() - suffixe]) < SEUIL_APPROX)
                {
                    return Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 };
                }
                Decision { chaine: Some(self.noms[*c].0.clone()), statut: Statut::AVerifier, score: *s }
            }
            _ => Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 },
        }
    }
}

/// Correction de l'utilisateur, réappliquée à chaque actualisation.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum Correction {
    /// Rattacher la variante à cette chaîne.
    Associer { chaine: String },
    /// Ne rattacher la variante à rien, même si l'association automatique le ferait.
    Dissocier,
    /// Masquer la variante.
    Ignorer,
}

/// Bilan d'association d'une source, sans adresse ni identifiant.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct Rapport {
    pub source: i64,
    pub nom_source: String,
    pub auto: u64,
    pub a_verifier: u64,
    pub manuelles: u64,
    pub non_associees: u64,
    pub ignorees: u64,
    /// Noms des chaînes visibles qui n'ont aucune variante dans cette source.
    pub chaines_sans_variante: Vec<String>,
}

impl Correction {
    fn type_et_valeur(&self) -> (&'static str, Option<&str>) {
        match self {
            Correction::Associer { chaine } => ("associer", Some(chaine)),
            Correction::Dissocier => ("dissocier", None),
            Correction::Ignorer => ("ignorer", None),
        }
    }
}

/// Enregistre une correction sur une variante (remplace la précédente) et l'applique à cette seule
/// variante : réassocier toute la source prendrait plusieurs secondes sur un gros catalogue.
pub fn corriger(base: &mut Base, source: i64, cle_stable: &str, c: Correction) -> Result<(), Erreur> {
    if let Correction::Associer { chaine } = &c {
        let existe: bool = base.cnx.query_row("SELECT EXISTS (SELECT 1 FROM chaine WHERE id = ?1 AND origine <> 'rubrique')", [chaine], |r| r.get(0))?;
        if !existe {
            return Err(Erreur::Dictionnaire(format!("{chaine} : chaîne inconnue")));
        }
    }
    let (genre, valeur) = c.type_et_valeur();
    let tx = base.cnx.transaction()?;
    tx.execute("DELETE FROM correction WHERE source = ?1 AND cle_stable = ?2", params![source, cle_stable])?;
    tx.execute(
        "INSERT INTO correction (source, cle_stable, type, valeur) VALUES (?1, ?2, ?3, ?4)",
        params![source, cle_stable, genre, valeur],
    )?;
    // Mêmes décisions que la boucle d'`associer_source`.
    let (statut, score) = match c {
        Correction::Associer { .. } => (Statut::Manuel, 1.0),
        Correction::Dissocier => (Statut::NonAssociee, 0.0),
        Correction::Ignorer => (Statut::Ignoree, 0.0),
    };
    tx.execute(
        "UPDATE variante SET chaine = ?3, statut = ?4, score = ?5, rubrique = NULL WHERE source = ?1 AND cle_stable = ?2",
        params![source, cle_stable, valeur, statut.as_str(), score],
    )?;
    tx.commit()?;
    Ok(())
}

/// Même chose que `corriger`, visée par l'identifiant de la variante (l'application ne voit pas la clé stable).
pub fn corriger_variante(base: &mut Base, variante: i64, c: Correction) -> Result<(), Erreur> {
    let (source, cle): (i64, String) = base
        .cnx
        .query_row("SELECT source, cle_stable FROM variante WHERE id = ?1", [variante], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| Erreur::Base(format!("variante {variante} inconnue")))?;
    corriger(base, source, &cle, c)
}

/// Ignore toutes les variantes d'un groupe de la source (`BE | …`) ; une correction de variante l'emporte.
pub fn ignorer_groupe(base: &mut Base, source: i64, groupe: &str) -> Result<(), Erreur> {
    let tx = base.cnx.transaction()?;
    tx.execute(
        "INSERT INTO correction (source, groupe, type) SELECT ?1, ?2, 'ignorer_groupe'
         WHERE NOT EXISTS (SELECT 1 FROM correction WHERE source = ?1 AND groupe = ?2)",
        params![source, groupe],
    )?;
    tx.execute(
        "UPDATE variante SET chaine = NULL, statut = 'ignoree', score = 0, rubrique = NULL WHERE source = ?1 AND groupe_brut = ?2
           AND cle_stable NOT IN (SELECT cle_stable FROM correction WHERE source = ?1 AND cle_stable IS NOT NULL)",
        params![source, groupe],
    )?;
    tx.commit()?;
    Ok(())
}

/// Associe toutes les variantes d'une source : corrections d'abord, puis décision automatique.
/// Les rubriques passent après toutes les chaînes du dictionnaire.
const ORDRE_RUBRIQUES: i64 = 1_000_000;

/// Variante lue avant décision, avec ce qui est enregistré (chaîne, statut, score, rubrique).
struct Ligne {
    id: i64,
    cle: String,
    nom: String,
    groupe: Option<String>,
    tvg: Option<String>,
    avant: (Option<String>, Option<String>, Option<f64>, Option<String>, Option<String>),
}

pub fn associer_source(base: &mut Base, source: i64) -> Result<Rapport, Erreur> {
    let a = Associateur::depuis_base(base)?;
    let mut groupes = a.regles.groupes_ignores.clone();
    let mut corrections: HashMap<String, (String, Option<String>)> = HashMap::new();
    {
        let mut req = base.cnx.prepare("SELECT cle_stable, groupe, type, valeur FROM correction WHERE source = ?1")?;
        let mut lignes = req.query([source])?;
        while let Some(l) = lignes.next()? {
            match (l.get::<_, Option<String>>(0)?, l.get::<_, Option<String>>(1)?) {
                (Some(cle), _) => {
                    corrections.insert(cle, (l.get(2)?, l.get(3)?));
                }
                (None, Some(g)) => {
                    groupes.insert(g);
                }
                _ => {}
            }
        }
    }
    // Lecture et décisions (plusieurs secondes) avant de prendre la base en écriture : les autres
    // écritures de l'app (favori, mesure) n'attendent que l'enregistrement du résultat.
    let (variantes, decisions) = {
        let mut req = base.cnx.prepare(
            "SELECT id, cle_stable, nom_brut, groupe_brut, tvg_id, chaine, statut, score, rubrique, pays FROM variante WHERE source = ?1",
        )?;
        let variantes: Vec<Ligne> = req
            .query_map([source], |r| {
                Ok(Ligne {
                    id: r.get(0)?,
                    cle: r.get(1)?,
                    nom: r.get(2)?,
                    groupe: r.get(3)?,
                    tvg: r.get(4)?,
                    avant: (r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?),
                })
            })?
            .collect::<Result<_, _>>()?;
        let classeur = Classeur::new(a.regles.clone());
        // Décisions sans écriture, réparties sur les cœurs du processeur (302 000 variantes,
        // ≈ 4 s sur un seul) ; même résultat, chaque variante est décidée seule.
        let decider = |l: &Ligne, deja: &mut HashMap<(String, Option<String>, Option<String>), Decision>| {
            let d = match corrections.get(&l.cle) {
                Some((t, Some(c))) if t == "associer" => Decision { chaine: Some(c.clone()), statut: Statut::Manuel, score: 1.0 },
                Some((t, _)) if t == "dissocier" => Decision { chaine: None, statut: Statut::NonAssociee, score: 0.0 },
                Some((t, _)) if t == "ignorer" => Decision { chaine: None, statut: Statut::Ignoree, score: 0.0 },
                _ if l.groupe.as_ref().is_some_and(|g| groupes.contains(g)) => Decision { chaine: None, statut: Statut::Ignoree, score: 0.0 },
                _ => deja
                    .entry((l.nom.clone(), l.tvg.clone(), l.groupe.clone()))
                    .or_insert_with_key(|(n, t, g)| a.decider(n, t.as_deref(), g.as_deref()))
                    .clone(),
            };
            // Un flux non reconnu reste visible dans sa rubrique (« Autre FR »…), jamais rattaché à une chaîne.
            let rubrique = (d.statut == Statut::NonAssociee).then(|| classeur.classer(&l.nom, l.groupe.as_deref())).flatten();
            let pays = d.chaine.as_deref().and_then(|c| a.pays_de_diffusion(c, &l.nom, l.groupe.as_deref()));
            (d, rubrique, pays)
        };
        let fils = std::thread::available_parallelism().map_or(1, |n| n.get());
        let decisions: Vec<_> = std::thread::scope(|portee| {
            let morceaux: Vec<_> = variantes
                .chunks(variantes.len().div_ceil(fils).max(1))
                .map(|m| {
                    portee.spawn(|| {
                        let mut deja = HashMap::new();
                        m.iter().map(|l| decider(l, &mut deja)).collect::<Vec<_>>()
                    })
                })
                .collect();
            morceaux.into_iter().flat_map(|f| f.join().expect("décision interrompue")).collect()
        });
        (variantes, decisions)
    };
    let tx = base.cnx.transaction()?;
    {
        // Ligne corrigée à la main pendant le calcul : elle a changé, la décision ne s'applique plus.
        let mut ecrire = tx.prepare(
            "UPDATE variante SET chaine = ?2, statut = ?3, score = ?4, rubrique = ?5, pays = ?8 WHERE id = ?1 AND chaine IS ?6 AND statut IS ?7",
        )?;
        let mut ligne = tx.prepare(
            "INSERT INTO chaine (id, nom, categorie, visible, ordre, origine) VALUES (?1, ?2, ?3, 1, ?4, 'rubrique')
             ON CONFLICT (id) DO UPDATE SET nom = excluded.nom, categorie = excluded.categorie, ordre = excluded.ordre
               WHERE nom <> excluded.nom OR categorie IS NOT excluded.categorie OR ordre IS NOT excluded.ordre",
        )?;
        // Premier import : presque tout change. Mettre les index à jour ligne par ligne coûtait ≈ 10 s
        // sur 302 000 variantes ; on les reconstruit d'un coup à la fin.
        let a_changer = variantes.iter().zip(&decisions).filter(|(l, (d, ..))| l.avant.1.as_deref() != Some(d.statut.as_str()) || l.avant.0 != d.chaine).count();
        let reconstruire = a_changer > 10_000;
        if reconstruire {
            tx.execute_batch("DROP INDEX IF EXISTS variante_chaine; DROP INDEX IF EXISTS variante_rubrique;")?;
        }
        let mut favori_suit = tx.prepare("INSERT OR IGNORE INTO favori (chaine) SELECT ?2 WHERE EXISTS (SELECT 1 FROM favori WHERE chaine = ?1)")?;
        let mut rubriques_vues = std::collections::HashSet::new();
        for (l, (d, rubrique, pays)) in variantes.iter().zip(decisions) {
            if let Some(r) = &rubrique
                && rubriques_vues.insert(r.id.clone())
            {
                ligne.execute(params![r.id, r.nom, r.categorie, ORDRE_RUBRIQUES + r.ordre])?;
            }
            let apres = (d.chaine, Some(d.statut.as_str().to_owned()), Some(d.score), rubrique.map(|r| r.id), pays);
            // Une actualisation garde la plupart des décisions : on n'écrit que ce qui change.
            if apres != l.avant {
                // Reconnu depuis, ou rangé ailleurs : l'étoile de l'ancienne ligne passe à la nouvelle.
                if let (Some(ancienne), Some(nouvelle)) = (&l.avant.3, apres.0.as_ref().or(apres.3.as_ref()))
                    && ancienne != nouvelle
                {
                    favori_suit.execute([ancienne, nouvelle])?;
                }
                ecrire.execute(params![l.id, apres.0, apres.1, apres.2, apres.3, l.avant.0, l.avant.1, apres.4])?;
            }
        }
        if reconstruire {
            tx.execute_batch(
                "CREATE INDEX variante_chaine ON variante(chaine); CREATE INDEX variante_rubrique ON variante(rubrique);",
            )?;
        }
    }
    // Lignes de rubrique devenues vides (flux reconnus depuis, ou disparus). Celles que l'utilisateur a
    // masquées ou modifiées restent, invisibles : le flux qui revient retrouve ses choix.
    tx.execute(
        "DELETE FROM chaine WHERE origine = 'rubrique' AND NOT EXISTS (SELECT 1 FROM variante v WHERE v.rubrique = chaine.id)
           AND visible = 1 AND nom_perso IS NULL AND categorie_perso IS NULL AND rang IS NULL
           AND NOT EXISTS (SELECT 1 FROM preference p WHERE p.chaine = chaine.id)",
        [],
    )?;
    tx.execute("DELETE FROM reglage WHERE cle = 'reclasser:' || ?1", [source])?;
    tx.commit()?;
    rapport(base, source)
}

/// Dictionnaires mis à jour avec l'app : range de nouveau, sans réseau, les listes qui ne l'ont pas été depuis.
/// Renvoie le nombre de listes concernées.
pub fn reclasser(base: &mut Base) -> Result<u32, Erreur> {
    let ids: Vec<i64> = base
        .cnx
        .prepare("SELECT s.id FROM source s JOIN reglage r ON r.cle = 'reclasser:' || s.id ORDER BY s.id")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for id in &ids {
        associer_source(base, *id)?;
    }
    Ok(ids.len() as u32)
}

pub fn rapport(base: &Base, source: i64) -> Result<Rapport, Erreur> {
    let nom_source: String = base.cnx.query_row("SELECT nom FROM source WHERE id = ?1", [source], |r| r.get(0))?;
    let mut r = Rapport { source, nom_source, ..Rapport::default() };
    let mut req = base.cnx.prepare("SELECT statut, COUNT(*) FROM variante WHERE source = ?1 GROUP BY statut")?;
    let mut lignes = req.query([source])?;
    while let Some(l) = lignes.next()? {
        let n = l.get::<_, i64>(1)? as u64;
        match l.get::<_, String>(0)?.as_str() {
            "auto" => r.auto = n,
            "a_verifier" => r.a_verifier = n,
            "manuel" => r.manuelles = n,
            "ignoree" => r.ignorees = n,
            _ => r.non_associees += n,
        }
    }
    let mut req = base.cnx.prepare(
        "SELECT nom FROM chaine WHERE visible = 1 AND origine <> 'rubrique'
           AND id NOT IN (SELECT chaine FROM variante WHERE source = ?1 AND chaine IS NOT NULL)
         ORDER BY numero IS NULL, numero, nom",
    )?;
    r.chaines_sans_variante = req.query_map([source], |l| l.get(0))?.collect::<Result<_, _>>()?;
    Ok(r)
}

/// Corrections au format préconfiguration : associations manuelles en alias, groupes ignorés en règle.
/// Un nom qui désignerait déjà une autre chaîne, ou que le format refuse, n'est pas exporté.
pub fn exporter_corrections(base: &Base) -> Result<String, Erreur> {
    let a = Associateur::depuis_base(base)?;
    let mut req = base.cnx.prepare(
        "SELECT c.valeur, v.nom_brut FROM correction c JOIN variante v ON v.source = c.source AND v.cle_stable = c.cle_stable
         WHERE c.type = 'associer' ORDER BY c.valeur, v.nom_brut",
    )?;
    let paires: Vec<(String, String)> = req.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let mut chaines: Vec<(String, Vec<String>)> = Vec::new();
    let mut cles_vues = HashMap::new();
    for (chaine, nom) in paires {
        let Cle::Nom(k) = cle(&nom, &a.regles) else { continue };
        let ailleurs = a.noms.get(&k).is_some_and(|(c, _)| *c != chaine);
        let interdit = crate::dictionnaire::suspect(&nom);
        if ailleurs || interdit || cles_vues.insert(k, chaine.clone()).is_some() {
            continue;
        }
        match chaines.last_mut() {
            Some((c, l)) if *c == chaine => l.push(nom),
            _ => chaines.push((chaine, vec![nom])),
        }
    }
    let groupes: Vec<String> =
        base.cnx.prepare("SELECT DISTINCT groupe FROM correction WHERE type = 'ignorer_groupe' ORDER BY groupe")?.query_map([], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
    let groupes: Vec<String> = groupes.into_iter().filter(|g| !crate::dictionnaire::suspect(g)).collect();
    let json = serde_json::json!({
        "format": "dictionnaire-chaines",
        "version": 1,
        "nom": "Mes corrections",
        "regles": { "groupes_ignores": groupes },
        "chaines": chaines.into_iter().map(|(id, alias)| serde_json::json!({ "id": id, "alias": alias })).collect::<Vec<_>>(),
    });
    let texte = serde_json::to_string_pretty(&json).map_err(|e| Erreur::Dictionnaire(e.to_string()))?;
    crate::dictionnaire::lire(&texte)?; // l'export doit toujours pouvoir être réimporté
    Ok(texte)
}

const SEUIL_APPROX: f64 = 0.88;
const ECART_APPROX: f64 = 0.05;

/// Indicatif d'une station américaine dans un nom (« CBS 18 (WECP-LD) Panama City », « KTLA 5 ») :
/// 3 ou 4 lettres commençant par K ou W. Sûr (`true`) entre parenthèses ou suivi de -TV, -DT, -LD, -CD ;
/// seulement probable (`false`) quand il est juste suivi d'un numéro de canal.
fn indicatif(nom: &str) -> Option<(String, bool)> {
    let haut = nom.to_uppercase();
    let mots: Vec<(usize, &str)> = haut.match_indices(|c: char| c.is_ascii_alphanumeric()).fold(Vec::new(), |mut v: Vec<(usize, &str)>, (i, _)| {
        match v.last_mut() {
            Some((d, m)) if *d + m.len() == i => *m = &haut[*d..i + 1],
            _ => v.push((i, &haut[i..i + 1])),
        }
        v
    });
    let forme = |m: &str| (3..=4).contains(&m.len()) && m.starts_with(['K', 'W']) && m.chars().all(|c| c.is_ascii_uppercase());
    mots.iter().enumerate().find_map(|(n, &(d, m))| {
        if !forme(m) {
            return None;
        }
        let suivant = mots.get(n + 1);
        let entre = suivant.map(|&(ds, _)| &haut[d + m.len()..ds]).unwrap_or(&haut[d + m.len()..]);
        let parenthese = haut[..d].trim_end().ends_with('(') && entre.trim_start().starts_with([')', '-']);
        let suffixe = entre == "-" && suivant.is_some_and(|&(_, s)| {
            ["TV", "DT", "LD", "CD"].contains(&s.trim_end_matches(|c: char| c.is_ascii_digit()))
        });
        // « KTLA 5 » : seulement en tête du nom (« NFL … WEEK 12 » n'est pas la station WEEK).
        let en_tete = mots[..n].iter().all(|&(_, m)| ["US", "USA"].contains(&m));
        let numero = en_tete && entre.trim().is_empty() && suivant.is_some_and(|&(_, s)| s.chars().all(|c| c.is_ascii_digit()));
        (parenthese || suffixe || numero).then(|| (m.to_owned(), parenthese || suffixe))
    })
}

/// Clé telle quelle, puis sans une mention de tête (`MENTIONS_ETRANGERES`) puis de fin (`MENTIONS_FINALES`),
/// chacune seulement si elle est un mot à part du nom (« CA-F | FOOD » mais pas « FX »).
fn variantes(nom: &str, k: &str) -> Vec<String> {
    let mots = crate::nettoyage::simplifier(nom);
    let mots: Vec<&str> = mots.split(|c: char| !c.is_alphanumeric()).collect();
    let mut v = vec![k.to_owned()];
    v.extend(MENTIONS_ETRANGERES.iter().filter(|m| mots.contains(m)).filter_map(|m| k.strip_prefix(m)).map(str::to_owned));
    let finales: Vec<String> = v
        .iter()
        .flat_map(|x| MENTIONS_FINALES.iter().filter(|m| mots.contains(m)).filter_map(move |m| x.strip_suffix(m)))
        .map(str::to_owned)
        .collect();
    v.extend(finales);
    v.retain(|x| !x.is_empty());
    v
}

/// « ##### MOVIES ##### », « ✦●✦ USA| ESPN PLUS ✦●✦ ».
pub(crate) fn titre_de_rubrique(nom: &str) -> bool {
    let nom = nom.trim();
    // « HR| -- FILMSKI -- » : le titre vient après l'étiquette de pays.
    let titre = nom.rsplit(['|', ':']).next().unwrap_or(nom).trim();
    nom.starts_with("##") && nom.ends_with("##")
        || titre.len() > 6 && titre.starts_with("-- ") && titre.ends_with(" --")
        || ["✦●✦", "✦ ✦", "☰☰☰", "▀▄", "=====", "-----", "*****"].iter().any(|m| nom.contains(m))
}

/// Le groupe annonce les États-Unis en tête (« US| … », « AM | USA | … », « ENGLISH US | … »).
fn groupe_americain(groupe: &str) -> bool {
    let g = groupe.to_ascii_uppercase();
    matches!(g.split(|c: char| !c.is_ascii_alphabetic()).filter(|m| !m.is_empty())
        .find(|m| !matches!(*m, "ENGLISH" | "NA" | "VIP" | "AM")), Some("US" | "USA"))
}

/// « AT&T: HBO », « SP - MSG 2 », « US Latin Universo », « CNN [USA] » dans un groupe américain :
/// la plateforme ou le rayon, pas un pays (« AT » n'est pas l'Autriche). Le nom devient « US| HBO ».
fn sans_plateforme(nom: &str, groupe: Option<&str>) -> Option<String> {
    let groupe = groupe.filter(|g| groupe_americain(g))?;
    let sans = |n: &str, p: &str| -> Option<String> {
        n.get(..p.len()).filter(|d| d.eq_ignore_ascii_case(p)).map(|_| n[p.len()..].trim_start().to_owned())
    };
    let nom = nom.trim();
    if let Some(reste) = ["[USA]", "[PRIME]", "[TUBI]", "[ROKU]", "[PLEAX]"].iter().find_map(|e| nom.strip_suffix(e)) {
        return Some(format!("US| {reste}"));
    }
    let reste = ["AT&T", "TV", "TUBI", "SP", "KIDS", "LAT", "LATINO", "RK", "PX", "US-P"].iter()
        .find_map(|p| sans(nom, p)?.strip_prefix([':', '|', '-', '┃', '★']).map(str::to_owned))
        .or_else(|| {
            let (nom, etiquete) = match sans(nom, "(SP2) ") { Some(n) => (n, true), None => (nom.to_owned(), false) };
            let n = sans(&nom, "US ").or_else(|| sans(&nom, "(US) "))?;
            // Le rayon répété dans le nom : seulement si le groupe est bien ce rayon.
            let rayon = ["LATIN ", "ASIAN "].iter()
                .filter(|r| groupe.to_ascii_uppercase().contains(r.trim_end())).find_map(|r| sans(&n, r));
            let langue = ["(RK)", "(PX)", "(TUBI)", "(TB)", "(PRIME)", "(FAITH)", "(SPANISH)", "(HINDI)"].iter()
                .find_map(|e| sans(rayon.as_deref().unwrap_or(&n), e));
            langue.or(rayon).or(etiquete.then_some(n))
        })?;
    (!reste.trim().is_empty()).then(|| format!("US| {}", reste.trim()))
}

/// Mentions de fin propres aux listes étrangères : édition côte Est/Ouest d'un réseau sans fiche distincte, étiquettes de fournisseur « (FL) », « RAW », « [PRIME] ».
const MENTIONS_FINALES: &[&str] = &["EAST", "WEST", "FL", "PRIME", "RAW"];

/// Mentions de langue ou d'offre glissées entre le pays et le nom (« CA (FR) LCN », « CAFR - UNIS TV »).
const MENTIONS_ETRANGERES: &[&str] = &[
    "CAFR", "FR", "EN", "F", "PRIME", "VIP", "USA", "IN", "HINDI", "TAMIL", "TELUGU", "MALAYALAM", "MARATHI", "GUJARATI", "PUNJABI", "BANGLA", "KANNADA", "ENGLISH", "URDU", "DSTV", "IZ", "IZZI",
];

/// En l'absence de fiche canadienne, exiger un réseau repris tel quel ou
/// une station identifiée par son indicatif officiel, jamais une ressemblance.
fn americaine<'a>(nom: &str, cles: &[String], us: &'a Pays) -> Option<&'a (String, Statut)> {
    for k in cles {
        let k = k.strip_suffix("CANADA").unwrap_or(k);
        if let Some(marque) = k.strip_suffix("MOVIES").filter(|m| m.len() >= 5)
            && let Some(f) = us.noms.get(&format!("{marque}MOVIENETWORK"))
        {
            return Some(f);
        }
        if k.len() >= 4 && k.starts_with(['W', 'K']) && k.is_ascii() {
            let (indicatif, reseau) = k.split_at(4);
            if let Some(f) = us.noms.get(indicatif)
                && f.0.starts_with(indicatif)
                && (reseau.is_empty() || us.noms.iter().any(|(alias, station)| {
                    station.0 == f.0 && alias.starts_with(reseau) && alias.contains(indicatif)
                }))
            {
                return Some(f);
            }
        }
        if let Some(fiche) = us.noms.get(k)
            && (AMERICAINES_AU_CANADA.contains(&fiche.0.as_str())
                || ["TheWeatherChannel.us", "BigTenNetwork.us", "ParamountNetwork.us"].contains(&fiche.0.as_str()))
        {
            return Some(fiche);
        }
    }
    let haut = nom.to_ascii_uppercase();
    let mut mots = haut.split(|c: char| !c.is_alphanumeric()).filter(|m| !m.is_empty() && *m != "CA");
    let premier = mots.next()?;
    // Indicatif sans le W/K initial, numéro et initiales de la ville.
    // Les trois doivent être présents ensemble dans un alias de station.
    if us.noms.contains_key(premier) && let Some(service) = mots.clone().next()
        && service.len() > 3 && service.is_ascii() && service[3..].parse::<u16>().is_ok()
        && let Some(ville) = mots.clone().nth(1)
    {
        let mut stations = ["K", "W"].into_iter().filter_map(|initiale| {
            let code = format!("{initiale}{}", &service[..3]);
            let f = us.noms.get(&code)?;
            let cle = format!("{initiale}{service}{ville}");
            (us.stations_abregees.get(&cle) == Some(&f.0)).then_some(f)
        });
        let f = stations.next()?;
        return stations.next().is_none().then_some(f);
    }
    let code = match indicatif(nom) {
        Some((i, true)) => i,
        _ if premier.len() == 4 && premier.starts_with(['K', 'W']) => premier.to_owned(),
        _ => return None,
    };
    let fiche = us.noms.get(&code)?;
    let station = fiche.0.strip_suffix(".us")?.strip_prefix(&code)?;
    if !matches!(station, "" | "TV" | "LD" | "DT" | "CD") {
        return None;
    }
    // Une ville contradictoire invalide même un indicatif entre parenthèses.
    if let Some((_, fin)) = haut.split_once(&format!("({code})")) {
        let ville: String = fin.split_whitespace().filter(|m| !matches!(*m, "HD" | "(FL)")).collect();
        if !ville.is_empty() && us.noms.iter().any(|(k, f)| f.0 == fiche.0 && k.starts_with(&code) && k.len() > code.len() + 2)
            && !us.noms.iter().any(|(k, f)| f.0 == fiche.0 && k.ends_with(&ville)) {
            return None;
        }
    }
    if premier == code {
        let ville: String = mots.filter(|m| !m.chars().all(|c| c.is_ascii_digit()) && *m != "HD").collect();
        if ville.is_empty() || !us.noms.iter().any(|(k, f)| f.0 == fiche.0 && k.ends_with(&ville)) {
            return None;
        }
    }
    Some(fiche)
}

/// Chaînes américaines reçues au Canada sans version canadienne (liste des services non canadiens du CRTC).
/// Une marque qui a sa version canadienne (HGTV, History, Nickelodeon…) est dans `canada.json`, pas ici.
const AMERICAINES_AU_CANADA: &[&str] = &["CNN.us", "CNNInternational.us", "HLN.us", "CNBC.us", "FoxNews.us", "MSNBC.us", "AandE.us",
    "AMC.us", "TCM.us", "TLC.us", "BET.us", "GameShowNetwork.us", "GolfChannel.us", "NFLNetwork.us", "MLBNetwork.us", "WGNTV.us",
    "AmericanHeroesChannel.us", "ABC.us", "CBS.us", "NBC.us", "FOX.us", "PBS.us", "NHLNetwork.us", "beINSportsXtra.us", "BBCWorldNews.us", "BloombergTelevision.us"];
const PAYS_FRANCOPHONES: &[&str] = &["BE", "CH", "LU"];

/// Chaînes belges dont la version flamande a ses propres programmes ; en Wallonie, c'est la version française.
const VERSIONS_FLAMANDES: &[&str] = &["Nickelodeon.be", "DisneyChannel.be", "DiscoveryChannel.be", "ComedyCentral.be", "NGC.be", "MTV.be", "MTV.nl",
    "NickJr.nl", "Boomerang.nl", "Cartoonito.nl", "BabyTV.nl", "BBCEntertainment.nl", "EEntertainment.nl"];

fn version_flamande_admise(id: &str, nom: &str, groupe: Option<&str>) -> bool {
    !VERSIONS_FLAMANDES.contains(&id) || matches!(langue(nom, groupe), Some(Langue::Autre))
}

/// Bouquets français à abonnement (france.json).
const BOUQUETS_ABONNEMENT: &[&str] = &["canalplus", "bein-sports", "eurosport", "rmc-sport", "dazn", "ligue1plus"];

enum Langue {
    Francais,
    /// Néerlandais, allemand ou italien : la version locale d'une chaîne internationale.
    Autre,
}

/// Langue d'une ligne d'un autre pays d'après les mots du nom et du groupe (« WALLONIË », « VLAANDEREN »,
/// « SCHWEIZ », « (DE) »). Un indice d'une autre langue l'emporte : dans le doute, pas de rattachement.
fn langue(nom: &str, groupe: Option<&str>) -> Option<Langue> {
    const NL: &[&str] = &["VL", "VLAANDEREN", "VLAAMS", "FLAMAND", "TELENET", "NL", "NEDERLAND", "DUTCH", "BELGIE", "ALGEMEEN", "KINDEREN", "BELGISCH",
        "DE", "DEUTSCH", "SCHWEIZ", "IT", "ITALIANO", "SVIZZERA"];
    const FR: &[&str] = &["WALLONIE", "WALLON", "WL", "WA", "FR", "FRENCH", "BELGIQUE", "FRANCAIS", "FRANCAISE", "SUISSE", "ROMANDIE", "SUISSES", "QUEBEC"];
    // Le nom d'abord : « NICKELODEON (Wa) » est francophone même dans un groupe « KINDEREN ».
    [nom, groupe.unwrap_or("")].into_iter().find_map(|t| {
        let texte = crate::nettoyage::simplifier(t);
        let mots: Vec<&str> = texte.split(|c: char| !c.is_alphanumeric()).collect();
        if mots.iter().any(|m| NL.contains(m)) {
            Some(Langue::Autre)
        } else if mots.iter().any(|m| FR.contains(m)) {
            Some(Langue::Francais)
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a() -> Associateur {
        Associateur::depuis_base(&Base::en_memoire().unwrap()).unwrap()
    }

    fn d(nom: &str, tvg: Option<&str>, groupe: Option<&str>) -> (Option<String>, Statut) {
        let d = a().decider(nom, tvg, groupe);
        (d.chaine, d.statut)
    }

    fn ok(c: &str, s: Statut) -> (Option<String>, Statut) {
        (Some(c.into()), s)
    }

    #[test]
    fn chaines_des_pays_voisins() {
        let a = a();
        for (nom, groupe, id) in [
            ("Jawy ★ Al Hayat HD", "AR ❖ JAWWY STC HD", "AlHayat.eg"),
            ("[TAM] COLORS UHD", "[IN] TAMIL", "ColorsTamil.in"),
            ("GR: MAGENTA SPORT 1 HD", "GR SPORT - AΘΛHTIKA", "CosmoteSport1.gr"),
            ("BANGLA ▎ATN BANGLA", "ASIA ▎BANGLA", "ATNBangla.bd"),
            ("Per- Ayeneh TV", "AS- IRAN", "AyenehTV.ir"),
            ("RU| Beeline| Чижик", "|RU| ✪ RUSSIAN BEELINE", "Chizhik.ru"),
            ("|SP| ARENA SPORT 10 ᵁᴴᴰ HR", "|EX|  ✪  SPORT", "ArenaSport10.hr"),
            ("ARENA SPORT 5 HD (HR)", "EU | EXYU | SPORTSKI KANALI", "ArenaSport5.hr"),
            ("|EXYU| ARENA SPORT 10 HD |HR|", "EXYU| SPORTSKI", "ArenaSport10.hr"),
            ("|SPORTS| DD SPORTS", "ASIA| SPORTS", "DDSports.in"),
            ("SRI - VASANTHAM TV", "|AS| SRILANKA", "VasanthamTV.lk"),
            ("BH: KANAL 6", "BH BOSNIA AND HERZEGOVINA", "Kanal6.ba"),
            ("|HE| HOT KIDS", "|ISL| ✪ HEBREW", "HotKids.il"),
            // Bouquet français d'un opérateur : ses chaînes africaines y sont annoncées « FR ».
            ("(FR) (M) 2STV", "SK: France", "2STV.af"),
            // Liste africaine : l'édition africaine, jamais la chaîne de métropole.
            ("C+: MANGAS", "AFR| CANAL+ VIP HD/4K", "MangasAfrique.af"),
            ("HT: TELE KISKEYA ᴴᴰ", "CR| HAITI", "TeleKiskeya.ht"),
            ("UKR | 5 CHANEL", "INT | Russia", "5Kanal.ua"),
            // Rayon qui mêle le monde entier : le pays est dans la ligne, ou le nom n'a qu'un porteur.
            ("|8ᴋ| BLUE SPORT 1 |CH|", "UHD CHANNELS ●", "blueSport1.ch"),
            ("WC┃ FOX CRICKET HD", "WORLD CRICKET", "FoxCricket.au"),
            // Étiquettes propres à une liste.
            ("TG┃ RTJVA", "AFR┃ TOGO", "RTJVA.af"),
            ("|LUX| RTL ZWEE", "EU| LËTZEBUERG", "RTLZwee.lu"),
            ("VTM GO+┃ VTM GOLD FHD", "BE┃ VTM GO+ LIVE", "VTMGold.be"),
            ("beIN MAX 1 (G) - SD", "SPORTS | beIN MAX", "beINSportsMAX1.ar"),
            // Une seule fiche, dans son pays, pour une chaîne arabe : les listes « AR » la retrouvent.
            ("AR| THMANYAH 1 HD", "BEE| THMANYAH", "Thmanyah1.sa"),
            ("AR ▎MBC MASR 2 FHD", "US ▎ARABIC -6", "MBCMasr2.eg"),
            // « HR » et « BR » sont ici deux chaînes, pas la Croatie ni le Brésil.
            ("DE| HR HD", "DE| REGIONAL", "hrfernsehen.de"),
            ("DE| BR HD", "DE| REGIONAL", "BRFernsehen.de"),
            // Chaînes suisses et africaines longtemps cachées dans les listes françaises.
            ("|FR| RTS UN HD", "FR| GENERAL", "RTSUn.ch"),
            ("FR - TVM3 FHD", "FR| MUSIQUE", "TVM3.ch"),
            ("|HE| CH 12 FHD", "|ISL| ✪ HEBREW", "Keshet12.il"),
            ("|EXYU| PINK", "EXYU| SRBIJA", "Pink.exyu"),
            ("8 Канал HD BY", "|RU|  ✪ BELARUS", "8Kanal.by"),
            ("|LBN| ONE", "|AR| ✪ LEBANON", "OneTV.lb"),
            ("EG - AL AOULA HD", "AR | EGYPT", "AlOula.eg"),
            ("DZ ★ AL HAYAT TV", "AR ❖ ALGERIA", "ElHayatAlgerie.ar"),
            // Fiche partagée par plusieurs pays : l'un d'eux est de la liste, quel que soit celui qui est lu en premier.
            ("TH: NHK WORLD JAPAN", "TH THAILAND", "NHKWorldJapan.jp"),
            ("IN ★ DW NEWS HD", "IN ❖ INDIA", "DWEnglish.uk"),
        ] {
            let d = a.decider(nom, None, Some(groupe));
            assert_eq!((d.chaine.as_deref(), d.statut), (Some(id), Statut::Auto), "{nom} / {groupe}");
        }
        for (nom, groupe) in [
            // Homonymes d'une autre région, étiquette d'un pays étranger, Antilles, autre signal.
            ("RTV 7 [LAT]", "LATINO | GENERAL"),
            ("UK: Arsenal", "UK ❖ EPL"),
            ("FR-CAR| MANGAS", "EU | FRANCE DOM TOM"),
            ("GR - ODYSSEY", "|GR| Γενικά"),
            ("SY - FREE TV", "|AR| ARABIC KIDS"),
        ] {
            assert_eq!(a.decider(nom, None, Some(groupe)).chaine, None, "{nom} / {groupe}");
        }
    }

    #[test]
    fn canaux_sportifs_americains() {
        let a = a();
        let mut erreurs = Vec::new();
        for (nom, id) in [
            ("(FLSP 993) | Finale : A @ B (18:00)", "FloSports993.us"),
            ("(FLSP 993) | Finale", "FloSports993.us"),
            ("US (Flo 993) | Finale", "FloSports993.us"),
            ("MILB 95", "MiLBTV95.us"),
            ("BTN+ 46 HD (D)", "B1GPlus46.us"),
            ("US (BTN+ 046) | Finale", "B1GPlus46.us"),
            ("(Apple) (MLS) 046 |", "MLSSeasonPass46.us"),
            ("Finale @ 18:00 :Disney+ USA  10", "DisneyPlusUSA10.us"),
            (":Disney+ USA  170", "DisneyPlusUSA170.us"),
            (":Flo College  97", "FloCollege97.us"),
            ("Fite TV 11 SD (D)", "TrillerTV11.us"),
            ("Dirtvision 07:", "DIRTVision7.us"),
            (":Paramount+  44", "ParamountPlusSport44.us"),
            (":FOX ONE  38", "FOXOne38.us"),
            ("Flo Racing 15 :", "FloRacing15.us"),
        ] {
            let d = a.decider(nom, None, Some("US | Sports PPV"));
            if (d.chaine, d.statut) != ok(id, Statut::Auto) {
                erreurs.push(nom);
            }
        }
        for groupe in ["ENGLISH US | Sports", "|NA| USA Sports"] {
            let d = a.decider("MILB 95", None, Some(groupe));
            assert_eq!(d.chaine.as_deref(), Some("MiLBTV95.us"), "{groupe}");
        }
        assert!(erreurs.is_empty(), "{erreurs:?}");
        for nom in ["Disney", "Teletoon", ":Paramount+ 44", "Paramount+ Series 44",
                    "Disney+ USA 10", "Disney+ USA 10 : Série", "HBO Max Originals 1",
                    "Peacock Series 1", "Apple TV+ Series 1", "MILB 99999"] {
            let d = a.decider(nom, None, Some("US | Series"));
            assert_ne!(d.statut, Statut::Auto, "{nom}");
        }
    }

    #[test]
    fn anciens_reseaux_et_marques() {
        let a = a();
        let local = |nom| a.decider(nom, None, Some("US | Local"));
        for (nom, id) in [
            ("ABC 10 (WPLG) Miami", "WPLG.us"),
            ("CBS 7 (WSPA)", "WSPATV.us"),
            ("CBS 42 (WIAT)", "WIAT.us"),
            ("CBS 12 (WJTV)", "WJTV.us"),
            ("CW 69 (WUPA)", "WUPA.us"),
            ("CBS 5 (WTVH)", "WTVH.us"),
            ("PBS (WSRE)", "WSRE.us"),
            ("CBS 46 WANF", "WANF.us"),
            ("CBS 46 WGCL Atlanta", "WANF.us"),
            ("CBS 13 (KRQE)", "KRQE.us"),
            ("FOX 11 (WVAH)", "WVAHTV.us"),
            ("Fox 10 Xtra Phoenix", "KUTP.us"),
            ("CBS 9 (KCAL)", "KCALTV.us"),
            ("CBS (WLNY)", "WLNYTV.us"),
            ("CW 69 Atlanta", "WUPA.us"),
            ("CW 44 St. Petersburg", "WTOG.us"),
            ("CW 58 Nashville", "WNAB.us"),
            ("CW 57 Philadelphia", "WPSG.us"),
        ] {
            let d = local(nom);
            assert_eq!((d.chaine, d.statut), ok(id, Statut::Auto), "{nom}");
        }
        // Seule la réutilisation sur le même indicatif rend l'ancien nom ambigu.
        for (nom, id) in [("FOX 44 (WEVV)", "WEVVTV.us"), ("CBS 7 (WBBJ)", "WBBJTV.us")] {
            let d = local(nom);
            assert_eq!((d.chaine, d.statut), ok(id, Statut::AVerifier), "{nom}");
        }
        for nom in ["CBS 2 (WLNY)", "CBS (WANF-LD)", "FOX 10 (KUTP)", "ABC 10.2 (WPLG)", "CBS (KRQE-DT2)", "CBS 2 (KCAL)"] {
            assert_eq!(local(nom).chaine, None, "{nom}");
        }
    }

    #[test]
    fn plusieurs_reseaux_dans_un_nom() {
        let a = a();
        for (nom, id) in [
            ("NBC (KSTS) Telemundo", "KSTS.us"),
            ("US: NBC (KUAN) TELEMUNDO", "KUANLD.us"),
            ("Telemundo (KSTS) NBC", "KSTS.us"),
            ("MeTV (KCRA) NBC", "KCRATV.us"),
        ] {
            let d = a.decider(nom, None, Some("US | Local"));
            assert_eq!((d.chaine, d.statut), ok(id, Statut::Auto), "{nom}");
        }
        assert_eq!(a.decider("NBC (KSTS-DT2) Telemundo", None, Some("US")).chaine, None);
    }

    #[test]
    fn etiquettes_d_operateur_a_l_etranger() {
        let a = a();
        let c = |n: &str, g: &str| a.decider(n, None, Some(g)).chaine;
        for (nom, groupe, id) in [
            ("MEO: HOLLYWOOD ᴿᴬᵂ", "PT| MEO ᴿᴬᵂ", "Hollywood.pt"),
            ("M+| FDF ᴿᴬᵂ", "ES| MOVISTAR ᴿᴬᵂ", "FDF.es"),
            ("DE: |MAGENTA| RED BULL TV", "DE MAGENTA TV", "RedBullTV.de"),
            ("DISNEY CHANNEL RAW [PLAY+]", "AUSTRIA | CANAL+ ONLINE", "DisneyChannel.at"),
            ("PRIME: BR FERNSEHEN NORD ᴿᴬᵂ", "DE| PRIME ᴿᴬᵂ", "BRFernsehen.de@Nord"),
            ("[ENG] TLC UHD", "[IN] ENGLISH", "TLC.in"),
            ("|TAMIL| RAJ MUSIX", "ASIA| TAMIL", "RajMusix.in"),
            ("Marathi- Sony", "AS- IN MARATHI", "SonyMarathi.in"),
            ("|MARATHI| STAR PRAVAH HD", "ASIA| MARATHI", "StarPravah.in"),
            ("OSN: ONE ᴿᴬᵂ", "AR| OSN PLATINUM ᴿᴬᵂ", "OSNOne.ar"),
            ("JO - ROYA HD", "AR | JORDAN", "Roya.ar"),
            ("BEIN SPORTS 2 EN 4K", "|AR| BEIN SPORTS 4K", "beINSportsEN2.ar"),
            ("BEIN SPORTS 2 FR 4K", "|AR| BEIN SPORTS 4K", "beINSportsFR2.ar"),
            ("STC: AL ARABIYA ʰᵉᵛᶜ", "AR| STC EXCLUSIVE ʰᵉᵛᶜ", "AlArabiya.ar"),
            ("(AR) Claro VOLVER", "Argentina", "Volver.arg"),
            // « HR » est la Hesse, pas la Croatie.
            ("DE- hr-fernsehen SD", "EU- DE SD LOWQ", "hrfernsehen.de"),
            ("PRIME: HR-FERNSEHEN ᴿᴬᵂ", "DE| PRIME ᴿᴬᵂ", "hrfernsehen.de"),
            // Noms anglais des pays, étiquettes de service, YuppTV, Bangladesh et Inde.
            ("[M+] AXN HD", "INT | Spain", "AXN.es"),
            ("ES TI| La 1 HD", "INT | Spain", "La1.es"),
            ("ES (AV) CANAL SUR 2", "EU- ES AVATEL", "CanalSur2.es"),
            ("YP: 9XM ᴿᴬᵂ", "ASIA| YUPP TV PREMIUM ᴿᴬᵂ", "9XM.in"),
            ("BAN: NEWS 24 FHD", "ASIA| BANGLADESH", "News24.bd"),
            ("BD| ZEE BANGLA HD", "AS |  BANGLADESH", "ZeeBangla.in"),
            // Chaînes étrangères vérifiées, Music Choice au Royaume-Uni, ViX en Espagne, numéros de Sky Sports+.
            ("NL - ZDF HD", "EU | NL | FHD", "ZDF.de"),
            ("ES| EURONEWS ᴿᴬᵂ", "ES| SPAIN VIP ᴿᴬᵂ", "Euronews.fr"),
            ("VIX  Bandamax", "|ES| ✪ VIX|TUDN", "Bandamax.mx"),
            ("UK - MC-RAP", "|UK| MUSIC", "MusicChoiceVideoRap.us"),
            ("UK: RAP - DIRECT ᴴᴰ", "UK| MC VIDEO ᴴᴰ", "MusicChoiceVideoRap.us"),
            ("SKY SPORTS+ 13:", "UK ▎SKY SPORTS+", "SkySportsPlus13.uk"),
            // Amérique latine : pays après la zone, chaîne régionale ou étrangère vérifiée, homonymes d'un voisin.
            ("LAT - CANAL 10", "|AM| URUGUAY", "Canal10.uy"),
            ("Discovery HD", "|LAT|  ✪ COLOMBIA", "DiscoveryChannel.lat"),
            ("AME 47 [DO]", "LATINO | R. DOMINICANA", "AME47.do"),
            ("CAR - AWE | ᴴᴰ", "|LAT|  ✪ CARRIBEAN", "AWE.us"),
            ("MX: NU 9 VE HD", "MX MEXICAN", "Nu9ve.mx"),
            // Afrique : étiquettes de pays et de bouquet, pays ajouté au nom, SS pour SuperSport.
            ("|SN| ASFIYAHI TV", "AF| SENEGAL", "AsfiyahiTV.af"),
            ("NG - SS BLITZ FHD", "AF | NIGERIA", "SuperSportBlitz.za"),
            ("GHANA - GTV SD", "AF | AFRICA", "GTVGhana.af"),
            ("|SO| UNIVERSAL TV", "AF| SOMALIA", "UniversalSomalia.af"),
            // Mexique : la station de la ville d'abord, puis la fiche nationale. CNN Chile seulement au Chili.
            ("(MX) (IZ) Canal 6 (Tampico)", "Latin", "MultimediosTampico.mx"),
            ("(MX) (IZ) Once TV (Celaya)", "Latin", "CanalOnce.mx"),
            ("|CHILE| CNN", "AM| CHILE", "CNNChile.cl"),
            ("MX - CNN HD", "AM | MEXICO", "CNN.us"),
            // Colors décliné par langue : l'édition du rayon, dès qu'elle a sa fiche.
            ("|KANNADA| COLORS HD", "ASIA| KANNADA", "ColorsKannada.in"),
            // Pays nouveaux : le code reste un mot du nom quand il n'est pas une étiquette (« BBC One NI », « ME Sat »).
            ("KZ| BALAPAN", "KZ| KAZAKHSTAN", "Balapan.kz"),
            ("ME SAT HD ◉", "AR ❖ CHRISTIAN", "MeSat.ar"),
            ("MALAYALAM| ASIANET ME", "ASIA | MALAYALAM", "AsianetMiddleEast.in"),
            ("VEN: ANTV", "VN VENEZUELA", "ANTV.ve"),
            // Code maison, étiquette d'opérateur ou de sous-titres, chaîne régionale d'ex-Yougoslavie.
            ("[CR] HRT 2", "[CR] CROATIA", "HRT2.hr"),
            ("YES SPORT 1 [IS]", "ISRAEL | YES BOXES", "YesSport1.il"),
            ("(PL) (MG) TVN24", "EU- PL Magenta", "TVN24.pl"),
            ("(ES) (VF) Cuatro", "INT | Spain", "Cuatro.es"),
            // Chaînes d'un pays voisin et noms à « TV » près.
            ("AT| PRO SIEBEN HD", "AT| AUSTRIA VIP", "ProSieben.de"),
            ("|MT| RAI 1 HD", "EU| MALTA", "Rai1.it"),
            ("SK - CANAL+ SPORT 2 FHD", "EU | SLOVAKIA", "CanalPlusSport2.cz"),
            ("PK| STAR SPORTS 1 FHD", "AS | PAKISTAN", "StarSports1.in"),
            ("|TN| HANNIBAL", "ARAB| TUNISIA", "HannibalTV.ar"),
            ("SA: beIN SP⚽RTS 2 ᴿᴬᵂ", "AR| BEIN SPORTS SA ⚽", "beINSports2.ar"),
            ("GR | NOVA SPORT 3 HD", "INT | Greece", "NovaSports3.gr"),
            ("SLO ★ BOOMERANG", "EXYU ❖ SLOVENIA", "Boomerang.exyu"),
            ("SAF - AZAM | SPORTS 1 HD", "AF | SOUTH AFRICA", "AzamSports1.af"),
            ("SAF - AZAM | NTV KENYA SD", "AF | SOUTH AFRICA", "NTVKenya.af"),
            ("MTV [MULTI-SUB] [FL]", "SCA | FINLAND", "MTV.fi"),
            ("DO| Vallevision", "AM | DOMINICAN REP", "Vallevision.do"),
            ("SOMALIA ★ UNIVERSAL TV", "AF ❖ SOMALIA", "UniversalSomalia.af"),
            // « Multimedios » est la mexicaine, sauf au Costa Rica.
            ("[LAT] MULTIMEDIOS", "[LAT] LATINO", "Multimedios.mx"),
            ("|VIA |BUNDESLIGA 01:", "NL| VIAPLAY", "ViaplayBundesliga1.nl"),
        ] {
            assert_eq!(c(nom, groupe).as_deref(), Some(id), "{nom}");
        }
        for (nom, groupe) in [
            ("[F1] SKY SPORTS FORMULA 1 HD IT", "[UK] FORMULA 1 + MOTO GP"),
            ("CA: FUBO PPV SPORTS ᵁᴴᴰ ³⁸⁴⁰ᴾ", "CA| SPORTS"),
            // Homonymes : la chaîne d'un voisin, ou un nom partagé par plusieurs pays.
            ("PE ▎VTV", "PE ❖ PERU"),
            ("LATIN ★ CANAL 5", "LAT ❖ KIDS"),
            ("CO| CANAL 3 HD", "AM | COLOMBIA"),
            ("|GUATEMALA| RETRO TV", "AM| GUATEMALA"),
            ("AR: BEIN SPORTS (BILBAO)", "AR SPORT"),
            ("M+| AXN (VALENCIA)", "INT | Spain"),
            ("AR| AL THANYA", "AR| ALGERIA"),
            // Une étiquette inconnue dans un rayon mondial est une plateforme.
            ("PRIME: CBS NEWS LOS ANGELES", "WORLD 4K"),
            ("CH| AL HAYAT", "AR | Food Music & West Asia"),
        ] {
            assert_eq!(c(nom, groupe), None, "{nom}");
        }
    }

    #[test]
    fn dernier_recours_dans_un_groupe_americain() {
        let a = a();
        let id = |n: &str, g: &str| a.decider(n, None, Some(g)).chaine;
        let est = |n: &str, g: &str, c: &str| assert_eq!(id(n, g).as_deref(), Some(c), "{n}");
        est("US - PARAMOUNT 05 : LECCE VS ATALANTA – 1:20 PM ET", "AM | USA | PARAMOUNT", "ParamountPlusSport5.us");
        est("US - BTN+ 10 HD : PENN @ #10 UCLA – 9:50 PM ET", "AM | USA | BTN+", "B1GPlus10.us");
        est("US| TRILLER TV [BG] 02 [EMAAR Super Cup]", "AM | USA TRILLER TV", "TrillerTV2.us");
        est("BOSTON BRUINS [TEAM]", "ENGLISH US | NHL", "NHLBostonBruins.us");
        est("AUSTIN| UNIMÁS 31 KTFO-CD [TX]", "ENGLISH US | LATIN UNIMAS", "KTFOCD.us");
        est("(US) (RK) Sky News", "VIP US- ROKU", "SkyNews.uk");
        est("CBC 16:", "VIP US- CBC SPORTS", "CBCSports16.ca");
        est("USA PBS Kids (WKPC)", "|US| ✪ LOCAL - PBS", "PBSKids.us");
        // Étiquette d'un autre pays, titre de rubrique, État, liste non américaine : jamais la chaîne américaine.
        for (n, g) in [("AR (TO) MTV", "US | Entertainment"), ("✦●✦USA| ESPN PLUS ✦●✦", "AM | USA ESPN PLUS"),
            ("HI (D) ᴿᴬᵂ", "US| NBC ᴴᴰ/ᴿᴬᵂ ⁶⁰ᶠᵖˢ"), ("(US) (RK) Sky News", "")] {
            assert_eq!(id(n, g).filter(|c| c.ends_with(".us") || g.is_empty()), None, "{n}");
        }
    }

    #[test]
    fn chaine_mexicaine_repetee_par_ville() {
        for (nom, groupe, id) in [
            ("(MX) (IZ) CANAL 5 (Tampico)", "Latin", "Canal5.mx"),
            ("VIP: CANAL 5 (CIUDAD JUAREZ)", "MX| MEXICO ⱽᴵᴾ", "Canal5.mx"),
            ("MXC| AZTECA UNO (ZAPOPAN)", "LAT| MEXICO VIP", "AztecaUno.mx"),
            ("MX: AZTECA 7 OPC 4 SD", "MX MEXICAN", "Azteca7.mx"),
            ("(MX) (IZ) CBS 8 de San Diego HD (Tijuana)", "Latin", "KFMBTV.us"),
        ] {
            assert_eq!(d(nom, None, Some(groupe)), ok(id, Statut::Auto), "{nom}");
        }
        // Un nom inconnu reste inconnu, et la règle ne sort pas des listes mexicaines.
        assert_eq!(d("(MX) (IZ) XYZZY (Altamira)", None, Some("Latin")).0, None);
        assert_ne!(d("CANAL 5 (Tampico)", None, Some("ES| ESPAÑA")).0.as_deref(), Some("Canal5.mx"));
    }

    #[test]
    fn plateforme_dans_un_groupe_americain() {
        let a = a();
        for (nom, groupe, id) in [
            ("AT&T: HBO EAST ᴿᴬᵂ", "US| AT&T ᴿᴬᵂ", "HBO.us@East"),
            ("AT&T: AMC ᴿᴬᵂ", "US| AT&T ᴿᴬᵂ", "AMC.us"),
            ("TV: ESPN ᴿᴬᵂ", "US| TV ᴿᴬᵂ", "ESPN.us"),
            ("TUBI: BOUNCE TV", "US| TUBI", "BounceTV.us"),
            ("SP - MSG 2 HD", "|NA| USA SPORTS", "MSG2.us"),
            ("KIDS - NICKTOONS HD", "|NA| USA KIDS", "Nicktoons.us"),
            ("LAT - VIX DEPORTES 10 HD", "AM | USA | DEPORTES", "ViXPremiumDeportes10.us"),
            ("US Latin Universo", "US | Latin", "NBCUniverso.us"),
            ("US (RK) CBS Sports Golazo Network", "US | Entertainment", "CBSSportsGolazoNetwork.us"),
            ("(SP2) US SPECTRUM NEWS - AUSTIN", "US | Spectrum", "SpectrumNewsAustin.us"),
            ("CNN HD [USA]", "ENGLISH US | NEWS NET", "CNN.us"),
            ("US| BTN+ 001 [Ice Hockey (W): Union College at W. Michigan]", "US | BTN+", "B1GPlus1.us"),
            ("(US) (RK) Haunt TV", "VIP US- ROKU", "HauntTV.us"),
            ("(US) (PX) FailArmy", "VIP US- PLEAX", "FailArmy.us"),
            ("US (TUBI) FilmRise Black TV", "VIP US- TUBI", "FilmRiseBlackTV.us"),
            ("RK: BET X TYLER PERRY COMEDY ᴿᴬᵂ", "US| ROKU ᴿᴬᵂ ⁶⁰ᶠᵖˢ", "BETTylerPerryComedy.us"),
            ("ION PLUS [PRIME]", "ENGLISH US | PRIME", "IONPlus.us"),
            ("ALIEN NATION BY DUST RAW [TUBI]", "ENGLISH US | TUBI RAW", "AlienNationbyDUST.us"),
            ("USA┃ ABC 7 | WASHINGTON | WJLA", "USA┃ ABC NETWORK", "WJLATV.us"),
            ("US| TELEMUNDO 39 (KGKC) KANSAS CITY", "US| TELEMUNDO NETWORK", "KGKCLD.us"),
            ("USA - FLO 10: THE RUMBLE", "|NA| USA FLO", "FloSports10.us"),
            // État, indicatif et réseau concordants : la ville annoncée est celle du relais.
            ("AR KATV ABC 7 A3 HD HOUSTON ᶜᶦᵗʸ ᴿᴬᵂ", "US| TV ᶜᶦᵗʸ ᴿᴬᵂ ⁶⁰ᶠᵖˢ", "KATV.us"),
            ("CA KGO ABC 7 A3 HD SAN FRANCISCO ᶜᶦᵗʸ ᴿᴬᵂ", "US| TV ᶜᶦᵗʸ ᴿᴬᵂ ⁶⁰ᶠᵖˢ", "KGOTV.us"),
            ("CA: LOS ANGELES: UNIVISION 34 KMEX ᴿᴬᵂ", "US| LATIN UNIVISION ᴿᴬᵂ ⁶⁰ᶠᵖˢ", "KMEXDT.us"),
            ("US NBC 3 (WLBT) Jackson", "US | NBC", "WLBT.us"),
        ] {
            let d = a.decider(nom, None, Some(groupe));
            assert_eq!((d.chaine.as_deref(), d.statut), (Some(id), Statut::Auto), "{nom}");
        }
        assert_eq!(a.decider("LAT - ESPN 2 HD", None, Some("AM | USA | DEPORTES")).chaine.as_deref(), Some("ESPN2.lat"));
        assert_eq!(a.decider("#### USA MOVIES #####", None, Some("US| MOVIES")).chaine, None);
        // Réseau contradictoire, sous-canal ou groupe d'un autre pays : pas la station.
        for (nom, groupe) in [
            ("AR KATV CBS 7 A3 HD HOUSTON", "US| TV"),
            ("CA: LOS ANGELES: UNIVISION 34.2 KMEX", "US| LATIN UNIVISION"),
            ("CA: KGO ABC 7", "CANADA"),
            ("USA┃ CBS 7 | LITTLE ROCK | KATV", "USA┃ CBS NETWORK"),
            ("USA┃ ABC 8 | LITTLE ROCK | KATV-DT2", "USA┃ ABC NETWORK"),
        ] {
            let d = a.decider(nom, None, Some(groupe));
            assert!(d.statut != Statut::Auto || !["KATV.us", "KMEXDT.us", "KGOTV.us"].contains(&d.chaine.as_deref().unwrap()), "{nom}");
        }
        // Hors d'un groupe américain, « AT » et « SP » restent des codes de pays.
        for (nom, groupe) in [("AT: HBO", "AUSTRIA"), ("SP - ESPN", "SPAIN"), ("SPORT 1", "US| SPORTS")] {
            assert_ne!(a.decider(nom, None, Some(groupe)).chaine.as_deref(), Some("HBO.us"), "{nom}");
            assert_ne!(a.decider(nom, None, Some(groupe)).chaine.as_deref(), Some("ESPN.us"), "{nom}");
        }
    }

    #[test]
    fn reseau_et_sous_canal_americain() {
        let a = a();
        for (nom, id) in [
            ("MeTV 3 (KCRA) Sacramento", Some("MeTV.us")),
            ("MeTV (WBNS)", Some("MeTV.us")),
            ("Start TV HD (KCBS)", Some("StartTV.us")),
            ("True Crime Network HD (WTSP)", None),
            // Réseau secondaire d'une station : sa propre fiche.
            ("CW 13 (WBKO)", Some("WBKO-CW.us")),
            ("MY 17 (KTMF-DT2)", Some("KTMF-MY.us")),
            ("NBC 9 (KBMT)", Some("KBMT-NBC.us")),
            ("CBS (WBBJ-D3)", Some("WBBJ-CBS.us")),
            ("KCRA-LD2", None),
            ("MeTV KCRA-DT2", Some("MeTV.us")),
            ("NBC 3.2 (KCRA)", None),
            ("NBC 3.1 (KCRA)", Some("KCRATV.us")),
            ("MeTV (KYAZ) Houston", Some("KYAZ.us")),
            ("MeTV Plus (KHTV)", Some("KHTVCD.us")),
            ("TV27 (WRDQ)", Some("WRDQ.us")),
            ("ABC (KTMF)", Some("KTMF.us")),
            ("Telemundo 11 KFFX Pendleton", Some("KFFX-TELEMUNDO.us")),
            ("CW 8 Missoula", Some("KPAX-CW.us")),
            ("FOX WEVV2 Owensboro", Some("WEVV-FOX.us")),
            ("Telemundo 24 Chico-Redding", Some("KNVN-TELEMUNDO.us")),
        ] {
            let d = a.decider(nom, None, Some("US | Local"));
            assert_eq!(d.chaine.as_deref(), id, "{nom}");
            if id.is_some() {
                assert_eq!(d.statut, Statut::Auto, "{nom}");
            }
        }
        let d = a.decider("CA | CW 13 (WBKO)", None, Some("CA | Local"));
        assert_eq!(d.chaine, None);
    }

    #[test]
    fn canal_numerote_avec_programme() {
        let a = a();
        let decider = |nom| a.decider(nom, None, Some("CA | Sports PPV"));
        for (nom, id) in [
            ("CA (SN+ 006) | Équipe A @ Équipe B (2026-12-21 18:00)", "SportsnetPlus6.ca"),
            ("SN+ 001 [Magazine du soir]", "SportsnetPlus1.ca"),
            ("DAZN 49 HD (D): Finale", "DAZN49.ca"),
            ("CBC 5: Sports | Patinage", "CBCSports5.ca"),
            ("Finale @ 18:00 :Sportsnet+ 03", "SportsnetPlus3.ca"),
        ] {
            let d = decider(nom);
            assert_eq!((d.chaine, d.statut), ok(id, Statut::Auto), "{nom}");
        }
        let local = a.decider("US: FOX 2 HD [SAN FRANCISCO]", None, Some("US| FOX HD"));
        let bet = a.decider("CA FR┃ BET", None, Some("CA FR┃ CINEMA"));
        assert_ne!(bet.chaine.as_deref(), Some("BET.fr"));
        assert_ne!(local.chaine.as_deref(), Some("FoxSports2.us"));
        for nom in ["EVENT 006 | Finale", "SN+ 99999 | Finale", "SN+ 0067X | Finale", "CPAC 1 | Débat", "SN+ 006 Autre chaîne"] {
            assert_ne!(decider(nom).statut, Statut::Auto, "{nom}");
        }
    }

    #[test]
    fn sports_canadiens_en_fin_de_titre() {
        let a = a();
        for (nom, groupe, id) in [
            ("Next | Finale | CA: DAZN PPV 7", "CA PPV", "DAZN7.ca"),
            ("Ended | Finale | CA: Canada West PPV 2", "CA PPV", "CanadaWestTV2.ca"),
            ("NFL | TSN 3", "US | NFL", "TSN3.ca"),
            ("CBC 4: Sports| Finale", "US CBC Sports", "CBCSports4.ca"),
        ] {
            let d = a.decider(nom, None, Some(groupe));
            assert_eq!((d.chaine, d.statut), ok(id, Statut::Auto), "{nom}");
        }
        assert_ne!(a.decider("Film | TSN 3", None, Some("US Films")).statut, Statut::Auto);
    }

    #[test]
    fn attente_avant_canal() {
        let a = a();
        let choisir = |nom| a.decider(nom, None, Some("CA | Sports"));
        let d = choisir("- NO EVENT STREAMING - | HD | CA: SPORTSNET PPV 1");
        assert_eq!((d.chaine, d.statut), ok("SportsnetPPV1.ca", Statut::Auto));
        for nom in ["NO EVENT STREAMING NOW", "NO EVENT STREAMING | 1", "NO EVENT STREAMING | CBC"] {
            assert_ne!(choisir(nom).statut, Statut::Auto);
        }
    }

    #[test]
    fn passe_deux_mentions() {
        let a = a();
        for (nom, id) in [
            ("CA EN: CBC Reginaᴴᴰ", "CBC.ca@Regina"),
            ("CA: EW CBC Vancouver HD(R)", "CBC.ca@Vancouver"),
            ("CA (FR) LCN (R) HD²", "LCN.ca"),
            ("CA (FR) LCN HD [back-up]", "LCN.ca"),
            ("CA (FR) ICI Télé Ontario Source HD", "ICITele.ca@Ontario"),
            ("CA TSN4 HD Blackout 2", "TSN4.ca"),
            ("CA (PA) ATN Punjabi 5", "ATNPunjabi5.ca"),
            ("CA (TA) Tamil Vision TV (D)", "TamilVisionTV.ca"),
            ("CA| (HI) Aapka Colors FHD", "ATNColors.ca"),
            ("CA Sportsnet Ontario HD (Premier League)", "SportsnetOntario.ca"),
            ("CA Liste 24/7 CityNews HD", "Citytv.ca@CityNews247"),
            ("CA TSN 4K WEST", "TSN4K.ca"),
        ] {
            let d = a.decider(nom, None, Some("CA"));
            assert_eq!((d.chaine, d.statut), ok(id, Statut::Auto), "{nom}");
        }
        let ancien = a.decider("|CA-FR| Moi&amp;Cie HD", None, Some("Canada"));
        assert_eq!((ancien.chaine, ancien.statut), ok("MoiCie.ca", Statut::Auto));
        for nom in ["CA Disney", "CA Teletoon", "CA TSN4 Blackout autre", "CA TSN4 HD 5"] {
            assert_ne!(a.decider(nom, None, Some("CA")).statut, Statut::Auto, "{nom}");
        }
    }

    #[test]
    fn mentions_canadiennes() {
        let a = a();
        for (nom, groupe, id) in [
            ("CAFR - RDS HD", "NA Canada FR", "RDS.ca"),
            ("CA (CITY) Citytv Calgary", "CA", "Citytv.ca@Calgary"),
            ("CA (ZH) Fairchild Television West", "CA", "FairchildTV.ca"),
            ("CA[FR] RDS (LQ) (R)", "CA", "RDS.ca"),
            ("CA-DAZN 49 HD (D)", "AM Canada", "DAZN49.ca"),
            ("CA (Asian) ATN LIFE", "CA", "ATNLife.ca"),
            ("CA (GR) Odyssey", "CA", "Odyssey.ca"),
            ("ICI RDI [CAFR]", "Canada", "ICIRDI.ca"),
        ] {
            let d = a.decider(nom, None, Some(groupe));
            assert_eq!((d.chaine, d.statut), ok(id, Statut::Auto), "{nom}");
        }
    }

    #[test]
    fn equipes_de_hockey() {
        let a = a();
        for (nom, groupe, id) in [
            ("NA| Barrie Colts", "Canada Hockey League", "CHLTVBarrieColts.ca"),
            ("[VA] Colorado Eagles", "[CA] AHL", "AHLTVColoradoEagles.ca"),
            ("(QMJHL) Québec Remparts [QR]", "CA QMJHL Event", "CHLTVQuebecRemparts.ca"),
            ("AHL-TEAM| Colorado Eagles [COL]", "Canada AHL TEAM", "AHLTVColoradoEagles.ca"),
            ("(AHL) Lehigh Valley Phantoms [LV]", "CA", "AHLTVLehighValleyPhantoms.ca"),
            ("[AM] Barrie Colts", "[CA] Hockey League", "CHLTVBarrieColts.ca"),
            ("[AM] W-B/Scranton Penguins", "[CA] Hockey League", "AHLTVWilkesBarreScrantonPenguins.ca"),
        ] {
            let d = a.decider(nom, None, Some(groupe));
            assert_eq!((d.chaine, d.statut), ok(id, Statut::Auto), "{nom}");
        }
        assert_ne!(a.decider("[AM] Barrie Colts", None, Some("AM")).statut, Statut::Auto);
        assert_ne!(a.decider("[AM] CPAC", None, Some("[CA] Hockey League")).statut, Statut::Auto);
    }

    #[test]
    fn passe_deux_pays() {
        let a = a();
        for (nom, groupe, id) in [
            ("CA (Latin) Benfica TV", "CA", "BenficaTV.pt"),
            ("CA (Latin) Globo (E)", "CA", "Globo.br@Internacional"),
            ("CA (Latin) TVIPT", "CA", "TVI.pt"),
            ("CA (PL) iTVN", "CA", "iTVN.pl"),
            ("CA Disney Junior France", "CA", "DisneyJunior.fr"),
            ("CA English Club TV", "CA", "EnglishClubTV.fr"),
            ("IN: Eawaz TV HD Canada", "IN", "EawazTV.ca"),
            ("Fairchild East [HK]", "ASIA", "FairchildTV.ca"),
            ("4K | Sportsnet CA UHD/4K", "4K UHD", "Sportsnet4K.ca"),
            ("US Willow Cricket (X)", "US", "WillowCricket.us"),
            ("US OWN (Y)", "US", "OWN.us"),
            ("CA Red Bull TV", "CA", "RedBullTV.us"),
            ("CA FailArmy", "CA Pluto TV", "FailArmy.us"),
            ("(CA) (Prime) USA Network (HD)", "CA", "USANetworkCanada.ca"),
            ("CA EN: Syfy", "CA", "Syfy.us"),
            ("CA TVA Sports 2 HD 5", "Canada Sport", "TVASports2.ca"),
            ("CA (FR) TVA (1)", "CA", "TVA.ca"),
            ("CA TNT Sports 4 FHD", "CA Sport", "TNTSports4.uk"),

            ("GH Canada TV [GHA]", "Africa | General", "GHCanadaTV.ca"),
            ("|FR| Red Bull TV", "CA | International", "RedBullTV.us"),
            ("|FR| Bloomberg TV", "CA", "BloombergTelevision.us"),
            ("CA Lifetime Movies", "CA Cinema", "LifetimeMovieNetwork.us"),
            ("CA CW Pix11 NYC (FL)", "CA", "WPIX.us"),
            ("CA WNED PBS HD", "Canada", "WNEDTV.us"),
        ] {
            let d = a.decider(nom, None, Some(groupe));
            assert_eq!((d.chaine, d.statut), ok(id, Statut::Auto), "{nom}");
        }
        for (nom, groupe) in [
            ("CA EN Disney XD (East) HD", "CA Kids"),
            ("US OWN (E)", "US"),
            ("CA EN Disney XD", "CA Kids"),
            ("CA EN MAV TV", "CA General"),
            ("4K | TSN West CA UHD/4K", "4K UHD"),
        ] {
            assert_ne!(a.decider(nom, None, Some(groupe)).statut, Statut::Auto, "{nom}");
        }
        assert_eq!(a.decider("PRIME| HBO 2 RAW", None, Some("US PRIME")).chaine.as_deref(), Some("HBO2.us"));
        for nom in ["CA FR BET", "CAFR Disney Channel", "CA Disney Junior (FR)", "CA PBS (WTVS) Seattle", "CA (FR) Syfy", "CA CW Pix12 NYC", "CA CW Pix11 LAX"] {
            assert_ne!(a.decider(nom, None, Some("Canada")).statut, Statut::Auto, "{nom}");
        }
    }

    #[test]
    fn pays_dans_liste_canadienne() {
        let a = a();
        for (nom, groupe, id) in [
            ("CA (FR) Trace Urban", "CA", "TraceUrban.fr"),
            ("CA (GR) Alpha Sat", "CA", "AlphaSat.gr"),
            ("CA (Carib) Feva (E)", "CA", "FevaTV.car"),
            ("CA (IT) Sky TG24 (HX)", "CA", "SkyTG24.it"),
            ("CA (PH) TFC", "CA", "TFC.ph"),
            ("CA (PT) Record TV", "CA", "TVRecord.pt"),
            ("CA (PK) ARY News", "CA", "ARYNews.pk"),
            ("CA (Asian) DD News", "CA", "ATNDDNews.ca"),
        ] {
            let d = a.decider(nom, None, Some(groupe));
            assert_eq!((d.chaine, d.statut), ok(id, Statut::Auto), "{nom}");
        }
    }

    #[test]
    fn diffusion_americaine_et_homonymes() {
        let a = a();
        for (nom, groupe, id) in [
            ("CA The Weather Channel", "CA", "TheWeatherChannel.us"),
            ("[CA] TLC Canada HD", "CA", "TLC.us"),
            ("CA ABC 4 (KOMO) Seattle", "CA", "KOMOTV.us"),
            ("CA KTLA Los Angeles", "CA", "KTLA.us"),
            ("CA Paramount Network", "CA", "ParamountNetwork.us"),
            ("CA (CITY) HGTV", "CA", "HGTVCanada.ca"),
        ] {
            let d = a.decider(nom, None, Some(groupe));
            assert_eq!((d.chaine, d.statut), ok(id, Statut::Auto), "{nom}");
        }
        for nom in ["Love Nature [4K/UHD]", "Stingray Classica"] {
            assert_eq!(a.decider(nom, None, Some("4K UHD")).chaine, None);
        }
        assert_eq!(a.decider("FR | Love Nature", None, None).chaine.as_deref(), Some("LoveNature.fr"));
    }

    #[test]
    fn priorites_canadiennes() {
        let a = a();
        for (nom, groupe, id) in [
            ("CA (Asian) ARY News", "CA", "ARYNews.pk"),
            ("(AHL) Lehigh Valley Phantoms [LV]", "VIP CA- AHL Event", "AHLTVLehighValleyPhantoms.ca"),
            ("CA (CITY) CityNews Toronto", "CA", "Citytv.ca@Toronto"),
            ("CA TSN 4K", "CA", "TSN4K.ca"),
            ("CA (Latin) Teleninos Teleninos", "CA", "Teleninos.ca"),
        ] {
            let d = a.decider(nom, None, Some(groupe));
            assert_eq!((d.chaine, d.statut), ok(id, Statut::Auto), "{nom}");
        }
    }

    #[test]
    fn editions_canadiennes() {
        let a = a();
        for (nom, groupe, id) in [
            ("CA-F | CPAC HD (FR)", "CA", "CPAC.ca@Francais"),
            ("CA (FR) CPAC", "CA", "CPAC.ca@Francais"),
            ("CPAC [FR]", "CA", "CPAC.ca@Francais"),
            ("CA CPAC", "CA", "CPAC.ca"),
            ("CA Family East", "CA", "Family.ca@East"),
            ("CA Family Channel East (R)", "CA", "Family.ca@East"),
            ("CA Family West", "CA", "Family.ca@West"),
        ] {
            let d = a.decider(nom, None, Some(groupe));
            assert_eq!((d.chaine, d.statut), ok(id, Statut::Auto), "{nom}");
        }
    }

    #[test]
    fn rubriques_internationales_et_suffixe_canadien() {
        let a = a();
        for (nom, groupe, id) in [
            ("CA | Benfica TV", "CA | Foreign", "BenficaTV.pt"),
            ("ARY QTV [CA]", "Canada | Foreign", "ARYQtv.pk"),
            ("CA: Alpha Sat", "CA Canada Other", "AlphaSat.gr"),
            ("4K | Sportsnet One CA UHD/4K", "4K UHD", "SportsnetOne.ca"),
            ("CAR: CA Feva", "CAR", "FevaTV.car"),
            ("CA SN+ 006 - Finale (2026-12-21 17:00)", "CA Sports", "SportsnetPlus6.ca"),
        ] {
            let d = a.decider(nom, None, Some(groupe));
            assert_eq!((d.chaine, d.statut), ok(id, Statut::Auto), "{nom}");
        }
        // Zee Tamil existe en Inde et en Malaisie.
        for nom in ["CA | Zee Tamil", "CA | MTV 2", "CA | News", "CA | Télé", "CA | SN+ 6 - Autre édition"] {
            assert_ne!(a.decider(nom, None, Some("CA | Foreign")).statut, Statut::Auto);
        }
    }

    #[test]
    fn limites_des_marqueurs_canadiens() {
        let a = a();
        for (nom, groupe, id) in [
            ("CA | CPAC (FR) (R)", "CA", "CPAC.ca@Francais"),
            ("CA | CPAC (EN)", "CA", "CPAC.ca@Anglais"),
            ("(AHL-TEAM) Colorado Eagles [COL]", "CA", "AHLTVColoradoEagles.ca"),
            ("[AM] Barrie Colts", "Hockey League", "CHLTVBarrieColts.ca"),
            ("CA | Alpha Sat (GR)", "CA", "AlphaSat.gr"),
            ("CA | ARY News (PK)", "CA", "ARYNews.pk"),
            ("CA | DAZN 49 (d): Finale", "CA", "DAZN49.ca"),
        ] {
            let d = a.decider(nom, None, Some(groupe));
            assert_eq!((d.chaine, d.statut), ok(id, Statut::Auto), "{nom}");
        }
        assert_ne!(a.decider("CA (PK) CNN", None, Some("CA")).statut, Statut::Auto);
        assert_ne!(a.decider("CA | MTV 2", None, Some("Canada")).statut, Statut::Auto);
    }

    #[test]
    fn radio_et_mentions_techniques() {
        let a = a();
        for nom in ["France Info", "TF1", "Melody"] {
            assert_eq!(a.decider(nom, Some("TF1.fr"), Some("FR | Radios")).chaine, None);
        }
        for (nom, id) in [
            ("VIP | Canal+ 4K", "CanalPlus4K.fr"),
            ("Canal+ 4K+ HDR", "CanalPlus4K.fr"),
            ("Canal+ 4K (Résolution exclusive)", "CanalPlus4K.fr"),
            ("Ligue 1+ 4K+", "Ligue1Plus.fr"),
            ("Ligue 1+ 4", "Ligue1Plus4.fr"),
            ("Ciné Nanar+", "CineNanar.fr"),
            ("OL Play TV", "OLPlay.fr"),
        ] {
            assert_eq!(a.decider(nom, Some("M6.fr"), None).chaine.as_deref(), Some(id), "{nom}");
        }
        assert_eq!(a.decider("Ligue 1+ 2 Full HD", None, Some("Ligue +")).chaine.as_deref(), Some("Ligue1Plus2.fr"));
        assert_eq!(a.decider("TS: France Info", None, None).chaine.as_deref(), Some("Franceinfo.fr"));
        assert_eq!(a.decider("RT France", None, None).chaine, None);
        assert_eq!(a.decider("IO TV Guadeloupe", None, None).chaine.as_deref(), Some("IOTV.fr"));
        assert_eq!(a.decider("Golf 4K", None, None).chaine, None);
        assert_eq!(a.decider("RT France", Some("arte.fr"), None).chaine, None);
        assert_eq!(a.decider("One TV", Some("JOne.fr"), None).chaine, None);
        assert_eq!(a.decider("Bravo", None, None).chaine.as_deref(), Some("EEntertainment.fr"), "nouveau nom d'E! en France");
        assert_eq!(a.decider("Canal 36", Some("Canal32.fr"), None).chaine, None);
        assert_eq!(a.decider("Match", Some("TF1.fr"), Some("PPV")).chaine, None);
        assert_eq!(a.decider("TF1", None, Some("Radiologie")).statut, Statut::Auto);
    }

    #[test]
    fn regles_de_mathias_20_decembre() {
        let rien = (None, Statut::NonAssociee);
        // 1. Chaîne payante numérotée, même dans un groupe PPV : sa fiche numérotée.
        assert_eq!(d("FR- LIGUE 1+ 9", None, Some("EU- FR LIGUE 1+ (events only)")).0.as_deref(), Some("Ligue1Plus9.fr"));
        assert_eq!(d("FR| DAZN 3 FHD", None, Some("FRENCH | DAZN LA LIGA PPV")).0.as_deref(), Some("DAZN3.fr"));
        // 2. Groupe Caraïbes ou Afrique : jamais la fiche française.
        assert_eq!(d("[FR] EUROSPORT 1 HD", None, Some("[FR] FRANÇAIS CARAÏBES")), rien);
        assert_eq!(d("FR - CANAL+LIVE 1", None, Some("|EU| FRANCE CARRIBEAN")), rien);
        assert_eq!(d("FR| MANGAS", None, Some("FR| CANAL+ AFRICA")).0.as_deref(), Some("MangasAfrique.af"), "version africaine à part (23 déc.)");
        assert_eq!(d("AF: SUD 1ERE", None, Some("FR| CANAL+ AFRICA")).0.as_deref(), Some("Sud1ereSenegal.af"), "la sénégalaise, jamais la française");
        assert_eq!(d("FR| GUADELOUPE LA 1ERE", None, Some("FR| CARIBBEAN")).0.as_deref(), Some("Guadeloupe1ere.fr"));
        // Mentions de fournisseur des listes canadiennes et réseaux américains East/West (essai deux IA).
        for (nom, groupe, id) in [
            ("CA-F | FOOD NETWORK", "CA", "FoodNetworkCanada.ca"),
            ("CA W Network (FL)", "CA", "WNetwork.ca"),
            ("CA Ã‰vasion (FL)", "CA", "Evasion.ca"),
            ("FX  RAW [PRIME]", "CANADA | PRIME RAW 60f", "FXCanada.ca"),
            ("FOX EAST HD [CA]", "CANADA | ENGLISH", "FOX.us"),
            ("CA - VIP CNN HD", "CA", "CNN.us"),
            ("CA-F | Sportsnet East HD", "CA", "SportsnetEast.ca"),
        ] {
            assert_eq!(d(nom, None, Some(groupe)), ok(id, Statut::Auto), "{nom}");
        }
        // 3. ABXplore est l'ancien nom d'ABX (Belgique) : plus de fiche française en double.
        assert_eq!(d("BE| ABXPLORE HD", None, Some("BE| WALLONIË")).0.as_deref(), Some("ABX.be"));
        assert_eq!(d("|FR| ABXPLORE", None, None).0, None);
    }

    #[test]
    fn tvg_id_reconnu_sans_tenir_compte_de_la_casse() {
        assert_eq!(d("tf1", Some("tf1.FR"), None), ok("TF1.fr", Statut::Auto));
        assert_eq!(d("", Some("TF1.fr"), None), ok("TF1.fr", Statut::Auto));
        assert_eq!(d("TF1 HD", Some("TF1.fr"), None), ok("TF1.fr", Statut::Auto));
    }

    #[test]
    fn le_pays_de_la_liste_decide() {
        let rien = (None, Statut::NonAssociee);
        assert_eq!(d("BE| LA UNE HD", None, None), ok("LaUne.be", Statut::Auto));
        assert_eq!(d("RTL TVI FHD", None, Some("|EU| BELGIUM WL")), ok("RTLTVI.be", Statut::Auto), "pays par le groupe");
        assert_eq!(d("BE| TF1 HD", None, Some("BE| WALLONIË")), ok("TF1.fr", Statut::Auto), "chaîne française diffusée en Belgique");
        assert_eq!(d("France 5", None, Some("BE| WALLONIË")), ok("France5.fr", Statut::Auto));
        assert_eq!(d("BE - TF1 HD", None, Some("EU | BELGIUM")), ok("TF1.fr", Statut::Auto), "mêmes programmes : la même chaîne");
        assert_eq!(d("BE| NICKELODEON HD", None, Some("BE| GENERAL")), ok("Nickelodeon.fr", Statut::AVerifier), "langue inconnue");
        assert_eq!(d("BE| NICKELODEON HD", None, Some("BE| WALLONIË")), ok("Nickelodeon.fr", Statut::Auto));
        for (nom, groupe, id) in [
            ("BE| DISCOVERY HD", "|BE| VLAANDEREN", "DiscoveryChannel.be"), ("NL| DISCOVERY HD", "NL| DOCU", "DiscoveryChannel.nl"),
            ("BE| BOOMERANG", "|BE| KINDEREN", "Boomerang.nl"), ("BE| MEZZO", "BE| GENERAL", "Mezzo.fr"), ("PT| MEZZO", "PT| MUSICA", "Mezzo.fr"),
            ("SE| SKY NEWS", "SE| NEWS", "SkyNews.uk"), ("CO| FRANCE 24 HD", "AM | COLOMBIA", "France24.fr"),
        ] {
            assert_eq!(d(nom, None, Some(groupe)), ok(id, Statut::Auto), "{nom}");
        }
        assert_eq!(d("BE - NICKELODEON HD", None, Some("|EU| BELGIUM VL")), ok("Nickelodeon.be", Statut::Auto), "version flamande");
        // Caraïbes : sans version caribéenne, la chaîne américaine (règle de CNN au Canada) ; sûre si elle n'a nulle part de version locale.
        assert_eq!(d("|CAR| CNN", None, None), ok("CNN.us", Statut::Auto));
        assert_eq!(d("|CAR| FX", None, None), ok("FX.us", Statut::AVerifier), "une version caribéenne peut exister");
        assert_eq!(d("CAR - TVJ", None, None), ok("TVJ.car", Statut::Auto), "la version caribéenne d'abord");
        assert_eq!(d("SW - RSI LA 1 FHD", None, Some("|EU| SWISS HD")), ok("RSILA1.ch", Statut::Auto));
        assert_eq!(d("SW| SVT1 HD", None, None), ok("SVT1.se", Statut::Auto), "« SW » seul : la Suède");
        assert_eq!(d("SW| SRF 1 HD", None, Some("[SW] SWISS FHD")), ok("SRF1.ch", Statut::Auto), "le mot suivant du groupe précise");
        assert_eq!(d("SRF 1 HD [SW]", None, Some("SWITZERLAND | SCHWEIZ")), ok("SRF1.ch", Statut::Auto), "en fin de nom aussi");
        assert_eq!(d("AUS: ORF 1", None, Some("EU | AUSTRIA")), ok("ORF1.at", Statut::Auto), "« AUS » : l'Autriche si le groupe le dit");
        assert_eq!(d("|HINDI| ZEE TV HD", None, None), ok("ZeeTV.in", Statut::Auto), "langue indienne : l'Inde");
        assert_eq!(d("AR: AL QAHERA NEWS", None, None), ok("AlQaheraNews.eg", Statut::Auto), "« Al » : l'article arabe");
        assert_eq!(d("SVT1", None, Some("SW | KIDS SWEDEN")), ok("SVT1.se", Statut::Auto));
        assert_eq!(d("CH| TF1 HD", None, Some("EU| SCHWEIZ")), rien, "groupe alémanique");
        assert_eq!(d("CH: TF1 HD", None, Some("SUISSES (SWITZERLAND)")), ok("TF1.fr", Statut::Auto));
        assert_eq!(d("CH - DAZN 1", None, Some("SUISSES (SWITZERLAND)")), rien, "abonnement : contenu suisse différent");
        assert_eq!(d("BE| CANAL+ HD", None, Some("BE| WALLONIË")), rien);
        assert_eq!(d("CH| ROUGE TV", None, None), ok("Carac1.ch", Statut::Auto), "ancien nom");
        assert_eq!(d("|FR|  LCN ᴴᴰ", None, Some("|CA| ✪ QUEBEC")), ok("LCN.ca", Statut::Auto), "groupe québécois");
        assert_eq!(d("CA (FR) TVA MONTREAL HD", None, Some("[CA] CANADA FRANÇAISE")), ok("TVA.ca@Montreal", Statut::Auto));
        assert_eq!(d("CA: TLC", None, Some("CA | General")), ok("TLC.us", Statut::Auto), "américaine sans version canadienne");
        assert_eq!(d("CA: MTV 2", None, Some("CA | General")), rien, "version canadienne possible : pas l'américaine");
        assert_eq!(d("US| EURONEWS HD", None, Some("US | News")), ok("Euronews.us", Statut::Auto), "version locale, pas la française");
        assert_eq!(d("US: MAV TV HD", None, None), ok("MAVTV.us", Statut::Auto));
        assert_eq!(indicatif("US| CBS 18 (WECP-LD) PANAMA CITY"), Some(("WECP".into(), true)));
        assert_eq!(indicatif("US KTLA 5 Los Angeles"), Some(("KTLA".into(), false)));
        assert_eq!(indicatif("US| KTLA-TV"), Some(("KTLA".into(), true)));
        assert_eq!(indicatif("US| WEST COAST FEED"), None);
        assert_eq!(indicatif("US| KIDS"), None);
        assert_eq!(indicatif("US - ESPN+ 325 : NFL FOOTBALL 2026 WEEK 12"), None);
        assert_eq!(d("|CA| MA TV HD", None, Some("CA CANADA FRENCH")), ok("MAtv.ca", Statut::Auto), "homonyme : le pays l'emporte");
        assert_eq!(d("|FR| TF1", None, Some("FR | Généralistes")), ok("TF1.fr", Statut::Auto));
        assert_eq!(d("BE| TF1 BELGIQUE", Some("TF1.fr"), None), rien, "version belge nommée : pas la TF1 française");
        assert_eq!(d("FR| LA UNE", None, None).0, None, "La Une dans une liste française reste en France");
        assert_eq!(d("FR| TF1 HD", None, None), ok("TF1.fr", Statut::Auto));
    }

    #[test]
    fn version_d_outre_mer() {
        let rien = (None, Statut::NonAssociee);
        assert_eq!(d("FR-CAR| Tf1", None, None), rien, "TF1 Caraïbes a sa catégorie, pas TF1");
        assert_eq!(d("C+ RÉU- FRANCE 2 HD", None, None), rien);
        assert_eq!(d("FR-CAR| GUADELOUPE 1ERE", None, None), ok("Guadeloupe1ere.fr", Statut::Auto), "chaîne d'outre-mer");
    }

    #[test]
    fn ancien_nom_range_sous_le_nouveau() {
        assert_eq!(d("Chérie 25", None, None), ok("RMCLife.fr", Statut::Auto));
        for (nom, groupe, id) in [
            ("CA - MUCH MUSIC HD", "AM | CA | MUSIC", "Much.ca"),
            ("|PT| FOX LIFE FHD", "PORTUGAISES (Português)", "StarLife.pt"),
            ("CA- HOLLYWOOD SUITE 90'", "VIP CA- ENGLISH", "HollywoodSuite90s.ca"),
            // Sky One est revenue le 24 février 2026 à la place de Sky Showcase.
            ("UK: SKY ONE HD", "UK ENTERTAINMENT", "SkyShowcase.uk"),
            ("UK - SKY SHOWCASE", "|UK| ENTERTAINMENT", "SkyShowcase.uk"),
        ] {
            assert_eq!(d(nom, None, Some(groupe)), ok(id, Statut::Auto), "{nom}");
        }
    }

    #[test]
    fn groupe_etranger_rend_douteux() {
        // Pays francophone (Luxembourg) : indice seulement. Autre pays avec dictionnaire : voir `le_pays_de_la_liste_decide`.
        assert_eq!(d("TF1", None, Some("LU | Luxembourg")), ok("TF1.fr", Statut::AVerifier));
        assert_eq!(d("TF1", None, Some("FR | Généralistes")), ok("TF1.fr", Statut::Auto));
    }

    #[test]
    fn tvg_id_avec_prefixe_refuse_a_verifier() {
        assert_eq!(d("LU | TF1", Some("TF1.fr"), None), ok("TF1.fr", Statut::AVerifier));
    }

    #[test]
    fn tvg_id_avec_nom_inconnu_a_verifier() {
        // Le nom ne confirme pas le tvg-id : « TF1 BE » (code refusé nu), « TF1 Belgique ».
        assert_eq!(d("TF1 BE", Some("TF1.fr"), None), ok("TF1.fr", Statut::AVerifier));
        assert_eq!(d("TF1 Belgique", Some("TF1.fr"), None), ok("TF1.fr", Statut::AVerifier));
        assert_eq!(d("Chaîne 1", Some("TF1.fr"), None), ok("TF1.fr", Statut::AVerifier));
    }

    #[test]
    fn nom_connu_dans_un_groupe_etranger_a_verifier() {
        assert_eq!(d("(FR) (M) 6ter", None, Some("BE | Belgique")), ok("6ter.fr", Statut::AVerifier));
    }

    #[test]
    fn cle_portee_par_deux_chaines_jamais_auto() {
        // Une préconfiguration qui fait de SERIES et FILMS du bruit : « TF1 SERIES FILMS » donnerait « TF1 ».
        let mut b = Base::en_memoire().unwrap();
        let p = crate::dictionnaire::lire(r#"{"format":"dictionnaire-chaines","version":1,"regles":{"mentions_techniques":["SERIES","FILMS"]}}"#).unwrap();
        crate::dictionnaire::charger(&mut b, &p, "preconfig:x").unwrap();
        let a = Associateur::depuis_base(&b).unwrap();
        assert_ne!(a.decider("TF1 HD", None, None).chaine.as_deref(), Some("TF1SeriesFilms.fr"));
        assert_ne!(a.decider("TF1 HD", None, None).statut, Statut::Auto);
    }

    #[test]
    fn tvg_id_et_nom_contradictoires_a_verifier() {
        assert_eq!(d("TF1 +1", Some("TF1.fr"), None), ok("TF1.fr@Plus1", Statut::AVerifier));
    }

    #[test]
    fn noms_connus_consultes_avant_les_regles() {
        // Nom connu associé : auto, même sans aucune règle qui le reconnaisse.
        assert_eq!(d("(FR) (M) 6ter", None, None), ok("6ter.fr", Statut::Auto));
        // Pièges connus des listes françaises : jamais associés, même avec un tvg-id.
        // (Ceux d'une liste étrangère suivent la règle du pays : test `le_pays_de_la_liste_decide`.)
        let r = crate::dictionnaire::regles(&Base::en_memoire().unwrap()).unwrap();
        let francais = |n: &str| crate::rubrique::pays(n, None, &r).is_none_or(|p| p == crate::rubrique::PAYS_DU_DICTIONNAIRE);
        let pieges: Vec<_> = noms_connus().iter().filter(|(n, c)| c.is_none() && francais(n)).map(|(n, _)| n.clone()).collect();
        assert!(!pieges.is_empty());
        let a = a();
        for piege in pieges {
            let resultat = a.decider(&piege, Some("TF1.fr"), None);
            assert_eq!((resultat.chaine, resultat.statut), (None, Statut::NonAssociee), "{piege}");
        }
    }

    #[test]
    fn noms_connus_valides() {
        let ids: Vec<String> = {
            let b = Base::en_memoire().unwrap();
            let mut r = b.cnx.prepare("SELECT id FROM chaine").unwrap();
            r.query_map([], |l| l.get(0)).unwrap().map(|x| x.unwrap()).collect()
        };
        assert!(noms_connus().len() > 2000);
        for (nom, c) in noms_connus() {
            assert!(!nom.contains("://") && !nom.contains('@'), "{nom}");
            if let Some(c) = c {
                assert!(ids.contains(c), "{nom} → {c} : chaîne inconnue du dictionnaire");
            }
        }
    }

    #[test]
    fn nombres_differents_jamais_rapproches() {
        assert_eq!(d("France 244", None, None), (None, Statut::NonAssociee));
        assert_eq!(d("HD", None, None), (None, Statut::NonAssociee));
    }

    // --- Corrections et rapport (tâche 4) ---

    use crate::import::{VarianteBrute, importer};

    fn v(cle: &str, nom: &str, groupe: Option<&str>) -> VarianteBrute {
        VarianteBrute {
            logo: None,
            cle_stable: cle.into(),
            nom_brut: nom.into(),
            groupe_brut: groupe.map(Into::into),
            tvg_id: None,
            format: Some("ts".into()),
            adresse: Some(format!("http://h/live/{{utilisateur}}/{{mot_de_passe}}/{cle}.ts")),
        }
    }

    fn liste() -> Vec<VarianteBrute> {
        vec![v("1", "TF1 HD", Some("FR | Généralistes")), v("2", "Chaîne inconnue", None), v("3", "France 2", Some("LU | Luxembourg")), v("4", "M6", Some("LU | Luxembourg"))]
    }

    fn base_et_source() -> Base {
        let mut b = Base::en_memoire().unwrap();
        b.cnx.execute("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'Ma source', 'm3u', 'x')", []).unwrap();
        importer(&mut b, 1, liste()).unwrap();
        b
    }

    fn etat(b: &Base, cle: &str) -> (Option<String>, String) {
        b.cnx.query_row("SELECT chaine, statut FROM variante WHERE cle_stable = ?1", [cle], |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
    }

    #[test]
    fn nouveaux_dictionnaires_reclassent_les_listes_deja_la() {
        let mut b = base_et_source();
        associer_source(&mut b, 1).unwrap();
        assert_eq!(reclasser(&mut b).unwrap(), 0, "rien n'a changé");
        // Liste rangée par une version précédente de l'app, qui ne connaissait pas TF1.
        b.cnx.execute("UPDATE variante SET chaine = NULL, statut = 'non_associee' WHERE cle_stable = '1'", []).unwrap();
        b.cnx.execute("DELETE FROM reglage WHERE cle = 'dictionnaire_empreinte'", []).unwrap();
        crate::dictionnaire::installer_dictionnaire(&mut b).unwrap();
        assert_eq!(reclasser(&mut b).unwrap(), 1);
        assert_eq!(etat(&b, "1"), (Some("TF1.fr".into()), "auto".into()));
        assert_eq!(reclasser(&mut b).unwrap(), 0, "une seule fois");
    }

    /// Certaines listes mettent une étiquette devant chaque groupe (« Étiquette ║ PT| PORTUGAL ») : seul ce qui suit compte.
    #[test]
    fn etiquette_devant_le_groupe_ignoree() {
        let mut b = Base::en_memoire().unwrap();
        b.cnx.execute("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'Ma source', 'm3u', 'x')", []).unwrap();
        let noms = [("PT: NICKELODEON HD", "PT| PORTUGAL"), ("NBC (WLBZ) BANGOR, ME (D)", "US| NBC HD"), ("Chaîne inconnue", "PT| PORTUGAL"), ("FRANCE 2 HD", "BE| BELGIQUE")];
        let lignes = noms.iter().enumerate().flat_map(|(i, (n, g))| {
            [v(&format!("n{i}"), n, Some(g)), v(&format!("e{i}"), n, Some(&format!("Mon Étiquette 4k ║ {g}")))]
        });
        importer(&mut b, 1, lignes.collect()).unwrap();
        associer_source(&mut b, 1).unwrap();
        let lire = |cle: String| -> [Option<String>; 4] {
            b.cnx.query_row("SELECT chaine, statut, rubrique, pays FROM variante WHERE cle_stable = ?1", [cle], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?])).unwrap()
        };
        for (i, (nom, _)) in noms.iter().enumerate() {
            assert_eq!(lire(format!("e{i}")), lire(format!("n{i}")), "{nom}");
        }
        assert_eq!(lire("e1".into())[0].as_deref(), Some("WLBZ.us"));
        assert_eq!(lire("e3".into())[3].as_deref(), Some("BE"));
        // Le groupe enregistré reste celui de la liste : les corrections par groupe s'y réfèrent.
        assert_eq!(b.cnx.query_row("SELECT groupe_brut FROM variante WHERE cle_stable = 'e0'", [], |r| r.get::<_, String>(0)).unwrap(), "Mon Étiquette 4k ║ PT| PORTUGAL");
    }

    /// Un flux qui change de ligne (règle ou dictionnaire mis à jour) emmène son étoile.
    #[test]
    fn le_favori_suit_le_flux_qui_change_de_ligne() {
        let mut b = base_et_source();
        b.cnx.execute_batch(
            "INSERT INTO chaine (id, nom, categorie, origine) VALUES ('~Radio~KRAL', 'KRAL', 'Radio', 'rubrique');
             INSERT INTO variante (source, cle_stable, nom_brut, groupe_brut, format, statut, rubrique)
               VALUES (1, 'kral', 'TR: KRAL FM', 'TR| RADIO', 'ts', 'non_associee', '~Radio~KRAL');
             INSERT INTO favori VALUES ('~Radio~KRAL');",
        ).unwrap();
        associer_source(&mut b, 1).unwrap();
        let (rubrique, favoris): (String, String) = b.cnx.query_row(
            "SELECT (SELECT rubrique FROM variante WHERE cle_stable = 'kral'), (SELECT group_concat(chaine) FROM favori)", [], |r| Ok((r.get(0)?, r.get(1)?)),
        ).unwrap();
        assert!(rubrique.starts_with("~Radio TR~"), "{rubrique}");
        assert!(favoris.split(',').any(|f| f == rubrique), "{favoris}");
    }

    /// Une règle corrigée dans le code reclasse aussi les listes, même si aucun dictionnaire n'a changé.
    #[test]
    fn nouvelles_regles_reclassent_les_listes_deja_la() {
        let mut b = base_et_source();
        associer_source(&mut b, 1).unwrap();
        b.definir_reglage("dictionnaire_empreinte", &crate::dictionnaire::empreinte(crate::dictionnaire::VERSION_DES_REGLES - 1)).unwrap();
        crate::dictionnaire::installer_dictionnaire(&mut b).unwrap();
        assert_eq!(reclasser(&mut b).unwrap(), 1);
        crate::dictionnaire::installer_dictionnaire(&mut b).unwrap();
        assert_eq!(reclasser(&mut b).unwrap(), 0, "une seule fois");
    }

    #[test]
    fn association_automatique_d_une_source() {
        let mut b = base_et_source();
        let r = associer_source(&mut b, 1).unwrap();
        assert_eq!(etat(&b, "1"), (Some("TF1.fr".into()), "auto".into()));
        assert_eq!(etat(&b, "2"), (None, "non_associee".into()));
        assert_eq!((r.auto, r.a_verifier, r.non_associees), (1, 2, 1));
        assert!(r.chaines_sans_variante.contains(&"France 5".to_string()));
        assert!(!r.chaines_sans_variante.contains(&"TF1".to_string()));
        assert!(!r.chaines_sans_variante.iter().any(|c| c == "TF1 +1" || c == "TMC +1"), "éditions masquées exclues");
        assert_eq!(rapport(&b, 1).unwrap(), r);
    }

    #[test]
    fn la_correction_survit_aux_actualisations() {
        let mut b = base_et_source();
        corriger(&mut b, 1, "2", Correction::Associer { chaine: "France5.fr".into() }).unwrap();
        corriger(&mut b, 1, "1", Correction::Dissocier).unwrap();
        for l in [liste(), liste()[..1].to_vec(), liste()] {
            importer(&mut b, 1, l).unwrap();
            associer_source(&mut b, 1).unwrap();
        }
        assert_eq!(etat(&b, "2"), (Some("France5.fr".into()), "manuel".into()));
        assert_eq!(etat(&b, "1"), (None, "non_associee".into()));
        assert_eq!(rapport(&b, 1).unwrap().manuelles, 1);
    }

    #[test]
    fn corriger_vers_une_chaine_inconnue_refuse() {
        let mut b = base_et_source();
        assert!(corriger(&mut b, 1, "2", Correction::Associer { chaine: "Inconnue.fr".into() }).is_err());
    }

    #[test]
    fn ignorer_une_variante_puis_un_groupe() {
        let mut b = base_et_source();
        corriger(&mut b, 1, "1", Correction::Ignorer).unwrap();
        assert_eq!(etat(&b, "1"), (None, "ignoree".into()));
        ignorer_groupe(&mut b, 1, "LU | Luxembourg").unwrap();
        assert_eq!(etat(&b, "3").1, "ignoree");
        assert_eq!(etat(&b, "4").1, "ignoree");
        assert_eq!(rapport(&b, 1).unwrap().ignorees, 3);
    }

    #[test]
    fn export_des_corrections_relisible() {
        let mut b = base_et_source();
        corriger(&mut b, 1, "2", Correction::Associer { chaine: "France5.fr".into() }).unwrap();
        ignorer_groupe(&mut b, 1, "LU | Luxembourg").unwrap();
        b.cnx.execute("INSERT INTO correction (source, groupe, type) VALUES (1, 'http://h/x', 'ignorer_groupe')", []).unwrap();
        let json = exporter_corrections(&b).unwrap();
        let d = crate::dictionnaire::lire(&json).unwrap();
        assert_eq!(d.entrees[0].id, "France5.fr");
        assert_eq!(d.entrees[0].alias, ["Chaîne inconnue"]);
        assert_eq!(d.regles["groupes_ignores"][0], "LU | Luxembourg");
        assert!(!json.contains("://"));
    }

    #[test]
    fn flux_non_reconnus_visibles_dans_leur_rubrique() {
        let mut b = Base::en_memoire().unwrap();
        b.cnx.execute("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'Ma source', 'm3u', 'x')", []).unwrap();
        let flux = vec![
            v("1", "FR| MGG TEST TV FHD", None),
            v("2", "|FR| MGG TEST TV HD", None),
            v("3", "LU | Sport Test", None),
            v("4", "FR | ##### SPORT #####", None),
            v("5", "TF1 HD", None),
        ];
        importer(&mut b, 1, flux).unwrap();
        associer_source(&mut b, 1).unwrap();
        let liste = crate::catalogue::chaines(&b).unwrap();
        let autres: Vec<_> = liste.iter().filter(|c| c.categorie.as_deref().is_some_and(|x| x.starts_with("Autre"))).collect();
        assert_eq!(autres.len(), 2, "un même nom nettoyé fait une seule ligne ; le décor n'apparaît pas");
        let fr = autres.iter().find(|c| c.categorie.as_deref() == Some("Autre FR")).unwrap();
        assert_eq!((fr.nom.as_str(), fr.nb_variantes), ("MGG TEST TV", 2));
        assert_eq!(crate::catalogue::variantes(&b, &fr.id).unwrap().len(), 2, "les flux se lancent comme une chaîne");
        assert!(autres.iter().any(|c| c.categorie.as_deref() == Some("Autre LU")));
        assert_eq!(etat(&b, "5"), (Some("TF1.fr".into()), "auto".into()), "une chaîne reconnue reste une chaîne");
        assert!(liste.iter().position(|c| c.id == "TF1.fr") < liste.iter().position(|c| c.id == fr.id), "rubriques en dernier");

        // Le flux devient reconnu (ou disparaît) : sa ligne s'en va.
        importer(&mut b, 1, vec![v("5", "TF1 HD", None)]).unwrap();
        associer_source(&mut b, 1).unwrap();
        importer(&mut b, 1, vec![v("5", "TF1 HD", None)]).unwrap();
        associer_source(&mut b, 1).unwrap();
        importer(&mut b, 1, vec![v("5", "TF1 HD", None)]).unwrap();
        associer_source(&mut b, 1).unwrap();
        assert!(!crate::catalogue::chaines(&b).unwrap().iter().any(|c| c.id == fr.id));
    }
}
