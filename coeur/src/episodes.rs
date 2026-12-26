// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Épisodes d'une série, lus dans sa fiche (`get_series_info`) à l'ouverture et gardés un jour.
//! Les saisons sont reconstruites depuis les épisodes : la liste `seasons` du fournisseur est vide
//! une fois sur deux ou ne correspond pas.

use crate::Erreur;
use crate::api::{Coeur, Identifiants};
use crate::base::Base;
use crate::lecture::Lecture;
use crate::masque::{encoder, masquer};
use crate::series::{COLONNES, DEPUIS, Serie, ligne, rassembler};
use crate::suivi_series::{SuiviEpisode, identite, meme_episode, suivis};
use crate::xtream::{entier, json, texte};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const FICHE_DELAI_S: i64 = 24 * 3600;
/// Un épisode reste annoncé « nouveau » un mois, ou jusqu'à ce qu'on le commence.
const NOUVEAU_S: i64 = 30 * 24 * 3600;

/// Un épisode d'une entrée du fournisseur, avec où l'on en est.
#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct Episode {
    pub saison: u32,
    pub numero: u32,
    /// Titre du fournisseur sans le nom de la série ni « S01E02 » ; absent : « Épisode 2 ».
    pub titre: Option<String>,
    pub resume: Option<String>,
    pub image: Option<String>,
    pub duree_s: Option<u32>,
    /// Hauteur d'image relevée sur le fichier par le fournisseur (bandes noires comptées).
    pub hauteur: Option<u32>,
    /// Langue de la piste audio du fichier (« FR »), relevée par le fournisseur.
    pub langue: Option<String>,
    /// Première diffusion, « 2008-01-20 ».
    pub diffuse_le: Option<String>,
    pub ajoute_le: Option<i64>,
    /// 0 : à lire depuis le début.
    pub position_s: u32,
    pub vu: bool,
    /// Arrivé chez le fournisseur depuis que l'app connaît la série, et pas encore commencé.
    pub nouveau: bool,
}

/// `numero` 0 : épisodes spéciaux, rangés à la fin.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Saison {
    pub numero: u32,
    pub vus: u32,
    pub episodes: Vec<Episode>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FicheSerie {
    pub serie: Serie,
    pub resume: Option<String>,
    pub acteurs: Option<String>,
    pub favori: bool,
    pub saisons: Vec<Saison>,
    /// Épisode du bouton principal (« Reprendre S2 E4 », « Lire S1 E1 ») ; absent : tout est vu.
    pub suivant: Option<Episode>,
}

/// Une entrée du fournisseur pour la même série (langue, qualité annoncée).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct VersionSerie {
    pub source: i64,
    pub series_id: i64,
    pub langue: Option<String>,
    /// Relevée sur les fichiers si `hauteur` est connue, sinon annoncée par le nom.
    pub qualite: Option<String>,
    /// Hauteur la plus fréquente des épisodes, si la fiche a déjà été lue.
    pub hauteur: Option<u32>,
    pub episodes: Option<u32>,
}

/// Réponse de `get_series_info`, avant enregistrement.
#[derive(Debug, Default)]
pub(crate) struct FicheLue {
    pub tmdb: Option<i64>,
    pub resume: Option<String>,
    /// (numéro de l'épisode chez le fournisseur, extension, épisode).
    pub episodes: Vec<(i64, Option<String>, Episode)>,
}

/// « FR - Lost - S01E02 - Le Réveil » → « Le Réveil » ; rien si le titre ne dit que le numéro.
fn titre_propre(titre: &str) -> Option<String> {
    let o = titre.as_bytes();
    let chiffres = |mut i: usize| {
        let d = i;
        while o.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        (i > d).then_some(i)
    };
    let apres = (0..o.len()).filter(|&i| matches!(o[i], b'S' | b's') && (i == 0 || !o[i - 1].is_ascii_alphanumeric())).find_map(|i| {
        let j = chiffres(i + 1)?;
        matches!(o.get(j), Some(b'E' | b'e')).then(|| chiffres(j + 1))?
    });
    let t = titre[apres.unwrap_or(0)..].trim_matches([' ', '-', ':', '_', '.']);
    let generique = crate::nettoyage::simplifier(t).split_whitespace().collect::<Vec<_>>().as_slice().first().is_some_and(|m| matches!(*m, "EPISODE" | "EP" | "FOLGE" | "AFLEVERING"))
        && t.split_whitespace().skip(1).all(|m| m.chars().all(|c| c.is_ascii_digit()));
    (!t.is_empty() && !generique).then(|| t.to_string())
}

/// Code ISO 639-2 d'une piste audio (« fre ») → code court de l'app. Liste fermée : inconnu = rien.
fn langue_audio(code: &str) -> Option<&'static str> {
    Some(match code.trim().to_ascii_lowercase().as_str() {
        "fre" | "fra" | "fr" => "FR",
        "eng" | "en" => "EN",
        "ger" | "deu" | "de" => "DE",
        "dut" | "nld" | "nl" => "NL",
        "spa" | "es" => "ES",
        "ita" | "it" => "IT",
        "por" | "pt" => "PT",
        "jpn" | "ja" => "JA",
        "kor" | "ko" => "KO",
        "chi" | "zho" | "zh" => "ZH",
        "tur" | "tr" => "TR",
        "ara" | "ar" => "AR",
        "hin" | "hi" => "HI",
        "rus" | "ru" => "RU",
        "pol" | "pl" => "PL",
        "swe" | "sv" => "SV",
        "dan" | "da" => "DA",
        "nor" | "nob" | "no" => "NO",
        "fin" | "fi" => "FI",
        "heb" | "he" => "HE",
        _ => return None,
    })
}

fn petit(v: &Value) -> Option<u32> {
    entier(v).and_then(|n| u32::try_from(n).ok())
}

/// Lit une fiche : `episodes` par saison (objet ou tableau), nombres acceptés en texte, un seul
/// épisode par saison et numéro (le dernier ajouté).
pub(crate) fn lire_fiche(reponse: &str) -> Result<FicheLue, Erreur> {
    let v = json(reponse)?;
    let i = &v["info"];
    if !i.is_object() && v["episodes"].is_null() {
        return Err(Erreur::ReponseInvalide("fiche de la série absente".into()));
    }
    // (saison donnée par le rangement, épisodes)
    let rayons: Vec<(Option<u32>, &Value)> = match &v["episodes"] {
        Value::Object(m) => m.iter().map(|(s, l)| (s.trim().parse().ok(), l)).collect(),
        Value::Array(a) => a.iter().map(|l| (None, l)).collect(),
        _ => Vec::new(),
    };
    let mut uniques: BTreeMap<(u32, u32), (i64, Option<String>, Episode)> = BTreeMap::new();
    for (rayon, l) in rayons {
        for e in l.as_array().map_or(std::slice::from_ref(l), Vec::as_slice) {
            let (Some(id), Some(saison), Some(numero)) = (entier(&e["id"]), petit(&e["season"]).or(rayon), petit(&e["episode_num"])) else { continue };
            let d = &e["info"];
            let positif = |v: &Value| petit(v).filter(|&n| n > 0);
            let hauteur = positif(&d["video"]["height"]).map(|h| h.max(positif(&d["video"]["width"]).unwrap_or(0) * 9 / 16));
            let ep = Episode {
                saison,
                numero,
                titre: texte(&e["title"]).as_deref().and_then(titre_propre),
                resume: texte(&d["plot"]).or_else(|| texte(&d["overview"])),
                image: texte(&d["movie_image"]).or_else(|| texte(&d["cover_big"])),
                duree_s: positif(&d["duration_secs"]),
                hauteur,
                langue: texte(&d["audio"]["tags"]["language"]).as_deref().and_then(langue_audio).map(str::to_owned),
                diffuse_le: texte(&d["air_date"]).or_else(|| texte(&d["releasedate"])).filter(|t| t.len() == 10),
                ajoute_le: entier(&e["added"]).filter(|&t| t > 0),
                ..Default::default()
            };
            let extension = texte(&e["container_extension"]).filter(|x| x.len() <= 8 && x.chars().all(|c| c.is_ascii_alphanumeric()));
            let garde = uniques.get(&(saison, numero)).is_none_or(|a| a.2.ajoute_le <= ep.ajoute_le);
            if garde {
                uniques.insert((saison, numero), (id, extension, ep));
            }
        }
    }
    Ok(FicheLue {
        tmdb: entier(&i["tmdb"]).or_else(|| entier(&i["tmdb_id"])).filter(|&t| t > 0),
        resume: texte(&i["plot"]).or_else(|| texte(&i["description"])),
        episodes: uniques.into_values().collect(),
    })
}

/// Garde la fiche. Sans épisode, les anciens restent (réponse vide ≠ série vidée). Le numéro TMDB
/// vaut pour l'entrée, et pour son groupe s'il n'est pas encore reconnu.
pub(crate) fn enregistrer_fiche(base: &mut Base, source: i64, series_id: i64, f: &FicheLue) -> Result<(), Erreur> {
    let tx = base.cnx.transaction()?;
    let avant: Option<(Option<i64>, String)> =
        tx.query_row("SELECT tmdb, groupe FROM serie WHERE source = ?1 AND series_id = ?2", params![source, series_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    let Some((tmdb, groupe)) = avant else {
        return Err(Erreur::Base(format!("série {series_id} inconnue")));
    };
    tx.execute(
        "UPDATE serie SET tmdb = coalesce(?3, tmdb), resume = coalesce(?4, resume), fiche_le = strftime('%s','now') WHERE source = ?1 AND series_id = ?2",
        params![source, series_id, f.tmdb, f.resume],
    )?;
    if !f.episodes.is_empty() {
        let mut req = tx.prepare("SELECT saison, numero, apparu_le FROM serie_episode WHERE source = ?1 AND series_id = ?2")?;
        let connus: BTreeMap<(u32, u32), Option<i64>> = req.query_map(params![source, series_id], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?.collect::<Result<_, _>>()?;
        let maintenant: i64 = tx.query_row("SELECT CAST(strftime('%s','now') AS INTEGER)", [], |r| r.get(0))?;
        // Des numéros ont disparu : saisons redécoupées, on ne sait plus ce qui est nouveau.
        let ajout = !connus.is_empty() && connus.keys().all(|c| f.episodes.iter().any(|(_, _, e)| (e.saison, e.numero) == *c));
        tx.execute("DELETE FROM serie_episode WHERE source = ?1 AND series_id = ?2", params![source, series_id])?;
        let mut req = tx.prepare(
            "INSERT INTO serie_episode (source, series_id, saison, numero, episode_id, titre, resume, image, extension, duree_s, hauteur, langue, diffuse_le, ajoute_le, apparu_le)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        )?;
        for (id, extension, e) in &f.episodes {
            let apparu_le = connus.get(&(e.saison, e.numero)).copied().unwrap_or(ajout.then_some(maintenant));
            req.execute(params![source, series_id, e.saison, e.numero, id, e.titre, e.resume, e.image, extension, e.duree_s, e.hauteur, e.langue, e.diffuse_le, e.ajoute_le, apparu_le])?;
        }
    }
    if let Some(t) = f.tmdb.filter(|t| Some(*t) != tmdb) {
        // `essai` 0 et titre vide : la reconnaissance complétera (titre traduit, genre, affiche).
        tx.execute(
            "INSERT INTO serie_reconnue (groupe, tmdb, essai) VALUES (?1, ?2, 0) ON CONFLICT (groupe) DO UPDATE SET tmdb = ?2, essai = 0 WHERE tmdb IS NULL",
            params![groupe, t],
        )?;
        rassembler(&tx)?;
        crate::suivi_series::suivre_identites(&tx)?;
    }
    tx.commit()?;
    Ok(())
}

/// Épisodes connus d'une entrée, dans l'ordre (spéciaux à la fin), avec le suivi de la série.
pub(crate) fn episodes(base: &Base, source: i64, series_id: i64) -> Result<Vec<Episode>, Erreur> {
    let vus: BTreeMap<(u32, u32), SuiviEpisode> = suivis(base, &identite(base, source, series_id)?)?;
    let mut req = base.cnx.prepare(
        "SELECT saison, numero, titre, resume, image, duree_s, hauteur, langue, diffuse_le, ajoute_le,
                coalesce(apparu_le > strftime('%s','now') - ?3, 0) FROM serie_episode
         WHERE source = ?1 AND series_id = ?2 ORDER BY saison = 0, saison, numero",
    )?;
    let l = req
        .query_map(params![source, series_id, NOUVEAU_S], |r| {
            let mut e = Episode {
                saison: r.get(0)?,
                numero: r.get(1)?,
                titre: r.get(2)?,
                resume: r.get(3)?,
                image: r.get(4)?,
                duree_s: r.get(5)?,
                hauteur: r.get(6)?,
                langue: r.get(7)?,
                diffuse_le: r.get(8)?,
                ajoute_le: r.get(9)?,
                nouveau: r.get(10)?,
                ..Default::default()
            };
            if let Some(s) = vus.get(&(e.saison, e.numero)).filter(|s| meme_episode(e.duree_s, Some(s.duree_s))) {
                (e.position_s, e.vu) = (s.position_s, s.vu);
                e.nouveau &= !e.vu && e.position_s == 0;
            }
            Ok(e)
        })?
        .collect::<Result<_, _>>()?;
    Ok(l)
}

/// Fiche telle que gardée sur l'appareil ; `None` si elle n'a jamais été lue.
pub fn fiche_gardee(base: &Base, source: i64, series_id: i64) -> Result<Option<FicheSerie>, Erreur> {
    let lue = base
        .cnx
        .query_row(
            &format!("SELECT {COLONNES}, e.resume, e.acteurs FROM {DEPUIS} WHERE e.source = ?1 AND e.series_id = ?2 AND e.fiche_le IS NOT NULL"),
            params![source, series_id],
            |r| Ok((ligne(r)?, r.get(13)?, r.get(14)?)),
        )
        .optional()?;
    let Some((serie, resume, acteurs)) = lue else { return Ok(None) };
    let tous = episodes(base, source, series_id)?;
    let suivant = crate::suivi_series::suivant(&suivis(base, &identite(base, source, series_id)?)?, &tous);
    let mut saisons: Vec<Saison> = Vec::new();
    for e in tous {
        if saisons.last().is_none_or(|s| s.numero != e.saison) {
            saisons.push(Saison { numero: e.saison, vus: 0, episodes: Vec::new() });
        }
        if let Some(s) = saisons.last_mut() {
            s.vus += u32::from(e.vu);
            s.episodes.push(e);
        }
    }
    let favori = crate::suivi_series::est_favorite(base, source, series_id)?;
    Ok(Some(FicheSerie { serie, resume, acteurs, favori, saisons, suivant }))
}

/// Entrées de la même série, française d'abord, puis la plus haute image connue.
pub fn versions(base: &Base, source: i64, series_id: i64) -> Result<Vec<VersionSerie>, Erreur> {
    let mut req = base.cnx.prepare(
        "SELECT e.langue, e.qualite, (SELECT p.hauteur FROM serie_episode p WHERE p.source = e.source AND p.series_id = e.series_id AND p.hauteur IS NOT NULL
                 GROUP BY p.hauteur ORDER BY count(*) DESC, p.hauteur DESC LIMIT 1),
                (SELECT nullif(count(*), 0) FROM serie_episode p WHERE p.source = e.source AND p.series_id = e.series_id)
         FROM serie e WHERE e.source = ?1 AND e.series_id = ?2",
    )?;
    let mut l = crate::suivi_series::entrees(base, &identite(base, source, series_id)?)?
        .into_iter()
        .map(|(source, series_id)| {
            req.query_row(params![source, series_id], |r| {
                let hauteur: Option<u32> = r.get(2)?;
                let qualite = hauteur.map(|h| crate::versions_films::qualite_de_hauteur(h).to_string()).or(r.get(1)?);
                Ok(VersionSerie { source, series_id, langue: r.get(0)?, qualite, hauteur, episodes: r.get(3)? })
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    l.sort_by_key(|v| (v.langue.as_deref() != Some("FR"), v.langue.clone(), std::cmp::Reverse(v.hauteur)));
    Ok(l)
}

/// `{serveur}/series/{utilisateur}/{mot_de_passe}/{episode_id}.{extension}`.
pub fn adresse_episode(serveur: &str, utilisateur: &str, mot_de_passe: &str, episode_id: i64, extension: &str) -> String {
    format!("{}/series/{}/{}/{episode_id}.{extension}", serveur.trim_end_matches('/'), encoder(utilisateur), encoder(mot_de_passe))
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    /// Fiche déjà lue, à montrer tout de suite pendant que `fiche_serie` vérifie.
    pub fn fiche_serie_gardee(&self, source: i64, series_id: i64) -> Result<Option<FicheSerie>, Erreur> {
        fiche_gardee(&self.base.lock().unwrap(), source, series_id)
    }

    /// Fiche et épisodes, redemandés au fournisseur si la copie a plus d'un jour ou si la liste
    /// annonce un changement depuis. En cas d'échec, l'erreur est rendue : la copie reste lisible.
    pub async fn fiche_serie(&self, source: i64, series_id: i64, identifiants: Identifiants) -> Result<FicheSerie, Erreur> {
        let s = self.source_xtream(source)?;
        let fraiche: bool = self.base.lock().unwrap().cnx.query_row(
            "SELECT coalesce((SELECT fiche_le > strftime('%s','now') - ?3 AND fiche_le >= coalesce(modifiee_le, 0) FROM serie WHERE source = ?1 AND series_id = ?2), 0)",
            params![source, series_id, FICHE_DELAI_S],
            |r| r.get(0),
        )?;
        if !fraiche {
            let (u, p) = (identifiants.utilisateur, identifiants.mot_de_passe);
            let adresse = crate::xtream::adresse_api(&s.adresse, &u, &p, Some(&format!("get_series_info&series_id={series_id}")));
            let octets = crate::reseau::telecharger(&self.client, &adresse, s.agent.as_deref(), &u, &p).await?;
            let mut lue = lire_fiche(&String::from_utf8_lossy(&octets))?;
            for (_, _, e) in &mut lue.episodes {
                e.image = e.image.as_ref().map(|i| masquer(i, &u, &p));
            }
            enregistrer_fiche(&mut self.base.lock().unwrap(), source, series_id, &lue)?;
        }
        fiche_gardee(&self.base.lock().unwrap(), source, series_id)?.ok_or_else(|| Erreur::Base(format!("série {series_id} inconnue")))
    }

    pub fn versions_serie(&self, source: i64, series_id: i64) -> Result<Vec<VersionSerie>, Erreur> {
        versions(&self.base.lock().unwrap(), source, series_id)
    }

    /// Le même épisode dans une autre entrée de la série, sa fiche étant lue au besoin ; `None` si
    /// elle ne l'a pas ou si la durée ne correspond pas (deux épisodes par fichier).
    pub async fn episode_dans_version(&self, source: i64, series_id: i64, saison: u32, numero: u32, duree_s: Option<u32>, identifiants: Identifiants) -> Result<Option<crate::suivi_series::EpisodePropose>, Erreur> {
        let f = self.fiche_serie(source, series_id, identifiants).await?;
        let episode = f.saisons.into_iter().flat_map(|s| s.episodes).find(|e| (e.saison, e.numero) == (saison, numero) && meme_episode(e.duree_s, duree_s));
        Ok(episode.map(|episode| crate::suivi_series::EpisodePropose { serie: f.serie, episode }))
    }

    /// Ouvre un épisode : prend une place de connexion comme un film (`variante()` vaut 0).
    pub fn ouvrir_episode(&self, source: i64, series_id: i64, saison: u32, numero: u32, identifiants: Identifiants) -> Result<Arc<Lecture>, Erreur> {
        let s = self.source_xtream(source)?;
        let (id, extension): (i64, String) = self
            .base
            .lock()
            .unwrap()
            .cnx
            .query_row(
                "SELECT episode_id, coalesce(extension, 'mp4') FROM serie_episode WHERE source = ?1 AND series_id = ?2 AND saison = ?3 AND numero = ?4",
                params![source, series_id, saison, numero],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| Erreur::Base(format!("épisode S{saison} E{numero} inconnu")))?;
        let adresse = adresse_episode(&s.adresse, &identifiants.utilisateur, &identifiants.mot_de_passe, id, &extension);
        let jeton = self.connexions_de(source, s.limite_connexions).prendre()?;
        Ok(Arc::new(Lecture { variante: 0, adresse, jeton: Mutex::new(Some(jeton)) }))
    }
}

#[cfg(test)]
#[path = "episodes_tests.rs"]
mod tests;
