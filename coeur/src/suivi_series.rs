// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Où l'on en est dans chaque série : épisodes vus et commencés, Reprendre, À suivre, favoris.
//! Le suivi tient à l'identité de la série (numéro TMDB, sinon titre et année) et au numéro de
//! l'épisode, jamais aux numéros du fournisseur, qui peuvent changer.

use crate::Erreur;
use crate::api::{Coeur, Identifiants};
use crate::base::Base;
use crate::episodes::{Episode, episodes};
use crate::series::{COLONNES, DEPUIS, IDENTITE, Serie, ligne};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeMap;

/// Mêmes règles que les films : vu à 95 %, rien retenu avant une minute.
pub(crate) const SEUIL_VU: f64 = 0.95;
const MINIMUM_REPRISE_S: u32 = 60;
/// Deux fichiers du même épisode : 4 % d'écart entre versions, jamais plus de 10 %.
const ECART_DUREE: f64 = 0.10;

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct SuiviEpisode {
    pub position_s: u32,
    /// 0 : inconnue.
    pub duree_s: u32,
    pub vu: bool,
    pub maj_le: i64,
}

/// Épisode à proposer (rangées Reprendre et À suivre), dans l'entrée regardée en dernier.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EpisodePropose {
    pub serie: Serie,
    pub episode: Episode,
}

/// Même saison et même numéro ne suffisent pas : certaines entrées mettent deux épisodes par fichier.
pub(crate) fn meme_episode(a: Option<u32>, b: Option<u32>) -> bool {
    match (a.filter(|&d| d > 0), b.filter(|&d| d > 0)) {
        (Some(a), Some(b)) => f64::from(a.abs_diff(b)) <= ECART_DUREE * f64::from(a.max(b)),
        _ => true,
    }
}

pub(crate) fn identite(base: &Base, source: i64, series_id: i64) -> Result<String, Erreur> {
    base.cnx
        .query_row(
            &format!("SELECT {IDENTITE} FROM serie e LEFT JOIN serie_reconnue r ON r.groupe = e.groupe WHERE e.source = ?1 AND e.series_id = ?2"),
            params![source, series_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| Erreur::Base(format!("série {series_id} inconnue")))
}

/// Entrées des sources actives pour cette série, celle qui la représente d'abord.
pub(crate) fn entrees(base: &Base, identite: &str) -> Result<Vec<(i64, i64)>, Erreur> {
    use rusqlite::types::Value;
    let (condition, valeur) = match identite.strip_prefix("tmdb:").and_then(|t| t.parse().ok()) {
        Some(t) => ("(e.tmdb = ?1 OR (e.tmdb IS NULL AND e.groupe IN (SELECT groupe FROM serie_reconnue WHERE tmdb = ?1)))", Value::Integer(t)),
        None => ("e.groupe = ?1 AND e.tmdb IS NULL", Value::Text(identite.into())),
    };
    let mut req = base.cnx.prepare(&format!(
        "SELECT e.source, e.series_id FROM serie e JOIN source s ON s.id = e.source AND s.active = 1
         WHERE {condition} ORDER BY e.principal DESC, e.modifiee_le DESC"
    ))?;
    let l = req.query_map([valeur], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    Ok(l)
}

pub(crate) fn suivis(base: &Base, identite: &str) -> Result<BTreeMap<(u32, u32), SuiviEpisode>, Erreur> {
    let mut req = base.cnx.prepare("SELECT saison, numero, position_s, duree_s, vu, maj_le FROM episode_suivi WHERE serie = ?1")?;
    let l = req
        .query_map([identite], |r| {
            Ok(((r.get(0)?, r.get(1)?), SuiviEpisode { position_s: r.get(2)?, duree_s: r.get(3)?, vu: r.get(4)?, maj_le: r.get(5)? }))
        })?
        .collect::<Result<_, _>>()?;
    Ok(l)
}

/// Une série reconnue sur TMDB change d'identité : son suivi la rejoint. Si les deux existent, un
/// épisode vu le reste et la position la plus récente l'emporte.
pub(crate) fn suivre_identites(cnx: &Connection) -> Result<(), Erreur> {
    let mut req = cnx.prepare(
        "SELECT t.serie, 'tmdb:' || r.tmdb FROM (SELECT serie FROM episode_suivi UNION SELECT serie FROM serie_suivi) t
         JOIN serie_reconnue r ON r.groupe = t.serie AND r.tmdb IS NOT NULL",
    )?;
    let l: Vec<(String, String)> = req.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    for (avant, apres) in l {
        cnx.execute(
            "INSERT INTO episode_suivi (serie, saison, numero, position_s, duree_s, vu, maj_le)
             SELECT ?2, saison, numero, position_s, duree_s, vu, maj_le FROM episode_suivi WHERE serie = ?1
             ON CONFLICT (serie, saison, numero) DO UPDATE SET vu = max(vu, excluded.vu), maj_le = max(maj_le, excluded.maj_le),
                 position_s = iif(excluded.maj_le > maj_le, excluded.position_s, position_s), duree_s = iif(excluded.maj_le > maj_le, excluded.duree_s, duree_s)",
            params![avant, apres],
        )?;
        cnx.execute(
            "INSERT INTO serie_suivi (serie, favori_le, retiree_le, source, series_id)
             SELECT ?2, favori_le, retiree_le, source, series_id FROM serie_suivi WHERE serie = ?1
             ON CONFLICT (serie) DO UPDATE SET favori_le = coalesce(favori_le, excluded.favori_le), retiree_le = coalesce(retiree_le, excluded.retiree_le)",
            params![avant, apres],
        )?;
        cnx.execute("DELETE FROM episode_suivi WHERE serie = ?1", [&avant])?;
        cnx.execute("DELETE FROM serie_suivi WHERE serie = ?1", [&avant])?;
    }
    Ok(())
}

/// Retient l'entrée regardée ; `reveiller` : la série revient dans À suivre si on l'en avait retirée.
fn toucher(base: &Base, serie: &str, source: i64, series_id: i64, reveiller: bool) -> Result<(), Erreur> {
    base.cnx.execute(
        "INSERT INTO serie_suivi (serie, source, series_id) VALUES (?1, ?2, ?3)
         ON CONFLICT (serie) DO UPDATE SET source = ?2, series_id = ?3, retiree_le = iif(?4, NULL, retiree_le)",
        params![serie, source, series_id, reveiller],
    )?;
    Ok(())
}

/// Retient où la lecture s'est arrêtée (toutes les 15 s environ et à la fermeture).
pub fn noter_position(base: &Base, source: i64, series_id: i64, saison: u32, numero: u32, position_s: u32, duree_s: u32) -> Result<(), Erreur> {
    let vu = duree_s > 0 && f64::from(position_s) >= SEUIL_VU * f64::from(duree_s);
    if !vu && position_s < MINIMUM_REPRISE_S {
        return Ok(());
    }
    let serie = identite(base, source, series_id)?;
    base.cnx.execute(
        "INSERT INTO episode_suivi (serie, saison, numero, position_s, duree_s, vu, maj_le) VALUES (?1, ?2, ?3, ?4, ?5, ?6, strftime('%s','now'))
         ON CONFLICT (serie, saison, numero) DO UPDATE SET position_s = ?4, duree_s = ?5, vu = max(vu, ?6), maj_le = strftime('%s','now')",
        params![serie, saison, numero, if vu { 0 } else { position_s }, duree_s, vu],
    )?;
    toucher(base, &serie, source, series_id, true)
}

/// Marque vus (ou non vus) un épisode, une saison (`numero` absent) ou toute la série (`saison`
/// absente, hors épisodes spéciaux) : les épisodes que cette entrée contient.
pub fn marquer_vu(base: &Base, source: i64, series_id: i64, saison: Option<u32>, numero: Option<u32>, vu: bool) -> Result<(), Erreur> {
    let serie = identite(base, source, series_id)?;
    base.cnx.execute(
        "INSERT INTO episode_suivi (serie, saison, numero, duree_s, vu, maj_le)
         SELECT ?1, saison, numero, coalesce(duree_s, 0), ?6, strftime('%s','now') FROM serie_episode
         WHERE source = ?2 AND series_id = ?3 AND (saison = ?4 OR (?4 IS NULL AND saison > 0)) AND (?5 IS NULL OR numero = ?5)
         ON CONFLICT (serie, saison, numero) DO UPDATE SET position_s = 0, duree_s = excluded.duree_s, vu = excluded.vu, maj_le = excluded.maj_le",
        params![serie, source, series_id, saison, numero, vu],
    )?;
    toucher(base, &serie, source, series_id, vu)
}

pub fn definir_favorite(base: &Base, source: i64, series_id: i64, favorite: bool) -> Result<(), Erreur> {
    let serie = identite(base, source, series_id)?;
    toucher(base, &serie, source, series_id, false)?;
    base.cnx.execute("UPDATE serie_suivi SET favori_le = iif(?2, coalesce(favori_le, strftime('%s','now')), NULL) WHERE serie = ?1", params![serie, favorite])?;
    Ok(())
}

pub(crate) fn est_favorite(base: &Base, source: i64, series_id: i64) -> Result<bool, Erreur> {
    let serie = identite(base, source, series_id)?;
    Ok(base.cnx.query_row("SELECT EXISTS (SELECT 1 FROM serie_suivi WHERE serie = ?1 AND favori_le IS NOT NULL)", [serie], |r| r.get(0))?)
}

/// Retire la série de Reprendre et d'À suivre, sans rien oublier ; elle revient dès qu'on la relance.
pub fn retirer_a_suivre(base: &Base, source: i64, series_id: i64) -> Result<(), Erreur> {
    let serie = identite(base, source, series_id)?;
    toucher(base, &serie, source, series_id, false)?;
    base.cnx.execute("UPDATE serie_suivi SET retiree_le = strftime('%s','now') WHERE serie = ?1", [serie])?;
    Ok(())
}

/// Épisode en cours, s'il est au moins aussi récent que le dernier vu ; sinon le premier non vu
/// après le plus avancé des vus, hors spéciaux ; sinon, rien de vu, le tout premier.
pub(crate) fn suivant(suivis: &BTreeMap<(u32, u32), SuiviEpisode>, episodes: &[Episode]) -> Option<Episode> {
    let maj = |e: &Episode| suivis.get(&(e.saison, e.numero)).map_or(0, |s| s.maj_le);
    let dernier_vu = episodes.iter().filter(|e| e.vu && e.position_s == 0).map(maj).max().unwrap_or(0);
    if let Some(e) = episodes.iter().filter(|e| e.position_s > 0 && maj(e) >= dernier_vu).max_by_key(|e| maj(e)) {
        return Some(e.clone());
    }
    let avance = episodes.iter().filter(|e| e.vu && e.saison > 0).map(|e| (e.saison, e.numero)).max();
    let apres = |e: &&Episode| !e.vu && e.saison > 0 && avance.is_none_or(|a| (e.saison, e.numero) > a);
    episodes.iter().find(apres).or_else(|| episodes.first().filter(|_| avance.is_none() && dernier_vu == 0)).cloned()
}

/// Séries suivies, la dernière regardée d'abord : `en_cours` pour Reprendre, sinon À suivre, où
/// l'arrivée d'un épisode fait aussi remonter la série.
pub fn a_continuer(base: &Base, en_cours: bool, limite: u32) -> Result<Vec<EpisodePropose>, Erreur> {
    let mut req = base.cnx.prepare(
        "SELECT t.serie, u.source, u.series_id FROM (SELECT serie, max(maj_le) AS maj FROM episode_suivi WHERE vu = 1 OR position_s > 0 GROUP BY serie) t
         LEFT JOIN serie_suivi u ON u.serie = t.serie WHERE u.retiree_le IS NULL
         ORDER BY max(t.maj, iif(?1, 0, coalesce((SELECT max(p.apparu_le) FROM serie_episode p WHERE p.source = u.source AND p.series_id = u.series_id), 0))) DESC, t.serie",
    )?;
    let series: Vec<(String, Option<i64>, Option<i64>)> = req.query_map([en_cours], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
    let mut l = Vec::new();
    for (identite, source, series_id) in series {
        if l.len() >= limite as usize {
            break;
        }
        // L'entrée regardée en dernier si elle existe toujours, sinon une autre version déjà lue.
        let mut possibles = entrees(base, &identite)?;
        possibles.sort_by_key(|e| Some(*e) != source.zip(series_id));
        let suivi = suivis(base, &identite)?;
        for (source, series_id) in possibles {
            let tous = episodes(base, source, series_id)?;
            if !tous.iter().any(|e| e.vu || e.position_s > 0) {
                continue; // fiche jamais lue, ou découpée autrement : rien d'elle n'a été regardé
            }
            if let Some(episode) = suivant(&suivi, &tous).filter(|e| (e.position_s > 0) == en_cours) {
                let serie = base.cnx.query_row(&format!("SELECT {COLONNES} FROM {DEPUIS} WHERE e.source = ?1 AND e.series_id = ?2"), params![source, series_id], ligne)?;
                l.push(EpisodePropose { serie, episode });
            }
            break;
        }
    }
    Ok(l)
}

/// Séries favorites encore au catalogue, la dernière ajoutée d'abord.
pub fn favorites(base: &Base, limite: u32) -> Result<Vec<Serie>, Erreur> {
    let mut req = base.cnx.prepare("SELECT serie FROM serie_suivi WHERE favori_le IS NOT NULL ORDER BY favori_le DESC, serie LIMIT ?1")?;
    let cles: Vec<String> = req.query_map([limite], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut une = base.cnx.prepare(&format!("SELECT {COLONNES} FROM {DEPUIS} WHERE e.source = ?1 AND e.series_id = ?2"))?;
    let mut l = Vec::new();
    for c in cles {
        if let Some((source, series_id)) = entrees(base, &c)?.first() {
            l.push(une.query_row(params![source, series_id], ligne)?);
        }
    }
    Ok(l)
}

/// Entrées suivies ou favorites dont la fiche manque ou date d'avant le dernier changement annoncé.
fn a_relire(base: &Base, source: i64, limite: u32) -> Result<Vec<i64>, Erreur> {
    let mut req = base.cnx.prepare("SELECT serie, source, series_id FROM serie_suivi ORDER BY favori_le IS NULL, serie")?;
    let suivies: Vec<(String, Option<i64>, Option<i64>)> = req.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
    let mut l = Vec::new();
    for (identite, s, id) in suivies {
        let toutes = entrees(base, &identite)?;
        let entree = s.zip(id).filter(|e| toutes.contains(e)).or_else(|| toutes.first().copied());
        let Some((_, id)) = entree.filter(|e| e.0 == source) else { continue };
        let perimee: bool = base.cnx.query_row(
            "SELECT fiche_le IS NULL OR fiche_le < coalesce(modifiee_le, 0) FROM serie WHERE source = ?1 AND series_id = ?2",
            params![source, id],
            |r| r.get(0),
        )?;
        if perimee && l.len() < limite as usize {
            l.push(id);
        }
    }
    Ok(l)
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    /// À appeler toutes les 15 s environ pendant la lecture et à la fermeture.
    pub fn noter_position_episode(&self, source: i64, series_id: i64, saison: u32, numero: u32, position_s: u32, duree_s: u32) -> Result<(), Erreur> {
        noter_position(&self.base.lock().unwrap(), source, series_id, saison, numero, position_s, duree_s)
    }

    /// Un épisode, une saison (`numero` absent) ou toute la série (`saison` absente).
    pub fn marquer_episodes_vus(&self, source: i64, series_id: i64, saison: Option<u32>, numero: Option<u32>, vu: bool) -> Result<(), Erreur> {
        marquer_vu(&self.base.lock().unwrap(), source, series_id, saison, numero, vu)
    }

    pub fn definir_serie_favorite(&self, source: i64, series_id: i64, favorite: bool) -> Result<(), Erreur> {
        definir_favorite(&self.base.lock().unwrap(), source, series_id, favorite)
    }

    /// Retire de Reprendre et d'À suivre sans rien oublier.
    pub fn retirer_serie_a_suivre(&self, source: i64, series_id: i64) -> Result<(), Erreur> {
        retirer_a_suivre(&self.base.lock().unwrap(), source, series_id)
    }

    /// Épisodes commencés, un par série.
    pub fn episodes_a_reprendre(&self, limite: u32) -> Result<Vec<EpisodePropose>, Erreur> {
        a_continuer(&self.base.lock().unwrap(), true, limite)
    }

    /// Prochain épisode des séries suivies, sans celles de Reprendre.
    pub fn episodes_a_suivre(&self, limite: u32) -> Result<Vec<EpisodePropose>, Erreur> {
        a_continuer(&self.base.lock().unwrap(), false, limite)
    }

    pub fn series_favorites(&self, limite: u32) -> Result<Vec<Serie>, Erreur> {
        favorites(&self.base.lock().unwrap(), limite)
    }

    /// Après une actualisation de la source : relit une à une les fiches des séries suivies qui ont
    /// changé (nouvel épisode, nouvelle saison). Rend le nombre de fiches relues.
    pub async fn relire_series_suivies(&self, source: i64, identifiants: Identifiants, limite: u32) -> Result<u32, Erreur> {
        let ids = a_relire(&self.base.lock().unwrap(), source, limite)?;
        let mut relues = 0;
        for id in ids {
            self.fiche_serie(source, id, identifiants.clone()).await?;
            relues += 1;
            tokio::time::sleep(std::time::Duration::from_millis(500)).await; // fournisseur ménagé
        }
        Ok(relues)
    }
}

#[cfg(test)]
#[path = "suivi_series_tests.rs"]
mod tests;
