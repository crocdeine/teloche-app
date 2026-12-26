// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Page d'une plateforme pour les séries : même modèle et mêmes filtres que les films
//! (`page_plateforme.rs`). « En cours » : commencée, ou un épisode déjà vu, tant qu'il en reste à voir.

use crate::Erreur;
use crate::api::Coeur;
use crate::base::Base;
use crate::films::RangeeFilms;
use crate::page_plateforme::{FiltresPlateforme, StatutFilm, TriPlateforme, composer};
use crate::series::{COLONNES, DEPUIS, IDENTITE, Serie, ligne, rangees_series};
use rusqlite::params;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RangeeSeries {
    pub titre: String,
    pub series: Vec<Serie>,
    /// Filtres de la grille ouverte par « Voir tout ».
    pub voir_tout: FiltresPlateforme,
}

#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct PagePlateformeSeries {
    pub nombre: u32,
    pub vedettes: Vec<Serie>,
    pub rangees: Vec<RangeeSeries>,
    /// Décennies présentes (`nom` : « 1990 »), la plus récente d'abord.
    pub decennies: Vec<RangeeFilms>,
}

/// Séries de la plateforme selon les filtres.
pub fn series_plateforme(base: &Base, f: &FiltresPlateforme, limite: u32) -> Result<Vec<Serie>, Erreur> {
    let suivie = format!("EXISTS (SELECT 1 FROM episode_suivi u WHERE u.serie = {IDENTITE} AND (u.vu = 1 OR u.position_s > 0))");
    let statut = match f.statut {
        StatutFilm::Tous => "1".into(),
        StatutFilm::NonVus => format!("NOT {suivie}"),
        // Terminée : tous les épisodes connus de l'entrée regardée sont vus (hors spéciaux), aucun
        // n'est entamé. Aucun épisode connu (sauvegarde relue) : on ne sait pas, elle reste.
        StatutFilm::EnCours => format!(
            "{suivie} AND (EXISTS (SELECT 1 FROM episode_suivi u WHERE u.serie = {IDENTITE} AND u.position_s > 0)
              OR (SELECT count(*) = 0 OR sum(coalesce(u.vu, 0) = 0) > 0 FROM serie_suivi v
                  JOIN serie_episode n ON n.source = v.source AND n.series_id = v.series_id AND n.saison > 0
                  LEFT JOIN episode_suivi u ON u.serie = v.serie AND u.saison = n.saison AND u.numero = n.numero
                  WHERE v.serie = {IDENTITE}))"
        ),
        StatutFilm::Favoris => format!("EXISTS (SELECT 1 FROM serie_suivi v WHERE v.serie = {IDENTITE} AND v.favori_le IS NOT NULL)"),
    };
    let tri = match f.tri {
        TriPlateforme::Populaires => "t.rang IS NULL, t.rang",
        TriPlateforme::Ajoutes => "e.modifiee_le IS NULL, e.modifiee_le DESC",
        TriPlateforme::MieuxNotes => "coalesce(t.votes, 0) < 100, coalesce(t.note, e.note) IS NULL, coalesce(t.note, e.note) DESC",
        TriPlateforme::Annee => "e.annee IS NULL, e.annee DESC",
        TriPlateforme::Titre => "3 COLLATE NOCASE",
    };
    let mut req = base.cnx.prepare(&format!(
        "SELECT {COLONNES} FROM {DEPUIS} JOIN tmdb_plateforme_serie t ON t.tmdb = coalesce(e.tmdb, r.tmdb) AND t.plateforme = ?1
         WHERE e.principal = 1 AND (?2 IS NULL OR coalesce(r.genre, e.genre) = ?2)
           AND (?3 IS NULL OR e.annee / 10 * 10 = ?3) AND (?4 IS NULL OR coalesce(t.note, e.note) >= ?4) AND {statut}
         ORDER BY {tri}, 3 COLLATE NOCASE LIMIT ?5"
    ))?;
    let l = req.query_map(params![f.plateforme, f.genre, f.decennie, f.note_min, limite], ligne)?.collect::<Result<_, _>>()?;
    Ok(l)
}

pub fn page_series(base: &Base, plateforme: &str) -> Result<PagePlateformeSeries, Erreur> {
    let mut req = base.cnx.prepare(&format!(
        "SELECT e.annee / 10 * 10 AS d, count(*) FROM {DEPUIS} JOIN tmdb_plateforme_serie t ON t.tmdb = coalesce(e.tmdb, r.tmdb) AND t.plateforme = ?1
         WHERE e.principal = 1 GROUP BY d ORDER BY d DESC"
    ))?;
    let decennies: Vec<(Option<i64>, u32)> = req.query_map([plateforme], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let nombre = decennies.iter().map(|d| d.1).sum();
    let cle = |s: &Serie| s.tmdb.map_or((0, s.source, s.series_id), |t| (t, 0, 0));
    let (vedettes, rangees) = composer(plateforme, nombre, rangees_series(base, false, Some(plateforme))?, |f, n| series_plateforme(base, f, n), cle, |s| s.modifiee_le)?;
    let mut decennies: Vec<RangeeFilms> = decennies.into_iter().filter_map(|(d, n)| Some(RangeeFilms { nom: d?.to_string(), nombre: n })).collect();
    if nombre < 12 || decennies.len() < 2 {
        decennies.clear();
    }
    // Mêmes rangées que les films, accordées au féminin.
    let feminin = |t: String| t.replace("Ajoutés ", "Ajoutées ").replace("Mieux notés ", "Mieux notées ");
    let rangees = rangees.into_iter().map(|r| RangeeSeries { titre: feminin(r.titre), series: r.elements, voir_tout: r.voir_tout }).collect();
    Ok(PagePlateformeSeries { nombre, vedettes, rangees, decennies })
}

#[uniffi::export]
impl Coeur {
    /// Page Séries d'une plateforme : carrousel, rangées sans doublons, décennies. Les rangées
    /// Reprendre et À suivre restent sur la page Séries.
    pub fn page_plateforme_series(&self, plateforme: String) -> Result<PagePlateformeSeries, Erreur> {
        page_series(&self.base.lock().unwrap(), &plateforme)
    }

    /// Genres présents dans la plateforme, pour le filtre de sa page.
    pub fn genres_plateforme_series(&self, plateforme: String) -> Result<Vec<RangeeFilms>, Erreur> {
        rangees_series(&self.base.lock().unwrap(), false, Some(&plateforme))
    }

    /// Grille filtrée des séries d'une plateforme.
    pub fn series_plateforme(&self, filtres: FiltresPlateforme, limite: u32) -> Result<Vec<Serie>, Erreur> {
        series_plateforme(&self.base.lock().unwrap(), &filtres, limite)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::episodes::{Episode, FicheLue, enregistrer_fiche};

    #[test]
    fn page_et_grille() {
        let mut b = Base::en_memoire().unwrap();
        b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a')").unwrap();
        let l: Vec<_> = (1..=60)
            .map(|i| (Serie { source: 1, series_id: i, titre: format!("Titre{i}x"), annee: Some(1960 + i as u32), genre: Some("Drame".into()), modifiee_le: Some(i * 86_400), ..Default::default() }, String::new()))
            .collect();
        crate::series::enregistrer_series(&mut b, 1, &l).unwrap();
        b.cnx.execute_batch("UPDATE serie SET tmdb = series_id; INSERT INTO tmdb_plateforme_serie (tmdb, plateforme, rang, note, votes) SELECT series_id, 'Netflix', series_id, series_id / 10.0, 500 FROM serie").unwrap();
        let p = page_series(&b, "Netflix").unwrap();
        assert_eq!((p.nombre, p.vedettes.iter().map(|s| s.series_id).collect::<Vec<_>>()), (60, vec![1, 2, 3, 4, 5]));
        assert_eq!(p.rangees.iter().map(|r| r.titre.as_str()).collect::<Vec<_>>(), ["Populaires (TMDB)", "Ajoutées récemment", "Mieux notées (TMDB)", "Drame"]);
        assert_eq!(p.decennies.first().map(|d| d.nom.as_str()), Some("2020"));
        assert_eq!(page_series(&b, "Disney+").unwrap(), PagePlateformeSeries::default());
        // Statuts.
        enregistrer_fiche(&mut b, 1, 7, &FicheLue { tmdb: Some(7), resume: None, episodes: [(0, 1), (1, 1), (1, 2)].map(|(saison, numero)| (i64::from(saison * 10 + numero), None, Episode { saison, numero, ..Default::default() })).into() }).unwrap();
        crate::suivi_series::marquer_vu(&b, 1, 7, Some(1), Some(1), true).unwrap();
        crate::suivi_series::definir_favorite(&b, 1, 8, true).unwrap();
        let ids = |statut| series_plateforme(&b, &FiltresPlateforme { plateforme: "Netflix".into(), statut, ..Default::default() }, 100).unwrap().iter().map(|s| s.series_id).collect::<Vec<_>>();
        assert_eq!((ids(StatutFilm::EnCours), ids(StatutFilm::Favoris), ids(StatutFilm::NonVus).len()), (vec![7], vec![8], 59));
        // Tout vu, hors spéciaux : terminée ; un épisode relancé : de nouveau en cours.
        crate::suivi_series::marquer_vu(&b, 1, 7, None, None, true).unwrap();
        assert_eq!((ids(StatutFilm::EnCours), ids(StatutFilm::NonVus).len()), (vec![], 59));
        crate::suivi_series::noter_position(&b, 1, 7, 1, 1, 600, 3000).unwrap();
        assert_eq!(ids(StatutFilm::EnCours), [7]);
    }
}
