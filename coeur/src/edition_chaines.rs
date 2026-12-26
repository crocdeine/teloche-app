// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Édition des chaînes par l'utilisateur : renommer, changer la catégorie, réordonner.
//! Les choix vont dans `nom_perso`, `categorie_perso` et `rang`, que le rechargement du dictionnaire ne touche pas.

use crate::base::Base;
use crate::Erreur;
use rusqlite::params;

fn erreur(m: impl Into<String>) -> Erreur {
    Erreur::Base(m.into())
}

/// Texte vide ou blanc : retour à la valeur d'origine.
fn choix(texte: Option<String>) -> Option<String> {
    texte.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

fn modifier(base: &Base, colonne: &str, id: &str, valeur: Option<String>) -> Result<(), Erreur> {
    let n = base.cnx.execute(&format!("UPDATE chaine SET {colonne} = ?2 WHERE id = ?1"), params![id, choix(valeur)])?;
    if n == 0 {
        return Err(erreur(format!("chaîne inconnue : {id}")));
    }
    Ok(())
}

/// Nom choisi par l'utilisateur ; `None` ou vide : nom d'origine.
pub fn renommer_chaine(base: &Base, id: &str, nom: Option<String>) -> Result<(), Erreur> {
    modifier(base, "nom_perso", id, nom)
}

/// Catégorie choisie par l'utilisateur ; `None` ou vide : catégorie d'origine.
pub fn changer_categorie(base: &Base, id: &str, categorie: Option<String>) -> Result<(), Erreur> {
    modifier(base, "categorie_perso", id, categorie)
}

/// Nouvel ordre des chaînes parentes `ids` (en général toutes celles d'une catégorie). Seules les chaînes
/// déplacées changent de place (`rang`) : les autres gardent la leur (rang, sinon numéro), si bien que les
/// autres catégories, mêlées par numéro dans « Toutes », ne bougent pas. Une chaîne déplacée prend une
/// place entre ses deux nouvelles voisines (rang décimal).
pub fn ordonner_chaines(base: &mut Base, ids: &[String]) -> Result<(), Erreur> {
    let tx = base.cnx.transaction()?;
    let mut places: Vec<Option<f64>> = Vec::new();
    for id in ids {
        let (place, parent): (Option<f64>, Option<String>) = tx
            .query_row("SELECT COALESCE(rang, numero), parent FROM chaine WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|_| erreur(format!("chaîne inconnue : {id}")))?;
        if parent.is_some() {
            return Err(erreur(format!("une édition suit sa chaîne parente : {id}")));
        }
        places.push(place);
    }
    // Chaînes qui gardent leur place : la plus longue suite déjà croissante (n² : une catégorie compte au plus quelques centaines de chaînes).
    let n = places.len();
    let (mut long, mut avant) = (vec![0usize; n], vec![usize::MAX; n]);
    for i in 0..n {
        let Some(p) = places[i] else { continue };
        long[i] = 1;
        for j in 0..i {
            if places[j].is_some_and(|q| q < p) && long[j] + 1 > long[i] {
                (long[i], avant[i]) = (long[j] + 1, j);
            }
        }
    }
    let mut gardees = vec![false; n];
    let mut i = (0..n).max_by_key(|&i| (long[i], usize::MAX - i)).filter(|&i| long[i] > 0);
    while let Some(k) = i {
        gardees[k] = true;
        i = (avant[k] != usize::MAX).then_some(avant[k]);
    }
    // Les autres se répartissent entre leurs voisines gardées.
    let mut i = 0;
    while i < n {
        if gardees[i] {
            i += 1;
            continue;
        }
        let fin = (i..n).find(|&k| gardees[k]).unwrap_or(n);
        let suivante = (fin < n).then(|| places[fin].unwrap());
        let precedente = (0..i).rev().find(|&k| gardees[k]).map(|k| places[k].unwrap());
        let (bas, haut) = match (precedente, suivante) {
            (Some(b), Some(h)) => (b, h),
            (Some(b), None) => (b, b + 1.0),
            (None, Some(h)) => (h - 1.0, h),
            (None, None) => (0.0, (fin - i + 1) as f64),
        };
        let pas = (haut - bas) / (fin - i + 1) as f64;
        for (rang, k) in (i..fin).enumerate() {
            places[k] = Some(bas + pas * (rang + 1) as f64);
        }
        i = fin;
    }
    for (id, place) in ids.iter().zip(places) {
        tx.execute("UPDATE chaine SET rang = ?2 WHERE id = ?1", params![id, place])?;
    }
    tx.commit()?;
    Ok(())
}

/// Crée une chaîne de l'utilisateur et renvoie son identifiant (`perso:` + nom simplifié, `-2`, `-3`… s'il est pris).
/// Elle n'apparaît dans la liste qu'une fois un flux associé (correction « Associer »).
pub fn creer_chaine(base: &Base, nom: &str, categorie: Option<String>) -> Result<String, Erreur> {
    let nom = nom.trim();
    if nom.is_empty() {
        return Err(erreur("une chaîne a besoin d'un nom"));
    }
    let simple: String = crate::nettoyage::simplifier(nom).to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let racine = format!("perso:{}", if simple.is_empty() { "chaine" } else { &simple });
    let mut id = racine.clone();
    let mut n = 1;
    while base.cnx.query_row("SELECT EXISTS (SELECT 1 FROM chaine WHERE id = ?1)", [&id], |r| r.get::<_, bool>(0))? {
        n += 1;
        id = format!("{racine}-{n}");
    }
    base.cnx.execute(
        "INSERT INTO chaine (id, nom, categorie, visible, origine) VALUES (?1, ?2, ?3, 1, 'perso')",
        params![id, nom, choix(categorie)],
    )?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::{chaines, ChaineListe};

    /// Base avec un flux pour TF1 (1), France 2 (2), M6 (6), France 3 et son édition Bretagne.
    fn base() -> Base {
        let base = Base::en_memoire().unwrap();
        base.cnx
            .execute_batch(
                "INSERT INTO source (id, nom, type, adresse, priorite) VALUES (1, 'A', 'xtream', 'http://a', 0);
                 INSERT INTO variante (id, source, cle_stable, nom_brut, format, chaine, statut) VALUES
                   (1, 1, '1', 'TF1', 'ts', 'TF1.fr', 'auto'), (2, 1, '2', 'France 2', 'ts', 'France2.fr', 'auto'),
                   (3, 1, '3', 'M6', 'ts', 'M6.fr', 'auto'), (4, 1, '4', 'France 3', 'ts', 'France3.fr', 'auto');",
            )
            .unwrap();
        base
    }

    fn chaine(base: &Base, id: &str) -> ChaineListe {
        chaines(base).unwrap().into_iter().find(|c| c.id == id).unwrap()
    }

    fn recharger_dictionnaire(base: &mut Base) {
        base.cnx.execute("DELETE FROM reglage WHERE cle = 'dictionnaire_empreinte'", []).unwrap();
        crate::dictionnaire::installer_dictionnaire(base).unwrap();
    }

    #[test]
    fn renommer_puis_recharger_le_dictionnaire_garde_le_nom() {
        let mut base = base();
        renommer_chaine(&base, "TF1.fr", Some(" La Une ".into())).unwrap();
        recharger_dictionnaire(&mut base);
        let c = chaine(&base, "TF1.fr");
        assert_eq!(c.nom, "La Une");
        assert!(c.renommee);
    }

    #[test]
    fn nom_vide_rend_le_nom_d_origine() {
        let base = base();
        renommer_chaine(&base, "TF1.fr", Some("La Une".into())).unwrap();
        renommer_chaine(&base, "TF1.fr", Some("  ".into())).unwrap();
        let c = chaine(&base, "TF1.fr");
        assert_eq!(c.nom, "TF1");
        assert!(!c.renommee);
        assert!(renommer_chaine(&base, "Inconnue.fr", Some("x".into())).is_err());
    }

    #[test]
    fn categorie_changee_puis_rendue() {
        let mut base = base();
        let origine = chaine(&base, "M6.fr").categorie;
        changer_categorie(&base, "M6.fr", Some("Mes chaînes".into())).unwrap();
        recharger_dictionnaire(&mut base);
        assert_eq!(chaine(&base, "M6.fr").categorie.as_deref(), Some("Mes chaînes"));
        changer_categorie(&base, "M6.fr", None).unwrap();
        assert_eq!(chaine(&base, "M6.fr").categorie, origine);
    }

    fn ordre(base: &Base) -> Vec<String> {
        let suivies = ["M6.fr", "TF1.fr", "France2.fr", "France3.fr", "France4.fr"];
        chaines(base).unwrap().into_iter().map(|c| c.id).filter(|id| suivies.contains(&id.as_str())).collect()
    }

    #[test]
    fn seule_la_chaine_deplacee_change_de_place() {
        let mut base = base();
        base.cnx.execute("INSERT INTO variante (id, source, cle_stable, nom_brut, format, chaine, statut) VALUES (5, 1, '5', 'France 4', 'ts', 'France4.fr', 'auto')", []).unwrap();
        // M6 (6) remonte en tête des généralistes : TF1, France 2 et France 3 gardent leur place, France 4 (4) aussi.
        ordonner_chaines(&mut base, &["M6.fr".into(), "TF1.fr".into(), "France2.fr".into(), "France3.fr".into()]).unwrap();
        assert_eq!(ordre(&base), ["M6.fr", "TF1.fr", "France2.fr", "France3.fr", "France4.fr"]);
        // TF1 tout en bas des généralistes : juste après France 3.
        ordonner_chaines(&mut base, &["M6.fr".into(), "France2.fr".into(), "France3.fr".into(), "TF1.fr".into()]).unwrap();
        assert_eq!(ordre(&base), ["M6.fr", "France2.fr", "France3.fr", "TF1.fr", "France4.fr"]);
        // Deux chaînes déplacées ensemble entre deux autres.
        ordonner_chaines(&mut base, &["France2.fr".into(), "M6.fr".into(), "TF1.fr".into(), "France3.fr".into()]).unwrap();
        assert_eq!(ordre(&base), ["France2.fr", "M6.fr", "TF1.fr", "France3.fr", "France4.fr"]);
        // Le rechargement du dictionnaire ne touche pas à l'ordre choisi.
        recharger_dictionnaire(&mut base);
        assert_eq!(ordre(&base), ["France2.fr", "M6.fr", "TF1.fr", "France3.fr", "France4.fr"]);
    }

    #[test]
    fn ordonner_refuse_une_edition() {
        let mut base = base();
        let edition: String = base.cnx.query_row("SELECT id FROM chaine WHERE parent = 'France3.fr' LIMIT 1", [], |r| r.get(0)).unwrap();
        assert!(ordonner_chaines(&mut base, &[edition, "TF1.fr".into()]).is_err());
        let rangs: i64 = base.cnx.query_row("SELECT COUNT(rang) FROM chaine", [], |r| r.get(0)).unwrap();
        assert_eq!(rangs, 0);
    }

    #[test]
    fn creer_deux_fois_le_meme_nom_donne_deux_identifiants() {
        let base = base();
        assert_eq!(creer_chaine(&base, "Ma Télé ", None).unwrap(), "perso:matele");
        assert_eq!(creer_chaine(&base, "Ma télé", Some("Locales".into())).unwrap(), "perso:matele-2");
        assert!(creer_chaine(&base, "  ", None).is_err());
    }

    #[test]
    fn chaine_creee_apparait_des_qu_un_flux_lui_est_associe() {
        let mut base = base();
        base.cnx
            .execute("INSERT INTO variante (id, source, cle_stable, nom_brut, format, statut) VALUES (9, 1, '9', 'XYZ Locale', 'ts', 'non_associee')", [])
            .unwrap();
        let id = creer_chaine(&base, "XYZ Locale", Some("Locales".into())).unwrap();
        assert!(!chaines(&base).unwrap().iter().any(|c| c.id == id));
        crate::association::corriger_variante(&mut base, 9, crate::association::Correction::Associer { chaine: id.clone() }).unwrap();
        assert_eq!(chaine(&base, &id).categorie.as_deref(), Some("Locales"));
        crate::association::associer_source(&mut base, 1).unwrap();
        assert_eq!(chaine(&base, &id).nb_variantes, 1);
    }
}
