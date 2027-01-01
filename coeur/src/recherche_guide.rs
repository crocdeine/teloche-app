// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Recherche dans le guide (choisie le 2026-12-11) : la barre de recherche trouve aussi les
//! programmes en cours et à venir, avec leur chaîne et leur horaire.

use crate::Erreur;
use crate::api::Coeur;
use crate::base::Base;
use crate::guide::ProgrammeTv;
use crate::nettoyage::simplifier;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProgrammeTrouve {
    pub chaine: String,
    pub programme: ProgrammeTv,
}

#[uniffi::export]
impl Coeur {
    /// Programmes en cours ou à venir dont le titre contient `texte` (au moins 3 caractères),
    /// du plus proche au plus lointain. Casse et accents ignorés.
    // Limite : titres comparés un par un ; colonne normalisée si la recherche devient lente.
    pub fn chercher_programmes(&self, texte: String, maintenant: i64, limite: u32) -> Result<Vec<ProgrammeTrouve>, Erreur> {
        let texte = texte.trim();
        if texte.chars().count() < 3 {
            return Ok(Vec::new());
        }
        let motif = simplifier(texte);
        // Connexion à part : sur un gros guide, cette lecture prend plusieurs secondes et l'écran attendrait.
        let base = Base::ouvrir(&self.chemin)?;
        // Titres d'abord, sans tri ni descriptions : bien plus court quand le guide est gros.
        let mut trouves: Vec<(i64, String, i64)> = Vec::new();
        {
            let mut req = base.cnx.prepare_cached(
                "SELECT p.debut, l.chaine, p.rowid, p.titre FROM programme p
                 JOIN epg_lien l ON l.epg_source = p.epg_source AND l.identifiant = p.identifiant WHERE p.fin > ?1",
            )?;
            let mut lignes = req.query([maintenant])?;
            while let Some(r) = lignes.next()? {
                let titre = r.get_ref(3)?.as_str().map_err(rusqlite::Error::from)?;
                let trouve = if titre.is_ascii() { titre.to_ascii_uppercase().contains(&motif) } else { simplifier(titre).contains(&motif) };
                if trouve {
                    trouves.push((r.get(0)?, r.get(1)?, r.get(2)?));
                }
            }
        }
        trouves.sort();
        trouves.truncate(limite.min(200) as usize);
        let mut req = base.cnx.prepare_cached("SELECT debut, fin, titre, sous_titre, description, categorie FROM programme WHERE rowid = ?1")?;
        let v = trouves
            .into_iter()
            .map(|(_, chaine, ligne)| {
                let programme = req.query_row([ligne], |r| {
                    Ok(ProgrammeTv { debut: r.get(0)?, fin: r.get(1)?, titre: r.get(2)?, sous_titre: r.get(3)?, description: r.get(4)?, categorie: r.get(5)? })
                })?;
                Ok(ProgrammeTrouve { chaine, programme })
            })
            .collect::<Result<_, Erreur>>()?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trouve_les_programmes_a_venir_par_leur_titre() {
        let d = std::env::temp_dir().join(format!("teloche-recherche-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        coeur
            .base
            .lock()
            .unwrap()
            .cnx
            .execute_batch(
                "INSERT INTO epg_source (id, type, adresse_masquee) VALUES (1, 'externe', 'x');
                 INSERT INTO epg_lien (chaine, epg_source, identifiant, origine) VALUES ('TF1.fr', 1, 'tf1', 'auto');
                 INSERT INTO programme (epg_source, identifiant, debut, fin, titre) VALUES
                   (1, 'tf1', 100, 200, 'Koh-Lanta'), (1, 'tf1', 300, 400, 'Koh-Lanta, la finale'),
                   (1, 'tf1', 500, 600, 'Journal'), (1, 'tf1', 600, 700, 'Le Père Noël'), (1, 'tf1', 0, 50, 'Koh-Lanta (passé)');",
            )
            .unwrap();
        let titres = |t: &str| coeur.chercher_programmes(t.into(), 150, 10).unwrap().into_iter().map(|p| p.programme.titre).collect::<Vec<_>>();
        assert_eq!(titres("koh"), ["Koh-Lanta", "Koh-Lanta, la finale"], "en cours puis à venir, casse ignorée");
        assert_eq!(titres("pere noel"), ["Le Père Noël"], "accents ignorés");
        assert_eq!(titres("PÈRE NOËL"), ["Le Père Noël"]);
        assert!(titres("ko").is_empty(), "moins de 3 caractères");
        assert!(titres("100%").is_empty(), "% pris à la lettre");
        assert_eq!(coeur.chercher_programmes("journal".into(), 150, 10).unwrap()[0].chaine, "TF1.fr");
        std::fs::remove_dir_all(d).unwrap();
    }

    /// L'écran attend la base partagée pour chaque geste : une recherche (guide de 3 millions de
    /// programmes) et la file de mesures ne doivent pas la tenir.
    #[test]
    fn recherche_et_mesures_sans_tenir_la_base() {
        let d = std::env::temp_dir().join(format!("teloche-recherche-verrou-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let _tenue = coeur.base.lock().unwrap();
        let (fini, attente) = std::sync::mpsc::channel();
        let autre = coeur.clone();
        std::thread::spawn(move || {
            autre.chercher_programmes("koh".into(), 0, 10).unwrap();
            autre.chercher_series("koh".into(), 10).unwrap();
            autre.chercher_films("koh".into(), 10).unwrap();
            autre.file_mesures(None, true).unwrap();
            fini.send(()).unwrap();
        });
        assert!(attente.recv_timeout(std::time::Duration::from_secs(10)).is_ok(), "la recherche attend la base de l'écran");
    }
}
