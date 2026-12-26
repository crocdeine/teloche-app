// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Ce que TMDB apprend sur les saisons : titres et résumés des épisodes, épisodes et saisons que le
//! fournisseur n'a pas, prochaine diffusion, et rappel des derniers épisodes vus. Les deux ne
//! découpent pas toujours les saisons pareil : au moindre doute, rien n'est affirmé.

use crate::Erreur;
use crate::api::Coeur;
use crate::base::Base;
use crate::episodes::{Episode, episodes};
use crate::masque::encoder;
use crate::reconnaissance_films::sans_introuvable;
use crate::suivi_series::{identite, suivant, suivis};
use crate::xmltv::jours_depuis_1970;
use crate::xtream::{json, texte};
use serde_json::Value;

/// Un fournisseur ajoute les épisodes avec un peu de retard sur leur diffusion.
const RETARD_JOURS: i64 = 14;
/// Pause à partir de laquelle « Où en étais-je ? » est proposé.
const PAUSE_JOURS: i64 = 14;
/// Épisodes rappelés.
const RAPPELES: usize = 3;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SaisonCompletee {
    pub episodes: Vec<Episode>,
    /// Numéros déjà diffusés que le fournisseur n'a pas ; vide au moindre doute.
    pub manquants: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct ActualiteSerie {
    /// Prochaine diffusion annoncée, « 2027-01-14 » (pays d'origine).
    pub prochain_le: Option<String>,
    /// Saisons déjà diffusées que le fournisseur n'a pas ; vide au moindre doute.
    pub saisons_manquantes: Vec<u32>,
}

/// Derniers épisodes vus, du plus ancien au plus récent.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Rappel {
    /// Jours écoulés depuis la dernière lecture.
    pub jours: u32,
    pub episodes: Vec<Episode>,
}

/// « 2008-01-20 » en jours depuis 1970.
fn jour(date: &str) -> Option<i64> {
    let mut p = date.splitn(3, '-').map(|x| x.parse::<i64>().ok());
    let (an, mois, jour) = (p.next()??, p.next()??, p.next()??);
    ((1..=12).contains(&mois) && (1..=31).contains(&jour)).then(|| jours_depuis_1970(an, mois, jour))
}

fn numero(v: &Value) -> Option<u32> {
    v.as_u64().and_then(|n| u32::try_from(n).ok())
}

fn tableau(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

/// Dates de diffusion pareilles des deux côtés, à un jour près : seule preuve que les numéros
/// désignent les mêmes épisodes. Il en faut une pour la moitié d'entre eux, et 9 sur 10 justes.
fn dates_concordent(paires: impl Iterator<Item = (Option<i64>, Option<i64>)>) -> bool {
    let (mut total, mut datees, mut justes) = (0, 0, 0);
    for (a, b) in paires {
        total += 1;
        if let (Some(a), Some(b)) = (a, b) {
            datees += 1;
            justes += u32::from((a - b).abs() <= 1);
        }
    }
    datees > 0 && datees * 2 >= total && justes * 10 >= datees * 9
}

/// Titres, résumés et images de `/tv/{id}/season/{n}` dans la langue de l'app, si la saison est
/// découpée pareil : mêmes dates, ou mêmes numéros aux épisodes à venir ou tout récents près.
fn completer(mut l: Vec<Episode>, reponse: &str, aujourdhui: i64) -> Result<SaisonCompletee, Erreur> {
    let v = json(reponse)?;
    let tmdb = tableau(&v["episodes"]);
    let de = |n: u32| tmdb.iter().find(|e| numero(&e["episode_number"]) == Some(n));
    let date = |e: &Value| e["air_date"].as_str().and_then(jour);
    let memes_dates = dates_concordent(l.iter().map(|x| (x.diffuse_le.as_deref().and_then(jour), de(x.numero).and_then(date))));
    let absents: Vec<u32> = tmdb
        .iter()
        .filter(|e| date(e).is_some_and(|d| d < aujourdhui - RETARD_JOURS))
        .filter_map(|e| numero(&e["episode_number"]))
        .filter(|n| !l.iter().any(|x| x.numero == *n))
        .collect();
    let connus = l.iter().all(|x| de(x.numero).is_some());
    if connus && (memes_dates || absents.is_empty()) {
        for x in &mut l {
            let Some(e) = de(x.numero) else { continue };
            x.titre = texte(&e["name"]).or(x.titre.take());
            x.resume = texte(&e["overview"]).or(x.resume.take());
            x.image = texte(&e["still_path"]).map(|c| format!("https://image.tmdb.org/t/p/w300{c}")).or(x.image.take());
            x.diffuse_le = texte(&e["air_date"]).or(x.diffuse_le.take());
        }
    }
    let speciaux = l.first().is_none_or(|x| x.saison == 0);
    Ok(SaisonCompletee { episodes: l, manquants: if connus && memes_dates && !speciaux { absents } else { Vec::new() } })
}

/// Prochaine diffusion et saisons absentes, d'après `/tv/{id}` et les épisodes connus.
fn actualite(l: &[Episode], reponse: &str, aujourdhui: i64) -> Result<ActualiteSerie, Erreur> {
    let v = json(reponse)?;
    let prochain_le = texte(&v["next_episode_to_air"]["air_date"]).filter(|d| jour(d).is_some_and(|d| d >= aujourdhui));
    let mut ici: Vec<u32> = l.iter().map(|e| e.saison).filter(|&s| s > 0).collect();
    ici.dedup();
    let tmdb = tableau(&v["seasons"]);
    let de = |n: u32| tmdb.iter().find(|s| numero(&s["season_number"]) == Some(n));
    let debut = |s: &Value| s["air_date"].as_str().and_then(jour);
    // Chaque saison du fournisseur existe, n'est pas plus longue, et commence à la même date.
    let tient = ici.iter().all(|&n| {
        let compte = l.iter().filter(|e| e.saison == n).count() as u64;
        de(n).is_some_and(|s| s["episode_count"].as_u64().is_some_and(|c| compte <= c))
    });
    let premiers = l.iter().filter(|e| e.saison > 0 && e.numero == 1);
    let memes_dates = dates_concordent(premiers.map(|e| (e.diffuse_le.as_deref().and_then(jour), de(e.saison).and_then(debut))));
    let mut saisons_manquantes = Vec::new();
    if tient && memes_dates {
        let absente = |s: &&Value| debut(s).is_some_and(|d| d < aujourdhui - RETARD_JOURS) && s["episode_count"].as_u64() > Some(0);
        saisons_manquantes = tmdb.iter().filter(absente).filter_map(|s| numero(&s["season_number"])).filter(|n| *n > 0 && !ici.contains(n)).collect();
        saisons_manquantes.sort_unstable();
    }
    Ok(ActualiteSerie { prochain_le, saisons_manquantes })
}

/// Après une longue pause : derniers épisodes vus avant celui à voir. `None` : rien à rappeler.
fn rappel(base: &Base, source: i64, series_id: i64, maintenant: i64) -> Result<Option<Rappel>, Erreur> {
    let suivi = suivis(base, &identite(base, source, series_id)?)?;
    let tous = episodes(base, source, series_id)?;
    let Some(a_voir) = suivant(&suivi, &tous) else { return Ok(None) };
    let dernier = suivi.values().filter(|s| s.vu || s.position_s > 0).map(|s| s.maj_le).max().unwrap_or(maintenant);
    let jours = (maintenant - dernier) / 86_400;
    let vus: Vec<Episode> = tous.into_iter().filter(|e| e.vu && e.saison > 0 && (e.saison, e.numero) < (a_voir.saison, a_voir.numero)).collect();
    if jours < PAUSE_JOURS || vus.is_empty() {
        return Ok(None);
    }
    Ok(Some(Rappel { jours: u32::try_from(jours).unwrap_or(u32::MAX), episodes: vus[vus.len().saturating_sub(RAPPELES)..].to_vec() }))
}

/// Fiche complète d'une série sur TMDB : une seule adresse, donc une seule réponse en réserve.
pub(crate) fn chemin_fiche(tmdb: i64, langue: &str) -> String {
    let court = encoder(&langue.split('-').next().unwrap_or("fr").to_ascii_lowercase());
    format!(
        "tv/{tmdb}?language={}&append_to_response=images,videos,aggregate_credits&include_image_language={court},en,null&include_video_language={court},en",
        encoder(langue)
    )
}

impl Coeur {
    fn maintenant(&self) -> Result<i64, Erreur> {
        Ok(self.base.lock().unwrap().cnx.query_row("SELECT CAST(strftime('%s','now') AS INTEGER)", [], |r| r.get(0))?)
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    /// Épisodes d'une saison avec les titres, résumés et images de TMDB si la saison est découpée
    /// pareil des deux côtés, sinon tels que le fournisseur les donne ; et ceux qui lui manquent.
    pub async fn saison_completee(&self, source: i64, series_id: i64, saison: u32, tmdb: i64, cle_tmdb: String, langue: String) -> Result<SaisonCompletee, Erreur> {
        let reponse = sans_introuvable(self.tmdb_en_reserve(&format!("tv/{tmdb}/season/{saison}?language={}", encoder(&langue)), &cle_tmdb).await.map(Some))?;
        let aujourdhui = self.maintenant()? / 86_400;
        let l: Vec<Episode> = episodes(&self.base.lock().unwrap(), source, series_id)?.into_iter().filter(|e| e.saison == saison).collect();
        match reponse {
            Some(r) => completer(l, &r, aujourdhui),
            None => Ok(SaisonCompletee { episodes: l, manquants: Vec::new() }),
        }
    }

    /// Prochaine diffusion et saisons que le fournisseur n'a pas.
    pub async fn actualite_serie(&self, source: i64, series_id: i64, tmdb: i64, cle_tmdb: String, langue: String) -> Result<ActualiteSerie, Erreur> {
        let reponse = self.tmdb_en_reserve(&chemin_fiche(tmdb, &langue), &cle_tmdb).await?;
        let aujourdhui = self.maintenant()? / 86_400;
        actualite(&episodes(&self.base.lock().unwrap(), source, series_id)?, &reponse, aujourdhui)
    }

    /// « Où en étais-je ? » : résumés des derniers épisodes vus, après deux semaines sans regarder.
    /// `None` si la pause est courte, la série finie, ou si aucun résumé n'est connu.
    pub async fn rappel_serie(&self, source: i64, series_id: i64, tmdb: Option<i64>, cle_tmdb: Option<String>, langue: String) -> Result<Option<Rappel>, Erreur> {
        let maintenant = self.maintenant()?;
        let Some(mut r) = rappel(&self.base.lock().unwrap(), source, series_id, maintenant)? else { return Ok(None) };
        if let (Some(tmdb), Some(cle)) = (tmdb, cle_tmdb) {
            let mut saisons: Vec<u32> = r.episodes.iter().map(|e| e.saison).collect();
            saisons.dedup();
            for saison in saisons {
                // Sans réseau, les résumés du fournisseur suffisent s'il en a.
                let Ok(s) = self.saison_completee(source, series_id, saison, tmdb, cle.clone(), langue.clone()).await else { continue };
                for e in r.episodes.iter_mut().filter(|e| e.saison == saison) {
                    if let Some(complet) = s.episodes.iter().find(|x| x.numero == e.numero) {
                        *e = complet.clone();
                    }
                }
            }
        }
        r.episodes.retain(|e| e.resume.as_ref().is_some_and(|t| !t.is_empty()));
        Ok(Some(r).filter(|r| !r.episodes.is_empty()))
    }
}

#[cfg(test)]
#[path = "saisons_tmdb_tests.rs"]
mod tests;
