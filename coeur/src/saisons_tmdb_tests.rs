// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tests de `saisons_tmdb.rs`.

use super::*;
use crate::episodes::{FicheLue, enregistrer_fiche};
use crate::series::Serie;

const SAISON: &str = r#"{"episodes":[{"episode_number":1,"name":"Pilote","overview":"","still_path":"/s.jpg","air_date":"2020-01-01"},
    {"episode_number":2,"name":"Deux","overview":"Suite","air_date":"2020-01-08"},{"episode_number":3,"name":"Trois","air_date":"2026-12-20"},{"episode_number":4,"name":"Quatre","air_date":null}]}"#;

fn aujourdhui() -> i64 {
    jour("2026-12-22").unwrap()
}

fn ep(saison: u32, numero: u32, date: Option<&str>) -> Episode {
    Episode { saison, numero, titre: Some(format!("F{numero}")), resume: Some("fournisseur".into()), diffuse_le: date.map(str::to_owned), ..Default::default() }
}

#[test]
fn saisons_decoupees_pareil_ou_rien() {
    let c = |l| completer(l, SAISON, aujourdhui()).unwrap();
    let s = c(vec![ep(1, 1, None), ep(1, 2, None)]);
    let l = &s.episodes;
    assert_eq!((l[0].titre.as_deref(), l[0].resume.as_deref(), l[0].image.as_deref()), (Some("Pilote"), Some("fournisseur"), Some("https://image.tmdb.org/t/p/w300/s.jpg")), "saison en cours : la suite est à venir");
    assert!(s.manquants.is_empty(), "diffusé avant-hier : le fournisseur a un peu de retard");
    let s = c(vec![ep(1, 1, None)]);
    assert_eq!((s.episodes[0].titre.as_deref(), s.manquants.len()), (Some("F1"), 0), "il manque un vieil épisode, sans date pour vérifier : découpage douteux");
    assert_eq!(c(vec![ep(1, 1, None), ep(1, 5, None)]).episodes[0].titre.as_deref(), Some("F1"));
}

#[test]
fn episodes_manquants_si_les_dates_concordent() {
    let c = |l| completer(l, SAISON, aujourdhui()).unwrap();
    let s = c(vec![ep(1, 2, Some("2020-01-09"))]);
    assert_eq!((s.episodes[0].titre.as_deref(), s.manquants), (Some("Deux"), vec![1]), "un jour d'écart accepté");
    let s = c(vec![ep(1, 1, Some("2020-01-08"))]);
    assert_eq!((s.episodes[0].titre.as_deref(), s.manquants), (Some("F1"), vec![]), "numéros décalés : rien n'est affirmé");
    assert!(c(vec![ep(1, 1, Some("2020-01-01")), ep(1, 9, None)]).manquants.is_empty(), "numéro inconnu de TMDB");
    assert!(c(vec![ep(0, 1, Some("2020-01-01"))]).manquants.is_empty(), "épisodes spéciaux");
    // La moitié des épisodes doit être datée.
    assert!(!dates_concordent([(Some(1), Some(1)), (None, Some(2)), (None, Some(3))].into_iter()));
    assert!(!dates_concordent([(None, None)].into_iter()) && !dates_concordent(std::iter::empty()));
    assert_eq!((jour("bientôt"), jour("2020-13-01"), jour("1970-01-02")), (None, None, Some(1)));
}

#[test]
fn saisons_manquantes_et_prochaine_diffusion() {
    let serie = r#"{"next_episode_to_air":{"air_date":"2027-01-14","season_number":5,"episode_number":1},"seasons":[
        {"season_number":0,"episode_count":3,"air_date":"2015-01-01"},{"season_number":1,"episode_count":2,"air_date":"2015-10-14"},
        {"season_number":2,"episode_count":6,"air_date":"2017-04-19"},{"season_number":3,"episode_count":6,"air_date":"2018-11-14"},{"season_number":5,"episode_count":1,"air_date":"2027-01-14"}]}"#;
    let a = |l: &[Episode]| actualite(l, serie, aujourdhui()).unwrap();
    let s1 = [ep(1, 1, Some("2015-10-14")), ep(1, 2, None)];
    assert_eq!(a(&s1), ActualiteSerie { prochain_le: Some("2027-01-14".into()), saisons_manquantes: vec![2, 3] }, "ni les spéciaux ni la saison à venir");
    let trop = [ep(1, 1, Some("2015-10-14")), ep(1, 2, None), ep(1, 3, None)];
    assert!(a(&trop).saisons_manquantes.is_empty(), "saison plus longue que sur TMDB : tout est peut-être dedans");
    assert!(a(&[ep(1, 1, Some("2016-02-02"))]).saisons_manquantes.is_empty() && a(&[ep(1, 1, None)]).saisons_manquantes.is_empty() && a(&[]).saisons_manquantes.is_empty());
    assert!(a(&[ep(1, 1, Some("2015-10-14")), ep(4, 1, None)]).saisons_manquantes.is_empty(), "saison inconnue de TMDB");
    // Réponse gardée depuis une semaine : la date est passée.
    assert_eq!(actualite(&s1, serie, jour("2027-01-15").unwrap()).unwrap().prochain_le, None);
    assert_eq!(actualite(&s1, "{}", aujourdhui()).unwrap(), ActualiteSerie::default());
}

/// Clé fausse, aucun réseau : tout vient de la réserve.
#[tokio::test]
async fn rappel_apres_une_longue_pause() {
    let d = std::env::temp_dir().join(format!("teloche-rappel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let c = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
    let demander = async || c.rappel_serie(1, 1, Some(7), Some("cle".into()), "fr-FR".into()).await.unwrap().map(|r| (r.jours, r.episodes.iter().map(|e| (e.saison, e.numero, e.resume.clone().unwrap())).collect::<Vec<_>>()));
    {
        let mut b = c.base.lock().unwrap();
        b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://127.0.0.1:9')").unwrap();
        crate::series::enregistrer_series(&mut b, 1, &[(Serie { source: 1, series_id: 1, titre: "Lost".into(), ..Default::default() }, String::new())]).unwrap();
        let e = |s, n| (i64::from(s * 100 + n), None, Episode { saison: s, numero: n, ..Default::default() });
        enregistrer_fiche(&mut b, 1, 1, &FicheLue { episodes: vec![e(1, 1), e(1, 2), e(1, 3), e(2, 1), e(2, 2)], ..Default::default() }).unwrap();
        let r = |cle: &str, json: &str| b.cnx.execute("INSERT INTO tmdb_reserve VALUES (?1, ?2, strftime('%s','now'))", [cle, json]).unwrap();
        r("tv/7/season/1?language=fr-FR", r#"{"episodes":[{"episode_number":1,"overview":"un","air_date":"2020-01-01"},{"episode_number":2,"overview":"","air_date":"2020-01-01"},{"episode_number":3,"overview":"trois","air_date":"2020-01-01"}]}"#);
        r("tv/7/season/2?language=fr-FR", r#"{"episodes":[{"episode_number":1,"overview":"quatre","air_date":"2020-01-01"},{"episode_number":2,"overview":"à ne pas dire","air_date":"2020-01-01"}]}"#);
        crate::suivi_series::marquer_vu(&b, 1, 1, Some(1), None, true).unwrap();
        crate::suivi_series::marquer_vu(&b, 1, 1, Some(2), Some(1), true).unwrap();
    }
    assert!(demander().await.is_none(), "regardée aujourd'hui");
    c.base.lock().unwrap().cnx.execute_batch("UPDATE episode_suivi SET maj_le = maj_le - 30 * 86400").unwrap();
    assert_eq!(demander().await, Some((30, vec![(1, 3, "trois".into()), (2, 1, "quatre".into())])), "trois derniers, sans celui qui n'a pas de résumé, jamais l'épisode à voir");
    crate::suivi_series::marquer_vu(&c.base.lock().unwrap(), 1, 1, None, None, true).unwrap();
    c.base.lock().unwrap().cnx.execute_batch("UPDATE episode_suivi SET maj_le = maj_le - 30 * 86400").unwrap();
    assert!(demander().await.is_none(), "série finie");
    let _ = std::fs::remove_dir_all(&d);
}
