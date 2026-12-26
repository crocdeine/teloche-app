// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tests de `films.rs`.

use super::*;

const CATEGORIES: &str = r#"[{"category_id":"7","category_name":"FR| Action"},{"category_id":"8","category_name":"FR| Comédie"},{"category_id":"9","category_name":"FR| NETFLIX"}]"#;
const FILMS: &str = r#"[
    {"stream_id":"101","name":"Film A","category_id":"7","stream_icon":"http://img/a.jpg","rating":"7.4","added":"1700000000","container_extension":"mkv","year":"2021"},
    {"stream_id":102,"name":"Film B","category_id":8,"rating":0,"added":1800000000,"container_extension":"mp4"},
    {"name":"Sans identifiant"},
    {"stream_id":"103","name":"Film C","category_id":"99","rating":"abc","container_extension":"../x"},
    {"stream_id":"104","name":"Film D","category_id":"9","genre":"Drame, Thriller"}
]"#;

fn base() -> Base {
    let b = Base::en_memoire().unwrap();
    b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a'), (2, 'B', 'xtream', 'http://b');").unwrap();
    b
}

fn lus(source: i64) -> Vec<Film> {
    let c = crate::xtream::lire_categories(CATEGORIES).unwrap();
    lire_films(FILMS, source, &c).unwrap()
}

#[test]
fn lecture_tolerante() {
    let f = lus(1);
    assert_eq!(f.len(), 4, "l'entrée sans stream_id est ignorée");
    assert_eq!((f[3].genre.as_deref(), f[3].plateforme.as_deref()), (Some("Drame"), Some("Netflix")), "genre du champ genre, plateforme de la catégorie");
    assert_eq!(f[0].categorie.as_deref(), Some("FR| Action"));
    assert_eq!((f[0].note, f[0].annee, f[0].ajoute_le), (Some(7.4), Some(2021), Some(1_700_000_000)));
    assert_eq!(f[1].categorie.as_deref(), Some("FR| Comédie"), "identifiant numérique accepté");
    assert_eq!(f[1].note, None, "note 0 = pas de note");
    assert_eq!((f[2].categorie.as_ref(), f[2].note, f[2].extension.as_ref()), (None, None, None), "valeurs douteuses écartées");
}

#[test]
fn nouveautes_categories_et_actualisation() {
    let mut b = base();
    enregistrer_films(&mut b, 1, &lus(1)).unwrap();
    let tous = films(&b, &FiltreFilms::Nouveautes, 10).unwrap();
    assert_eq!(tous.iter().map(|f| f.titre.as_str()).collect::<Vec<_>>(), ["Film B", "Film A", "Film C", "Film D"], "plus récents d'abord, sans date à la fin");
    assert_eq!(films(&b, &FiltreFilms::Genre { nom: "Action".into() }, 10).unwrap().len(), 1);
    assert_eq!(rangees(&b, false, None).unwrap(), [RangeeFilms { nom: "Action".into(), nombre: 1 }, RangeeFilms { nom: "Comédie".into(), nombre: 1 }, RangeeFilms { nom: "Drame".into(), nombre: 1 }]);
    assert_eq!(rangees(&b, true, None).unwrap(), [], "la catégorie du fournisseur ne fait plus de tuile : TMDB seulement");
    assert!(films(&b, &FiltreFilms::Plateforme { nom: "Netflix".into() }, 10).unwrap().is_empty());

    // Actualisation : la liste est remplacée, une liste vide ne l'efface pas.
    let mut un = lus(1);
    un.truncate(1);
    enregistrer_films(&mut b, 1, &un).unwrap();
    enregistrer_films(&mut b, 1, &[]).unwrap();
    assert_eq!(films(&b, &FiltreFilms::Nouveautes, 10).unwrap().len(), 1);

    // Source coupée : ses films disparaissent ; source supprimée : ils sont effacés.
    b.cnx.execute("UPDATE source SET active = 0 WHERE id = 1", []).unwrap();
    assert!(films(&b, &FiltreFilms::Nouveautes, 10).unwrap().is_empty());
    b.cnx.execute("DELETE FROM source WHERE id = 1", []).unwrap();
    assert_eq!(b.cnx.query_row("SELECT count(*) FROM film", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn fiche_tolerante() {
    let f = lire_fiche(r#"{"info":{"plot":"Un résumé","genre":"Drame","duration_secs":"5400","backdrop_path":["http://img/f.jpg"],"cast":""},"movie_data":{}}"#).unwrap();
    assert_eq!((f.resume.as_deref(), f.genre.as_deref(), f.duree_s, f.fond.as_deref(), f.acteurs), (Some("Un résumé"), Some("Drame"), Some(5400), Some("http://img/f.jpg"), None));
    assert!(lire_fiche(r#"{"info":[]}"#).is_err(), "fiche vide refusée");
    assert_eq!(f.hauteur, None, "pas de description technique : rien");
    let v = lire_fiche(r#"{"info":{"video":{"codec_name":"hevc","width":3840,"height":"2160"}}}"#).unwrap();
    assert_eq!(v.hauteur, Some(2160), "hauteur relevée sur le fichier");
    assert_eq!(lire_fiche(r#"{"info":{"video":[]}}"#).unwrap().hauteur, None);
}

#[test]
fn reprise_vu_et_favoris() {
    let mut b = base();
    enregistrer_films(&mut b, 1, &lus(1)).unwrap();
    noter_position(&b, 1, 101, 30, 6000).unwrap();
    assert_eq!(suivi(&b, 1, 101).unwrap().position_s, 0, "moins d'une minute : rien retenu");
    noter_position(&b, 1, 101, 2040, 6000).unwrap();
    assert_eq!(a_reprendre(&b, 10).unwrap()[0].vod_id, 101);
    assert_eq!(suivi(&b, 1, 101).unwrap(), SuiviFilm { position_s: 2040, duree_s: 6000, vu: false, favori: false });

    // Actualisation : la reprise reste.
    enregistrer_films(&mut b, 1, &lus(1)).unwrap();
    assert_eq!(a_reprendre(&b, 10).unwrap().len(), 1);

    noter_position(&b, 1, 101, 5800, 6000).unwrap();
    assert!(a_reprendre(&b, 10).unwrap().is_empty(), "à 95 % le film est vu");
    assert_eq!((suivi(&b, 1, 101).unwrap().vu, suivi(&b, 1, 101).unwrap().position_s), (true, 0));
    marquer_vu(&b, 1, 101, false).unwrap();
    assert!(!suivi(&b, 1, 101).unwrap().vu);

    definir_favori(&b, 1, 102, true).unwrap();
    definir_favori(&b, 1, 102, true).unwrap();
    assert_eq!(favoris(&b, 10).unwrap().iter().map(|f| f.vod_id).collect::<Vec<_>>(), [102]);
    definir_favori(&b, 1, 102, false).unwrap();
    assert!(favoris(&b, 10).unwrap().is_empty());
}

#[test]
fn recherche_sans_accents() {
    let mut b = base();
    let mut l = lus(1);
    l[0].titre = "L'Été meurtrier".into();
    enregistrer_films(&mut b, 1, &l).unwrap();
    assert_eq!(chercher(&b, "ete", 10).unwrap()[0].vod_id, 101);
    assert_eq!(chercher(&b, "film", 10).unwrap().iter().map(|f| f.vod_id).collect::<Vec<_>>(), [102, 103, 104], "début du titre d'abord, puis récents");
    assert!(chercher(&b, " - ", 10).unwrap().is_empty());
}

#[test]
fn adresse_de_lecture() {
    assert_eq!(adresse_film("http://h:8080/", "u", "p@s", 101, "mkv"), "http://h:8080/movie/u/p%40s/101.mkv");
}

/// Une actualisation n'écrit que les différences : retiré, modifié, ajouté, et versions recomptées.
#[test]
fn actualisation_par_differences() {
    let mut b = crate::base::Base::en_memoire().unwrap();
    b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a'), (2, 'B', 'xtream', 'http://b')").unwrap();
    let film = |source, vod_id, titre: &str| Film { source, vod_id, titre: titre.into(), ..Default::default() };
    enregistrer_films(&mut b, 2, &[film(2, 1, "Autre (2000)")]).unwrap();
    enregistrer_films(&mut b, 1, &[film(1, 1, "FR - Dune (2021)"), film(1, 2, "FR - Matrix (1999)"), film(1, 3, "FR - Alien (1979)")]).unwrap();
    let avant = b.cnx.total_changes();
    enregistrer_films(&mut b, 1, &[film(1, 1, "FR - Dune (2021)"), film(1, 2, "FR - Matrix (1999)"), film(1, 3, "FR - Alien (1979)")]).unwrap();
    assert_eq!(b.cnx.total_changes() - avant, 3, "liste identique : seule la table temporaire est écrite");
    enregistrer_films(&mut b, 1, &[film(1, 1, "FR - Dune (2021)"), film(1, 3, "FR - Aliens (1986)"), film(1, 4, "EN - Dune (2021)")]).unwrap();
    let l: Vec<(i64, i64, String, bool, u32)> = b
        .cnx
        .prepare("SELECT source, vod_id, titre, principal, versions FROM film ORDER BY source, vod_id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let attendu = [(1, 1, "Dune", true, 2), (1, 3, "Aliens", true, 1), (1, 4, "Dune", false, 2), (2, 1, "Autre", true, 1)];
    assert_eq!(l.iter().map(|x| (x.0, x.1, x.2.as_str(), x.3, x.4)).collect::<Vec<_>>(), attendu);
}

/// Chronomètre (à la main) : durée pendant laquelle les autres écritures sont bloquées.
#[test]
#[ignore]
fn chronometrer_actualisation_films() {
    let d = std::env::temp_dir().join(format!("teloche-chrono-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let chemin = d.join("b.sqlite");
    let mut b = crate::base::Base::ouvrir(&chemin).unwrap();
    b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a')").unwrap();
    let films: Vec<Film> = (0..380_000)
        .map(|i| Film { source: 1, vod_id: i, titre: format!("FR - Film numero {} ({})", i / 3, 1950 + i / 3 % 70), affiche: Some(format!("http://a/images/{i}.jpg")), ajoute_le: Some(i), ..Default::default() })
        .collect();
    for essai in ["première", "identique"] {
        let fini = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (f, c) = (fini.clone(), chemin.clone());
        let temoin = std::thread::spawn(move || {
            let autre = crate::base::Base::ouvrir(&c).unwrap();
            autre.cnx.busy_timeout(std::time::Duration::from_secs(120)).unwrap();
            let mut pire = std::time::Duration::ZERO;
            while !f.load(std::sync::atomic::Ordering::Relaxed) {
                let t = std::time::Instant::now();
                autre.cnx.execute("INSERT OR REPLACE INTO film_reconnu (groupe, tmdb, titre, cle, essai) VALUES ('X|1', 1, 'X', 'X', 0)", []).unwrap();
                pire = pire.max(t.elapsed());
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            pire
        });
        let t = std::time::Instant::now();
        enregistrer_films(&mut b, 1, &films).unwrap();
        let total = t.elapsed();
        fini.store(true, std::sync::atomic::Ordering::Relaxed);
        println!("{essai} : total {total:?}, attente la plus longue ailleurs {:?}", temoin.join().unwrap());
    }
    std::fs::remove_dir_all(d).unwrap();
}
