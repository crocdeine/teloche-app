// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Guide TV : enregistrement d'un guide XMLTV, puis rattachement **chaîne par chaîne**.
//! Tous les guides se complètent : chaque chaîne prend le premier candidat qui a vraiment des
//! programmes, et passe au suivant s'il devient vide (même idée que le secours du lecteur).

use std::collections::{HashMap, HashSet};
use std::io::Read;

use rusqlite::{OptionalExtension, params};

use crate::Erreur;
use crate::association::{Associateur, Statut};
use crate::base::Base;
use crate::xmltv::{self, Element};

/// Ce qu'un guide a apporté.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BilanGuide {
    pub chaines_annoncees: u32,
    pub programmes_gardes: u32,
}

/// Programme prêt à afficher (heures en secondes UTC).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProgrammeTv {
    pub debut: i64,
    pub fin: i64,
    pub titre: String,
    pub sous_titre: Option<String>,
    pub description: Option<String>,
    pub categorie: Option<String>,
}

/// Programme en cours et suivant d'une chaîne.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EnCoursEtSuivant {
    pub chaine: String,
    pub en_cours: Option<ProgrammeTv>,
    pub suivant: Option<ProgrammeTv>,
}

const JOUR: i64 = 86_400;
/// Au-delà, un programme est un « long bloc » : boucle d'une chaîne thématique, ou faux bloc d'un fournisseur.
const LONG_BLOC: i64 = 12 * 3600;

/// Ce qu'il faut savoir de la base pour trier un guide : préparé sous verrou, puis la lecture
/// (longue) se fait **sans** bloquer la base, et l'écriture (courte) de nouveau sous verrou.
pub struct Filtre {
    fenetre: (i64, i64),
    associateur: Associateur,
    regles: crate::nettoyage::Regles,
    connus: HashSet<String>,
}

/// Contenu gardé d'un guide : chaînes annoncées et programmes des chaînes qu'on pourrait rattacher.
pub struct Contenu {
    canaux: Vec<xmltv::Canal>,
    programmes: Vec<xmltv::Programme>,
}

pub fn filtre(base: &Base, maintenant: i64) -> Result<Filtre, Erreur> {
    let jours: i64 = base.reglage("epg_fenetre_jours")?.and_then(|j| j.parse().ok()).unwrap_or(7);
    Ok(Filtre {
        fenetre: (maintenant - JOUR, maintenant + jours * JOUR),
        associateur: Associateur::depuis_base(base)?,
        regles: crate::dictionnaire::regles(base)?,
        connus: identifiants_connus(base)?,
    })
}

/// Lit le guide et ne garde que les programmes des chaînes connues, ou dont le nom désigne une chaîne,
/// de la veille à J+n. Erreur si le fichier est tronqué ou au mauvais format.
// Limite : programmes gardés en mémoire (quelques dizaines de Mo au pire) pour ne pas bloquer la base pendant la lecture.
pub fn lire(f: &Filtre, lecteur: impl Read) -> Result<Contenu, Erreur> {
    let mut c = Contenu { canaux: Vec::new(), programmes: Vec::new() };
    let mut gardes: HashSet<String> = HashSet::new();
    // Noms nettoyés de chaque chaîne du guide, pour reconnaître les faux programmes.
    let mut noms: HashMap<String, Vec<crate::nettoyage::Cle>> = HashMap::new();
    xmltv::lire(lecteur, f.fenetre, |e| match e {
        Element::Canal(canal) => {
            if f.connus.contains(&canal.identifiant.to_lowercase())
                || canal.noms.iter().any(|n| rattache_par_nom(&f.associateur, n).is_some())
            {
                gardes.insert(canal.identifiant.clone());
            }
            noms.insert(canal.identifiant.clone(), canal.noms.iter().map(|n| crate::nettoyage::cle(n, &f.regles)).collect());
            c.canaux.push(canal);
        }
        Element::Programme(p) => {
            let garde = gardes.contains(&p.identifiant) || f.connus.contains(&p.identifiant.to_lowercase());
            if garde && !bouche_trou(f, &p, noms.get(&p.identifiant)) {
                c.programmes.push(p);
            }
        }
    })
    .map_err(Erreur::ReponseInvalide)?;
    Ok(c)
}

/// Faux programme : son titre n'est que le nom de la chaîne, ou celui d'un flux (« FR - LA CHAINE EQUIPE FHD »),
/// souvent mis par les fournisseurs quand ils n'ont pas de vrai guide. On l'écarte : la chaîne
/// passe alors au guide suivant, qui a peut-être le vrai programme.
/// Sans mention de fournisseur, le nom d'une autre chaîne est une émission : « Météo », « Star Academy » sur TF1.
fn bouche_trou(f: &Filtre, p: &xmltv::Programme, noms_du_canal: Option<&Vec<crate::nettoyage::Cle>>) -> bool {
    let titre = p.titre.as_str();
    let k = crate::nettoyage::cle(titre, &f.regles);
    let nom_du_canal = matches!(k, crate::nettoyage::Cle::Nom(_)) && noms_du_canal.is_some_and(|n| n.contains(&k));
    nom_du_canal || (crate::nettoyage::a_une_mention(titre, &f.regles) && rattache_par_nom(&f.associateur, titre).is_some())
}

/// Remplace le contenu du guide `epg_source`, en une transaction.
pub fn ecrire(base: &mut Base, epg_source: i64, c: &Contenu) -> Result<BilanGuide, Erreur> {
    let tx = base.cnx.transaction()?;
    let decalage: i64 = tx.query_row("SELECT decalage_minutes * 60 FROM epg_source WHERE id = ?1", [epg_source], |r| r.get(0)).unwrap_or(0);
    tx.execute("DELETE FROM programme WHERE epg_source = ?1", [epg_source])?;
    tx.execute("DELETE FROM epg_canal WHERE epg_source = ?1", [epg_source])?;
    let mut bilan = BilanGuide { chaines_annoncees: c.canaux.len() as u32, programmes_gardes: 0 };
    {
        let mut canal = tx.prepare("INSERT OR REPLACE INTO epg_canal (epg_source, identifiant, nom) VALUES (?1, ?2, ?3)")?;
        for k in &c.canaux {
            canal.execute(params![epg_source, k.identifiant, k.noms.first()])?;
        }
        let mut prog = tx.prepare(
            "INSERT OR IGNORE INTO programme (epg_source, identifiant, debut, fin, titre, sous_titre, description, categorie)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        for p in &c.programmes {
            bilan.programmes_gardes +=
                prog.execute(params![epg_source, p.identifiant, p.debut + decalage, p.fin + decalage, p.titre, p.sous_titre, p.description, p.categorie])? as u32;
        }
    }
    tx.execute("UPDATE epg_source SET derniere_maj = CURRENT_TIMESTAMP, etat = 'ok' WHERE id = ?1", [epg_source])?;
    tx.commit()?;
    Ok(bilan)
}

/// Filtre, lecture et écriture d'un coup. En cas d'erreur (fichier tronqué, mauvais format),
/// rien n'est changé : les anciens programmes restent.
pub fn enregistrer(base: &mut Base, epg_source: i64, lecteur: impl Read, maintenant: i64) -> Result<BilanGuide, Erreur> {
    let contenu = lire(&filtre(base, maintenant)?, lecteur)?;
    ecrire(base, epg_source, &contenu)
}

/// Nom de chaîne du guide → chaîne, seulement si l'association est sûre (jamais « à vérifier »).
fn rattache_par_nom(a: &Associateur, nom: &str) -> Option<String> {
    let d = a.decider(nom, None, None);
    (d.statut == Statut::Auto).then_some(d.chaine).flatten()
}

/// `tvg-id` des variantes sûrement associées, identifiants des chaînes et choix manuels, en minuscules.
fn identifiants_connus(base: &Base) -> Result<HashSet<String>, Erreur> {
    let mut req = base.cnx.prepare(
        "SELECT lower(tvg_id) FROM variante WHERE tvg_id <> '' AND chaine IS NOT NULL AND statut IN ('auto', 'manuel')
         UNION SELECT lower(id) FROM chaine WHERE origine <> 'rubrique'
         UNION SELECT lower(identifiant) FROM epg_lien WHERE origine = 'manuel'",
    )?;
    let ids = req.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<_, _>>()?;
    Ok(ids)
}

/// Recalcule le guide retenu pour chaque chaîne (sauf choix manuel). Ordre des candidats :
/// celui qui marchait déjà, puis chaque `tvg-id` des variantes (le plus fréquent d'abord), puis
/// l'identifiant de la chaîne, puis les noms annoncés par les guides ; à critère égal, guide de
/// plus haute priorité. Retenu : le premier qui a un programme détaillé en cours, sinon un long bloc
/// en cours, sinon un programme à venir.
pub fn relier(base: &mut Base, maintenant: i64) -> Result<(), Erreur> {
    let associateur = Associateur::depuis_base(base)?;
    // Guides par ordre de priorité.
    let guides: Vec<i64> = {
        let mut req = base.cnx.prepare("SELECT id FROM epg_source ORDER BY priorite, id")?;
        req.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?
    };
    // Identifiant en minuscules → (guide, identifiant exact) ; et chaîne → canaux désignés par leur nom.
    let mut canaux: HashMap<String, Vec<(i64, String)>> = HashMap::new();
    let mut par_nom: HashMap<String, Vec<(i64, String)>> = HashMap::new();
    {
        let mut req = base.cnx.prepare("SELECT epg_source, identifiant, nom FROM epg_canal")?;
        let lignes = req.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?)))?;
        for l in lignes {
            let (g, id, nom) = l?;
            if let Some(c) = nom.and_then(|n| rattache_par_nom(&associateur, &n)) {
                par_nom.entry(c).or_default().push((g, id.clone()));
            }
            canaux.entry(id.to_lowercase()).or_default().push((g, id));
        }
    }
    let rang = |g: i64| guides.iter().position(|x| *x == g).unwrap_or(usize::MAX);
    for liste in canaux.values_mut().chain(par_nom.values_mut()) {
        liste.sort_by_key(|(g, _)| rang(*g));
    }
    // `tvg-id` des variantes sûres, par chaîne, du plus fréquent au moins fréquent.
    let mut tvg: HashMap<String, Vec<String>> = HashMap::new();
    {
        let mut req = base.cnx.prepare(
            "SELECT chaine, lower(tvg_id) FROM variante
             WHERE tvg_id <> '' AND chaine IS NOT NULL AND statut IN ('auto', 'manuel')
             GROUP BY chaine, lower(tvg_id) ORDER BY chaine, count(*) DESC, lower(tvg_id)",
        )?;
        let lignes = req.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for l in lignes {
            let (c, t) = l?;
            tvg.entry(c).or_default().push(t);
        }
    }
    let chaines: Vec<(String, Option<(i64, String, String)>)> = {
        let mut req = base.cnx.prepare(
            "SELECT c.id, l.epg_source, l.identifiant, l.origine FROM chaine c LEFT JOIN epg_lien l ON l.chaine = c.id WHERE c.origine <> 'rubrique'",
        )?;
        req.query_map([], |r| {
            let lien = match r.get::<_, Option<i64>>(1)? {
                Some(g) => Some((g, r.get(2)?, r.get(3)?)),
                None => None,
            };
            Ok((r.get(0)?, lien))
        })?
        .collect::<Result<_, _>>()?
    };
    let tx = base.cnx.transaction()?;
    {
        // ?4 : durée maximale du programme en cours (un long bloc passe après un programme détaillé).
        let mut en_cours = tx.prepare(
            "SELECT 1 FROM programme WHERE epg_source = ?1 AND identifiant = ?2 AND debut <= ?3 AND fin > ?3 AND fin - debut <= ?4 LIMIT 1",
        )?;
        let mut a_venir = tx.prepare("SELECT 1 FROM programme WHERE epg_source = ?1 AND identifiant = ?2 AND fin > ?3 LIMIT 1")?;
        let mut ecrire = tx.prepare(
            "INSERT INTO epg_lien (chaine, epg_source, identifiant, origine) VALUES (?1, ?2, ?3, 'auto')
             ON CONFLICT (chaine) DO UPDATE SET epg_source = excluded.epg_source, identifiant = excluded.identifiant",
        )?;
        let mut effacer = tx.prepare("DELETE FROM epg_lien WHERE chaine = ?1 AND origine = 'auto'")?;
        for (chaine, lien) in chaines {
            if lien.as_ref().is_some_and(|(_, _, origine)| origine == "manuel") {
                continue;
            }
            let mut candidats: Vec<(i64, String)> = lien.map(|(g, id, _)| (g, id)).into_iter().collect();
            for t in tvg.get(&chaine).into_iter().flatten() {
                candidats.extend(canaux.get(t).into_iter().flatten().cloned());
            }
            candidats.extend(canaux.get(&chaine.to_lowercase()).into_iter().flatten().cloned());
            candidats.extend(par_nom.get(&chaine).into_iter().flatten().cloned());
            // 1. programme détaillé en cours ; 2. long bloc en cours (chaînes qui diffusent en boucle :
            //    jamais effacé, seulement moins bien placé) ; 3. programme à venir.
            let mut choisi = None;
            for duree_max in [LONG_BLOC, i64::MAX] {
                for (g, id) in candidats.iter() {
                    if choisi.is_none() && en_cours.exists(params![g, id, maintenant, duree_max])? {
                        choisi = Some((g, id));
                    }
                }
            }
            if choisi.is_none() {
                for (g, id) in candidats.iter() {
                    if a_venir.exists(params![g, id, maintenant])? {
                        choisi = Some((g, id));
                        break;
                    }
                }
            }
            match choisi {
                Some((g, id)) => ecrire.execute(params![chaine, g, id])?,
                None => effacer.execute([&chaine])?,
            };
        }
    }
    tx.commit()?;
    Ok(())
}

/// Choix manuel du guide d'une chaîne (conservé à chaque actualisation) ; `None` rend la main au choix automatique.
pub fn lier(base: &Base, chaine: &str, guide: Option<(i64, &str)>) -> Result<(), Erreur> {
    match guide {
        Some((g, id)) => base.cnx.execute(
            "INSERT INTO epg_lien (chaine, epg_source, identifiant, origine) VALUES (?1, ?2, ?3, 'manuel')
             ON CONFLICT (chaine) DO UPDATE SET epg_source = excluded.epg_source, identifiant = excluded.identifiant, origine = 'manuel'",
            params![chaine, g, id],
        )?,
        None => base.cnx.execute("DELETE FROM epg_lien WHERE chaine = ?1", [chaine])?,
    };
    Ok(())
}

/// Programmes de la chaîne qui recouvrent `[depuis, jusqua[`, dans l'ordre.
pub fn programmes(base: &Base, chaine: &str, depuis: i64, jusqua: i64) -> Result<Vec<ProgrammeTv>, Erreur> {
    let mut req = base.cnx.prepare_cached(
        "SELECT p.debut, p.fin, p.titre, p.sous_titre, p.description, p.categorie
         FROM epg_lien l JOIN programme p ON p.epg_source = l.epg_source AND p.identifiant = l.identifiant
         WHERE l.chaine = ?1 AND p.fin > ?2 AND p.debut < ?3 ORDER BY p.debut",
    )?;
    let v = req
        .query_map(params![chaine, depuis, jusqua], |r| {
            Ok(ProgrammeTv {
                debut: r.get(0)?,
                fin: r.get(1)?,
                titre: r.get(2)?,
                sous_titre: r.get(3)?,
                description: r.get(4)?,
                categorie: r.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

/// Programme en cours et suivant de chaque chaîne demandée.
/// Seules les chaînes reliées à un guide sont interrogées : l'application demande toute la liste
/// (70 000 lignes avec les rubriques), une requête par chaîne prenait près d'une seconde.
pub fn en_cours_et_suivant(base: &Base, chaines: &[String], maintenant: i64) -> Result<Vec<EnCoursEtSuivant>, Erreur> {
    let liees: std::collections::HashSet<String> =
        base.cnx.prepare("SELECT DISTINCT chaine FROM epg_lien")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    chaines
        .iter()
        .map(|c| {
            if !liees.contains(c) {
                return Ok(EnCoursEtSuivant { chaine: c.clone(), en_cours: None, suivant: None });
            }
            let mut v = programmes(base, c, maintenant, maintenant + JOUR)?.into_iter().peekable();
            let en_cours = v.next_if(|p| p.debut <= maintenant);
            Ok(EnCoursEtSuivant { chaine: c.clone(), en_cours, suivant: v.next() })
        })
        .collect()
}

/// Nombre de chaînes visibles sans aucun programme à venir (pour juger les guides).
pub fn chaines_sans_programme(base: &Base, maintenant: i64) -> Result<u32, Erreur> {
    let n = base
        .cnx
        .query_row(
            "SELECT count(*) FROM chaine c WHERE c.visible = 1 AND c.parent IS NULL AND c.origine <> 'rubrique' AND NOT EXISTS (
               SELECT 1 FROM epg_lien l JOIN programme p ON p.epg_source = l.epg_source AND p.identifiant = l.identifiant
               WHERE l.chaine = c.id AND p.fin > ?1)",
            [maintenant],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(0);
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 10/12/2026 à 20:15 UTC.
    const MAINTENANT: i64 = 1_796_860_800 + 20 * 3600 + 900;

    fn base() -> Base {
        let base = Base::en_memoire().unwrap();
        base.cnx
            .execute_batch(
                "INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a'), (2, 'B', 'xtream', 'http://b');
                 INSERT INTO epg_source (id, type, source, priorite) VALUES (1, 'xtream', 1, 0), (2, 'xtream', 2, 1), (3, 'externe', NULL, 2);",
            )
            .unwrap();
        base
    }

    fn variante(base: &Base, id: i64, source: i64, chaine: &str, tvg: &str, statut: &str) {
        base.cnx
            .execute(
                "INSERT INTO variante (id, source, cle_stable, nom_brut, tvg_id, chaine, statut) VALUES (?1, ?2, ?1, 'x', ?3, ?4, ?5)",
                params![id, source, tvg, chaine, statut],
            )
            .unwrap();
    }

    /// Guide avec, pour chaque (identifiant, nom, titre), une chaîne et un programme 20:00-21:00 UTC.
    fn guide(entrees: &[(&str, &str, &str)]) -> String {
        let mut x = String::from("<tv>");
        for (id, nom, _) in entrees {
            x += &format!("<channel id=\"{id}\"><display-name>{nom}</display-name></channel>");
        }
        for (id, _, titre) in entrees {
            if !titre.is_empty() {
                x += &format!(
                    "<programme start=\"20261210200000 +0000\" stop=\"20261210210000 +0000\" channel=\"{id}\"><title>{titre}</title></programme>"
                );
            }
        }
        x + "</tv>"
    }

    fn charger(base: &mut Base, g: i64, entrees: &[(&str, &str, &str)]) -> BilanGuide {
        enregistrer(base, g, guide(entrees).as_bytes(), MAINTENANT).unwrap()
    }

    fn titre(base: &Base, chaine: &str) -> Option<String> {
        en_cours_et_suivant(base, &[chaine.to_string()], MAINTENANT).unwrap()[0].en_cours.as_ref().map(|p| p.titre.clone())
    }

    #[test]
    fn decalage_du_guide_applique_au_chargement() {
        let mut b = base();
        variante(&b, 1, 1, "TF1.fr", "tf1.guide", "auto");
        b.cnx.execute("UPDATE epg_source SET decalage_minutes = 60 WHERE id = 1", []).unwrap();
        charger(&mut b, 1, &[("tf1.guide", "TF1", "Décalé")]);
        relier(&mut b, MAINTENANT + 3600).unwrap();
        let p = programmes(&b, "TF1.fr", 0, i64::MAX).unwrap();
        assert_eq!(p[0].debut, 1_796_860_800 + 21 * 3600, "20:00 annoncé, 21:00 après décalage d'une heure");
    }

    #[test]
    fn tvg_id_d_abord() {
        let mut b = base();
        variante(&b, 1, 1, "TF1.fr", "tf1.guide", "auto");
        charger(&mut b, 1, &[("tf1.guide", "Une autre", "Par tvg-id"), ("TF1.fr", "TF1", "Par identifiant")]);
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "TF1.fr").as_deref(), Some("Par tvg-id"));
    }

    #[test]
    fn identifiant_puis_nom() {
        let mut b = base();
        charger(&mut b, 1, &[("tf1.fr", "rien", "Par identifiant"), ("x.m6", "M6", "Par nom")]);
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "TF1.fr").as_deref(), Some("Par identifiant"), "l'identifiant ne tient pas compte de la casse");
        assert_eq!(titre(&b, "M6.fr").as_deref(), Some("Par nom"));
    }

    #[test]
    fn pas_de_rattachement_croise() {
        let mut b = base();
        charger(&mut b, 1, &[("f3c", "France 3 Corse ViaStella", "Corse"), ("f3n", "France 3", "National")]);
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "France3.fr").as_deref(), Some("National"));
    }

    #[test]
    fn nom_ambigu_pas_de_lien() {
        let mut b = base();
        // Nom approximatif : il serait « à vérifier » pour une variante, donc jamais retenu pour un guide.
        charger(&mut b, 1, &[("x", "TF 1 Séries Films", "Douteux")]);
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "TF1.fr"), None);
        // Un tvg-id d'une variante « à vérifier » ne compte pas non plus.
        variante(&b, 1, 1, "TF1.fr", "x", "a_verifier");
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "TF1.fr"), None);
    }

    #[test]
    fn second_tvg_id_si_le_premier_est_vide() {
        let mut b = base();
        variante(&b, 1, 1, "TF1.fr", "vide", "auto");
        variante(&b, 2, 1, "TF1.fr", "vide", "auto");
        variante(&b, 3, 1, "TF1.fr", "plein", "auto");
        charger(&mut b, 1, &[("vide", "?", ""), ("plein", "?", "Le bon")]);
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "TF1.fr").as_deref(), Some("Le bon"));
    }

    #[test]
    fn faux_programme_au_nom_de_la_chaine_passe_au_guide_suivant() {
        let mut b = base();
        charger(&mut b, 1, &[("TF1.fr", "TF1", "FR - TF1 FHD"), ("LEquipe.fr", "FR - LA CHAINE EQUIPE FHD", "FR - LA CHAINE EQUIPE FHD")]);
        charger(&mut b, 2, &[("TF1.fr", "TF1", "Journal"), ("LEquipe.fr", "L'Équipe", "Football")]);
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "TF1.fr").as_deref(), Some("Journal"));
        assert_eq!(titre(&b, "LEquipe.fr").as_deref(), Some("Football"));
        // Un vrai titre qui contient un nom de chaîne reste.
        charger(&mut b, 1, &[("TF1.fr", "TF1", "TF1 Séries Films : la soirée")]);
        let gardes: u32 = b.cnx.query_row("SELECT count(*) FROM programme WHERE epg_source = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(gardes, 1);
    }

    #[test]
    fn emission_au_nom_d_une_autre_chaine_gardee() {
        let mut b = base();
        charger(&mut b, 1, &[("TF1.fr", "TF1", "Météo"), ("TMC.fr", "TMC", "Star Academy"), ("W9.fr", "W9", "FR - M6 FHD"), ("M6.fr", "FR: M6 HD", "M6")]);
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "TF1.fr").as_deref(), Some("Météo"), "et non un trou : La Chaîne Météo n'y est pour rien");
        assert_eq!(titre(&b, "TMC.fr").as_deref(), Some("Star Academy"));
        assert_eq!(titre(&b, "W9.fr"), None, "nom de flux, même celui d'une autre chaîne");
        assert_eq!(titre(&b, "M6.fr"), None, "nom de la chaîne elle-même");
    }

    #[test]
    fn faux_programmes_d_un_fournisseur_et_vrais_titres_gardes() {
        // Forme relevée sur un vrai guide : plusieurs flux d'une chaîne, certains avec
        // un bloc de 51 h au nom du flux, d'autres avec le vrai programme.
        let mut b = base();
        variante(&b, 1, 1, "LEquipe.fr", "10_1", "auto");
        variante(&b, 2, 1, "LEquipe.fr", "10_1", "auto");
        variante(&b, 3, 1, "LEquipe.fr", "4_2", "auto");
        let x = "<tv><channel id=\"10_1\"><display-name>FR - LA CHAINE EQUIPE FHD</display-name></channel>
            <channel id=\"4_2\"><display-name>FR: L'EQUIPE</display-name></channel>
            <programme start=\"20261209183950 +0000\" stop=\"20261211213950 +0000\" channel=\"10_1\"><title>Autre chose</title></programme>
            <programme start=\"20261210200000 +0000\" stop=\"20261210203000 +0000\" channel=\"10_1\"><title>FR - LA CHAINE EQUIPE FHD</title></programme>
            <programme start=\"20261210200000 +0000\" stop=\"20261210220000 +0000\" channel=\"4_2\"><title>L'Équipe du soir</title></programme>
            <programme start=\"20261210220000 +0000\" stop=\"20261210230000 +0000\" channel=\"4_2\"><title>L'Équipe de Greg</title></programme></tv>";
        enregistrer(&mut b, 1, x.as_bytes(), MAINTENANT).unwrap();
        relier(&mut b, MAINTENANT).unwrap();
        let e = &en_cours_et_suivant(&b, &["LEquipe.fr".into()], MAINTENANT).unwrap()[0];
        assert_eq!(e.en_cours.as_ref().map(|p| p.titre.as_str()), Some("L'Équipe du soir"));
        assert_eq!(e.suivant.as_ref().map(|p| p.titre.as_str()), Some("L'Équipe de Greg"));
    }

    #[test]
    fn long_bloc_garde_mais_apres_un_programme_detaille() {
        let mut b = base();
        let bloc = |id: &str, titre: &str| {
            format!("<channel id=\"{id}\"/><programme start=\"20261209000000\" stop=\"20261212000000\" channel=\"{id}\"><title>{titre}</title></programme>")
        };
        // Chaîne qui diffuse en boucle : son seul programme dure trois jours, il reste affiché.
        let x = format!("<tv>{}</tv>", bloc("M6.fr", "Les meilleurs clips en continu"));
        enregistrer(&mut b, 1, x.as_bytes(), MAINTENANT).unwrap();
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "M6.fr").as_deref(), Some("Les meilleurs clips en continu"));
        // Un autre guide détaille la même chaîne : il passe devant, même moins prioritaire.
        charger(&mut b, 2, &[("M6.fr", "M6", "Le 19.45")]);
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "M6.fr").as_deref(), Some("Le 19.45"));
    }

    #[test]
    fn guides_se_completent() {
        let mut b = base();
        charger(&mut b, 1, &[("M6.fr", "M6", "M6 par A")]);
        charger(&mut b, 2, &[("TF1.fr", "TF1", "TF1 par B"), ("M6.fr", "M6", "M6 par B")]);
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "TF1.fr").as_deref(), Some("TF1 par B"));
        assert_eq!(titre(&b, "M6.fr").as_deref(), Some("M6 par A"), "à égalité, le guide prioritaire");
    }

    #[test]
    fn meme_guide_deux_fois_sans_doublon() {
        let mut b = base();
        let g = [("TF1.fr", "TF1", "Journal")];
        charger(&mut b, 1, &g);
        charger(&mut b, 3, &g);
        charger(&mut b, 1, &g);
        relier(&mut b, MAINTENANT).unwrap();
        let p = programmes(&b, "TF1.fr", MAINTENANT - JOUR, MAINTENANT + JOUR).unwrap();
        assert_eq!(p.len(), 1);
    }

    #[test]
    fn candidat_vide_passe_au_suivant_apres_actualisation() {
        let mut b = base();
        charger(&mut b, 1, &[("TF1.fr", "TF1", "Par A")]);
        charger(&mut b, 2, &[("TF1.fr", "TF1", "Par B")]);
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "TF1.fr").as_deref(), Some("Par A"));
        // Le guide A n'a plus rien pour TF1 : on passe à B.
        charger(&mut b, 1, &[("TF1.fr", "TF1", "")]);
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "TF1.fr").as_deref(), Some("Par B"));
        // A revient : B, qui marche, est gardé (le dernier qui a marché passe d'abord).
        charger(&mut b, 1, &[("TF1.fr", "TF1", "Par A")]);
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "TF1.fr").as_deref(), Some("Par B"));
    }

    #[test]
    fn correction_manuelle_conservee() {
        let mut b = base();
        charger(&mut b, 1, &[("TF1.fr", "TF1", "Auto"), ("autre", "?", "Choisi")]);
        lier(&b, "TF1.fr", Some((1, "autre"))).unwrap();
        charger(&mut b, 1, &[("TF1.fr", "TF1", "Auto"), ("autre", "?", "Choisi")]);
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "TF1.fr").as_deref(), Some("Choisi"));
        lier(&b, "TF1.fr", None).unwrap();
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "TF1.fr").as_deref(), Some("Auto"));
    }

    #[test]
    fn guide_casse_garde_l_ancien() {
        let mut b = base();
        charger(&mut b, 1, &[("TF1.fr", "TF1", "Ancien")]);
        let casse = guide(&[("TF1.fr", "TF1", "Nouveau")]);
        assert!(enregistrer(&mut b, 1, &casse.as_bytes()[..casse.len() - 10], MAINTENANT).is_err());
        relier(&mut b, MAINTENANT).unwrap();
        assert_eq!(titre(&b, "TF1.fr").as_deref(), Some("Ancien"));
    }

    #[test]
    fn chaines_inconnues_non_gardees_et_en_cours_suivant() {
        let mut b = base();
        let x = "<tv><channel id=\"TF1.fr\"/><channel id=\"zz\"><display-name>Chaîne lointaine</display-name></channel>
            <programme start=\"20261210200000\" stop=\"20261210210000\" channel=\"TF1.fr\"><title>Un</title></programme>
            <programme start=\"20261210210000\" stop=\"20261210220000\" channel=\"TF1.fr\"><title>Deux</title></programme>
            <programme start=\"20261210200000\" stop=\"20261210210000\" channel=\"zz\"><title>Ailleurs</title></programme></tv>";
        let bilan = enregistrer(&mut b, 1, x.as_bytes(), MAINTENANT).unwrap();
        assert_eq!(bilan, BilanGuide { chaines_annoncees: 2, programmes_gardes: 2 });
        relier(&mut b, MAINTENANT).unwrap();
        let e = &en_cours_et_suivant(&b, &["TF1.fr".into()], MAINTENANT).unwrap()[0];
        assert_eq!((e.en_cours.as_ref().unwrap().titre.as_str(), e.suivant.as_ref().unwrap().titre.as_str()), ("Un", "Deux"));
        let total: u32 = b.cnx.query_row("SELECT count(*) FROM chaine WHERE visible = 1 AND parent IS NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(chaines_sans_programme(&b, MAINTENANT).unwrap(), total - 1);
    }
}
