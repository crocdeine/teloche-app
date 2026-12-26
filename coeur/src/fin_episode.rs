// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Que faire quand l'image d'un épisode s'arrête : enchaîner, demander, s'arrêter, ou signaler une
//! coupure. Un flux coupé en plein milieu ne doit jamais lancer l'épisode suivant.

use crate::Erreur;
use crate::api::Coeur;
use crate::base::Base;
use crate::episodes::{Episode, episodes};
use crate::suivi_series::SEUIL_VU;

/// Compte à rebours avant l'épisode suivant, annulable.
const COMPTE_A_REBOURS_S: u32 = 10;
/// Épisodes enchaînés sans un geste avant de demander « Toujours là ? ».
const ENCHAINES_MAX: u32 = 3;

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FinEpisode {
    /// Proposer `episode`, lancé tout seul après `secondes` (0 : enchaînement coupé aux Réglages, attendre un geste).
    Suivant { episode: Episode, secondes: u32 },
    /// Demander « Toujours là ? » : `episode` ne part que sur un geste.
    ToujoursLa { episode: Episode },
    /// Dernier épisode connu.
    Terminee,
    /// Arrêt avant la fin, ou durée inconnue : message et « Réessayer ».
    Coupure,
}

/// `enchaines` : épisodes partis tout seuls depuis le dernier geste, celui qui finit compris.
pub fn fin(base: &Base, source: i64, series_id: i64, (saison, numero): (u32, u32), position_s: u32, duree_s: u32, enchaines: u32) -> Result<FinEpisode, Erreur> {
    let tous = episodes(base, source, series_id)?;
    let ici = tous.iter().position(|e| (e.saison, e.numero) == (saison, numero));
    // Le lecteur ne connaît pas toujours la durée : celle du fournisseur la remplace.
    let duree = Some(duree_s).filter(|&d| d > 0).or_else(|| ici.and_then(|i| tous[i].duree_s)).unwrap_or(0);
    if duree == 0 || f64::from(position_s) < SEUIL_VU * f64::from(duree) {
        return Ok(FinEpisode::Coupure);
    }
    // Les épisodes spéciaux, rangés à la fin, ne s'enchaînent pas.
    let Some(episode) = ici.and_then(|i| tous.get(i + 1)).filter(|e| e.saison > 0).cloned() else {
        return Ok(FinEpisode::Terminee);
    };
    if base.reglage("enchainer_episodes")?.as_deref() == Some("non") {
        return Ok(FinEpisode::Suivant { episode, secondes: 0 });
    }
    Ok(if enchaines >= ENCHAINES_MAX { FinEpisode::ToujoursLa { episode } } else { FinEpisode::Suivant { episode, secondes: COMPTE_A_REBOURS_S } })
}

#[uniffi::export]
impl Coeur {
    /// À demander quand le lecteur s'arrête de lui-même. `enchaines` revient à 0 à chaque geste.
    #[allow(clippy::too_many_arguments)]
    pub fn fin_episode(&self, source: i64, series_id: i64, saison: u32, numero: u32, position_s: u32, duree_s: u32, enchaines: u32) -> Result<FinEpisode, Erreur> {
        fin(&self.base.lock().unwrap(), source, series_id, (saison, numero), position_s, duree_s, enchaines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::episodes::{FicheLue, enregistrer_fiche};

    #[test]
    fn suite_coupure_et_toujours_la() {
        let mut b = Base::en_memoire().unwrap();
        b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a')").unwrap();
        crate::series::enregistrer_series(&mut b, 1, &[(crate::series::Serie { source: 1, series_id: 1, titre: "Lost".into(), ..Default::default() }, String::new())]).unwrap();
        let ep = |saison, numero, duree_s| (i64::from(saison * 100 + numero), None, Episode { saison, numero, duree_s, ..Default::default() });
        // Saison 1 à trous (le 3 manque), saison 2, un spécial.
        let liste = vec![ep(1, 1, Some(1000)), ep(1, 2, Some(1000)), ep(1, 4, None), ep(2, 1, Some(1000)), ep(0, 1, Some(1000)), ep(0, 2, Some(1000))];
        enregistrer_fiche(&mut b, 1, 1, &FicheLue { tmdb: None, resume: None, episodes: liste }).unwrap();
        let f = |ou, position, duree, enchaines| match fin(&b, 1, 1, ou, position, duree, enchaines).unwrap() {
            FinEpisode::Suivant { episode, secondes } => format!("suivant S{}E{} {secondes}", episode.saison, episode.numero),
            FinEpisode::ToujoursLa { episode } => format!("là ? S{}E{}", episode.saison, episode.numero),
            FinEpisode::Terminee => "terminée".into(),
            FinEpisode::Coupure => "coupure".into(),
        };
        assert_eq!(f((1, 1), 970, 1000, 0), "suivant S1E2 10");
        assert_eq!(f((1, 1), 400, 1000, 0), "coupure");
        assert_eq!(f((1, 2), 1000, 1000, 1), "suivant S1E4 10", "numéro manquant sauté");
        assert_eq!(f((1, 4), 1000, 1000, 2), "suivant S2E1 10", "saison suivante");
        assert_eq!(f((1, 1), 970, 1000, 3), "là ? S1E2");
        assert_eq!(f((1, 1), 400, 1000, 3), "coupure", "une coupure ne demande pas « Toujours là ? »");
        assert_eq!(f((2, 1), 1000, 1000, 3), "terminée", "dernier épisode, jamais les spéciaux");
        assert_eq!(f((0, 1), 1000, 1000, 0), "terminée");
        // Durée inconnue du lecteur : celle du fournisseur, sinon coupure.
        assert_eq!((f((1, 1), 990, 0, 0), f((1, 4), 990, 0, 0)), ("suivant S1E2 10".into(), "coupure".into()));
        assert_eq!(f((9, 9), 1000, 1000, 0), "terminée", "épisode retiré du catalogue entre-temps");
        b.definir_reglage("enchainer_episodes", "non").unwrap();
        assert_eq!(fin(&b, 1, 1, (1, 1), 970, 1000, 5).unwrap(), FinEpisode::Suivant { episode: episodes(&b, 1, 1).unwrap()[1].clone(), secondes: 0 });
    }
}
