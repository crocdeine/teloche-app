// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Rattrapage (replay Xtream, choisi le 2026-12-11) : revoir un programme passé quand le fournisseur
//! garde des archives pour ce flux (`tv_archive`). Adresse :
//! `{serveur}/timeshift/{utilisateur}/{mot_de_passe}/{durée en minutes}/{AAAA-MM-JJ:HH-MM}/{stream_id}.ts`,
//! l'heure de début à l'heure du serveur (`source.fuseau`) : l'application la met en forme.

use crate::Erreur;
use crate::api::{Coeur, Identifiants};
use crate::base::Base;
use crate::lecture::Lecture;
use crate::xtream::FluxXtream;
use rusqlite::{OptionalExtension, params};
use std::sync::{Arc, Mutex};

pub(crate) fn enregistrer_archives(base: &Base, source: i64, flux: &[FluxXtream]) -> Result<(), Erreur> {
    base.cnx.execute("UPDATE variante SET archive_jours = NULL WHERE source = ?1 AND archive_jours IS NOT NULL", [source])?;
    // Clés `{stream_id}.ts` et `{stream_id}.m3u8` (`variantes_xtream`) : égalité exacte, l'index sert.
    let mut req = base.cnx.prepare("UPDATE variante SET archive_jours = ?3 WHERE source = ?1 AND cle_stable IN (?2 || '.ts', ?2 || '.m3u8')")?;
    for f in flux {
        if let Some(j) = f.archive_jours {
            req.execute(params![source, f.stream_id.to_string(), j])?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Rattrapage {
    /// Variante qui garde des archives (la meilleure mesurée parmi elles).
    pub variante: i64,
    pub source: i64,
    /// Jours d'archives gardés par le fournisseur.
    pub jours: u32,
    /// Fuseau du serveur (« Europe/Paris », « UTC »…), `None` : inconnu, l'heure UTC est utilisée.
    pub fuseau: Option<String>,
}

/// `AAAA-MM-JJ:HH-MM`, seule forme acceptée dans l'adresse.
fn debut_valide(d: &str) -> bool {
    let o = d.as_bytes();
    o.len() == 16
        && o.iter().enumerate().all(|(i, c)| match i {
            4 | 7 | 13 => *c == b'-',
            10 => *c == b':',
            _ => c.is_ascii_digit(),
        })
}

#[uniffi::export]
impl Coeur {
    /// Rattrapage possible pour la chaîne : sa meilleure variante avec archives, sinon `None`.
    pub fn rattrapage(&self, chaine: String) -> Result<Option<Rattrapage>, Erreur> {
        let ordre = self.variantes(chaine)?;
        let base = self.base.lock().unwrap();
        for v in ordre {
            let r = base
                .cnx
                .query_row(
                    "SELECT v.archive_jours, s.fuseau FROM variante v JOIN source s ON s.id = v.source
                     WHERE v.id = ?1 AND v.archive_jours > 0 AND s.type = 'xtream'",
                    [v.id],
                    |r| Ok((r.get::<_, u32>(0)?, r.get::<_, Option<String>>(1)?)),
                )
                .optional()?;
            if let Some((jours, fuseau)) = r {
                return Ok(Some(Rattrapage { variante: v.id, source: v.source, jours, fuseau }));
            }
        }
        Ok(None)
    }

    /// Ouvre un programme passé : `debut` « AAAA-MM-JJ:HH-MM » à l'heure du serveur, durée en minutes.
    /// Prend une place de connexion comme une chaîne en direct.
    pub fn ouvrir_rattrapage(&self, variante: i64, debut: String, duree_minutes: u32, identifiants: Identifiants) -> Result<Arc<Lecture>, Erreur> {
        if !debut_valide(&debut) || !(1..=24 * 60).contains(&duree_minutes) {
            return Err(Erreur::ReponseInvalide("horaire de rattrapage invalide".into()));
        }
        let (source, serveur, cle): (i64, String, String) = self
            .base
            .lock()
            .unwrap()
            .cnx
            .query_row(
                "SELECT s.id, s.adresse, v.cle_stable FROM variante v JOIN source s ON s.id = v.source
                 WHERE v.id = ?1 AND s.type = 'xtream' AND v.archive_jours > 0",
                [variante],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| Erreur::Base(format!("pas de rattrapage pour la variante {variante}")))?;
        let stream_id: i64 = cle.split('.').next().and_then(|s| s.parse().ok()).ok_or_else(|| Erreur::ReponseInvalide("flux sans numéro".into()))?;
        let adresse = crate::xtream::adresse_rattrapage(&serveur, &identifiants.utilisateur, &identifiants.mot_de_passe, duree_minutes, &debut, stream_id);
        let limite = self.sources()?.into_iter().find(|s| s.id == source).map_or(1, |s| s.limite_connexions);
        let jeton = self.connexions_de(source, limite).prendre()?;
        Ok(Arc::new(Lecture { variante, adresse, jeton: Mutex::new(Some(jeton)) }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::TypeSource;

    #[test]
    fn rattrapage_d_un_programme_passe() {
        let d = std::env::temp_dir().join(format!("teloche-rattrapage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let s = coeur.ajouter_source("X".into(), TypeSource::Xtream, "http://h:8080/".into(), None).unwrap();
        coeur
            .base
            .lock()
            .unwrap()
            .cnx
            .execute_batch(&format!(
                "UPDATE source SET fuseau = 'Europe/Paris' WHERE id = {s};
                 INSERT INTO variante (id, source, cle_stable, nom_brut, format, chaine, statut) VALUES
                   (1, {s}, '12.ts', 'TF1', 'ts', 'TF1.fr', 'auto'), (2, {s}, '13.ts', 'France 2', 'ts', 'France2.fr', 'auto');"
            ))
            .unwrap();
        let flux = |id, j| FluxXtream { stream_id: id, nom: String::new(), categorie_id: None, epg_channel_id: None, logo: None, archive_jours: j };
        enregistrer_archives(&coeur.base.lock().unwrap(), s, &[flux(12, Some(3)), flux(13, None)]).unwrap();

        assert_eq!(coeur.rattrapage("France2.fr".into()).unwrap(), None);
        let r = coeur.rattrapage("TF1.fr".into()).unwrap().unwrap();
        assert_eq!((r.variante, r.jours, r.fuseau.as_deref()), (1, 3, Some("Europe/Paris")));

        let id = || Identifiants { utilisateur: "u".into(), mot_de_passe: "p".into() };
        let l = coeur.ouvrir_rattrapage(1, "2026-12-10:20-50".into(), 95, id()).unwrap();
        assert_eq!(l.adresse(), "http://h:8080/timeshift/u/p/95/2026-12-10:20-50/12.ts");
        assert!(matches!(coeur.ouvrir_rattrapage(1, "2026-12-10:20-50".into(), 95, id()), Err(Erreur::LimiteAtteinte)));
        drop(l);
        assert!(coeur.ouvrir_rattrapage(1, "2026-12-10 20:50/../x".into(), 95, id()).is_err());
        assert!(coeur.ouvrir_rattrapage(2, "2026-12-10:20-50".into(), 95, id()).is_err(), "pas d'archives");
        std::fs::remove_dir_all(d).unwrap();
    }
}
