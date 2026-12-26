// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Séries dans la sauvegarde (clé `series`) : favoris, épisodes vus et commencés, par
//! identité de série. `groupe` (« LOST|2004 ») permet de la retrouver sur un appareil neuf, avant
//! toute reconnaissance TMDB.

use crate::Erreur;
use crate::sauvegarde::{entier, liste, refus, requis, texte};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

pub(crate) struct SerieS {
    serie: String,
    groupe: Option<String>,
    favori_le: Option<i64>,
    retiree_le: Option<i64>,
    episodes: Vec<EpisodeS>,
}
struct EpisodeS {
    saison: i64,
    numero: i64,
    position_s: i64,
    duree_s: i64,
    vu: bool,
    maj_le: i64,
}

pub(crate) fn exporter(c: &Connection) -> Result<Vec<Value>, Erreur> {
    let mut req = c.prepare("SELECT saison, numero, position_s, duree_s, vu, maj_le FROM episode_suivi WHERE serie = ?1 AND (vu = 1 OR position_s > 0) ORDER BY saison, numero")?;
    let mut series = c.prepare(
        "SELECT t.serie, coalesce(e.groupe, (SELECT min(r.groupe) FROM serie_reconnue r WHERE 'tmdb:' || r.tmdb = t.serie)), u.favori_le, u.retiree_le
         FROM (SELECT serie FROM episode_suivi WHERE vu = 1 OR position_s > 0 UNION SELECT serie FROM serie_suivi WHERE favori_le IS NOT NULL) t
         LEFT JOIN serie_suivi u ON u.serie = t.serie LEFT JOIN serie e ON e.source = u.source AND e.series_id = u.series_id ORDER BY t.serie",
    )?;
    let l: Vec<(String, Option<String>, Option<i64>, Option<i64>)> = series.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
    l.into_iter()
        .map(|(serie, groupe, favori_le, retiree_le)| {
            let episodes: Vec<Value> = req
                .query_map([&serie], |r| {
                    Ok(json!({ "saison": r.get::<_, i64>(0)?, "numero": r.get::<_, i64>(1)?, "position_s": r.get::<_, i64>(2)?,
                        "duree_s": r.get::<_, i64>(3)?, "vu": r.get::<_, bool>(4)?, "maj_le": r.get::<_, i64>(5)? }))
                })?
                .collect::<Result<_, _>>()?;
            Ok(json!({ "serie": serie, "groupe": groupe, "favori_le": favori_le, "retiree_le": retiree_le, "episodes": episodes }))
        })
        .collect()
}

pub(crate) fn lire(v: &Value) -> Result<Vec<SerieS>, Erreur> {
    let date = |v: &Value, cle: &str| entier(v, cle, 0, 100_000_000_000);
    liste(v, "series")?
        .iter()
        .map(|s| {
            let serie = requis(s, "serie")?;
            let valide = match serie.strip_prefix("tmdb:") {
                Some(t) => t.parse::<u32>().is_ok_and(|t| t > 0),
                None => serie.contains('|'),
            };
            if !valide {
                return Err(refus("série"));
            }
            let episodes = liste(s, "episodes")?
                .iter()
                .map(|e| {
                    Ok(EpisodeS {
                        saison: entier(e, "saison", 0, 100_000)?.ok_or_else(|| refus("saison"))?,
                        numero: entier(e, "numero", 0, 1_000_000)?.ok_or_else(|| refus("épisode"))?,
                        position_s: entier(e, "position_s", 0, 100_000)?.unwrap_or(0),
                        duree_s: entier(e, "duree_s", 0, 100_000)?.unwrap_or(0),
                        vu: e["vu"].as_bool().unwrap_or(false),
                        maj_le: date(e, "maj_le")?.unwrap_or(0),
                    })
                })
                .collect::<Result<_, Erreur>>()?;
            Ok(SerieS { serie, groupe: texte(s, "groupe")?, favori_le: date(s, "favori_le")?, retiree_le: date(s, "retiree_le")?, episodes })
        })
        .collect()
}

/// Ajoute ce qui manque ; ce que l'appareil sait déjà d'un épisode l'emporte. Rend le nombre de
/// séries complétées.
pub(crate) fn restaurer(c: &Connection, series: &[SerieS]) -> Result<u32, Erreur> {
    // Suivi local encore au nom du titre alors que la série est reconnue : réuni d'abord.
    crate::suivi_series::suivre_identites(c)?;
    let mut n = 0;
    for s in series {
        if let (Some(t), Some(g)) = (s.serie.strip_prefix("tmdb:").and_then(|t| t.parse::<i64>().ok()), &s.groupe) {
            c.execute("INSERT OR IGNORE INTO serie_reconnue (groupe, tmdb, essai) VALUES (?1, ?2, 0)", params![g, t])?;
        }
        // Reconnue ici depuis la sauvegarde : son identité est le numéro TMDB.
        let serie: String = c.query_row("SELECT coalesce((SELECT 'tmdb:' || tmdb FROM serie_reconnue WHERE groupe = ?1 AND tmdb IS NOT NULL), ?1)", [&s.serie], |r| r.get(0))?;
        let mut ajouts = 0;
        for e in &s.episodes {
            ajouts += c.execute(
                "INSERT INTO episode_suivi (serie, saison, numero, position_s, duree_s, vu, maj_le) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT DO NOTHING",
                params![serie, e.saison, e.numero, e.position_s, e.duree_s, e.vu, e.maj_le],
            )?;
        }
        ajouts += c.execute(
            "INSERT INTO serie_suivi (serie, favori_le, retiree_le) VALUES (?1, ?2, ?3)
             ON CONFLICT (serie) DO UPDATE SET favori_le = excluded.favori_le WHERE favori_le IS NULL AND excluded.favori_le IS NOT NULL",
            params![serie, s.favori_le, s.retiree_le],
        )?;
        n += u32::from(ajouts > 0);
    }
    crate::suivi_series::suivre_identites(c)?;
    crate::series::rassembler(c)?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::Base;
    use crate::episodes::{Episode, FicheLue, enregistrer_fiche};
    use crate::series::{Serie, enregistrer_series};
    use crate::suivi_series::{a_continuer, definir_favorite, favorites, noter_position};

    fn base() -> Base {
        let mut b = Base::en_memoire().unwrap();
        b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a')").unwrap();
        let s = |series_id, titre: &str| (Serie { source: 1, series_id, titre: titre.into(), annee: Some(2004), ..Default::default() }, String::new());
        enregistrer_series(&mut b, 1, &[s(1, "FR - Lost"), s(2, "FR - Autre")]).unwrap();
        b
    }
    fn fiche(tmdb: Option<i64>) -> FicheLue {
        let ep = |numero| (i64::from(numero), None, Episode { saison: 1, numero, duree_s: Some(2400), ..Default::default() });
        FicheLue { tmdb, resume: None, episodes: vec![ep(1), ep(2), ep(3)] }
    }

    #[test]
    fn aller_retour_sur_un_appareil_neuf() {
        let mut b = base();
        enregistrer_fiche(&mut b, 1, 1, &fiche(Some(4607))).unwrap();
        noter_position(&b, 1, 1, 1, 1, 2390, 2400).unwrap();
        noter_position(&b, 1, 1, 1, 2, 700, 2400).unwrap();
        definir_favorite(&b, 1, 2, true).unwrap();
        let v = json!({ "series": exporter(&b.cnx).unwrap() });
        assert_eq!((v["series"][0]["serie"].as_str(), v["series"][1]["groupe"].as_str()), (Some("AUTRE|2004"), Some("LOST|2004")));

        // Appareil neuf : aucune fiche lue, aucun numéro TMDB connu.
        let mut neuf = base();
        assert_eq!(restaurer(&neuf.cnx, &lire(&v).unwrap()).unwrap(), 2);
        assert_eq!(restaurer(&neuf.cnx, &lire(&v).unwrap()).unwrap(), 0, "deuxième restauration : rien de neuf");
        assert_eq!(favorites(&neuf, 5).unwrap().iter().map(|s| s.series_id).collect::<Vec<_>>(), [2]);
        enregistrer_fiche(&mut neuf, 1, 1, &fiche(None)).unwrap();
        let r = a_continuer(&neuf, true, 5).unwrap();
        assert_eq!(r.iter().map(|p| (p.serie.series_id, p.episode.numero, p.episode.position_s)).collect::<Vec<_>>(), [(1, 2, 700)], "retrouvée par son titre");
        assert_eq!(exporter(&neuf.cnx).unwrap()[1]["episodes"], v["series"][1]["episodes"]);
    }

    #[test]
    fn sauvegarde_d_avant_la_reconnaissance() {
        let mut b = base();
        enregistrer_fiche(&mut b, 1, 1, &fiche(None)).unwrap();
        noter_position(&b, 1, 1, 1, 1, 2390, 2400).unwrap();
        let v = json!({ "series": exporter(&b.cnx).unwrap() });
        let mut autre = base();
        enregistrer_fiche(&mut autre, 1, 1, &fiche(Some(4607))).unwrap();
        noter_position(&autre, 1, 1, 1, 1, 900, 2400).unwrap();
        assert_eq!(restaurer(&autre.cnx, &lire(&v).unwrap()).unwrap(), 0, "l'appareil sait déjà");
        assert_eq!(a_continuer(&autre, true, 5).unwrap()[0].episode.position_s, 900);
    }

    #[test]
    fn fichier_douteux_refuse() {
        for s in [json!({ "serie": "tmdb:abc" }), json!({ "serie": "sans barre" }), json!({ "serie": "A|1", "episodes": [{ "saison": -1, "numero": 1 }] }), json!({ "serie": "A|1", "episodes": 3 })] {
            assert!(lire(&json!({ "series": [s] })).is_err(), "{s}");
        }
        assert!(lire(&json!({})).unwrap().is_empty(), "sauvegarde d'avant les séries");
    }
}
