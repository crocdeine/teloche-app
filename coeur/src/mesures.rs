// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! File de mesures : quelles variantes mesurer, dans quel ordre.
//! Le cœur décide, l'application mesure une variante à la fois.

use crate::Erreur;
use crate::base::Base;

/// Variante à mesurer et sa source (pour ses identifiants côté application).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AMesurer {
    pub variante: i64,
    pub source: i64,
    /// Radio : le son suffit, l'absence d'image n'est pas un échec.
    pub radio: bool,
}

/// Une variante est à mesurer si elle n'a jamais été mesurée, si sa dernière mesure
/// est périmée (`validite_mesure_jours`), en échec avant ce démarrage de l'application, ou plus
/// ancienne qu'une analyse demandée (`analyse_avant`, pour `analyse_chaine` ou toutes).
///
/// Ordre : 1. chaîne en cours ; 2. analyse demandée et flux hors ligne (toujours retentés) ; 3. chaînes vues ces 30 derniers
/// jours ; 4. le reste, seulement si `tout`. Les variantes des sources de `pleines`
/// (toutes les connexions prises) sont écartées : la lecture garde toujours sa place.
pub fn file(base: &Base, chaine_en_cours: Option<&str>, tout: bool, pleines: &[i64]) -> Result<Vec<AMesurer>, Erreur> {
    let validite: i64 = base.reglage("validite_mesure_jours")?.and_then(|v| v.parse().ok()).unwrap_or(7);
    let analyse_avant = base.reglage("analyse_avant")?;
    let analyse_chaine = base.reglage("analyse_chaine")?;
    let demarrage = base.reglage("demarrage")?;
    let pleines = pleines.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(",");
    let mut req = base.cnx.prepare(&format!(
        "WITH derniere AS (
             SELECT v.id, v.chaine, c.vue_le, v.source, s.priorite, COALESCE(c.categorie_perso, c.categorie, '') AS cat,
                    (SELECT date FROM mesure m WHERE m.variante = v.id ORDER BY date DESC, id DESC LIMIT 1) AS date,
                    (SELECT reussite FROM mesure m WHERE m.variante = v.id ORDER BY date DESC, id DESC LIMIT 1) AS reussite
             FROM variante v JOIN chaine c ON c.id = v.chaine JOIN source s ON s.id = v.source
             WHERE v.statut IN ('auto', 'manuel') AND v.absences = 0 AND v.source NOT IN ({pleines})
               AND v.source IN (SELECT id FROM source WHERE active = 1)
         ), classee AS (
             SELECT id, source, priorite, date, cat = 'Radio' OR cat LIKE 'Radio %' AS radio,
                    ((?4 IS NOT NULL AND date < ?4 AND (?5 IS NULL OR chaine = ?5))
                     OR (reussite = 0 AND date < ?6)) AS demandee,
                    CASE WHEN chaine = ?1 THEN 1
                         WHEN (?4 IS NOT NULL AND date < ?4 AND (?5 IS NULL OR chaine = ?5))
                              OR (reussite = 0 AND date < ?6) THEN 2
                         WHEN vue_le > datetime('now', '-30 days') THEN 3
                         ELSE 4 END AS rang
             FROM derniere
             WHERE date IS NULL
                OR date < datetime('now', '-' || ?2 || ' days')
                OR (reussite = 0 AND date < ?6)
                OR (?4 IS NOT NULL AND date < ?4 AND (?5 IS NULL OR chaine = ?5))
         )
         SELECT id, source, radio FROM classee WHERE rang < 4 OR ?3 OR demandee
         ORDER BY rang, date IS NOT NULL, date, priorite, source, id"
    ))?;
    let ids = req
        .query_map(rusqlite::params![chaine_en_cours, validite, tout, analyse_avant, analyse_chaine, demarrage], |r| {
            Ok(AMesurer { variante: r.get(0)?, source: r.get(1)?, radio: r.get(2)? })
        })?
        .collect::<Result<_, _>>()?;
    Ok(ids)
}

/// Note l'heure de démarrage de l'application : les flux hors ligne avant elle seront retentés.
pub fn demarrage(base: &Base) -> Result<(), Erreur> {
    base.cnx.execute(
        "INSERT INTO reglage (cle, valeur) VALUES ('demarrage', CURRENT_TIMESTAMP)
         ON CONFLICT(cle) DO UPDATE SET valeur = excluded.valeur",
        [],
    )?;
    Ok(())
}

/// « Analyser maintenant » : toute mesure antérieure à cet instant est à refaire,
/// pour une chaîne ou pour toute la liste (`None`).
pub fn analyser(base: &Base, chaine: Option<&str>) -> Result<(), Erreur> {
    let maintenant: String = base.cnx.query_row("SELECT datetime('now', '+1 second')", [], |r| r.get(0))?;
    base.definir_reglage("analyse_avant", &maintenant)?;
    match chaine {
        Some(c) => base.definir_reglage("analyse_chaine", c)?,
        None => {
            base.cnx.execute("DELETE FROM reglage WHERE cle = 'analyse_chaine'", [])?;
        }
    }
    Ok(())
}

/// Arrête l'analyse demandée (bouton « Arrêter ») ; la file reprend son rythme normal.
pub fn arreter_analyse(base: &Base) -> Result<(), Erreur> {
    base.cnx.execute("DELETE FROM reglage WHERE cle IN ('analyse_avant', 'analyse_chaine')", [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::tests::{base_essai, mesurer};

    /// `base_essai` (TF1 : 10 et 13-15 sur A, 11-12 sur B ; lisibles 10, 11, 12) plus France 2 (20 sur A).
    fn base() -> Base {
        let b = base_essai();
        b.cnx
            .execute_batch(
                "INSERT OR IGNORE INTO chaine (id, nom, origine) VALUES ('France2.fr', 'France 2', 'dictionnaire');
                 INSERT INTO variante (id, source, cle_stable, nom_brut, format, chaine, statut) VALUES (20, 1, '20.ts', 'F2', 'ts', 'France2.fr', 'auto');",
            )
            .unwrap();
        b
    }

    fn file(b: &Base, chaine: Option<&str>, tout: bool, pleines: &[i64]) -> Result<Vec<i64>, Erreur> {
        Ok(super::file(b, chaine, tout, pleines)?.into_iter().map(|a| a.variante).collect())
    }

    fn vieillir(b: &Base, variante: i64, jours: u32) {
        b.cnx.execute("UPDATE mesure SET date = datetime('now', ?2) WHERE variante = ?1", rusqlite::params![variante, format!("-{jours} days")]).unwrap();
    }

    #[test]
    fn jamais_mesuree_d_abord() {
        let b = base();
        mesurer(&b, 10, 1080, 25.0);
        vieillir(&b, 10, 8);
        assert_eq!(file(&b, Some("TF1.fr"), false, &[]).unwrap(), [11, 12, 10], "jamais mesurées, puis la plus ancienne");
    }

    #[test]
    fn perimee_apres_validite() {
        let b = base();
        for v in [10, 11, 12] {
            mesurer(&b, v, 1080, 25.0);
        }
        vieillir(&b, 10, 6);
        assert_eq!(file(&b, Some("TF1.fr"), false, &[]).unwrap(), Vec::<i64>::new(), "6 jours : encore valable");
        b.definir_reglage("validite_mesure_jours", "5").unwrap();
        assert_eq!(file(&b, Some("TF1.fr"), false, &[]).unwrap(), [10], "validité réglable");
    }

    #[test]
    fn hors_ligne_retente_au_prochain_demarrage_meme_jamais_regardee() {
        let b = base();
        for v in [10, 11, 12, 20] {
            mesurer(&b, v, 1080, 25.0);
        }
        vieillir(&b, 20, 1);
        b.cnx.execute("INSERT INTO mesure (variante, reussite) VALUES (20, 0)", []).unwrap();
        assert!(file(&b, None, false, &[]).unwrap().is_empty(), "pas pendant la même séance");
        b.cnx.execute("UPDATE mesure SET date = datetime('now', '-1 hour') WHERE reussite = 0", []).unwrap();
        demarrage(&b).unwrap();
        assert_eq!(file(&b, None, false, &[]).unwrap(), [20], "au démarrage suivant, sans `tout`");
    }

    #[test]
    fn chaine_en_cours_avant_recentes() {
        let b = base();
        b.cnx.execute("UPDATE chaine SET vue_le = datetime('now', '-1 day') WHERE id = 'TF1.fr'", []).unwrap();
        assert_eq!(file(&b, Some("France2.fr"), false, &[]).unwrap(), [20, 10, 11, 12]);
    }

    #[test]
    fn reste_seulement_si_tout() {
        let b = base();
        assert_eq!(file(&b, None, false, &[]).unwrap(), Vec::<i64>::new());
        assert_eq!(file(&b, None, true, &[]).unwrap(), [10, 20, 11, 12], "priorité de la source, puis source et id");
    }

    #[test]
    fn radio_signalee_au_mesureur() {
        let b = base();
        let radios = |b: &Base| super::file(b, None, true, &[]).unwrap().iter().filter(|a| a.radio).map(|a| a.variante).collect::<Vec<_>>();
        assert!(radios(&b).is_empty());
        b.cnx.execute("UPDATE chaine SET categorie_perso = 'Radio BE' WHERE id = 'France2.fr'", []).unwrap();
        assert_eq!(radios(&b), [20]);
    }

    #[test]
    fn aucune_mesure_si_source_pleine() {
        let b = base();
        assert_eq!(file(&b, Some("TF1.fr"), true, &[1]).unwrap(), [11, 12], "source A pleine : ni 10 ni 20");
    }

    #[test]
    fn analyse_demandee_pour_une_chaine_puis_arretee() {
        let b = base();
        for v in [10, 11, 12, 20] {
            mesurer(&b, v, 1080, 25.0);
        }
        analyser(&b, Some("France2.fr")).unwrap();
        assert_eq!(file(&b, None, false, &[]).unwrap(), [20]);
        mesurer(&b, 20, 1080, 25.0);
        b.cnx.execute("UPDATE mesure SET date = datetime('now', '+2 seconds') WHERE id = (SELECT MAX(id) FROM mesure)", []).unwrap();
        assert!(file(&b, None, false, &[]).unwrap().is_empty(), "mesurée après la demande");
        b.cnx.execute("UPDATE mesure SET date = datetime('now', '-1 minute')", []).unwrap();
        analyser(&b, None).unwrap();
        assert_eq!(file(&b, None, false, &[]).unwrap().len(), 4, "toute la liste, même sans `tout`");
        arreter_analyse(&b).unwrap();
        assert!(file(&b, None, false, &[]).unwrap().is_empty());
    }
}
