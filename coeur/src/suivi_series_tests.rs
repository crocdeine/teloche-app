// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tests de `suivi_series.rs`.

use super::*;
use crate::episodes::{FicheLue, enregistrer_fiche, fiche_gardee};
use crate::series::enregistrer_series;

fn entree(series_id: i64, titre: &str, annee: u32) -> (Serie, String) {
    (Serie { source: 1, series_id, titre: titre.into(), annee: Some(annee), modifiee_le: Some(10), ..Default::default() }, String::new())
}

fn base() -> Base {
    let mut b = Base::en_memoire().unwrap();
    b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a')").unwrap();
    enregistrer_series(&mut b, 1, &[entree(1, "FR - Lost", 2004), entree(2, "EN - Lost", 2004), entree(5, "FR - Dallas", 1978)]).unwrap();
    b
}

/// Fiche de `saisons` (numéro, nombre d'épisodes), épisodes de `duree` secondes.
fn fiche(tmdb: Option<i64>, saisons: &[(u32, u32)], duree: u32) -> FicheLue {
    let ep = |saison, numero| (i64::from(saison * 100 + numero), None, Episode { saison, numero, duree_s: Some(duree), ..Default::default() });
    FicheLue { tmdb, resume: None, episodes: saisons.iter().flat_map(|&(s, n)| (1..=n).map(move |e| ep(s, e))).collect() }
}

/// Avance l'horloge du suivi : les gestes précédents deviennent plus anciens.
fn plus_tard(b: &Base) {
    b.cnx.execute_batch("UPDATE episode_suivi SET maj_le = maj_le - 100").unwrap();
}

fn proposes(b: &Base, en_cours: bool) -> Vec<(i64, u32, u32)> {
    a_continuer(b, en_cours, 10).unwrap().iter().map(|p| (p.serie.series_id, p.episode.saison, p.episode.numero)).collect()
}

#[test]
fn a_suivre_passe_a_la_saison_suivante() {
    let mut b = base();
    enregistrer_fiche(&mut b, 1, 1, &fiche(None, &[(0, 1), (1, 2), (2, 2)], 2400)).unwrap();
    assert!(proposes(&b, false).is_empty(), "rien regardé");
    noter_position(&b, 1, 1, 1, 1, 30, 2400).unwrap();
    assert!(proposes(&b, true).is_empty(), "moins d'une minute : rien retenu");
    noter_position(&b, 1, 1, 1, 1, 900, 2400).unwrap();
    assert_eq!((proposes(&b, true), proposes(&b, false)), (vec![(1, 1, 1)], vec![]), "commencée : Reprendre, pas les deux");
    noter_position(&b, 1, 1, 1, 1, 2300, 2400).unwrap();
    assert_eq!((proposes(&b, true), proposes(&b, false)), (vec![], vec![(1, 1, 2)]));
    noter_position(&b, 1, 1, 1, 2, 2300, 2400).unwrap();
    assert_eq!(proposes(&b, false), [(1, 2, 1)], "saison suivante");
    marquer_vu(&b, 1, 1, Some(2), None, true).unwrap();
    assert!(proposes(&b, false).is_empty(), "finie, l'épisode spécial n'est pas proposé");
    // Une nouvelle saison arrive : la série revient.
    enregistrer_fiche(&mut b, 1, 1, &fiche(None, &[(0, 1), (1, 2), (2, 2), (3, 1)], 2400)).unwrap();
    assert_eq!(proposes(&b, false), [(1, 3, 1)]);
}

#[test]
fn nouvel_episode_chez_le_fournisseur() {
    let mut b = base();
    let nouveaux = |b: &Base, id| episodes(b, 1, id).unwrap().iter().filter(|e| e.nouveau).map(|e| (e.saison, e.numero)).collect::<Vec<_>>();
    enregistrer_fiche(&mut b, 1, 5, &fiche(None, &[(1, 3)], 2400)).unwrap();
    noter_position(&b, 1, 5, 1, 1, 2390, 2400).unwrap();
    enregistrer_fiche(&mut b, 1, 1, &fiche(None, &[(1, 2)], 2400)).unwrap();
    marquer_vu(&b, 1, 1, None, None, true).unwrap();
    assert!(nouveaux(&b, 1).is_empty(), "première lecture de la fiche : rien n'est nouveau");
    plus_tard(&b);
    b.cnx.execute_batch("UPDATE episode_suivi SET maj_le = maj_le - 100 WHERE saison = 1 AND serie LIKE 'LOST%'").unwrap();
    enregistrer_fiche(&mut b, 1, 1, &fiche(None, &[(1, 3)], 2400)).unwrap();
    assert_eq!(nouveaux(&b, 1), [(1, 3)]);
    assert_eq!(proposes(&b, false), [(1, 1, 3), (5, 1, 2)], "elle passe devant, même regardée il y a plus longtemps");
    // Fiche relue sans changement : toujours nouveau. Vu, ou au bout d'un mois : plus nouveau.
    enregistrer_fiche(&mut b, 1, 1, &fiche(None, &[(1, 3)], 2400)).unwrap();
    assert_eq!(nouveaux(&b, 1), [(1, 3)]);
    marquer_vu(&b, 1, 1, Some(1), Some(3), true).unwrap();
    assert!(nouveaux(&b, 1).is_empty());
    enregistrer_fiche(&mut b, 1, 1, &fiche(None, &[(1, 4)], 2400)).unwrap();
    assert_eq!(nouveaux(&b, 1), [(1, 4)]);
    b.cnx.execute_batch("UPDATE serie_episode SET apparu_le = apparu_le - 31 * 86400").unwrap();
    assert!(nouveaux(&b, 1).is_empty());
    // Saisons redécoupées par le fournisseur : des numéros disparaissent, rien n'est annoncé.
    enregistrer_fiche(&mut b, 1, 1, &fiche(None, &[(1, 2), (2, 2)], 2400)).unwrap();
    assert!(nouveaux(&b, 1).is_empty());
}

#[test]
fn episode_abandonne_et_retrait() {
    let mut b = base();
    enregistrer_fiche(&mut b, 1, 1, &fiche(None, &[(1, 6)], 2400)).unwrap();
    noter_position(&b, 1, 1, 1, 2, 900, 2400).unwrap();
    plus_tard(&b);
    noter_position(&b, 1, 1, 1, 4, 2390, 2400).unwrap();
    assert_eq!((proposes(&b, true), proposes(&b, false)), (vec![], vec![(1, 1, 5)]), "l'épisode 2 laissé en plan ne bloque pas la suite");
    retirer_a_suivre(&b, 1, 1).unwrap();
    assert!(proposes(&b, false).is_empty());
    assert!(fiche_gardee(&b, 1, 1).unwrap().unwrap().saisons[0].episodes[3].vu, "rien n'est oublié");
    noter_position(&b, 1, 1, 1, 5, 900, 2400).unwrap();
    assert_eq!(proposes(&b, true), [(1, 1, 5)], "relancée : elle revient");
    marquer_vu(&b, 1, 1, None, None, false).unwrap();
    assert!(proposes(&b, true).is_empty() && proposes(&b, false).is_empty(), "toute la série non vue");
}

#[test]
fn versions_decoupees_autrement() {
    let mut b = base();
    enregistrer_fiche(&mut b, 1, 1, &fiche(None, &[(1, 3)], 200)).unwrap();
    enregistrer_fiche(&mut b, 1, 2, &fiche(None, &[(1, 3)], 208)).unwrap();
    marquer_vu(&b, 1, 1, Some(1), Some(1), true).unwrap();
    let vus = |b: &Base, id| fiche_gardee(b, 1, id).unwrap().unwrap().saisons[0].vus;
    assert_eq!((vus(&b, 1), vus(&b, 2)), (1, 1), "4 % d'écart : même épisode");
    enregistrer_fiche(&mut b, 1, 2, &fiche(None, &[(1, 3)], 420)).unwrap();
    assert_eq!(vus(&b, 2), 0, "deux épisodes par fichier : le « vu » ne s'y reporte pas");
    assert_eq!(proposes(&b, false), [(1, 1, 2)], "la suite dans l'entrée regardée");
}

#[test]
fn le_suivi_survit_au_fournisseur_et_a_la_reconnaissance() {
    let mut b = base();
    enregistrer_fiche(&mut b, 1, 1, &fiche(None, &[(1, 3)], 2400)).unwrap();
    noter_position(&b, 1, 1, 1, 1, 2390, 2400).unwrap();
    noter_position(&b, 1, 1, 1, 2, 700, 2400).unwrap();
    definir_favorite(&b, 1, 1, true).unwrap();
    // Le fournisseur renumérote toutes ses séries.
    enregistrer_series(&mut b, 1, &[entree(71, "FR - Lost", 2004), entree(72, "EN - Lost", 2004)]).unwrap();
    assert_eq!(favorites(&b, 5).unwrap().iter().map(|s| s.series_id).collect::<Vec<_>>(), [71]);
    assert_eq!(a_relire(&b, 1, 5).unwrap(), [71], "fiche à relire");
    // Sa fiche donne un numéro TMDB qui avait déjà un suivi : le plus avancé est gardé.
    b.cnx.execute_batch("INSERT INTO episode_suivi VALUES ('tmdb:4607', 1, 2, 0, 2400, 1, 5), ('tmdb:4607', 1, 1, 80, 2400, 0, 5)").unwrap();
    enregistrer_fiche(&mut b, 1, 71, &fiche(Some(4607), &[(1, 3)], 2400)).unwrap();
    let f = fiche_gardee(&b, 1, 71).unwrap().unwrap();
    assert_eq!(f.saisons[0].episodes.iter().map(|e| (e.vu, e.position_s)).collect::<Vec<_>>(), [(true, 0), (true, 700), (false, 0)]);
    assert!(f.favori);
    assert_eq!(b.cnx.query_row("SELECT count(DISTINCT serie) FROM episode_suivi", [], |r| r.get::<_, i64>(0)).unwrap(), 1, "ancienne identité effacée");
    assert_eq!(identite(&b, 1, 72).unwrap(), "tmdb:4607", "l'autre version suit");
    assert_eq!(proposes(&b, true), [(71, 1, 2)]);
}

#[test]
fn source_coupee() {
    let mut b = base();
    enregistrer_fiche(&mut b, 1, 1, &fiche(None, &[(1, 3)], 2400)).unwrap();
    noter_position(&b, 1, 1, 1, 1, 700, 2400).unwrap();
    definir_favorite(&b, 1, 1, true).unwrap();
    b.cnx.execute_batch("UPDATE source SET active = 0").unwrap();
    assert!(proposes(&b, true).is_empty() && favorites(&b, 5).unwrap().is_empty() && a_relire(&b, 1, 5).unwrap().is_empty());
    b.cnx.execute_batch("UPDATE source SET active = 1").unwrap();
    assert_eq!(proposes(&b, true), [(1, 1, 1)]);
    definir_favorite(&b, 1, 1, false).unwrap();
    assert!(favorites(&b, 5).unwrap().is_empty());
}
