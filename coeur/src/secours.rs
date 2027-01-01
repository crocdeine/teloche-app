// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Secours automatique : quelle variante lire quand celle en cours échoue.

use crate::Erreur;
use crate::base::Base;
use crate::catalogue::{Qualite, VarianteLecture, variantes};

/// Variante suivante du classement pour remplacer `en_echec`, jamais une de `deja_essayees`.
/// Qualité visée : celle choisie dans le menu, sinon celle mesurée de la variante en échec.
/// D'abord la même qualité chez une autre source, puis la même qualité chez la même source,
/// puis la meilleure autre qualité. `None` : plus rien à essayer.
/// Les flux hors ligne ou signalés (écran noir, instable) ne viennent qu'en dernier recours.
pub fn secours(base: &Base, chaine: &str, en_echec: i64, deja_essayees: &[i64], qualite: Option<Qualite>) -> Result<Option<i64>, Erreur> {
    secours_hors(base, chaine, en_echec, deja_essayees, qualite, &[])
}

/// Comme `secours`, sans les sources `pleines` (toutes leurs connexions prises) : leur flux
/// échouerait à l'ouverture. Sert aussi quand la source choisie est pleine au démarrage.
pub fn secours_hors(base: &Base, chaine: &str, en_echec: i64, deja_essayees: &[i64], qualite: Option<Qualite>, pleines: &[i64]) -> Result<Option<i64>, Erreur> {
    let toutes = variantes(base, chaine)?;
    let echec = toutes.iter().find(|v| v.id == en_echec);
    let visee = qualite.or(echec.and_then(|v| v.qualite));
    let source = echec.map(|v| v.source);
    let restantes: Vec<&VarianteLecture> = toutes.iter().filter(|v| v.id != en_echec && !deja_essayees.contains(&v.id) && !pleines.contains(&v.source)).collect();
    let saines: Vec<&VarianteLecture> = restantes.iter().copied().filter(|v| v.alerte.is_none() && !v.hors_ligne).collect();
    let meme_qualite = |v: &&&VarianteLecture| v.qualite == visee;
    Ok(saines
        .iter()
        .filter(meme_qualite)
        .find(|v| Some(v.source) != source)
        .or_else(|| saines.iter().find(meme_qualite))
        .or(saines.first())
        .or(restantes.first())
        .map(|v| v.id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::choix_initial;
    use crate::catalogue::tests::{base_essai, mesurer};

    // base_essai : TF1 lisible en 10 (source A), 11 et 12 (source B).
    fn ids(v: &[VarianteLecture]) -> Vec<i64> {
        v.iter().map(|v| v.id).collect()
    }

    fn echouer(base: &Base, variante: i64) {
        base.cnx.execute("INSERT INTO mesure (variante, reussite, raison_echec) VALUES (?1, 0, 'écran noir')", [variante]).unwrap();
    }

    #[test]
    fn echec_recent_classe_apres() {
        let base = base_essai();
        mesurer(&base, 11, 1080, 50.0);
        mesurer(&base, 12, 720, 25.0);
        echouer(&base, 11);
        assert_eq!(ids(&variantes(&base, "TF1.fr").unwrap()), [12, 10, 11], "une variante en échec passe après celles qui marchent ou non mesurées");
        mesurer(&base, 11, 1080, 50.0);
        assert_eq!(ids(&variantes(&base, "TF1.fr").unwrap())[0], 11, "une réussite plus récente efface la pénalité");
    }

    #[test]
    fn debit_departage_a_egalite() {
        let base = base_essai();
        mesurer(&base, 11, 1080, 25.0);
        mesurer(&base, 12, 1080, 25.0);
        base.cnx.execute("UPDATE mesure SET debit_kbps = CASE variante WHEN 11 THEN 3000 ELSE 8000 END", []).unwrap();
        assert_eq!(ids(&variantes(&base, "TF1.fr").unwrap())[..2], [12, 11]);
    }

    #[test]
    fn un_clic_note_la_chaine_comme_vue() {
        let base = base_essai();
        choix_initial(&base, "TF1.fr").unwrap();
        let vue: Option<String> = base.cnx.query_row("SELECT vue_le FROM chaine WHERE id = 'TF1.fr'", [], |r| r.get(0)).unwrap();
        assert!(vue.is_some());
    }

    #[test]
    fn source_desactivee_invisible() {
        let base = base_essai();
        base.cnx.execute("UPDATE source SET active = 0 WHERE id = 1", []).unwrap();
        assert_eq!(ids(&variantes(&base, "TF1.fr").unwrap()), [11, 12], "les flux de A disparaissent");
        let tf1 = crate::catalogue::chaines(&base).unwrap().into_iter().find(|c| c.id == "TF1.fr").unwrap();
        assert_eq!((tf1.nb_variantes, tf1.nb_sources), (2, 1));
        base.cnx.execute("UPDATE source SET active = 0 WHERE id = 2", []).unwrap();
        assert!(crate::catalogue::chaines(&base).unwrap().iter().all(|c| c.id != "TF1.fr"), "plus aucune source : la chaîne disparaît");
    }

    #[test]
    fn source_pleine_ecartee() {
        let base = base_essai();
        for v in [10, 11, 12] {
            mesurer(&base, v, 1080, 25.0);
        }
        // 11 (B) tombe ; A (10) est pleine : on reste chez B plutôt que d'échouer à l'ouverture.
        assert_eq!(secours_hors(&base, "TF1.fr", 11, &[], None, &[1]).unwrap(), Some(12));
        assert_eq!(secours_hors(&base, "TF1.fr", 11, &[12], None, &[1]).unwrap(), None, "plus rien de libre");
    }

    #[test]
    fn secours_meme_qualite_autre_source_d_abord() {
        let base = base_essai();
        for v in [10, 11, 12] {
            mesurer(&base, v, 1080, 25.0);
        }
        echouer(&base, 11);
        assert_eq!(secours(&base, "TF1.fr", 11, &[], None).unwrap(), Some(10), "source A avant 12, même source que 11");
    }

    #[test]
    fn secours_ignore_deja_essayees() {
        let base = base_essai();
        for v in [10, 11, 12] {
            mesurer(&base, v, 1080, 25.0);
        }
        echouer(&base, 10);
        echouer(&base, 11);
        assert_eq!(secours(&base, "TF1.fr", 11, &[10], None).unwrap(), Some(12));
    }

    #[test]
    fn secours_qualite_choisie_dans_le_menu() {
        let base = base_essai();
        mesurer(&base, 10, 720, 25.0);
        mesurer(&base, 11, 1080, 25.0);
        mesurer(&base, 12, 720, 25.0);
        echouer(&base, 12);
        assert_eq!(secours(&base, "TF1.fr", 12, &[], Some(Qualite::Hd)).unwrap(), Some(10), "HD choisie : pas la FHD");
    }

    #[test]
    fn secours_autre_qualite_si_meme_qualite_epuisee() {
        let base = base_essai();
        mesurer(&base, 10, 720, 25.0);
        mesurer(&base, 11, 1080, 25.0);
        mesurer(&base, 12, 2160, 25.0);
        echouer(&base, 11);
        assert_eq!(secours(&base, "TF1.fr", 11, &[], None).unwrap(), Some(12), "meilleure autre qualité");
    }

    #[test]
    fn secours_epuise_renvoie_rien() {
        let base = base_essai();
        assert_eq!(secours(&base, "TF1.fr", 12, &[10, 11], None).unwrap(), None);
        assert_eq!(secours(&base, "Inconnue", 1, &[], None).unwrap(), None);
    }

    /// L'autre source hors ligne passait devant un flux qui marche.
    #[test]
    fn hors_ligne_seulement_en_dernier() {
        let base = base_essai();
        for v in [10, 11, 12] {
            mesurer(&base, v, 1080, 50.0);
        }
        echouer(&base, 10);
        assert_eq!(secours(&base, "TF1.fr", 11, &[], None).unwrap(), Some(12), "même source, mais il marche");
        assert_eq!(secours(&base, "TF1.fr", 11, &[12], None).unwrap(), Some(10), "plus rien d'autre : on tente le flux hors ligne");
    }
}
