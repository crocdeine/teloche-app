// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tests de `series.rs`.

use super::*;

const LISTE: &str = r#"[
    {"series_id":1,"name":"FR - Dallas","category_id":"7","releaseDate":"1978-04-02","cast":"Larry Hagman","last_modified":"100","rating":"7.5","cover":"http://i/1.jpg","genre":"Drame"},
    {"series_id":"2","name":"Dallas-fr","category_id":7,"releaseDate":"2012-06-13","cast":"Josh Henderson","last_modified":300},
    {"series_id":3,"name":"EN - Dallas (1978) (US)","category_id":"8","releaseDate":"","cast":"","last_modified":"400"},
    {"series_id":4,"name":"EN - Lost (US)","category_id":"8","releaseDate":"2004-09-22","last_modified":"200"},
    {"name":"Sans identifiant"}
]"#;

fn base() -> Base {
    let b = Base::en_memoire().unwrap();
    b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a'), (2, 'B', 'xtream', 'http://b');").unwrap();
    b
}

fn lues() -> Vec<(Serie, String)> {
    let c = [("7".to_string(), "FR| SERIES".to_string()), ("8".to_string(), "EN| COMEDY".to_string())];
    lire_series(LISTE, 1, &c).unwrap()
}

fn ids(l: &[Serie]) -> Vec<i64> {
    l.iter().map(|s| s.series_id).collect()
}

#[test]
fn lecture_tolerante() {
    let l = lues();
    assert_eq!(l.len(), 4, "l'entrée sans numéro est ignorée");
    assert_eq!((l[0].0.annee, l[0].0.note, l[0].0.genre.as_deref()), (Some(1978), Some(7.5), Some("Drame")));
    assert_eq!((l[1].0.series_id, l[1].0.categorie.as_deref()), (2, Some("FR| SERIES")), "nombre ou texte");
    assert_eq!((l[2].0.annee, l[2].0.genre.as_deref()), (None, Some("Comédie")), "genre de la catégorie à défaut");
    assert!(lire_series("{}", 1, &[]).is_err());
}

#[test]
fn versions_reunies_epoques_separees() {
    let mut b = base();
    enregistrer_series(&mut b, 1, &lues()).unwrap();
    let l = series(&b, &FiltreFilms::Nouveautes, 10).unwrap();
    assert_eq!(l.iter().map(|s| (s.series_id, s.titre.as_str(), s.annee, s.versions)).collect::<Vec<_>>(), [
        (2, "Dallas", Some(2012), 1),
        (4, "Lost", Some(2004), 1),
        (1, "Dallas", Some(1978), 2),
    ], "1978 en deux versions, la française représente la série");
    assert_eq!(ids(&chercher_series(&b, "dallàs", 10).unwrap()), [2, 1]);
    assert_eq!(ids(&series(&b, &FiltreFilms::Genre { nom: "Comédie".into() }, 10).unwrap()), [4]);
    assert_eq!(rangees_series(&b, false, None).unwrap(), [RangeeFilms { nom: "Comédie".into(), nombre: 1 }, RangeeFilms { nom: "Drame".into(), nombre: 1 }]);
    b.cnx.execute("UPDATE source SET active = 0 WHERE id = 1", []).unwrap();
    assert!(series(&b, &FiltreFilms::Nouveautes, 10).unwrap().is_empty(), "source coupée");
}

#[test]
fn actualisation_par_differences() {
    let mut b = base();
    enregistrer_series(&mut b, 1, &lues()).unwrap();
    b.cnx.execute_batch("UPDATE serie SET tmdb = series_id + 39, fiche_le = 5 WHERE series_id IN (1, 4)").unwrap();
    rassembler(&b.cnx).unwrap();
    enregistrer_series(&mut b, 1, &[]).unwrap();
    let avant = b.cnx.total_changes();
    enregistrer_series(&mut b, 1, &lues()).unwrap();
    assert_eq!(b.cnx.total_changes() - avant, 4, "liste identique : seule la table temporaire est écrite");
    let mut l = lues();
    l.remove(1);
    l[0].0.modifiee_le = Some(900);
    l[2].0.titre = "EN - Autre chose".into();
    enregistrer_series(&mut b, 1, &l).unwrap();
    let fiche = |id: i64| b.cnx.query_row("SELECT tmdb, modifiee_le FROM serie WHERE series_id = ?1", [id], |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, i64>(1)?))).ok();
    assert_eq!(fiche(1), Some((Some(40), 900)), "ce que la fiche a appris reste");
    assert_eq!(fiche(2), None, "série retirée par le fournisseur");
    assert_eq!(fiche(4), Some((None, 200)), "numéro repris par une autre série : oublié");
}

#[test]
fn meme_numero_tmdb_une_seule_serie() {
    let mut b = base();
    enregistrer_series(&mut b, 1, &lues()).unwrap();
    // La recherche a reconnu un groupe, la fiche un autre : même numéro, une seule entrée.
    b.cnx.execute_batch("INSERT INTO serie_reconnue (groupe, tmdb, titre, cle, essai) VALUES ('LOST|2004', 7, 'Lost, les disparus', 'LOSTLESDISPARUS', 1); UPDATE serie SET tmdb = 7 WHERE series_id = 2;").unwrap();
    rassembler(&b.cnx).unwrap();
    let l = series(&b, &FiltreFilms::Nouveautes, 10).unwrap();
    assert_eq!(l.iter().map(|s| (s.series_id, s.versions, s.tmdb)).collect::<Vec<_>>(), [(2, 2, Some(7)), (1, 2, None)]);
}

/// Un échec du téléchargement des films ou des séries se lit dans sa page ; une réussite l'efface.
#[test]
fn echec_garde_puis_efface() {
    let b = base();
    let (l, raison) = ou_raison::<u8>(Err(Erreur::Reseau("réponse HTTP 503".into())));
    assert!(l.is_empty());
    noter_echec(&b, 1, true, raison.as_deref()).unwrap();
    assert!(echecs_catalogue(&b, false).unwrap().is_empty(), "les films, eux, sont arrivés");
    noter_echec(&b, 1, false, Some("trop lent")).unwrap();
    assert_eq!(echecs_catalogue(&b, false).unwrap(), ["A : trop lent"]);
    let lus = echecs_catalogue(&b, true).unwrap();
    assert!(lus.len() == 1 && lus[0].ends_with("réseau : réponse HTTP 503"), "{lus:?}");
    assert!(ou_raison::<u8>(Ok(vec![])).1.is_some(), "liste vide : à dire aussi");
    noter_echec(&b, 1, true, ou_raison(Ok(vec![1])).1.as_deref()).unwrap();
    assert!(echecs_catalogue(&b, true).unwrap().is_empty());
}
