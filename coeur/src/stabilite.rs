// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Flux instables et écrans noirs (choisi le 2026-12-11) : un verdict tiré de l'historique
//! des 7 derniers jours, jamais d'un seul incident. Sources : les pannes notées par le lecteur
//! (raison de la mesure en échec) et le bilan de chaque lecture (durée, pauses de chargement,
//! images perdues).

use crate::Erreur;
use crate::api::Coeur;
use rusqlite::params;

/// Alerte affichée dans les menus de flux ; le classement et le secours évitent ces flux.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AlerteFlux {
    /// Coupures, son coupé, buffering fréquent ou images perdues.
    Instable,
    /// Image noire ou figée alors que les données arrivent.
    EcranNoir,
}

/// Bilan d'une lecture en direct, rendu par le lecteur à la fermeture.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BilanLecture {
    /// Secondes depuis la première image.
    pub duree_s: u32,
    /// Retours en mémoire tampon (chargement) après le démarrage.
    pub pauses: u32,
    pub images_perdues: u32,
    pub images_affichees: u32,
    /// Secondes d'écran noir ou d'image figée, comptées dès 4 s d'affilée, même sans bascule.
    pub noir_s: u32,
    /// Secondes sans aucune donnée reçue (coupures courtes, même sans bascule).
    pub sans_donnees_s: u32,
    /// Son haché ou désynchronisé alors qu'il arrive : trous comblés par du silence, retard
    /// rattrapé (avertissements du moteur de lecture), même sans bascule.
    pub incidents_son: u32,
    /// Secondes passées à attendre la vidéo (buffering) : retard de l'horloge de lecture sur
    /// l'heure réelle, même sans bascule.
    pub attente_s: u32,
}

/// En dessous, une lecture ne dit rien de la stabilité (zapping).
const DUREE_MIN_S: u32 = 30;
/// Incidents du même genre sur 7 jours avant l'alerte : un incident isolé ne suffit pas.
const INCIDENTS_MIN: u32 = 2;
/// Lecture cumulée (7 jours) avant de juger les pauses et les images perdues.
const CUMUL_MIN_S: u32 = 300;
/// Part du temps regardé passée à attendre la vidéo (buffering) : 6 s sur 5 minutes.
const PART_ATTENTE_MAX: f64 = 0.02;
const PART_PERDUE_MAX: f64 = 0.02;
/// Part du temps regardé en écran noir ou figé (hors bascule) : 6 s sur 5 minutes.
const PART_NOIR_MAX: f64 = 0.02;
/// Part du temps regardé sans données (coupures courtes) : 3 s sur 5 minutes.
const PART_SANS_DONNEES_MAX: f64 = 0.01;
/// Incidents du son : plus d'un par minute en moyenne.
const INCIDENTS_SON_PAR_HEURE_MAX: u32 = 60;

/// Expression SQL du verdict d'une variante (`v.id`) : 0 rien, 1 instable, 2 écran noir.
pub(crate) fn alerte_sql() -> String {
    let incidents = |raisons: &str| {
        format!(
            "(SELECT COUNT(*) FROM mesure x WHERE x.variante = v.id AND x.reussite = 0
              AND x.date > datetime('now', '-7 days') AND x.raison_echec IN ({raisons})) >= {INCIDENTS_MIN}"
        )
    };
    // Bilans des 7 derniers jours, jugés seulement au-delà de CUMUL_MIN_S de lecture.
    let bilans = |condition: &str| {
        format!(
            "(SELECT SUM(duree_s) >= {CUMUL_MIN_S} AND ({condition})
              FROM lecture_bilan l WHERE l.variante = v.id AND l.date > datetime('now', '-7 days'))"
        )
    };
    format!(
        "CASE WHEN {noir} OR {noir_court} THEN 2 WHEN {coupures} OR {bilan_instable} THEN 1 ELSE 0 END",
        noir = incidents("'écran noir', 'image figée'"),
        coupures = incidents("'coupures répétées', 'plus de données', 'flux interrompu', 'son coupé', 'son haché', 'buffering'"),
        noir_court = bilans(&format!("SUM(noir_s) * 1.0 / SUM(duree_s) >= {PART_NOIR_MAX}")),
        bilan_instable = bilans(&format!(
            "SUM(attente_s) * 1.0 / SUM(duree_s) >= {PART_ATTENTE_MAX}
             OR SUM(images_perdues) * 1.0 / MAX(1, SUM(images_perdues + images_affichees)) >= {PART_PERDUE_MAX}
             OR SUM(sans_donnees_s) * 1.0 / SUM(duree_s) >= {PART_SANS_DONNEES_MAX}
             OR SUM(incidents_son) * 3600.0 / SUM(duree_s) > {INCIDENTS_SON_PAR_HEURE_MAX}"
        )),
    )
}

pub(crate) fn alerte(code: i64) -> Option<AlerteFlux> {
    match code {
        2 => Some(AlerteFlux::EcranNoir),
        1 => Some(AlerteFlux::Instable),
        _ => None,
    }
}

#[uniffi::export]
impl Coeur {
    /// Note le bilan d'une lecture en direct (ignoré sous 30 s).
    pub fn noter_lecture(&self, variante: i64, bilan: BilanLecture) -> Result<(), Erreur> {
        noter(&self.base.lock().unwrap(), variante, &bilan)
    }
}

fn noter(base: &crate::base::Base, variante: i64, b: &BilanLecture) -> Result<(), Erreur> {
    if b.duree_s < DUREE_MIN_S {
        return Ok(());
    }
    base.cnx.execute(
        "INSERT INTO lecture_bilan (variante, duree_s, pauses, images_perdues, images_affichees, noir_s, sans_donnees_s, incidents_son, attente_s)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![variante, b.duree_s, b.pauses, b.images_perdues, b.images_affichees, b.noir_s, b.sans_donnees_s, b.incidents_son, b.attente_s],
    )?;
    // Seuls les 7 derniers jours servent au verdict : on garde un mois, le reste s'efface.
    base.cnx.execute("DELETE FROM lecture_bilan WHERE date < datetime('now', '-30 days')", [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::Base;
    use crate::catalogue::tests::{base_essai, mesurer};
    use crate::catalogue::variantes;
    use crate::secours::secours;

    fn panne(base: &Base, variante: i64, raison: &str, il_y_a_jours: u32) {
        base.cnx
            .execute(
                "INSERT INTO mesure (variante, reussite, raison_echec, date) VALUES (?1, 0, ?2, datetime('now', ?3))",
                params![variante, raison, format!("-{il_y_a_jours} days")],
            )
            .unwrap();
    }

    fn alertes(base: &Base) -> Vec<(i64, Option<AlerteFlux>)> {
        variantes(base, "TF1.fr").unwrap().iter().map(|v| (v.id, v.alerte)).collect()
    }

    fn bilan(duree_s: u32, pauses: u32, images_perdues: u32, images_affichees: u32) -> BilanLecture {
        BilanLecture { duree_s, pauses, images_perdues, images_affichees, noir_s: 0, sans_donnees_s: 0, incidents_son: 0, attente_s: 0 }
    }

    #[test]
    fn bilans_de_plus_d_un_mois_effaces() {
        let base = base_essai();
        mesurer(&base, 10, 1080, 50.0);
        base.cnx
            .execute("INSERT INTO lecture_bilan (variante, date, duree_s, pauses, images_perdues, images_affichees)
                      VALUES (10, datetime('now', '-31 days'), 600, 0, 0, 1000), (10, datetime('now', '-29 days'), 600, 0, 0, 1000)", [])
            .unwrap();
        noter(&base, 10, &bilan(60, 0, 0, 3000)).unwrap();
        let n: i64 = base.cnx.query_row("SELECT COUNT(*) FROM lecture_bilan", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2, "le bilan de 31 jours est effacé, celui de 29 jours et le nouveau restent");
    }

    #[test]
    fn petits_incidents_comptent_dans_l_historique() {
        let base = base_essai();
        mesurer(&base, 10, 1080, 50.0);
        mesurer(&base, 12, 720, 25.0);
        let noir = |s| BilanLecture { noir_s: s, ..bilan(600, 0, 0, 30_000) };
        noter(&base, 10, &noir(6)).unwrap();
        assert!(alertes(&base).contains(&(10, None)), "6 s de noir sur 10 minutes : un fondu, toléré");
        noter(&base, 10, &noir(30)).unwrap();
        assert!(alertes(&base).contains(&(10, Some(AlerteFlux::EcranNoir))), "36 s sur 20 minutes : 3 %");
        let coupures = BilanLecture { sans_donnees_s: 8, ..bilan(600, 0, 0, 30_000) };
        noter(&base, 12, &coupures).unwrap();
        assert!(alertes(&base).contains(&(12, Some(AlerteFlux::Instable))), "8 s sans données sur 10 minutes");
    }

    #[test]
    fn ecran_noir_seulement_apres_deux_incidents_recents() {
        let base = base_essai();
        mesurer(&base, 10, 1080, 50.0);
        mesurer(&base, 11, 1080, 50.0);
        mesurer(&base, 12, 720, 25.0);
        panne(&base, 11, "écran noir", 2);
        mesurer(&base, 11, 1080, 50.0); // remesurée depuis : de nouveau lisible
        assert!(alertes(&base).iter().all(|(_, a)| a.is_none()), "un incident isolé ne suffit pas");
        panne(&base, 11, "image figée", 1);
        mesurer(&base, 11, 1080, 50.0);
        assert!(alertes(&base).contains(&(11, Some(AlerteFlux::EcranNoir))));
        panne(&base, 10, "écran noir", 9);
        panne(&base, 10, "écran noir", 8);
        assert!(alertes(&base).contains(&(10, None)), "au-delà de 7 jours, l'incident est oublié");
    }

    #[test]
    fn son_hache_rend_instable() {
        let base = base_essai();
        mesurer(&base, 10, 1080, 50.0);
        mesurer(&base, 12, 720, 25.0);
        let son = |n| BilanLecture { incidents_son: n, ..bilan(600, 0, 0, 30_000) };
        noter(&base, 10, &son(5)).unwrap();
        assert!(alertes(&base).contains(&(10, None)), "5 incidents en 10 minutes : tolérés (coupures pub)");
        noter(&base, 12, &son(15)).unwrap();
        assert!(alertes(&base).contains(&(12, Some(AlerteFlux::Instable))), "15 incidents en 10 minutes");
        panne(&base, 10, "son haché", 1);
        panne(&base, 10, "son haché", 0);
        mesurer(&base, 10, 1080, 50.0);
        assert!(alertes(&base).contains(&(10, Some(AlerteFlux::Instable))), "deux bascules pour son haché");
    }

    #[test]
    fn coupures_repetees_rendent_instable() {
        let base = base_essai();
        mesurer(&base, 12, 720, 25.0);
        panne(&base, 12, "plus de données", 3);
        panne(&base, 12, "coupures répétées", 0);
        mesurer(&base, 12, 720, 25.0);
        assert!(alertes(&base).contains(&(12, Some(AlerteFlux::Instable))));
    }

    #[test]
    fn bilans_de_lecture_jugent_buffering_et_images_perdues() {
        let base = base_essai();
        mesurer(&base, 10, 1080, 50.0);
        mesurer(&base, 12, 720, 25.0);
        noter(&base, 10, &bilan(20, 9, 0, 1000)).unwrap(); // zapping : ignoré
        noter(&base, 10, &bilan(200, 1, 0, 10_000)).unwrap();
        assert!(alertes(&base).contains(&(10, None)), "trop peu de lecture pour juger");
        noter(&base, 10, &bilan(400, 1, 0, 30_000)).unwrap();
        assert!(alertes(&base).contains(&(10, None)), "10 minutes, 2 pauses : stable");
        noter(&base, 12, &bilan(600, 0, 900, 15_000)).unwrap();
        assert!(alertes(&base).contains(&(12, Some(AlerteFlux::Instable))), "6 % d'images perdues");
        noter(&base, 10, &bilan(300, 3, 0, 15_000)).unwrap();
        assert!(alertes(&base).contains(&(10, None)), "les pauses comptées par VLC ne jugent plus (VLC 3 ne signale pas la reprise)");
        noter(&base, 10, &BilanLecture { attente_s: 30, ..bilan(300, 0, 0, 15_000) }).unwrap();
        assert!(alertes(&base).contains(&(10, Some(AlerteFlux::Instable))), "30 s de buffering en 20 minutes : 2,5 %");
    }

    #[test]
    fn classement_et_secours_evitent_les_flux_signales() {
        let base = base_essai();
        mesurer(&base, 10, 1080, 50.0);
        mesurer(&base, 11, 1080, 50.0);
        mesurer(&base, 12, 720, 25.0);
        panne(&base, 10, "écran noir", 1);
        panne(&base, 10, "écran noir", 0);
        mesurer(&base, 10, 1080, 50.0);
        let ids: Vec<i64> = variantes(&base, "TF1.fr").unwrap().iter().map(|v| v.id).collect();
        assert_eq!(ids, [11, 12, 10], "le flux à écran noir passe derrière un flux stable moins bon");
        assert_eq!(secours(&base, "TF1.fr", 11, &[], None).unwrap(), Some(12), "le secours ne choisit pas l'écran noir");
    }
}
