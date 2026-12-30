// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Pays affichés : au premier lancement, l'utilisateur choisit son pays ;
//! la liste ne montre que ses chaînes, les autres pays restent téléchargés et s'ajoutent dans Réglages.
//! Le pays d'une ligne se déduit de son origine (`dictionnaire:BE` → BE) ou de sa catégorie : chaînes du dictionnaire et rubriques sans pays
//! étranger (flux, PPV, radio, outre-mer) → pays du dictionnaire ; « Autre XX » → XX ; « Autre » → inconnu.

use crate::Erreur;
use crate::api::Coeur;
use crate::base::Base;
use crate::rubrique::{ADULTES, CANADA, CODE_ADULTES, EVENEMENTS, FLUX, PAYS_DU_DICTIONNAIRE, RADIO, THEMATIQUES};

/// Code des flux dont le pays n'a pas pu être reconnu (catégorie « Autre »).
pub const PAYS_INCONNU: &str = "?";

/// Expression SQL du pays de la ligne `c` de la table `chaine`.
// Limite : calculé à chaque lecture (≈ 72 000 lignes, quelques ms) ; colonne indexée si ça devient lent.
pub fn pays_sql(c: &str) -> String {
    format!(
        "CASE WHEN {c}.origine LIKE 'dictionnaire:%' THEN substr({c}.origine, 14)
              WHEN {c}.origine <> 'rubrique' THEN '{PAYS_DU_DICTIONNAIRE}'
              WHEN {c}.categorie = '{FLUX}' OR {c}.categorie LIKE '{FLUX} › %'
                OR {c}.categorie = '{EVENEMENTS}' OR {c}.categorie LIKE '{EVENEMENTS} › %' THEN '{THEMATIQUES}'
              WHEN {c}.categorie = '{ADULTES}' THEN '{CODE_ADULTES}'
              WHEN {c}.categorie LIKE 'Autre %' OR {c}.categorie LIKE '{RADIO} %' THEN substr({c}.categorie, 7)
              WHEN {c}.categorie = '{CANADA}' OR {c}.categorie LIKE '{CANADA} › %' THEN 'CA'
              WHEN {c}.categorie = 'Autre' THEN '{PAYS_INCONNU}'
              -- Radios françaises et outre-mer : toute nouvelle rubrique étrangère doit avoir sa ligne au-dessus.
              ELSE '{PAYS_DU_DICTIONNAIRE}' END"
    )
}

/// Pays choisis, `None` tant que l'utilisateur n'a pas choisi (tout est alors affiché).
pub fn pays_affiches(base: &Base) -> Result<Option<Vec<String>>, Erreur> {
    Ok(base.reglage("pays_affiches")?.map(|v| {
        v.split(',').filter(|p| !p.is_empty()).map(|p| crate::rubrique::code_du_dictionnaire(p).to_owned()).collect()
    }))
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PaysDisponible {
    /// Code tel que dans les catégories (« FR », « UK », « ? » pour inconnu).
    pub code: String,
    /// Lignes de la liste dans ce pays (chaînes et flux visibles).
    pub lignes: u32,
}

/// Code des listes pour une région de l'appareil (ISO 3166), où « AR » est l'Argentine et « AF » l'Afghanistan.
/// `None` : aucun dictionnaire ne porte ses chaînes.
#[uniffi::export]
pub fn code_de_pays(region: String) -> Option<String> {
    let code = match region.as_str() {
        "GB" => "UK",
        "AR" => "ARG",
        "AF" => "AFG",
        r => crate::rubrique::code_du_dictionnaire(r),
    };
    (code == PAYS_DU_DICTIONNAIRE || crate::dictionnaire::AUTRES_PAYS.iter().any(|(c, _)| *c == code)).then(|| code.to_owned())
}

#[uniffi::export]
impl Coeur {
    /// Pays présents dans les sources, du plus fourni au moins fourni.
    pub fn pays_disponibles(&self) -> Result<Vec<PaysDisponible>, Erreur> {
        let base = self.base.lock().unwrap();
        let mut req = base.cnx.prepare(&format!(
            "WITH vues AS (
               SELECT c.id, {} AS p FROM chaine c WHERE c.visible = 1 AND c.parent IS NULL
               -- Un pays n'est proposé que si une source en a des flux (le dictionnaire belge seul ne suffit pas).
               AND (EXISTS (SELECT 1 FROM variante v WHERE v.absences = 0 AND (v.rubrique = c.id OR v.chaine = c.id
                            OR v.chaine IN (SELECT e.id FROM chaine e WHERE e.parent = c.id))))
               UNION
               -- Chaîne d'un autre pays diffusée dans une liste de celui-ci.
               SELECT COALESCE(c.parent, c.id), v.pays FROM variante v JOIN chaine c ON c.id = v.chaine LEFT JOIN chaine m ON m.id = c.parent
               WHERE v.pays IS NOT NULL AND v.absences = 0 AND v.statut IN ('auto', 'manuel') AND COALESCE(m.visible, c.visible) = 1)
             SELECT p, COUNT(*) FROM vues GROUP BY p ORDER BY COUNT(*) DESC, p",
            pays_sql("c")
        ))?;
        let liste = req.query_map([], |r| Ok(PaysDisponible { code: r.get(0)?, lignes: r.get(1)? }))?.collect::<Result<_, _>>()?;
        Ok(liste)
    }

    pub fn pays_affiches(&self) -> Result<Option<Vec<String>>, Erreur> {
        pays_affiches(&self.base.lock().unwrap())
    }

    /// Enregistre les pays à afficher (au moins un : une liste vide afficherait tout).
    pub fn choisir_pays_affiches(&self, pays: Vec<String>) -> Result<(), Erreur> {
        let propres: Vec<String> = pays.into_iter().map(|p| p.trim().to_owned()).filter(|p| !p.is_empty() && !p.contains(',')).collect();
        self.base.lock().unwrap().definir_reglage("pays_affiches", &propres.join(","))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque dictionnaire embarqué arrive jusqu'à l'écran : une ligne d'une de ses chaînes propose son pays, puis s'affiche.
    #[test]
    fn chaque_dictionnaire_arrive_dans_la_liste() {
        let d = std::env::temp_dir().join(format!("teloche-dicos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let s = coeur.ajouter_source("X".into(), crate::api::TypeSource::Xtream, "http://h".into(), None).unwrap();
        let codes: Vec<&str> = crate::dictionnaire::AUTRES_PAYS.iter().map(|(c, _)| *c).collect();
        for code in &codes {
            coeur.base.lock().unwrap().cnx.execute(
                "INSERT INTO variante (source, cle_stable, nom_brut, format, chaine, statut)
                 SELECT ?1, ?2, nom, 'ts', id, 'auto' FROM chaine WHERE origine = 'dictionnaire:' || ?2 AND parent IS NULL AND visible = 1 LIMIT 1",
                rusqlite::params![s, code],
            ).unwrap();
        }
        let proposes: Vec<String> = coeur.pays_disponibles().unwrap().into_iter().map(|p| p.code).collect();
        for code in &codes {
            assert!(proposes.iter().any(|p| p == code), "{code} absent du choix des pays");
        }
        coeur.choisir_pays_affiches(vec!["JP".into(), "KZ".into()]).unwrap();
        let vues: Vec<String> = coeur.chaines().unwrap().into_iter().map(|c| c.id).collect();
        assert!(vues.iter().any(|i| i.ends_with(".jp")) && vues.iter().any(|i| i.ends_with(".kz")), "{vues:?}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// « BE| FRANCE 2 » est la France 2 de France : elle s'affiche dans les deux pays.
    #[test]
    fn une_chaine_partagee_s_affiche_dans_chacun_de_ses_pays() {
        let d = std::env::temp_dir().join(format!("teloche-partage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let s = coeur.ajouter_source("X".into(), crate::api::TypeSource::Xtream, "http://h".into(), None).unwrap();
        {
            let mut base = coeur.base.lock().unwrap();
            base.cnx.execute_batch(&format!(
                "INSERT INTO variante (source, cle_stable, nom_brut, groupe_brut, format) VALUES
                   ({s}, '1', 'FRANCE 2 HD', 'BE| WALLONIË', 'ts'), ({s}, '2', 'FR| TF1 HD', 'FR| GENERAL', 'ts'),
                   ({s}, '3', 'BE| NICKELODEON HD', 'BE| VLAANDEREN', 'ts'), ({s}, '4', 'NL| NICKELODEON HD', 'NL| KIDS', 'ts');"
            )).unwrap();
            crate::association::associer_source(&mut base, s).unwrap();
        }
        let ids = |p: &str| {
            coeur.choisir_pays_affiches(vec![p.into()]).unwrap();
            let mut l: Vec<_> = coeur.chaines().unwrap().into_iter().map(|c| c.id).collect();
            l.sort();
            l
        };
        assert_eq!(ids("BE"), ["France2.fr", "Nickelodeon.be"]);
        assert_eq!(ids("FR"), ["France2.fr", "TF1.fr"]);
        assert_eq!(ids("NL"), ["Nickelodeon.nl"], "version distincte : chacune dans son pays");
        let lignes = |p: &str| coeur.pays_disponibles().unwrap().iter().find(|x| x.code == p).map(|x| x.lignes);
        assert_eq!((lignes("BE"), lignes("FR"), lignes("NL")), (Some(2), Some(2), Some(1)));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn la_liste_ne_montre_que_les_pays_choisis() {
        let d = std::env::temp_dir().join(format!("teloche-pays-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let s = coeur.ajouter_source("X".into(), crate::api::TypeSource::Xtream, "http://h".into(), None).unwrap();
        coeur
            .base
            .lock()
            .unwrap()
            .cnx
            .execute_batch(&format!(
                "INSERT INTO chaine (id, nom, categorie, origine) VALUES
                   ('~Autre UK~SKY', 'Sky', 'Autre UK', 'rubrique'), ('~Autre~X', 'X', 'Autre', 'rubrique'),
                   ('~Flux en continu › France~Y', 'Y', 'Flux en continu › France', 'rubrique');
                 INSERT INTO variante (source, cle_stable, nom_brut, format, chaine, statut, rubrique) VALUES
                   ({s}, '1', 'TF1', 'ts', 'TF1.fr', 'auto', NULL), ({s}, '5', 'BE| La Une', 'ts', 'LaUne.be', 'auto', NULL), ({s}, '2', 'UK: Sky', 'ts', NULL, 'non_associee', '~Autre UK~SKY'),
                   ({s}, '3', 'X', 'ts', NULL, 'non_associee', '~Autre~X'), ({s}, '4', 'Y 24/7', 'ts', NULL, 'non_associee', '~Flux en continu › France~Y');"
            ))
            .unwrap();
        let ids = |c: &Coeur| c.chaines().unwrap().into_iter().map(|l| l.id).collect::<Vec<_>>();
        assert!(ids(&coeur).contains(&"~Autre UK~SKY".to_string()), "pas encore choisi : tout est affiché");
        assert_eq!(coeur.pays_affiches().unwrap(), None);

        coeur.choisir_pays_affiches(vec!["FR".into()]).unwrap();
        let fr = ids(&coeur);
        assert!(fr.contains(&"TF1.fr".to_string()) && !fr.contains(&"~Flux en continu › France~Y".to_string()), "flux : pays « Thématiques et PPV »");
        assert!(!fr.contains(&"~Autre UK~SKY".to_string()) && !fr.contains(&"~Autre~X".to_string()));
        assert!(!fr.contains(&"LaUne.be".to_string()), "chaîne du dictionnaire belge : pays BE");

        coeur.choisir_pays_affiches(vec!["FR".into(), "UK".into(), PAYS_INCONNU.into()]).unwrap();
        assert!(ids(&coeur).contains(&"~Autre UK~SKY".to_string()) && ids(&coeur).contains(&"~Autre~X".to_string()));
        let dispo = coeur.pays_disponibles().unwrap();
        assert_eq!(dispo.iter().find(|p| p.code == "UK").map(|p| p.lignes), Some(1));
        assert_eq!(dispo.iter().find(|p| p.code == "BE").map(|p| p.lignes), Some(1));
        coeur.choisir_pays_affiches(vec!["BE".into(), "FR".into()]).unwrap();
        let tout = ids(&coeur);
        let pos = |id: &str| tout.iter().position(|x| x == id).unwrap();
        assert!(pos("TF1.fr") < pos("LaUne.be"), "la France d'abord");
        assert!(dispo.iter().any(|p| p.code == PAYS_INCONNU));
        assert_eq!(dispo.iter().find(|p| p.code == THEMATIQUES).map(|p| p.lignes), Some(1));
        coeur.choisir_pays_affiches(vec![THEMATIQUES.into()]).unwrap();
        assert_eq!(ids(&coeur), vec!["~Flux en continu › France~Y".to_string()]);
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Aucun pays n'est « le pays par défaut » : chaque flux non reconnu, radio comprise, reste dans le sien.
    #[test]
    fn chaque_flux_non_reconnu_reste_dans_son_pays() {
        let (coeur, s, d) = coeur_d_essai("rubriques");
        let codes: Vec<&str> = crate::dictionnaire::AUTRES_PAYS.iter().map(|(c, _)| *c).chain(["FR"]).collect();
        let mut base = coeur.base.lock().unwrap();
        for c in &codes {
            for nom in ["XQZV", "XQZV RADIO"] {
                base.cnx.execute(
                    "INSERT INTO variante (source, cle_stable, nom_brut, groupe_brut, format) VALUES (?1, ?2 || ?3, ?2 || '| ' || ?3, ?2 || '| XQZ', 'ts')",
                    rusqlite::params![s, c, nom],
                ).unwrap();
            }
        }
        base.cnx.execute("INSERT INTO variante (source, cle_stable, nom_brut, format) VALUES (?1, 'sans', 'XQZV RADIO', 'ts')", [s]).unwrap();
        crate::association::associer_source(&mut base, s).unwrap();
        let sql = format!("SELECT v.nom_brut, {} FROM variante v JOIN chaine c ON c.id = v.rubrique", pays_sql("c"));
        let vus: Vec<(String, String)> =
            base.cnx.prepare(&sql).unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<Result<_, _>>().unwrap();
        assert_eq!(vus.len(), codes.len() * 2 + 1);
        let faux: Vec<_> = vus.iter().filter(|(n, p)| n.split_once('|').map_or(PAYS_INCONNU, |(c, _)| c) != p).collect();
        assert!(faux.is_empty(), "{faux:?}");
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Le pays choisi passe en tête, même si ce n'est pas la France ; une chaîne créée à la main n'est d'aucun pays, elle reste visible.
    #[test]
    fn le_pays_choisi_d_abord_et_les_chaines_creees_toujours() {
        let (coeur, s, d) = coeur_d_essai("ordre");
        coeur.base.lock().unwrap().cnx.execute_batch(&format!(
            "INSERT INTO chaine (id, nom, categorie, origine) VALUES ('perso:x', 'X', 'Locales', 'perso');
             INSERT INTO variante (source, cle_stable, nom_brut, format, chaine, statut, pays) VALUES
               ({s}, '1', 'BE| TF1', 'ts', 'TF1.fr', 'auto', 'BE'), ({s}, '2', 'BE| La Une', 'ts', 'LaUne.be', 'auto', NULL),
               ({s}, '3', 'X', 'ts', 'perso:x', 'manuel', NULL);"
        )).unwrap();
        coeur.choisir_pays_affiches(vec!["BE".into()]).unwrap();
        let vues: Vec<_> = coeur.chaines().unwrap().into_iter().map(|c| (c.id, c.pays)).collect();
        let pos = |id: &str| vues.iter().position(|(x, _)| x == id);
        assert!(pos("LaUne.be") < pos("TF1.fr"), "{vues:?}");
        assert!(vues.contains(&("perso:x".into(), "BE".into())), "{vues:?}");
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Une région de l'appareil ou un ancien choix sans dictionnaire mène à celui qui porte ses chaînes, jamais à une liste vide.
    #[test]
    fn un_pays_sans_dictionnaire_mene_a_celui_qui_a_ses_chaines() {
        let code = |r: &str| code_de_pays(r.into());
        for (region, attendu) in [("FR", "FR"), ("GB", "UK"), ("AR", "ARG"), ("AF", "AFG"), ("DZ", "AR"), ("CI", "AF"), ("BE", "BE")] {
            assert_eq!(code(region).as_deref(), Some(attendu), "{region}");
        }
        assert_eq!(code("FJ"), None);
        let (coeur, _, d) = coeur_d_essai("ancien-choix");
        coeur.choisir_pays_affiches(vec!["QC".into(), "TN".into(), "FR".into()]).unwrap();
        assert_eq!(coeur.pays_affiches().unwrap(), Some(vec!["CA".into(), "AR".into(), "FR".into()]));
        std::fs::remove_dir_all(d).unwrap();
    }

    fn coeur_d_essai(nom: &str) -> (std::sync::Arc<Coeur>, i64, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("teloche-pays-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let s = coeur.ajouter_source("X".into(), crate::api::TypeSource::Xtream, "http://h".into(), None).unwrap();
        (coeur, s, d)
    }
}
