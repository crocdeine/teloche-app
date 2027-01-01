// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Séries du fournisseur (Xtream `get_series`) : la liste seulement, une ligne par
//! entrée, versions d'une même série réunies par `groupe` (`noms_series.rs`) puis par numéro TMDB.
//! Les épisodes viennent à l'ouverture de la fiche. Une actualisation n'écrit que les différences
//! et garde ce que la fiche a appris (`tmdb`, `resume`, `fiche_le`).

use crate::Erreur;
use crate::api::Coeur;
use crate::base::Base;
use crate::films::{FiltreFilms, RangeeFilms, cle, reel};
use crate::noms_series::{acteurs, decrire_serie, grouper};
use crate::xtream::{entier, json, texte};
use rusqlite::params;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct Serie {
    pub source: i64,
    /// `series_id` de l'entrée chez le fournisseur (la version française d'abord).
    pub series_id: i64,
    pub titre: String,
    pub categorie: Option<String>,
    pub genre: Option<String>,
    pub affiche: Option<String>,
    /// Note sur 10 annoncée par le fournisseur.
    pub note: Option<f64>,
    pub annee: Option<u32>,
    /// Dernier changement chez le fournisseur (souvent un nouvel épisode), secondes Unix.
    pub modifiee_le: Option<i64>,
    pub langue: Option<String>,
    pub qualite: Option<String>,
    pub tmdb: Option<i64>,
    /// Nombre d'entrées réunies sous cette série.
    #[uniffi(default = 1)]
    pub versions: u32,
}

/// Lit `get_series` : chaque série (`titre` : nom brut, `annee` : celle de la sortie) et ses acteurs.
/// Une entrée sans `series_id` est ignorée.
pub fn lire_series(reponse: &str, source: i64, categories: &[(String, String)]) -> Result<Vec<(Serie, String)>, Erreur> {
    let v = json(reponse)?;
    let liste = v.as_array().ok_or_else(|| Erreur::ReponseInvalide("liste de séries attendue".into()))?;
    let noms: HashMap<&str, &str> = categories.iter().map(|(i, n)| (i.as_str(), n.as_str())).collect();
    Ok(liste
        .iter()
        .filter_map(|s| {
            let categorie = texte(&s["category_id"]).and_then(|c| noms.get(c.as_str()).map(|n| n.to_string()));
            let sortie = texte(&s["releaseDate"]).or_else(|| texte(&s["release_date"]));
            let genre = texte(&s["genre"]).as_deref().and_then(crate::genres_films::genre).or_else(|| crate::genres_films::genre(categorie.as_deref()?));
            Some((
                Serie {
                    source,
                    series_id: entier(&s["series_id"])?,
                    titre: texte(&s["name"]).unwrap_or_default(),
                    genre: genre.map(str::to_owned),
                    categorie,
                    affiche: texte(&s["cover"]),
                    note: reel(&s["rating"]),
                    annee: sortie.and_then(|d| d.get(..4)?.parse().ok()).filter(|a| (1900..=2100).contains(a)),
                    modifiee_le: entier(&s["last_modified"]).filter(|&t| t > 0),
                    versions: 1,
                    ..Default::default()
                },
                texte(&s["cast"]).unwrap_or_default(),
            ))
        })
        .collect())
}

/// Colonnes venues de la liste, comparées pour n'écrire que ce qui a changé.
const COMPAREES: &str = "titre, cle, groupe, categorie, genre, affiche, note, annee, modifiee_le, langue, qualite, acteurs";

fn colonnes(f: impl Fn(&str) -> String) -> String {
    COMPAREES.split(", ").map(f).collect::<Vec<_>>().join(", ")
}

/// Remplace les séries de la source. Une liste vide n'efface rien (réponse vide ≠ plus de séries).
/// Comme pour les films, la liste est préparée à part : la base n'est prise que pour les différences.
pub(crate) fn enregistrer_series(base: &mut Base, source: i64, series: &[(Serie, String)]) -> Result<(), Erreur> {
    if series.is_empty() {
        return Ok(());
    }
    let mut noms: Vec<_> = series.iter().map(|(s, a)| (decrire_serie(&s.titre, s.categorie.as_deref(), s.annee), acteurs(a))).collect();
    grouper(&mut noms);
    base.cnx.execute_batch(&format!(
        "DROP TABLE IF EXISTS temp.serie_neuve; CREATE TEMP TABLE serie_neuve AS SELECT series_id, {COMPAREES} FROM serie WHERE 0;
         CREATE UNIQUE INDEX temp.serie_neuve_i ON serie_neuve(series_id);"
    ))?;
    let tx = base.cnx.transaction_with_behavior(rusqlite::TransactionBehavior::Deferred)?;
    {
        let mut req = tx.prepare(&format!(
            "INSERT OR REPLACE INTO temp.serie_neuve (series_id, {COMPAREES}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"
        ))?;
        for ((s, a), (d, _)) in series.iter().zip(&noms) {
            req.execute(params![
                s.series_id, d.titre, cle(&d.titre), d.groupe, s.categorie, s.genre, s.affiche, s.note, s.annee.or(d.annee), s.modifiee_le, d.langue, d.qualite,
                Some(a).filter(|a| !a.is_empty())
            ])?;
        }
    }
    tx.commit()?;
    let tx = base.cnx.transaction()?;
    tx.execute("DELETE FROM serie WHERE source = ?1 AND series_id NOT IN (SELECT series_id FROM temp.serie_neuve)", [source])?;
    // Numéro repris par une autre série (groupe différent) : ce que l'ancienne fiche disait ne vaut plus.
    tx.execute(
        &format!(
            "INSERT INTO serie (source, series_id, {COMPAREES}) SELECT ?1, series_id, {COMPAREES} FROM temp.serie_neuve n WHERE NOT EXISTS (
                 SELECT 1 FROM serie e WHERE e.source = ?1 AND e.series_id = n.series_id AND ({}) IS ({}))
             ON CONFLICT (source, series_id) DO UPDATE SET {},
                 tmdb = CASE WHEN groupe = excluded.groupe THEN tmdb END, fiche_le = CASE WHEN groupe = excluded.groupe THEN fiche_le END",
            colonnes(|c| format!("e.{c}")),
            colonnes(|c| format!("n.{c}")),
            colonnes(|c| format!("{c} = excluded.{c}"))
        ),
        [source],
    )?;
    rassembler(&tx)?;
    tx.commit()?;
    base.cnx.execute_batch("DROP TABLE temp.serie_neuve")?;
    Ok(())
}

/// Ce qui fait l'identité d'une série, et la clé de son suivi : numéro TMDB (« tmdb:1396 ») s'il est
/// connu par la fiche ou la recherche, sinon le groupe (« BREAKING BAD|2008 »).
pub(crate) const IDENTITE: &str = "coalesce('tmdb:' || coalesce(e.tmdb, r.tmdb), e.groupe)";

/// Séries des sources actives, avec leur reconnaissance (sauf si la fiche a donné un autre numéro :
/// le titre et l'affiche du groupe sont alors ceux d'un homonyme).
pub(crate) const DEPUIS: &str = "serie e JOIN source s ON s.id = e.source AND s.active = 1 LEFT JOIN serie_reconnue r ON r.groupe = e.groupe AND r.tmdb IS coalesce(e.tmdb, r.tmdb)";

/// Représentant et nombre de versions de chaque série : français d'abord, puis le plus récent.
// Limite : par source, comme les films ; une même série de deux sources apparaît deux fois.
pub(crate) fn rassembler(cnx: &rusqlite::Connection) -> Result<(), Erreur> {
    cnx.execute_batch(&format!(
        "WITH k AS (SELECT e.source, e.series_id,
                ROW_NUMBER() OVER (PARTITION BY e.source, {IDENTITE} ORDER BY e.langue IS NOT 'FR', e.modifiee_le IS NULL, e.modifiee_le DESC, e.series_id) = 1 AS p,
                COUNT(*) OVER (PARTITION BY e.source, {IDENTITE}) AS c
            FROM serie e LEFT JOIN serie_reconnue r ON r.groupe = e.groupe)
         UPDATE serie SET principal = k.p, versions = k.c FROM k
         WHERE serie.source = k.source AND serie.series_id = k.series_id AND (serie.principal != k.p OR serie.versions != k.c)"
    ))?;
    Ok(())
}

pub(crate) const COLONNES: &str =
    "e.source, e.series_id, coalesce(r.titre, e.titre), e.categorie, coalesce(r.genre, e.genre), coalesce(r.affiche, e.affiche), e.note, e.annee, e.modifiee_le,
     e.langue, e.qualite, coalesce(e.tmdb, r.tmdb), e.versions";

pub(crate) fn ligne(r: &rusqlite::Row) -> rusqlite::Result<Serie> {
    Ok(Serie {
        source: r.get(0)?,
        series_id: r.get(1)?,
        titre: r.get(2)?,
        categorie: r.get(3)?,
        genre: r.get(4)?,
        affiche: r.get(5)?,
        note: r.get(6)?,
        annee: r.get(7)?,
        modifiee_le: r.get(8)?,
        langue: r.get(9)?,
        qualite: r.get(10)?,
        tmdb: r.get(11)?,
        versions: r.get(12)?,
    })
}

const DANS_PLATEFORME: &str = "EXISTS (SELECT 1 FROM tmdb_plateforme_serie t WHERE t.tmdb = coalesce(e.tmdb, r.tmdb) AND t.plateforme = ?3)";

/// Séries selon le filtre, les plus récemment complétées d'abord.
pub fn series(base: &Base, filtre: &FiltreFilms, limite: u32) -> Result<Vec<Serie>, Erreur> {
    let (genre, plateforme) = match filtre {
        FiltreFilms::Nouveautes => (None, None),
        FiltreFilms::Genre { nom } => (Some(nom), None),
        FiltreFilms::Plateforme { nom } => (None, Some(nom)),
    };
    let mut req = base.cnx.prepare(&format!(
        "SELECT {COLONNES} FROM {DEPUIS} WHERE e.principal = 1 AND (?1 IS NULL OR coalesce(r.genre, e.genre) = ?1) AND (?3 IS NULL OR {DANS_PLATEFORME})
         ORDER BY e.modifiee_le IS NULL, e.modifiee_le DESC, 3 COLLATE NOCASE LIMIT ?2"
    ))?;
    let l = req.query_map(params![genre, limite, plateforme], ligne)?.collect::<Result<_, _>>()?;
    Ok(l)
}

/// Genres (ordre officiel) ou plateformes (les mieux fournies d'abord), et leur nombre de séries ;
/// `dans` : celles d'une plateforme seulement.
pub fn rangees_series(base: &Base, plateformes: bool, dans: Option<&str>) -> Result<Vec<RangeeFilms>, Erreur> {
    let nom = if plateformes {
        format!("t.plateforme AS nom FROM {DEPUIS} JOIN tmdb_plateforme_serie t ON t.tmdb = coalesce(e.tmdb, r.tmdb)")
    } else {
        format!("coalesce(r.genre, e.genre) AS nom FROM {DEPUIS}")
    };
    let mut req = base.cnx.prepare(&format!("SELECT nom, count(*) FROM (SELECT {nom} WHERE e.principal = 1 AND (?1 IS NULL OR {})) WHERE nom IS NOT NULL GROUP BY nom ORDER BY count(*) DESC, nom", DANS_PLATEFORME.replace("?3", "?1")))?;
    let mut l: Vec<RangeeFilms> = req.query_map([dans], |r| Ok(RangeeFilms { nom: r.get(0)?, nombre: r.get(1)? }))?.collect::<Result<_, _>>()?;
    if !plateformes {
        l.sort_by_key(|r| crate::genres_films::rang_genre(&r.nom));
    }
    Ok(l)
}

/// Séries dont le titre contient `texte` (accents et ponctuation ignorés), celles qui commencent par lui d'abord.
pub fn chercher_series(base: &Base, texte: &str, limite: u32) -> Result<Vec<Serie>, Erreur> {
    let t = cle(texte);
    if t.is_empty() {
        return Ok(Vec::new());
    }
    let mut req = base.cnx.prepare(&format!(
        "SELECT {COLONNES} FROM {DEPUIS} WHERE e.principal = 1 AND (instr(e.cle, ?1) > 0 OR instr(r.cle, ?1) > 0)
         ORDER BY instr(coalesce(r.cle, e.cle), ?1) != 1, e.modifiee_le IS NULL, e.modifiee_le DESC LIMIT ?2"
    ))?;
    let l = req.query_map(params![t, limite], ligne)?.collect::<Result<_, _>>()?;
    Ok(l)
}

/// Pourquoi la dernière actualisation n'a pas reçu de films ou de séries, gardé pour être affiché dans la page.
pub(crate) fn cle_echec(source: i64, series: bool) -> String {
    format!("echec-{}:{source}", if series { "series" } else { "films" })
}

pub(crate) fn ou_raison<T>(recu: Result<Vec<T>, Erreur>) -> (Vec<T>, Option<String>) {
    match recu {
        Ok(l) if l.is_empty() => (l, Some("le fournisseur a renvoyé une liste vide".into())),
        Ok(l) => (l, None),
        Err(e) => (Vec::new(), Some(e.to_string())),
    }
}

pub(crate) fn noter_echec(base: &Base, source: i64, series: bool, raison: Option<&str>) -> Result<(), Erreur> {
    match raison {
        Some(r) => base.definir_reglage(&cle_echec(source, series), r)?,
        None => { base.cnx.execute("DELETE FROM reglage WHERE cle = ?1", [cle_echec(source, series)])?; }
    }
    Ok(())
}

/// « Nom de la source : raison », une ligne par source active dont les films (ou les séries) n'ont pas été reçus.
pub fn echecs_catalogue(base: &Base, series: bool) -> Result<Vec<String>, Erreur> {
    let mut req = base.cnx.prepare("SELECT s.nom || ' : ' || g.valeur FROM source s JOIN reglage g ON g.cle = ?1 || s.id WHERE s.active = 1 ORDER BY s.id")?;
    let l = req.query_map([if series { "echec-series:" } else { "echec-films:" }], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(l)
}

#[uniffi::export]
impl Coeur {
    /// Raisons à afficher quand la page Films ou Séries est vide.
    pub fn echecs_catalogue(&self, series: bool) -> Result<Vec<String>, Erreur> {
        echecs_catalogue(&self.base.lock().unwrap(), series)
    }

    /// Séries d'un genre, d'une plateforme, ou les dernières complétées.
    pub fn series(&self, filtre: FiltreFilms, limite: u32) -> Result<Vec<Serie>, Erreur> {
        series(&self.base.lock().unwrap(), &filtre, limite)
    }

    pub fn genres_series(&self) -> Result<Vec<RangeeFilms>, Erreur> {
        rangees_series(&self.base.lock().unwrap(), false, None)
    }

    pub fn plateformes_series(&self) -> Result<Vec<RangeeFilms>, Erreur> {
        rangees_series(&self.base.lock().unwrap(), true, None)
    }

    pub fn chercher_series(&self, texte: String, limite: u32) -> Result<Vec<Serie>, Erreur> {
        chercher_series(&Base::ouvrir(&self.chemin)?, &texte, limite)
    }
}

#[cfg(test)]
#[path = "series_tests.rs"]
mod tests;
