// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tests de `reconnaissance_series.rs`.

use super::*;
use crate::episodes::{Episode, FicheLue, enregistrer_fiche};
use crate::series::enregistrer_series;

const DALLAS: &str = r#"{"results":[
    {"id":1,"name":"Dallas","original_name":"Dallas","first_air_date":"1978-04-02","genre_ids":[18,10766],"poster_path":"/d.jpg"},
    {"id":2,"name":"Dallas","original_name":"Dallas","first_air_date":"2012-06-13","genre_ids":[18]},
    {"id":3,"name":"Dallas Cowboys","original_name":"Dallas Cowboys","first_air_date":"1978-01-01","genre_ids":[]}]}"#;

fn numeros(c: Choix) -> Vec<i64> {
    match c {
        Choix::Une(x) => vec![x.tmdb],
        Choix::Hesite(l) => l.iter().map(|x| -x.tmdb).collect(),
        Choix::Autres(l) => l.iter().map(|x| 1000 + x.0.tmdb).collect(),
        Choix::Aucune => vec![],
    }
}

#[test]
fn titre_annee_et_doute() {
    let c = |r: &str, g: &str| numeros(choisir(r, g).unwrap());
    assert_eq!(c(DALLAS, "DALLAS|1978"), [1]);
    assert_eq!(c(DALLAS, "DALLAS|2013"), [2], "un an d'écart toléré");
    assert_eq!(c(DALLAS, "DALLAS|1995"), [0; 0]);
    assert_eq!(c(DALLAS, "DALAS|1978"), [1001, 1003], "aucun titre égal : leurs autres titres, année d'abord");
    assert_eq!(c(DALLAS, "DALLAS|"), [-1, -2], "sans année : les acteurs départagent");
    let diplomat = r#"{"results":[{"id":5,"name":"La Diplomate","original_name":"The Diplomat","first_air_date":"2023-04-20","genre_ids":[]},
        {"id":6,"name":"The Diplomat","original_name":"The Diplomat","first_air_date":"2023-02-28","genre_ids":[]}]}"#;
    assert_eq!(c(diplomat, "DIPLOMAT|2023"), [-5, -6], "homonymes de la même année");
    let seule = r#"{"results":[{"id":5,"name":"La Diplomate","original_name":"The Diplomat","first_air_date":"2023-04-20","genre_ids":[]}]}"#;
    assert_eq!(c(seule, "DIPLOMAT|2023"), [5]);
    assert_eq!(c(seule, "DIPLOMAT|2023|SOPHIE RUNDLE"), [-5], "homonyme au catalogue : jamais sans vérifier");
    assert_eq!(lire(&json(DALLAS).unwrap()["results"][0]).unwrap(), Reconnue { tmdb: 1, titre: "Dallas".into(), genre: Some("Drame".into()), affiche: Some("https://image.tmdb.org/t/p/w342/d.jpg".into()) });
}

#[test]
fn versions_nationales() {
    let r = |autre: &str, date: &str| format!(r#"{{"results":[{{"id":8,"name":"Mariés au premier regard : Australie","original_name":"Married at First Sight","first_air_date":"2015-05-18","genre_ids":[10764]}},
        {{"id":9,"name":"{autre}","original_name":"{autre}","first_air_date":"{date}","genre_ids":[10764]}}]}}"#);
    let c = |r: String| numeros(choisir(&r, "MARRIED AT FIRST SIGHT|2015").unwrap());
    assert_eq!(c(r("Married at First Sight UK", "2015-07-09")), [-8, -9]);
    assert_eq!(c(r("Married at First Sight: New Zealand", "2016-07-09")), [-8, -9]);
    assert_eq!(c(r("Married at First Sight UK", "2020-07-09")), [8], "autre époque : pas de doute");
    assert_eq!(c(r("Married at First Sight: The Reunion", "2015-07-09")), [8]);
}

#[test]
fn autres_titres_d_une_fiche() {
    let f = r#"{"name":"Badehotellet","original_name":"Badehotellet","alternative_titles":{"results":[{"iso_3166_1":"GB","title":"The Seaside Hotel","type":""}]},
        "translations":{"translations":[{"iso_639_1":"de","data":{"name":"Hotel am Meer"}},{"iso_639_1":"fr","data":{"name":""}}]}}"#;
    for (t, oui) in [("Seaside Hotel", true), ("Hotel am Meer", true), ("Badehotellet", true), ("Seaside", false), ("", false)] {
        assert_eq!(porte_le_titre(f, &plier(t)).unwrap(), oui, "{t}");
    }
}

#[test]
fn acteurs_departagent() {
    let fiche = r#"{"aggregate_credits":{"cast":[{"name":"Keri Russell"},{"name":"Rufus Sewell"}]}}"#;
    assert!(acteur_commun(fiche, &acteurs("Kéri Russell, David Gyasi")).unwrap());
    assert!(!acteur_commun(fiche, &acteurs("Sophie Rundle")).unwrap());
    assert!(!acteur_commun("{}", &acteurs("Sophie Rundle")).unwrap());
}

fn coeur(nom: &str) -> std::sync::Arc<Coeur> {
    let d = std::env::temp_dir().join(format!("teloche-series-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let c = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
    {
        let mut b = c.base.lock().unwrap();
        b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a')").unwrap();
        let s = |series_id, titre: &str, annee| (Serie { source: 1, series_id, titre: titre.into(), annee: Some(annee), modifiee_le: Some(series_id), ..Default::default() }, String::new());
        enregistrer_series(&mut b, 1, &[s(1, "EN - Breaking Bad", 2008), s(2, "PL - Breaking Bad: Chemia", 2008), s(3, "FR - Dallas", 1978)]).unwrap();
    }
    c
}

fn reserve(c: &Coeur, cle: &str, json: &str) {
    c.base.lock().unwrap().cnx.execute("INSERT INTO tmdb_reserve VALUES (?1, ?2, strftime('%s','now'))", [cle, json]).unwrap();
}

/// Clé fausse, aucun réseau : tout vient de la réserve et de la liste locale.
#[tokio::test]
async fn numero_de_la_fiche_puis_liste_locale() {
    let c = coeur("ordre");
    let fiche = |tmdb| FicheLue { tmdb: Some(tmdb), resume: None, episodes: vec![(1, None, Episode { saison: 1, numero: 1, ..Default::default() })] };
    {
        let mut b = c.base.lock().unwrap();
        // Regardée avant toute reconnaissance, puis reconnue par sa fiche.
        enregistrer_fiche(&mut b, 1, 2, &FicheLue { tmdb: None, ..fiche(0) }).unwrap();
        crate::suivi_series::noter_position(&b, 1, 2, 1, 1, 700, 2400).unwrap();
        enregistrer_fiche(&mut b, 1, 2, &fiche(1396)).unwrap();
        b.cnx.execute_batch("INSERT INTO tmdb_catalogue_serie VALUES ('BREAKING BAD|2008', 1396, 'Breaking Bad', 'Drame', NULL), ('DALLAS|1978', 1, 'Dallas', 'Drame', NULL)").unwrap();
    }
    assert_eq!(c.etat_reconnaissance_series().unwrap(), EtatReconnaissance { films: 3, cherches: 0, reconnus: 0 }, "numéro connu, titre encore à traduire");
    reserve(&c, "tv/1396?language=fr-FR", r#"{"id":1396,"name":"Breaking Bad","genres":[{"id":18}],"poster_path":"/b.jpg"}"#);
    assert_eq!(c.reconnaitre_suite_series(10, "x".into(), "fr-FR".into()).await.unwrap(), 3);
    assert_eq!(c.etat_reconnaissance_series().unwrap(), EtatReconnaissance { films: 2, cherches: 2, reconnus: 2 });
    let l = c.series(crate::films::FiltreFilms::Nouveautes, 10).unwrap();
    assert_eq!(l.iter().map(|s| (s.titre.as_str(), s.tmdb, s.versions)).collect::<Vec<_>>(), [("Dallas", Some(1), 1), ("Breaking Bad", Some(1396), 2)], "titres différents réunis");
    assert_eq!(c.episodes_a_reprendre(5).unwrap()[0].episode.position_s, 700, "la place est gardée");
    assert_eq!(c.reconnaitre_suite_series(10, "x".into(), "fr-FR".into()).await.unwrap(), 0, "rien à refaire");
    // Cinq mois plus tard : à redemander, sans perdre le numéro.
    c.base.lock().unwrap().cnx.execute("UPDATE serie_reconnue SET essai = essai - ?1", [FRAICHEUR_S + 60]).unwrap();
    assert_eq!(c.etat_reconnaissance_series().unwrap().cherches, 0);
    enregistrer(&c.base.lock().unwrap(), "DALLAS|1978", None).unwrap();
    let r: (Option<i64>, Option<String>) = c.base.lock().unwrap().cnx.query_row("SELECT tmdb, titre FROM serie_reconnue WHERE groupe = 'DALLAS|1978'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(r, (Some(1), None), "TMDB ne la connaît plus : le suivi garde sa clé");
}

/// Migration 41 : tout est recherché de nouveau, sauf les numéros d'une fiche ou d'un suivi.
#[test]
fn recherche_refaite_sans_perdre_le_suivi() {
    let c = coeur("migration41");
    let chemin = {
        let mut b = c.base.lock().unwrap();
        enregistrer_fiche(&mut b, 1, 1, &FicheLue { tmdb: Some(1396), ..Default::default() }).unwrap();
        b.cnx.execute_batch("UPDATE source SET derniere_actualisation = 'x'; INSERT OR REPLACE INTO serie_reconnue (groupe, tmdb, essai) VALUES ('A|', NULL, 1), ('B|', 7, 1), ('C|', 8, 1);
            INSERT INTO serie_suivi (serie, favori_le) VALUES ('tmdb:8', 1); PRAGMA user_version = 40").unwrap();
        b.cnx.path().unwrap().to_string()
    };
    let c = Coeur::new(chemin).unwrap();
    let b = c.base.lock().unwrap();
    let l: Vec<i64> = b.cnx.prepare("SELECT tmdb FROM serie_reconnue ORDER BY tmdb").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    assert_eq!(l, [8, 1396]);
    assert!(b.cnx.query_row("SELECT derniere_actualisation IS NULL FROM source", [], |r| r.get::<_, bool>(0)).unwrap());
}

#[test]
fn homonyme_sans_le_titre_de_l_autre() {
    let c = coeur("homonyme");
    let mut b = c.base.lock().unwrap();
    enregistrer(&b, "DALLAS|1978", Some(Reconnue { tmdb: 1, titre: "Dallas, ton univers impitoyable".into(), genre: None, affiche: Some("a".into()) })).unwrap();
    enregistrer_fiche(&mut b, 1, 3, &FicheLue { tmdb: Some(77), ..Default::default() }).unwrap();
    let l = crate::series::series(&b, &crate::films::FiltreFilms::Nouveautes, 1).unwrap();
    assert_eq!((l[0].tmdb, l[0].titre.as_str(), l[0].affiche.as_deref()), (Some(77), "Dallas", None), "le numéro de sa fiche l'emporte sur celui du groupe");
}
