// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Réglages fins choisis le 2026-12-11 : identifiant de lecteur (user-agent) imposé par un
//! fournisseur, et décalage horaire d'un guide dont les heures sont fausses. Puis
//! intervalles d'actualisation automatique des listes et des guides.

use crate::Erreur;
use crate::api::Coeur;
use crate::base::Base;
use crate::catalogue::{QUALITE_PREFEREE, Qualite, lire_qualite, texte_qualite};
use rusqlite::params;

/// Au-delà de 14 h, ce n'est plus un décalage mais une erreur de saisie.
const DECALAGE_MAX_MINUTES: i32 = 14 * 60;
/// Au-delà de 30 jours, autant actualiser à la main.
const INTERVALLE_MAX_HEURES: u32 = 30 * 24;

/// Intervalles d'actualisation automatique, en heures ; 0 : à la main seulement.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct IntervallesActualisation {
    pub listes_heures: u32,
    pub guides_heures: u32,
}

#[uniffi::export]
impl Coeur {
    pub fn intervalles_actualisation(&self) -> Result<IntervallesActualisation, Erreur> {
        intervalles(&self.base.lock().unwrap())
    }

    pub fn regler_intervalles_actualisation(&self, intervalles: IntervallesActualisation) -> Result<(), Erreur> {
        regler_intervalles(&self.base.lock().unwrap(), intervalles)
    }

    /// Qualité préférée : plafond du choix automatique au clic ; `None` = la meilleure.
    pub fn qualite_preferee(&self) -> Result<Option<Qualite>, Erreur> {
        let base = self.base.lock().unwrap();
        Ok(base.reglage(QUALITE_PREFEREE)?.as_deref().and_then(lire_qualite))
    }

    pub fn regler_qualite_preferee(&self, qualite: Option<Qualite>) -> Result<(), Erreur> {
        // « meilleure » est écrit (pas effacé) pour qu'une restauration de sauvegarde le reprenne aussi.
        let texte = qualite.map_or("meilleure", texte_qualite);
        Ok(self.base.lock().unwrap().definir_reglage(QUALITE_PREFEREE, texte)?)
    }

    /// Langue à rechercher sur OpenSubtitles (« fr ») ; `None` : celle de l'appareil. N'active aucune piste.
    pub fn langue_sous_titres(&self) -> Result<Option<String>, Erreur> {
        Ok(self.base.lock().unwrap().reglage("langue_sous_titres")?)
    }

    pub fn regler_langue_sous_titres(&self, langue: String) -> Result<(), Erreur> {
        Ok(self.base.lock().unwrap().definir_reglage("langue_sous_titres", &langue)?)
    }

    /// Images floutées et résumés cachés pour les épisodes non vus : non, sauf si l'utilisateur l'a demandé.
    pub fn anti_divulgachage(&self) -> Result<bool, Erreur> {
        Ok(self.base.lock().unwrap().reglage("anti_divulgachage")?.as_deref() == Some("oui"))
    }

    pub fn regler_anti_divulgachage(&self, actif: bool) -> Result<(), Erreur> {
        Ok(self.base.lock().unwrap().definir_reglage("anti_divulgachage", if actif { "oui" } else { "non" })?)
    }

    /// L'épisode suivant part tout seul : oui, sauf si l'utilisateur a dit non.
    pub fn enchainer_episodes(&self) -> Result<bool, Erreur> {
        Ok(self.base.lock().unwrap().reglage("enchainer_episodes")?.as_deref() != Some("non"))
    }

    pub fn regler_enchainer_episodes(&self, actif: bool) -> Result<(), Erreur> {
        Ok(self.base.lock().unwrap().definir_reglage("enchainer_episodes", if actif { "oui" } else { "non" })?)
    }

    /// Boutons « Passer l'intro » et « Passer le générique » (demandés à TheIntroDB) : oui, sauf si
    /// l'utilisateur a dit non.
    pub fn passer_intro(&self) -> Result<bool, Erreur> {
        Ok(self.base.lock().unwrap().reglage("passer_intro")?.as_deref() != Some("non"))
    }

    pub fn regler_passer_intro(&self, actif: bool) -> Result<(), Erreur> {
        Ok(self.base.lock().unwrap().definir_reglage("passer_intro", if actif { "oui" } else { "non" })?)
    }

    /// Identifiant de lecteur envoyé à cette source (liste, guide, flux) ; vide ou `None` : celui par défaut.
    pub fn definir_agent(&self, source: i64, agent: Option<String>) -> Result<(), Erreur> {
        definir_agent(&self.base.lock().unwrap(), source, agent.as_deref())
    }

    /// Décale les programmes d'un guide (déjà chargés et aux prochaines actualisations).
    pub fn decaler_guide(&self, guide: i64, minutes: i32) -> Result<(), Erreur> {
        decaler_guide(&mut self.base.lock().unwrap(), guide, minutes)
    }
}

fn intervalles(base: &Base) -> Result<IntervallesActualisation, Erreur> {
    let lire = |cle: &str| -> Result<u32, Erreur> { Ok(base.reglage(cle)?.and_then(|v| v.parse().ok()).unwrap_or(24)) };
    Ok(IntervallesActualisation { listes_heures: lire("liste_actualisation_heures")?, guides_heures: lire("epg_actualisation_heures")? })
}

fn regler_intervalles(base: &Base, i: IntervallesActualisation) -> Result<(), Erreur> {
    if i.listes_heures > INTERVALLE_MAX_HEURES || i.guides_heures > INTERVALLE_MAX_HEURES {
        return Err(Erreur::ReponseInvalide("intervalle de 30 jours au plus".into()));
    }
    base.definir_reglage("liste_actualisation_heures", &i.listes_heures.to_string())?;
    base.definir_reglage("epg_actualisation_heures", &i.guides_heures.to_string())?;
    Ok(())
}

fn definir_agent(base: &Base, source: i64, agent: Option<&str>) -> Result<(), Erreur> {
    let agent = agent.map(str::trim).filter(|a| !a.is_empty());
    // Envoyé tel quel dans un en-tête HTTP : caractères visibles et espaces seulement.
    if agent.is_some_and(|a| a.len() > 200 || !a.chars().all(|c| c.is_ascii_graphic() || c == ' ')) {
        return Err(Erreur::ReponseInvalide("identifiant de lecteur invalide (lettres, chiffres et ponctuation simples, 200 caractères au plus)".into()));
    }
    base.cnx.execute("UPDATE source SET agent = ?2 WHERE id = ?1", params![source, agent])?;
    Ok(())
}

fn decaler_guide(base: &mut Base, guide: i64, minutes: i32) -> Result<(), Erreur> {
    if minutes.abs() > DECALAGE_MAX_MINUTES {
        return Err(Erreur::ReponseInvalide("décalage de 14 heures au plus".into()));
    }
    let tx = base.cnx.transaction()?;
    let avant: i32 = tx.query_row("SELECT decalage_minutes FROM epg_source WHERE id = ?1", [guide], |r| r.get(0))?;
    let ecart = i64::from(minutes - avant) * 60;
    tx.execute("UPDATE programme SET debut = debut + ?2, fin = fin + ?2 WHERE epg_source = ?1", params![guide, ecart])?;
    tx.execute("UPDATE epg_source SET decalage_minutes = ?2 WHERE id = ?1", params![guide, minutes])?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervalles_par_defaut_puis_regles() {
        let b = Base::en_memoire().unwrap();
        assert_eq!(intervalles(&b).unwrap(), IntervallesActualisation { listes_heures: 24, guides_heures: 24 });
        regler_intervalles(&b, IntervallesActualisation { listes_heures: 6, guides_heures: 0 }).unwrap();
        assert_eq!(intervalles(&b).unwrap(), IntervallesActualisation { listes_heures: 6, guides_heures: 0 });
        assert!(regler_intervalles(&b, IntervallesActualisation { listes_heures: 24 * 31, guides_heures: 24 }).is_err());
    }

    fn base() -> Base {
        let base = Base::en_memoire().unwrap();
        base.cnx
            .execute_batch(
                "INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a');
                 INSERT INTO epg_source (id, type, source) VALUES (1, 'xtream', 1), (2, 'externe', NULL);
                 INSERT INTO programme (epg_source, identifiant, debut, fin, titre) VALUES (1, 'tf1', 3600, 7200, 'JT'), (2, 'tf1', 3600, 7200, 'JT');",
            )
            .unwrap();
        base
    }

    fn agent(b: &Base) -> Option<String> {
        b.cnx.query_row("SELECT agent FROM source WHERE id = 1", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn identifiant_de_lecteur_verifie() {
        let b = base();
        definir_agent(&b, 1, Some("  VLC/3.0.20 LibVLC/3.0.20 ")).unwrap();
        assert_eq!(agent(&b).as_deref(), Some("VLC/3.0.20 LibVLC/3.0.20"));
        assert!(definir_agent(&b, 1, Some("x\r\nCookie: a")).is_err(), "pas de retour à la ligne dans un en-tête");
        assert!(definir_agent(&b, 1, Some("é")).is_err());
        definir_agent(&b, 1, Some("  ")).unwrap();
        assert_eq!(agent(&b), None, "vide : identifiant par défaut");
    }

    #[test]
    fn decalage_deplace_les_programmes_deja_charges() {
        let mut b = base();
        decaler_guide(&mut b, 1, 60).unwrap();
        decaler_guide(&mut b, 1, -30).unwrap();
        let heures: Vec<(i64, i64)> = b
            .cnx
            .prepare("SELECT debut, fin FROM programme ORDER BY epg_source")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(heures, [(1800, 5400), (3600, 7200)], "seul le guide décalé bouge, d'une demi-heure en arrière au total");
        assert!(decaler_guide(&mut b, 1, 15 * 60).is_err());
    }
}
