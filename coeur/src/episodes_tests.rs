// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tests de `episodes.rs`.

use super::*;

const FICHE: &str = r#"{"seasons":[],"info":{"tmdb":"4607","plot":"Un avion s'écrase."},"episodes":{
  "2":[{"id":"21","episode_num":"1","season":2,"title":"FR - Lost - S02E01 - Le Réveil","container_extension":"mkv","added":"20","info":{"duration_secs":2500,"video":{"width":1920,"height":800},"audio":{"tags":{"language":"fre"}},"air_date":"2005-09-21","movie_image":"http://i/21.jpg"}}],
  "1":[{"id":12,"episode_num":2,"title":"Lost S01E02","container_extension":"../x","info":[]},
       {"id":10,"episode_num":1,"season":"1","title":"Episode 1","added":"5","info":{"duration_secs":"2400"}},
       {"id":11,"episode_num":1,"season":1,"title":"S01E01 - Pilote","added":"9"},
       {"episode_num":3,"title":"sans identifiant"}],
  "0":[{"id":1,"episode_num":1,"season":0,"title":"Making of"}]}}"#;

pub(crate) fn base() -> Base {
    let mut b = Base::en_memoire().unwrap();
    b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a')").unwrap();
    let s = |series_id, titre: &str, annee| (Serie { source: 1, series_id, titre: titre.into(), annee: Some(annee), modifiee_le: Some(series_id), ..Default::default() }, String::new());
    crate::series::enregistrer_series(&mut b, 1, &[s(1, "FR - Lost", 2004), s(2, "EN - Lost (US)", 2004), s(3, "EN - Lost, les disparus", 2004)]).unwrap();
    b
}

#[test]
fn reponses_tordues() {
    let f = lire_fiche(FICHE).unwrap();
    assert_eq!((f.tmdb, f.resume.as_deref()), (Some(4607), Some("Un avion s'écrase.")));
    let l: Vec<_> = f.episodes.iter().map(|(id, x, e)| (e.saison, e.numero, *id, x.as_deref(), e.titre.as_deref())).collect();
    assert_eq!(l, [
        (0, 1, 1, None, Some("Making of")),
        (1, 1, 11, None, Some("Pilote")), // doublon : le dernier ajouté
        (1, 2, 12, None, None),           // saison du rangement, extension douteuse écartée
        (2, 1, 21, Some("mkv"), Some("Le Réveil")),
    ]);
    let e = &f.episodes[3].2;
    assert_eq!((e.duree_s, e.hauteur, e.langue.as_deref(), e.diffuse_le.as_deref()), (Some(2500), Some(1080), Some("FR"), Some("2005-09-21")), "1920 × 800 est du 1080p");
    // Tableau de saisons, ou épisodes à plat.
    assert_eq!(lire_fiche(r#"{"info":{},"episodes":[[{"id":1,"season":1,"episode_num":1}],[{"id":2,"season":2,"episode_num":1}]]}"#).unwrap().episodes.len(), 2);
    assert_eq!(lire_fiche(r#"{"info":{},"episodes":[{"id":1,"season":1,"episode_num":1}]}"#).unwrap().episodes.len(), 1);
    assert!(lire_fiche(r#"{"info":[],"episodes":[]}"#).unwrap().episodes.is_empty());
    assert!(lire_fiche("[]").is_err());
}

#[test]
fn titres_d_episodes() {
    assert_eq!(titre_propre("FR - 9-1-1 (US) - S08E03 - Tornade").as_deref(), Some("Tornade"));
    assert_eq!(titre_propre("S05E50"), None);
    assert_eq!(titre_propre("Épisode 12"), None);
    assert_eq!(titre_propre("L'épisode final").as_deref(), Some("L'épisode final"));
    assert_eq!(titre_propre("Les S4 s'en vont").as_deref(), Some("Les S4 s'en vont"));
}

#[test]
fn fiche_gardee_et_reunion_par_tmdb() {
    let mut b = base();
    assert_eq!(fiche_gardee(&b, 1, 1).unwrap(), None, "jamais lue");
    assert_eq!(versions(&b, 1, 1).unwrap().len(), 2, "réunies par titre et année");
    enregistrer_fiche(&mut b, 1, 1, &lire_fiche(FICHE).unwrap()).unwrap();
    let f = fiche_gardee(&b, 1, 1).unwrap().unwrap();
    assert_eq!(f.saisons.iter().map(|s| (s.numero, s.episodes.len())).collect::<Vec<_>>(), [(1, 2), (2, 1), (0, 1)], "spéciaux à la fin");
    assert_eq!(f.suivant.map(|e| (e.saison, e.numero)), Some((1, 1)));
    assert_eq!((f.serie.tmdb, f.serie.versions), (Some(4607), 2), "le numéro vaut pour tout le groupe");
    // Une entrée au titre différent rejoint la série par son numéro TMDB.
    enregistrer_fiche(&mut b, 1, 3, &lire_fiche(FICHE).unwrap()).unwrap();
    let v = versions(&b, 1, 2).unwrap();
    assert_eq!(v.iter().map(|v| (v.series_id, v.langue.as_deref(), v.episodes)).collect::<Vec<_>>(), [(1, Some("FR"), Some(4)), (3, Some("EN"), Some(4)), (2, Some("EN"), None)]);
    // Réponse vide : les épisodes restent.
    enregistrer_fiche(&mut b, 1, 1, &FicheLue::default()).unwrap();
    assert_eq!(fiche_gardee(&b, 1, 1).unwrap().unwrap().saisons.len(), 3);
}

/// Fiches fraîches : aucune demande au fournisseur.
#[tokio::test]
async fn meme_episode_dans_une_autre_version() {
    let d = std::env::temp_dir().join(format!("teloche-version-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let c = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
    {
        let mut b = c.base.lock().unwrap();
        b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://127.0.0.1:9')").unwrap();
        let s = |series_id, titre: &str| (Serie { source: 1, series_id, titre: titre.into(), annee: Some(2004), ..Default::default() }, String::new());
        crate::series::enregistrer_series(&mut b, 1, &[s(1, "FR - Lost"), s(2, "4K-FR - Lost")]).unwrap();
        let ep = |numero, duree| (i64::from(numero), None, Episode { saison: 1, numero, duree_s: Some(duree), ..Default::default() });
        enregistrer_fiche(&mut b, 1, 2, &FicheLue { episodes: vec![ep(1, 2500), ep(2, 5000)], ..Default::default() }).unwrap();
    }
    let acces = || Identifiants { utilisateur: "u".into(), mot_de_passe: "p".into() };
    let e = c.episode_dans_version(1, 2, 1, 1, Some(2400), acces()).await.unwrap().unwrap();
    assert_eq!((e.serie.series_id, e.episode.numero, e.episode.duree_s), (2, 1, Some(2500)));
    assert!(c.episode_dans_version(1, 2, 1, 2, Some(2400), acces()).await.unwrap().is_none(), "deux épisodes par fichier");
    assert!(c.episode_dans_version(1, 2, 1, 3, None, acces()).await.unwrap().is_none(), "épisode absent");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn adresse() {
    assert_eq!(adresse_episode("http://a/", "u é", "p/q", 7, "mkv"), format!("http://a/series/{}/{}/7.mkv", encoder("u é"), encoder("p/q")));
}
