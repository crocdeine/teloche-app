// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Import des variantes d'une source (« Commun ») : chaque variante
//! est suivie par sa clé stable ; une variante disparue est d'abord marquée
//! absente, puis retirée après `absences_avant_retrait` actualisations.

use crate::Erreur;
use crate::base::Base;
use crate::m3u::EntreeM3u;
use crate::masque::masquer;
use crate::xtream::FluxXtream;
use rusqlite::params;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct VarianteBrute {
    pub cle_stable: String,
    pub nom_brut: String,
    pub groupe_brut: Option<String>,
    pub logo: Option<String>,
    pub tvg_id: Option<String>,
    pub format: Option<String>,
    /// Adresse masquée (M3U) ; `None` pour Xtream, reconstruite depuis `stream_id`.
    pub adresse: Option<String>,
}

#[derive(Debug, Default, PartialEq, uniffi::Record)]
pub struct Bilan {
    pub ajoutees: u64,
    pub conservees: u64,
    pub absentes: u64,
    pub retirees: u64,
}

/// Variantes d'une playlist M3U ; clé stable = adresse masquée + nom brut.
pub fn variantes_m3u(
    entrees: impl Iterator<Item = EntreeM3u>,
    utilisateur: &str,
    mot_de_passe: &str,
) -> Vec<VarianteBrute> {
    entrees
        .map(|e| {
            let adresse = masquer(&e.adresse, utilisateur, mot_de_passe);
            let chemin = adresse.split(['?', '#']).next().unwrap_or("");
            let format = if chemin.ends_with(".m3u8") {
                Some("m3u8".to_string())
            } else if chemin.ends_with(".ts") {
                Some("ts".to_string())
            } else {
                None
            };
            VarianteBrute {
                cle_stable: format!("{adresse}\n{}", e.nom),
                nom_brut: e.nom,
                groupe_brut: e.groupe,
                tvg_id: e.tvg_id,
                logo: e.tvg_logo.map(|l| masquer(&l, utilisateur, mot_de_passe)),
                format,
                adresse: Some(adresse),
            }
        })
        .collect()
}

/// Variantes Xtream : une par flux et par format autorisé ; clé stable = `{stream_id}.{format}`.
pub fn variantes_xtream(
    flux: &[FluxXtream],
    categories: &[(String, String)],
    formats: &[String],
) -> Vec<VarianteBrute> {
    let noms: HashMap<&str, &str> = categories.iter().map(|(id, nom)| (id.as_str(), nom.as_str())).collect();
    let noms = &noms;
    flux.iter()
        .flat_map(|f| {
            formats.iter().map(move |format| VarianteBrute {
                cle_stable: format!("{}.{format}", f.stream_id),
                nom_brut: f.nom.clone(),
                groupe_brut: f.categorie_id.as_deref().and_then(|c| noms.get(c)).map(|n| n.to_string()),
                tvg_id: f.epg_channel_id.clone(),
                logo: f.logo.clone(),
                format: Some(format.clone()),
                adresse: None,
            })
        })
        .collect()
}

pub fn importer(base: &mut Base, source: i64, variantes: Vec<VarianteBrute>) -> Result<Bilan, Erreur> {
    let seuil: i64 = base.reglage("absences_avant_retrait")?.and_then(|v| v.parse().ok()).unwrap_or(3);
    let tx = base.cnx.transaction()?;
    let mut bilan = Bilan::default();
    let existantes: HashSet<String> = {
        let mut req = tx.prepare("SELECT cle_stable FROM variante WHERE source = ?1")?;
        req.query_map([source], |r| r.get(0))?.collect::<Result<_, _>>()?
    };
    let mut vues = HashSet::new();
    {
        let mut ecrire = tx.prepare(
            "INSERT INTO variante (source, cle_stable, nom_brut, groupe_brut, tvg_id, format, adresse, logo)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (source, cle_stable) DO UPDATE SET nom_brut = excluded.nom_brut,
               groupe_brut = excluded.groupe_brut, tvg_id = excluded.tvg_id,
               format = excluded.format, adresse = excluded.adresse, logo = excluded.logo, absences = 0",
        )?;
        for v in variantes {
            if !vues.insert(v.cle_stable.clone()) {
                continue; // doublon exact dans la même liste
            }
            ecrire.execute(params![source, v.cle_stable, v.nom_brut, v.groupe_brut, v.tvg_id, v.format, v.adresse, v.logo])?;
            if existantes.contains(&v.cle_stable) {
                bilan.conservees += 1;
            } else {
                bilan.ajoutees += 1;
            }
        }
        let mut absente = tx.prepare(
            "UPDATE variante SET absences = absences + 1 WHERE source = ?1 AND cle_stable = ?2 RETURNING absences",
        )?;
        let mut retirer = tx.prepare("DELETE FROM variante WHERE source = ?1 AND cle_stable = ?2")?;
        for cle in existantes.difference(&vues) {
            let absences: i64 = absente.query_row(params![source, cle], |r| r.get(0))?;
            if absences >= seuil {
                retirer.execute(params![source, cle])?;
                bilan.retirees += 1;
            } else {
                bilan.absentes += 1;
            }
        }
    }
    tx.commit()?;
    Ok(bilan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_avec_source() -> Base {
        let base = Base::en_memoire().unwrap();
        base.cnx
            .execute("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'Essai', 'm3u', 'x')", [])
            .unwrap();
        base
    }

    fn v(cle: &str) -> VarianteBrute {
        VarianteBrute {
            logo: None,
            cle_stable: cle.into(),
            nom_brut: cle.into(),
            groupe_brut: None,
            tvg_id: None,
            format: None,
            adresse: None,
        }
    }

    fn id(base: &Base, cle: &str) -> i64 {
        base.cnx.query_row("SELECT id FROM variante WHERE cle_stable = ?1", [cle], |r| r.get(0)).unwrap()
    }

    #[test]
    fn reimport_identique_sans_doublon_et_memes_identifiants() {
        let mut base = base_avec_source();
        let b = importer(&mut base, 1, vec![v("a"), v("b")]).unwrap();
        assert_eq!(b, Bilan { ajoutees: 2, ..Default::default() });
        let avant = id(&base, "a");
        let b = importer(&mut base, 1, vec![v("a"), v("b")]).unwrap();
        assert_eq!(b, Bilan { conservees: 2, ..Default::default() });
        assert_eq!(id(&base, "a"), avant);
    }

    #[test]
    fn absente_puis_retiree_apres_trois_actualisations() {
        let mut base = base_avec_source();
        importer(&mut base, 1, vec![v("a"), v("b")]).unwrap();
        for _ in 0..2 {
            assert_eq!(importer(&mut base, 1, vec![v("a")]).unwrap().absentes, 1);
        }
        assert_eq!(importer(&mut base, 1, vec![v("a")]).unwrap().retirees, 1);
        assert_eq!(importer(&mut base, 1, vec![v("a"), v("b")]).unwrap().ajoutees, 1);
    }

    #[test]
    fn revenue_avant_le_retrait_garde_son_identifiant() {
        let mut base = base_avec_source();
        importer(&mut base, 1, vec![v("a"), v("b")]).unwrap();
        let avant = id(&base, "b");
        importer(&mut base, 1, vec![v("a")]).unwrap();
        let b = importer(&mut base, 1, vec![v("a"), v("b")]).unwrap();
        assert_eq!(b.conservees, 2);
        assert_eq!(id(&base, "b"), avant);
        importer(&mut base, 1, vec![v("a")]).unwrap();
        importer(&mut base, 1, vec![v("a")]).unwrap();
        assert_eq!(importer(&mut base, 1, vec![v("a")]).unwrap().retirees, 1, "compteur remis à zéro");
    }

    #[test]
    fn logos_actualises() {
        let mut b = base_avec_source();
        for logo in [Some("https://img/exemple/a.png"), None] {
            let entree = EntreeM3u { tvg_logo: logo.map(String::from), ..Default::default() };
            importer(&mut b, 1, variantes_m3u([entree].into_iter(), "exemple", "")).unwrap();
            let lu: Option<String> = b.cnx.query_row("SELECT logo FROM variante", [], |r| r.get(0)).unwrap();
            assert_eq!(lu.as_deref(), logo.map(|_| "https://img/{utilisateur}/a.png"));
        }
    }

    #[test]
    fn m3u_doublons_et_homonymes() {
        let e = |nom: &str, adresse: &str| EntreeM3u { nom: nom.into(), adresse: adresse.into(), ..Default::default() };
        let variantes = variantes_m3u(
            vec![e("TF1", "http://h/jean/s3cret/1.ts"), e("TF1", "http://h/jean/s3cret/1.ts"), e("TF1", "http://h/jean/s3cret/2.m3u8?x")]
                .into_iter(),
            "jean",
            "s3cret",
        );
        assert_eq!(variantes[0].adresse.as_deref(), Some("http://h/{utilisateur}/{mot_de_passe}/1.ts"));
        assert_eq!(variantes[2].format.as_deref(), Some("m3u8"));
        let mut base = base_avec_source();
        let b = importer(&mut base, 1, variantes).unwrap();
        assert_eq!(b.ajoutees, 2);
    }

    #[test]
    fn xtream_une_variante_par_format() {
        let flux = [FluxXtream {
            stream_id: 12,
            nom: "TF1".into(),
            categorie_id: Some("5".into()),
            epg_channel_id: None,
            logo: Some("https://img/a".into()),
            archive_jours: None,
        }];
        let v = variantes_xtream(&flux, &[("5".into(), "France".into())], &["ts".into(), "m3u8".into()]);
        assert_eq!(v.iter().map(|v| v.cle_stable.as_str()).collect::<Vec<_>>(), ["12.ts", "12.m3u8"]);
        assert_eq!(v[1].logo.as_deref(), Some("https://img/a"));
        assert_eq!(v[0].groupe_brut.as_deref(), Some("France"));
    }
}
