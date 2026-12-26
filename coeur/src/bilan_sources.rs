// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Bilan des sources (choisi le 2026-12-11) : pour chaque source, ce qu'elle apporte
//! (chaînes, chaînes qu'elle seule propose, qualités) et comment elle se comporte
//! (flux qui marchent à la dernière mesure, flux signalés, démarrage, temps regardé).
//! Tout vient des mesures et des bilans de lecture déjà en base : aucune connexion en plus.
//! Seules les chaînes du dictionnaire comptent (pas les flux rangés en rubriques).

use crate::Erreur;
use crate::api::Coeur;
use crate::base::Base;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BilanSource {
    pub source: i64,
    pub nom: String,
    /// Chaînes du dictionnaire que la source propose.
    pub chaines: u32,
    /// Chaînes qu'aucune autre source ne propose (0 tant qu'il n'y a qu'une source).
    pub exclusives: u32,
    /// Flux de ces chaînes déjà mesurés, et ceux dont la dernière mesure a réussi.
    pub flux_mesures: u32,
    pub flux_en_ligne: u32,
    /// Chaînes selon la meilleure qualité mesurée chez cette source.
    pub uhd: u32,
    pub fhd: u32,
    pub hd: u32,
    pub sd: u32,
    /// Flux marqués « Instable » ou « Écran noir » (7 derniers jours).
    pub flux_signales: u32,
    /// Temps de démarrage moyen des flux mesurés, en millisecondes.
    pub demarrage_ms: Option<u32>,
    /// Minutes regardées sur 7 jours.
    pub minutes_regardees: u32,
}

#[uniffi::export]
impl Coeur {
    /// Bilan de chaque source, dans l'ordre de préférence des sources.
    pub fn bilan_sources(&self) -> Result<Vec<BilanSource>, Erreur> {
        bilan(&self.base.lock().unwrap())
    }
}

pub(crate) fn bilan(base: &Base) -> Result<Vec<BilanSource>, Erreur> {
    let alerte = crate::stabilite::alerte_sql();
    // Une table temporaire plutôt qu'une sous-requête répétée : l'alerte de chaque flux
    // n'est calculée qu'une fois.
    base.cnx.execute_batch(&format!(
        "DROP TABLE IF EXISTS temp.bilan_flux;
         CREATE TEMP TABLE bilan_flux AS
         SELECT v.id, v.source, v.chaine,
                (SELECT reussite FROM mesure d WHERE d.variante = v.id ORDER BY date DESC, id DESC LIMIT 1) AS derniere,
                m.hauteur, m.demarrage_ms, {alerte} AS alerte
         FROM variante v
         LEFT JOIN mesure m ON m.id = (SELECT id FROM mesure WHERE variante = v.id AND reussite = 1
                                       ORDER BY date DESC, id DESC LIMIT 1)
         WHERE v.chaine IS NOT NULL AND v.statut IN ('auto', 'manuel') AND v.absences = 0;"
    ))?;
    let mut req = base.cnx.prepare(
        "WITH meilleure AS (SELECT source, chaine, MAX(hauteur) AS h FROM temp.bilan_flux GROUP BY source, chaine),
              seule AS (SELECT chaine, MIN(source) AS source FROM temp.bilan_flux GROUP BY chaine
                        HAVING COUNT(DISTINCT source) = 1 AND (SELECT COUNT(*) FROM source) > 1)
         SELECT s.id, s.nom,
                (SELECT COUNT(DISTINCT chaine) FROM temp.bilan_flux f WHERE f.source = s.id),
                (SELECT COUNT(*) FROM seule WHERE seule.source = s.id),
                (SELECT COUNT(*) FROM temp.bilan_flux f WHERE f.source = s.id AND derniere IS NOT NULL),
                (SELECT COUNT(*) FROM temp.bilan_flux f WHERE f.source = s.id AND derniere = 1),
                (SELECT COUNT(*) FROM meilleure WHERE meilleure.source = s.id AND h >= 2160),
                (SELECT COUNT(*) FROM meilleure WHERE meilleure.source = s.id AND h >= 1080 AND h < 2160),
                (SELECT COUNT(*) FROM meilleure WHERE meilleure.source = s.id AND h >= 720 AND h < 1080),
                (SELECT COUNT(*) FROM meilleure WHERE meilleure.source = s.id AND h < 720),
                (SELECT COUNT(*) FROM temp.bilan_flux f WHERE f.source = s.id AND alerte > 0),
                (SELECT CAST(AVG(demarrage_ms) AS INTEGER) FROM temp.bilan_flux f WHERE f.source = s.id),
                (SELECT COALESCE(SUM(l.duree_s), 0) / 60 FROM lecture_bilan l JOIN variante v ON v.id = l.variante
                  WHERE v.source = s.id AND l.date > datetime('now', '-7 days'))
         FROM source s ORDER BY s.priorite, s.id",
    )?;
    let liste = req
        .query_map([], |r| {
            Ok(BilanSource {
                source: r.get(0)?,
                nom: r.get(1)?,
                chaines: r.get(2)?,
                exclusives: r.get(3)?,
                flux_mesures: r.get(4)?,
                flux_en_ligne: r.get(5)?,
                uhd: r.get(6)?,
                fhd: r.get(7)?,
                hd: r.get(8)?,
                sd: r.get(9)?,
                flux_signales: r.get(10)?,
                demarrage_ms: r.get(11)?,
                minutes_regardees: r.get(12)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    base.cnx.execute_batch("DROP TABLE temp.bilan_flux;")?;
    Ok(liste)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::tests::{base_essai, mesurer};

    #[test]
    fn bilan_par_source() {
        // Source A (1) : TF1 via 10 ; 13 à vérifier, 14 ignorée, 15 absente ne comptent pas.
        // Source B (2) : TF1 via 11 et 12, plus France 2 qu'elle seule propose.
        let base = base_essai();
        base.cnx
            .execute_batch(
                "INSERT INTO variante (id, source, cle_stable, nom_brut, format, chaine, statut) VALUES
                   (16, 2, '16.ts', 'France 2', 'ts', 'France2.fr', 'auto');
                 INSERT INTO variante (id, source, cle_stable, nom_brut, format, rubrique) VALUES
                   (17, 1, '17.ts', 'Flux 24/7', 'ts', 'Flux en continu');",
            )
            .unwrap();
        mesurer(&base, 10, 1080, 50.0);
        mesurer(&base, 11, 2160, 50.0);
        mesurer(&base, 12, 720, 25.0);
        base.cnx
            .execute_batch(
                "UPDATE mesure SET demarrage_ms = 800 WHERE variante = 11;
                 UPDATE mesure SET demarrage_ms = 1200 WHERE variante = 12;
                 INSERT INTO mesure (variante, reussite, raison_echec) VALUES (12, 0, 'délai dépassé');
                 INSERT INTO lecture_bilan (variante, duree_s, pauses, images_perdues, images_affichees) VALUES (11, 600, 0, 0, 30000);",
            )
            .unwrap();
        let b = bilan(&base).unwrap();
        assert_eq!(b.len(), 2);
        let (a, bb) = (&b[0], &b[1]);
        assert_eq!((a.nom.as_str(), a.chaines, a.exclusives, a.flux_mesures, a.flux_en_ligne), ("A", 1, 0, 1, 1));
        assert_eq!((a.uhd, a.fhd, a.hd, a.sd), (0, 1, 0, 0));
        assert_eq!((bb.chaines, bb.exclusives), (2, 1), "France 2 n'est que chez B");
        assert_eq!((bb.flux_mesures, bb.flux_en_ligne), (2, 1), "12 a échoué à sa dernière mesure");
        assert_eq!((bb.uhd, bb.fhd, bb.hd, bb.sd), (1, 0, 0, 0), "TF1 compte une fois, à sa meilleure qualité");
        assert_eq!(bb.demarrage_ms, Some(1000));
        assert_eq!((bb.minutes_regardees, a.minutes_regardees), (10, 0));
        assert_eq!(bb.flux_signales, 0);
        assert!(base.cnx.prepare("SELECT 1 FROM temp.bilan_flux").is_err(), "table temporaire effacée");
        base.cnx.execute("DELETE FROM source WHERE id = 1", []).unwrap();
        assert_eq!(bilan(&base).unwrap()[0].exclusives, 0, "une seule source : rien n'est « seulement ici »");
    }
}
