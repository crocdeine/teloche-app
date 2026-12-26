// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! État de l'abonnement Xtream : date de fin, connexions ouvertes, statut.
//! Relevé à chaque actualisation, ou à la demande par une seule petite requête (`verifier_compte`).

use crate::Erreur;
use crate::api::{Coeur, Identifiants, Source, TypeSource};
use crate::base::Base;
use crate::reseau::telecharger;
use crate::xtream::{CompteXtream, adresse_api, lire_compte};
use rusqlite::params;

pub(crate) fn enregistrer_compte(base: &Base, source: i64, c: &CompteXtream) -> Result<(), Erreur> {
    base.cnx.execute(
        "UPDATE source SET expiration = ?2, connexions_actives = ?3, statut_compte = ?4, essai = ?5,
                fuseau = COALESCE(?6, fuseau), compte_verifie_le = datetime('now') WHERE id = ?1",
        params![source, c.expiration, c.connexions_actives, c.statut, c.essai, c.fuseau],
    )?;
    Ok(())
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    /// Relit l'état de l'abonnement d'une source Xtream (une requête, sans télécharger la liste).
    /// Ne prend pas de place de connexion : ce n'est pas un flux.
    pub async fn verifier_compte(&self, source: i64, identifiants: Identifiants) -> Result<Source, Erreur> {
        let s = self.sources()?.into_iter().find(|s| s.id == source).ok_or_else(|| Erreur::Base(format!("source {source} inconnue")))?;
        if s.type_source != TypeSource::Xtream {
            return Ok(s);
        }
        let (u, p) = (identifiants.utilisateur.as_str(), identifiants.mot_de_passe.as_str());
        let octets = telecharger(&self.client, &adresse_api(&s.adresse, u, p, None), s.agent.as_deref(), u, p).await?;
        let compte = lire_compte(&String::from_utf8_lossy(&octets))?;
        enregistrer_compte(&self.base.lock().unwrap(), source, &compte)?;
        self.sources()?.into_iter().find(|s| s.id == source).ok_or_else(|| Erreur::Base("source disparue".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etat_du_compte_enregistre_et_relu() {
        let d = std::env::temp_dir().join(format!("teloche-compte-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let id = coeur.ajouter_source("X".into(), TypeSource::Xtream, "http://h".into(), None).unwrap();
        assert_eq!(coeur.sources().unwrap()[0].expiration, None);
        let c = lire_compte(
            r#"{"user_info":{"auth":1,"status":"Active","exp_date":"1767225600","max_connections":"2","active_cons":"1","is_trial":"1"}}"#,
        )
        .unwrap();
        enregistrer_compte(&coeur.base.lock().unwrap(), id, &c).unwrap();
        let s = &coeur.sources().unwrap()[0];
        assert_eq!((s.expiration, s.connexions_actives, s.statut_compte.as_deref(), s.essai), (Some(1767225600), Some(1), Some("Active"), true));
        std::fs::remove_dir_all(d).unwrap();
    }
}
