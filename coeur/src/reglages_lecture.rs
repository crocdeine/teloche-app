// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Réglages du lecteur pour une chaîne (choisis le 2026-12-12) : format de l'image, décalage du
//! son, volume égalisé. **Rien n'est appliqué d'office** : par défaut Auto, 0 ms, désactivé ;
//! seul un choix de l'utilisateur (ou un ajustement automatique qu'il lance) les change.
//! Rangés dans `preference`, à côté du choix de qualité, donc dans la sauvegarde.

use crate::Erreur;
use crate::api::Coeur;
use crate::base::Base;
use rusqlite::{OptionalExtension, params};

/// Formats d'image proposés ; `None` : celui du flux (Auto). « recadrer » : retirer les bandes
/// noires détectées dans l'image (rien si l'image n'en a pas).
pub const FORMATS: [&str; 4] = ["16:9", "4:3", "remplir", "recadrer"];
/// Au-delà de 2 s, ce n'est plus un décalage mais un flux cassé.
pub const DECALAGE_MAX_MS: i32 = 2000;

#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct ReglagesLecture {
    /// `None` : Auto ; sinon « 16:9 », « 4:3 », « remplir » ou « recadrer ».
    pub format: Option<String>,
    /// Positif : son retardé ; négatif : son avancé.
    pub decalage_son_ms: i32,
    pub volume_egalise: bool,
}

#[uniffi::export]
impl Coeur {
    pub fn reglages_lecture(&self, chaine: String) -> Result<ReglagesLecture, Erreur> {
        lire(&self.base.lock().unwrap(), &chaine)
    }

    pub fn memoriser_reglages_lecture(&self, chaine: String, reglages: ReglagesLecture) -> Result<(), Erreur> {
        memoriser(&self.base.lock().unwrap(), &chaine, &reglages)
    }
}

pub fn valides(r: &ReglagesLecture) -> bool {
    r.format.as_deref().is_none_or(|f| FORMATS.contains(&f)) && r.decalage_son_ms.abs() <= DECALAGE_MAX_MS
}

fn lire(base: &Base, chaine: &str) -> Result<ReglagesLecture, Erreur> {
    Ok(base
        .cnx
        .query_row("SELECT format, decalage_son_ms, volume_egalise FROM preference WHERE chaine = ?1", [chaine], |r| {
            Ok(ReglagesLecture { format: r.get(0)?, decalage_son_ms: r.get(1)?, volume_egalise: r.get(2)? })
        })
        .optional()?
        .unwrap_or_default())
}

fn memoriser(base: &Base, chaine: &str, r: &ReglagesLecture) -> Result<(), Erreur> {
    if !valides(r) {
        return Err(Erreur::ReponseInvalide("réglage du lecteur hors limites".into()));
    }
    // La ligne garde le choix de qualité ou de fournisseur déjà mémorisé.
    base.cnx.execute(
        "INSERT INTO preference (chaine, format, decalage_son_ms, volume_egalise) SELECT ?1, ?2, ?3, ?4
         WHERE EXISTS (SELECT 1 FROM chaine WHERE id = ?1)
         ON CONFLICT (chaine) DO UPDATE SET format = excluded.format, decalage_son_ms = excluded.decalage_son_ms,
                                            volume_egalise = excluded.volume_egalise",
        params![chaine, r.format, r.decalage_son_ms, r.volume_egalise],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rien_par_defaut_puis_choix_garde_avec_la_qualite() {
        let b = Base::en_memoire().unwrap();
        assert_eq!(lire(&b, "TF1.fr").unwrap(), ReglagesLecture::default());
        crate::catalogue::memoriser_choix(&b, "TF1.fr", Some(crate::catalogue::Qualite::Fhd), None).unwrap();
        let r = ReglagesLecture { format: Some("4:3".into()), decalage_son_ms: -150, volume_egalise: true };
        memoriser(&b, "TF1.fr", &r).unwrap();
        assert_eq!(lire(&b, "TF1.fr").unwrap(), r);
        // Un nouveau choix de qualité ne touche pas aux réglages du lecteur, et inversement.
        crate::catalogue::memoriser_choix(&b, "TF1.fr", None, None).unwrap();
        assert_eq!(lire(&b, "TF1.fr").unwrap(), r);
    }

    #[test]
    fn valeurs_hors_limites_refusees() {
        let b = Base::en_memoire().unwrap();
        assert!(memoriser(&b, "TF1.fr", &ReglagesLecture { format: Some("21:9 étiré".into()), ..Default::default() }).is_err());
        assert!(memoriser(&b, "TF1.fr", &ReglagesLecture { decalage_son_ms: 2500, ..Default::default() }).is_err());
    }
}
