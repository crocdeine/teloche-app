// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Films (VOD Xtream) : uniquement ce que propose le fournisseur de l'utilisateur
//! (`get_vod_categories`, `get_vod_streams`), aucune donnée extérieure dans la liste (TMDB et IMDb seulement pour les notes). La liste est remplacée à
//! chaque actualisation de la source ; la reprise et les favoris vivent dans d'autres
//! tables, gardées d'une actualisation à l'autre.

use crate::Erreur;
use crate::api::{Coeur, Identifiants, TypeSource};
use crate::base::Base;
use crate::lecture::Lecture;
use crate::masque::encoder;
use crate::xtream::{entier, json, texte};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct Film {
    pub source: i64,
    /// `stream_id` du film chez le fournisseur.
    pub vod_id: i64,
    pub titre: String,
    /// Nom de la catégorie du fournisseur, tel quel.
    pub categorie: Option<String>,
    /// Genre officiel (`genres_films.rs`), lu dans le champ `genre` ou la catégorie du fournisseur.
    pub genre: Option<String>,
    /// Plateforme (Netflix, Disney+…) nommée par la catégorie : tuile à part, pas un genre.
    pub plateforme: Option<String>,
    /// Adresse de l'affiche (masquée si elle contient les identifiants).
    pub affiche: Option<String>,
    /// Note sur 10 annoncée par le fournisseur.
    pub note: Option<f64>,
    pub annee: Option<u32>,
    /// Ajout chez le fournisseur, secondes Unix : sert aux nouveautés.
    pub ajoute_le: Option<i64>,
    /// Extension du fichier (`mkv`, `mp4`…), nécessaire à l'adresse de lecture.
    pub extension: Option<String>,
    /// Langue (« FR », « VOSTFR », « MULTI »…) et qualité annoncée de cette version (`versions_films.rs`).
    #[uniffi(default = None)]
    pub langue: Option<String>,
    #[uniffi(default = None)]
    pub qualite: Option<String>,
    /// Identifiant TMDB donné par le fournisseur (rare dans la liste, voir `versions_film`).
    #[uniffi(default = None)]
    pub tmdb: Option<i64>,
    /// Nombre de versions réunies sous cette entrée (1 : une seule) ; détail par `versions_film`.
    #[uniffi(default = 1)]
    pub versions: u32,
}

/// Un genre ou une plateforme, et son nombre de films.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RangeeFilms {
    pub nom: String,
    pub nombre: u32,
}

/// Quels films afficher.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FiltreFilms {
    /// Tous, les plus récemment ajoutés d'abord (rangée « Nouveautés » du Salon).
    Nouveautes,
    Genre { nom: String },
    Plateforme { nom: String },
}

/// Le film est dans la plateforme `?3` selon TMDB.
const DANS_PLATEFORME: &str = "EXISTS (SELECT 1 FROM tmdb_plateforme t WHERE t.tmdb = coalesce(f.tmdb, r.tmdb) AND t.plateforme = ?3)";

pub(crate) fn reel(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
    .filter(|n: &f64| n.is_finite() && *n > 0.0 && *n <= 10.0)
}

/// Lit `get_vod_streams` ; `categories` vient de `get_vod_categories`. Une entrée sans
/// `stream_id` est ignorée.
pub fn lire_films(reponse: &str, source: i64, categories: &[(String, String)]) -> Result<Vec<Film>, Erreur> {
    let v = json(reponse)?;
    let liste = v.as_array().ok_or_else(|| Erreur::ReponseInvalide("liste de films attendue".into()))?;
    let noms: HashMap<&str, &str> = categories.iter().map(|(i, n)| (i.as_str(), n.as_str())).collect();
    Ok(liste
        .iter()
        .filter_map(|f| {
            Some((Film {
                source,
                vod_id: entier(&f["stream_id"])?,
                titre: texte(&f["name"]).unwrap_or_default(),
                categorie: texte(&f["category_id"]).and_then(|c| noms.get(c.as_str()).map(|n| n.to_string())),
                genre: None,
                plateforme: None,
                affiche: texte(&f["stream_icon"]),
                note: reel(&f["rating"]),
                annee: entier(&f["year"]).and_then(|a| u32::try_from(a).ok()).filter(|a| (1880..=2100).contains(a)),
                ajoute_le: entier(&f["added"]).filter(|&t| t > 0),
                extension: texte(&f["container_extension"]).filter(|e| e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric())),
                langue: None,
                qualite: None,
                tmdb: entier(&f["tmdb"]).filter(|&t| t > 0),
                versions: 1,
            }, texte(&f["genre"])))
        })
        .map(|(mut film, genre): (Film, Option<String>)| {
            let cat = film.categorie.as_deref().unwrap_or("");
            film.genre = genre.as_deref().and_then(crate::genres_films::genre).or_else(|| crate::genres_films::genre(cat)).map(str::to_owned);
            film.plateforme = crate::genres_films::plateforme(cat).map(str::to_owned);
            film
        })
        .collect())
}

/// Colonnes comparées pour savoir si un film a changé (`principal` et `versions` sont calculés à part).
const COMPAREES: &str = "titre, categorie, affiche, note, annee, ajoute_le, extension, cle, genre, plateforme, groupe, langue, qualite, tmdb, region";

/// Remplace les films de la source. Une liste vide n'efface rien (réponse vide ≠ plus de films).
/// La liste est d'abord préparée dans une table temporaire, sans bloquer personne ; la base n'est
/// prise que le temps d'écrire les différences (sinon, « base occupée » ailleurs pendant ce temps).
pub(crate) fn enregistrer_films(base: &mut Base, source: i64, films: &[Film]) -> Result<(), Erreur> {
    if films.is_empty() {
        return Ok(());
    }
    let groupes = crate::versions_films::regrouper(films);
    base.cnx.execute_batch(
        "DROP TABLE IF EXISTS temp.film_neuf; CREATE TEMP TABLE film_neuf AS SELECT * FROM film WHERE 0;
         CREATE UNIQUE INDEX temp.film_neuf_i ON film_neuf(vod_id);",
    )?;
    let tx = base.cnx.transaction_with_behavior(rusqlite::TransactionBehavior::Deferred)?;
    {
        let mut req = tx.prepare(
            "INSERT OR REPLACE INTO temp.film_neuf (source, vod_id, titre, categorie, affiche, note, annee, ajoute_le, extension, cle, genre, plateforme,
                 groupe, langue, qualite, tmdb, principal, versions, region)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
        )?;
        for (f, (d, principal, n)) in films.iter().zip(groupes) {
            req.execute(params![
                source, f.vod_id, d.titre, f.categorie, f.affiche, f.note, f.annee.or(d.annee), f.ajoute_le, f.extension, cle(&d.titre), f.genre, f.plateforme,
                d.groupe, d.langue, d.qualite, f.tmdb, principal, n, d.region
            ])?;
        }
    }
    tx.commit()?;
    let tx = base.cnx.transaction()?;
    tx.execute("DELETE FROM film WHERE source = ?1 AND vod_id NOT IN (SELECT vod_id FROM temp.film_neuf)", [source])?;
    tx.execute(
        &format!(
            "INSERT OR REPLACE INTO film (source, vod_id, principal, versions, {COMPAREES})
             SELECT source, vod_id, principal, versions, {COMPAREES} FROM temp.film_neuf n WHERE NOT EXISTS (
                 SELECT 1 FROM film f WHERE f.source = n.source AND f.vod_id = n.vod_id AND ({}) IS ({}))",
            prefixer("f"),
            prefixer("n")
        ),
        [],
    )?;
    if !crate::reconnaissance_films::rassembler(&tx)? {
        tx.execute(
            "UPDATE film SET principal = n.principal, versions = n.versions FROM temp.film_neuf n
             WHERE film.source = n.source AND film.vod_id = n.vod_id AND (film.principal != n.principal OR film.versions != n.versions)",
            [],
        )?;
    }
    tx.commit()?;
    base.cnx.execute_batch("DROP TABLE temp.film_neuf")?;
    Ok(())
}

fn prefixer(table: &str) -> String {
    COMPAREES.split(", ").map(|c| format!("{table}.{c}")).collect::<Vec<_>>().join(", ")
}

/// Titre plié pour la recherche : sans accents ni ponctuation, majuscules (« L'Été » → « LETE »).
pub(crate) fn cle(titre: &str) -> String {
    crate::nettoyage::simplifier(titre).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Films dont le titre contient `texte` (accents et ponctuation ignorés) ; ceux qui commencent
/// par le texte d'abord, puis les plus récents.
pub fn chercher(base: &Base, texte: &str, limite: u32) -> Result<Vec<Film>, Erreur> {
    let t = cle(texte);
    if t.is_empty() {
        return Ok(Vec::new());
    }
    let mut req = base.cnx.prepare(&format!(
        "SELECT {COLONNES} FROM film f JOIN source s ON s.id = f.source LEFT JOIN film_reconnu r ON r.groupe = f.groupe
         WHERE s.active = 1 AND f.principal = 1 AND (instr(f.cle, ?1) > 0 OR instr(r.cle, ?1) > 0)
         ORDER BY instr(coalesce(r.cle, f.cle), ?1) != 1, f.ajoute_le IS NULL, f.ajoute_le DESC LIMIT ?2"
    ))?;
    let l = req.query_map(params![t, limite], ligne)?.collect::<Result<_, _>>()?;
    Ok(l)
}

pub(crate) const COLONNES: &str =
    "f.source, f.vod_id, coalesce(r.titre, f.titre), f.categorie, coalesce(r.affiche, f.affiche), f.note, f.annee, f.ajoute_le, f.extension, coalesce(r.genre, f.genre),
     (SELECT min(t.plateforme) FROM tmdb_plateforme t WHERE t.tmdb = coalesce(f.tmdb, r.tmdb)), f.langue, f.qualite, coalesce(f.tmdb, r.tmdb), f.versions";

pub(crate) fn ligne(r: &rusqlite::Row) -> rusqlite::Result<Film> {
    Ok(Film {
        source: r.get(0)?,
        vod_id: r.get(1)?,
        titre: r.get(2)?,
        categorie: r.get(3)?,
        affiche: r.get(4)?,
        note: r.get(5)?,
        annee: r.get(6)?,
        ajoute_le: r.get(7)?,
        extension: r.get(8)?,
        genre: r.get(9)?,
        plateforme: r.get(10)?,
        langue: r.get(11)?,
        qualite: r.get(12)?,
        tmdb: r.get(13)?,
        versions: r.get(14)?,
    })
}

/// Genres (ordre officiel) ou plateformes (les mieux fournies d'abord) des sources actives ;
/// `dans` : genres des seuls films de cette plateforme.
pub fn rangees(base: &Base, plateformes: bool, dans: Option<&str>) -> Result<Vec<RangeeFilms>, Erreur> {
    // Rangement selon TMDB : plateforme seulement si TMDB la
    // confirme pour le pays ; genre TMDB, celui du fournisseur en attendant la reconnaissance.
    let nom = if plateformes {
        "t.plateforme AS nom FROM film f JOIN source s ON s.id = f.source LEFT JOIN film_reconnu r ON r.groupe = f.groupe
         JOIN tmdb_plateforme t ON t.tmdb = coalesce(f.tmdb, r.tmdb)"
    } else {
        "coalesce(r.genre, f.genre) AS nom FROM film f JOIN source s ON s.id = f.source LEFT JOIN film_reconnu r ON r.groupe = f.groupe"
    };
    let mut req = base.cnx.prepare(&format!(
        "SELECT nom, count(*) FROM (SELECT {nom} WHERE s.active = 1 AND f.principal = 1 AND (?3 IS NULL OR {DANS_PLATEFORME}))
         WHERE nom IS NOT NULL GROUP BY nom ORDER BY count(*) DESC, nom"
    ))?;
    let mut l: Vec<RangeeFilms> = req.query_map(params![None::<i64>, None::<i64>, dans], |r| Ok(RangeeFilms { nom: r.get(0)?, nombre: r.get(1)? }))?.collect::<Result<_, _>>()?;
    if !plateformes {
        l.sort_by_key(|r| crate::genres_films::rang_genre(&r.nom));
    }
    Ok(l)
}

/// Films des sources actives selon le filtre, les plus récemment ajoutés d'abord.
pub fn films(base: &Base, filtre: &FiltreFilms, limite: u32) -> Result<Vec<Film>, Erreur> {
    let (condition, valeur, plateforme) = match filtre {
        FiltreFilms::Nouveautes => ("1", None, None),
        FiltreFilms::Genre { nom } => ("coalesce(r.genre, f.genre) = ?1", Some(nom), None),
        FiltreFilms::Plateforme { nom } => ("1", None, Some(nom)),
    };
    let mut req = base.cnx.prepare(&format!(
        "SELECT {COLONNES} FROM film f JOIN source s ON s.id = f.source LEFT JOIN film_reconnu r ON r.groupe = f.groupe
         WHERE s.active = 1 AND f.principal = 1 AND (?1 IS NULL OR {condition}) AND (?3 IS NULL OR {DANS_PLATEFORME})
         ORDER BY f.ajoute_le IS NULL, f.ajoute_le DESC, f.titre COLLATE NOCASE LIMIT ?2"
    ))?;
    let l = req.query_map(params![valeur, limite, plateforme], ligne)?.collect::<Result<_, _>>()?;
    Ok(l)
}

/// Fiche d'un film, demandée au fournisseur à l'ouverture (`get_vod_info`), jamais stockée.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FicheFilm {
    pub resume: Option<String>,
    pub genre: Option<String>,
    pub realisateur: Option<String>,
    pub acteurs: Option<String>,
    pub sortie: Option<String>,
    pub duree_s: Option<u32>,
    /// Grande image de fond (première de `backdrop_path`).
    pub fond: Option<String>,
    /// Identifiant TMDB (`tmdb_id`), gardé pour réunir les versions et chercher la note.
    pub tmdb: Option<i64>,
    /// Hauteur d'image relevée par le fournisseur sur le fichier lui-même (`info.video.height`),
    /// quand il la donne : une mesure du fichier, pas l'étiquette du nom.
    pub hauteur: Option<u32>,
}

pub fn lire_fiche(reponse: &str) -> Result<FicheFilm, Erreur> {
    let v = json(reponse)?;
    let i = &v["info"];
    if !i.is_object() {
        return Err(Erreur::ReponseInvalide("fiche du film absente".into()));
    }
    let un = |cles: &[&str]| cles.iter().find_map(|c| texte(&i[*c]));
    Ok(FicheFilm {
        resume: un(&["plot", "description"]),
        genre: un(&["genre"]),
        realisateur: un(&["director"]),
        acteurs: un(&["cast", "actors"]),
        sortie: un(&["releasedate", "release_date"]),
        duree_s: entier(&i["duration_secs"]).and_then(|d| u32::try_from(d).ok()).filter(|&d| d > 0),
        fond: match &i["backdrop_path"] {
            Value::Array(a) => a.iter().find_map(texte),
            autre => texte(autre),
        },
        tmdb: entier(&i["tmdb_id"]).filter(|&t| t > 0),
        hauteur: entier(&i["video"]["height"]).and_then(|h| u32::try_from(h).ok()).filter(|&h| h > 0),
    })
}

/// Au-delà, le film est vu et sa position oubliée.
const SEUIL_VU: f64 = 0.95;
/// En deçà, rien n'est retenu : on a juste regardé le début.
const MINIMUM_REPRISE_S: u32 = 60;

/// Retient où la lecture s'est arrêtée (appelée par l'app régulièrement et à la fermeture).
pub fn noter_position(base: &Base, source: i64, vod_id: i64, position_s: u32, duree_s: u32) -> Result<(), Erreur> {
    let vu = duree_s > 0 && f64::from(position_s) >= SEUIL_VU * f64::from(duree_s);
    if !vu && position_s < MINIMUM_REPRISE_S {
        return Ok(());
    }
    base.cnx.execute(
        "INSERT INTO film_suivi (source, vod_id, position_s, duree_s, vu, maj_le) VALUES (?1, ?2, ?3, ?4, ?5, strftime('%s','now'))
         ON CONFLICT (source, vod_id) DO UPDATE SET position_s = ?3, duree_s = ?4, vu = max(vu, ?5), maj_le = strftime('%s','now')",
        params![source, vod_id, if vu { 0 } else { position_s }, duree_s, vu],
    )?;
    Ok(())
}

pub fn marquer_vu(base: &Base, source: i64, vod_id: i64, vu: bool) -> Result<(), Erreur> {
    base.cnx.execute(
        "INSERT INTO film_suivi (source, vod_id, position_s, duree_s, vu, maj_le) VALUES (?1, ?2, 0, 0, ?3, strftime('%s','now'))
         ON CONFLICT (source, vod_id) DO UPDATE SET position_s = 0, vu = ?3, maj_le = strftime('%s','now')",
        params![source, vod_id, vu],
    )?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SuiviFilm {
    /// 0 : à lire depuis le début.
    pub position_s: u32,
    pub duree_s: u32,
    pub vu: bool,
    pub favori: bool,
}

pub fn suivi(base: &Base, source: i64, vod_id: i64) -> Result<SuiviFilm, Erreur> {
    let (position_s, duree_s, vu) = base
        .cnx
        .query_row("SELECT position_s, duree_s, vu FROM film_suivi WHERE source = ?1 AND vod_id = ?2", params![source, vod_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()?
        .unwrap_or((0, 0, false));
    let favori = base
        .cnx
        .query_row("SELECT 1 FROM film_favori WHERE source = ?1 AND vod_id = ?2", params![source, vod_id], |_| Ok(()))
        .optional()?
        .is_some();
    Ok(SuiviFilm { position_s, duree_s, vu, favori })
}

pub fn definir_favori(base: &Base, source: i64, vod_id: i64, favori: bool) -> Result<(), Erreur> {
    let req = if favori {
        "INSERT OR IGNORE INTO film_favori (source, vod_id, ajoute_le) VALUES (?1, ?2, strftime('%s','now'))"
    } else {
        "DELETE FROM film_favori WHERE source = ?1 AND vod_id = ?2"
    };
    base.cnx.execute(req, params![source, vod_id])?;
    Ok(())
}

/// Films commencés et pas finis (rangée « Reprendre » du Salon et de l'écran Films), le dernier d'abord.
pub fn a_reprendre(base: &Base, limite: u32) -> Result<Vec<Film>, Erreur> {
    let mut req = base.cnx.prepare(&format!(
        "SELECT {COLONNES} FROM film f JOIN source s ON s.id = f.source LEFT JOIN film_reconnu r ON r.groupe = f.groupe
         JOIN film_suivi u ON u.source = f.source AND u.vod_id = f.vod_id
         WHERE s.active = 1 AND u.vu = 0 AND u.position_s > 0 ORDER BY u.maj_le DESC LIMIT ?1"
    ))?;
    let l = req.query_map([limite], ligne)?.collect::<Result<_, _>>()?;
    Ok(l)
}

/// Favoris, le dernier ajouté d'abord.
pub fn favoris(base: &Base, limite: u32) -> Result<Vec<Film>, Erreur> {
    let mut req = base.cnx.prepare(&format!(
        "SELECT {COLONNES} FROM film f JOIN source s ON s.id = f.source LEFT JOIN film_reconnu r ON r.groupe = f.groupe
         JOIN film_favori u ON u.source = f.source AND u.vod_id = f.vod_id
         WHERE s.active = 1 ORDER BY u.ajoute_le DESC, f.titre COLLATE NOCASE LIMIT ?1"
    ))?;
    let l = req.query_map([limite], ligne)?.collect::<Result<_, _>>()?;
    Ok(l)
}

/// `{serveur}/movie/{utilisateur}/{mot_de_passe}/{vod_id}.{extension}`.
pub fn adresse_film(serveur: &str, utilisateur: &str, mot_de_passe: &str, vod_id: i64, extension: &str) -> String {
    format!("{}/movie/{}/{}/{vod_id}.{extension}", serveur.trim_end_matches('/'), encoder(utilisateur), encoder(mot_de_passe))
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    /// Genres officiels présents, dans l'ordre d'affichage.
    pub fn genres_films(&self) -> Result<Vec<RangeeFilms>, Erreur> {
        rangees(&self.base.lock().unwrap(), false, None)
    }

    /// Genres présents dans une plateforme (page de la plateforme), dans l'ordre d'affichage.
    pub fn genres_plateforme(&self, plateforme: String) -> Result<Vec<RangeeFilms>, Erreur> {
        crate::page_plateforme::genres(&self.base.lock().unwrap(), &plateforme)
    }

    /// Plateformes confirmées par TMDB dans le pays (tuiles), les mieux fournies d'abord.
    pub fn plateformes_films(&self) -> Result<Vec<RangeeFilms>, Erreur> {
        rangees(&self.base.lock().unwrap(), true, None)
    }

    pub fn films(&self, filtre: FiltreFilms, limite: u32) -> Result<Vec<Film>, Erreur> {
        films(&self.base.lock().unwrap(), &filtre, limite)
    }

    /// Recherche commune (TV, films, séries) : la partie films.
    pub fn chercher_films(&self, texte: String, limite: u32) -> Result<Vec<Film>, Erreur> {
        chercher(&Base::ouvrir(&self.chemin)?, &texte, limite)
    }

    pub fn films_a_reprendre(&self, limite: u32) -> Result<Vec<Film>, Erreur> {
        a_reprendre(&self.base.lock().unwrap(), limite)
    }

    pub fn films_favoris(&self, limite: u32) -> Result<Vec<Film>, Erreur> {
        favoris(&self.base.lock().unwrap(), limite)
    }

    pub fn suivi_film(&self, source: i64, vod_id: i64) -> Result<SuiviFilm, Erreur> {
        suivi(&self.base.lock().unwrap(), source, vod_id)
    }

    pub fn definir_favori_film(&self, source: i64, vod_id: i64, favori: bool) -> Result<(), Erreur> {
        definir_favori(&self.base.lock().unwrap(), source, vod_id, favori)
    }

    /// À appeler pendant la lecture (toutes les 15 s environ) et à la fermeture.
    pub fn noter_position_film(&self, source: i64, vod_id: i64, position_s: u32, duree_s: u32) -> Result<(), Erreur> {
        noter_position(&self.base.lock().unwrap(), source, vod_id, position_s, duree_s)
    }

    pub fn marquer_film_vu(&self, source: i64, vod_id: i64, vu: bool) -> Result<(), Erreur> {
        marquer_vu(&self.base.lock().unwrap(), source, vod_id, vu)
    }

    /// Ouvre un film : prend une place de connexion comme une chaîne. Pas de mesure ni de secours
    /// (`variante()` vaut 0) ; la reprise se fait côté lecteur avec `suivi_film().position_s`.
    pub fn ouvrir_film(&self, source: i64, vod_id: i64, identifiants: Identifiants) -> Result<Arc<Lecture>, Erreur> {
        let s = self.source_xtream(source)?;
        let extension: String = self
            .base
            .lock()
            .unwrap()
            .cnx
            .query_row("SELECT coalesce(extension, 'mp4') FROM film WHERE source = ?1 AND vod_id = ?2", params![source, vod_id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| Erreur::Base(format!("film {vod_id} inconnu")))?;
        let adresse = adresse_film(&s.adresse, &identifiants.utilisateur, &identifiants.mot_de_passe, vod_id, &extension);
        let jeton = self.connexions_de(source, s.limite_connexions).prendre()?;
        Ok(Arc::new(Lecture { variante: 0, adresse, jeton: Mutex::new(Some(jeton)) }))
    }

    /// Fiche du film demandée au fournisseur (résumé, genre, durée, image de fond).
    pub async fn fiche_film(&self, source: i64, vod_id: i64, identifiants: Identifiants) -> Result<FicheFilm, Erreur> {
        let s = self.source_xtream(source)?;
        let (u, p) = (identifiants.utilisateur, identifiants.mot_de_passe);
        let adresse = crate::xtream::adresse_api(&s.adresse, &u, &p, Some(&format!("get_vod_info&vod_id={vod_id}")));
        let octets = crate::reseau::telecharger(&self.client, &adresse, s.agent.as_deref(), &u, &p).await?;
        let mut fiche = lire_fiche(&String::from_utf8_lossy(&octets))?;
        fiche.fond = fiche.fond.map(|f| crate::masque::masquer(&f, &u, &p));
        // Hauteur relevée sur le fichier : qualité de la version, sauf si la lecture l'a déjà mesurée.
        if let Some(h) = fiche.hauteur {
            self.base.lock().unwrap().cnx.execute(
                "INSERT OR IGNORE INTO film_qualite (source, vod_id, hauteur) VALUES (?1, ?2, ?3)",
                params![source, vod_id, h],
            )?;
        }
        // La fiche donne souvent le genre que la catégorie taisait (« NETFLIX ») : on le garde.
        if let Some(t) = fiche.tmdb {
            self.base.lock().unwrap().cnx.execute(
                "INSERT INTO film_tmdb (source, vod_id, tmdb) VALUES (?1, ?2, ?3) ON CONFLICT (source, vod_id) DO UPDATE SET tmdb = ?3",
                params![source, vod_id, t],
            )?;
        }
        if let Some(g) = fiche.genre.as_deref().and_then(crate::genres_films::genre) {
            self.base.lock().unwrap().cnx.execute(
                "UPDATE film SET genre = ?3 WHERE source = ?1 AND vod_id = ?2 AND genre IS NULL",
                params![source, vod_id, g],
            )?;
        }
        Ok(fiche)
    }
}

impl Coeur {
    pub(crate) fn source_xtream(&self, source: i64) -> Result<crate::api::Source, Erreur> {
        self.sources()?
            .into_iter()
            .find(|s| s.id == source && s.type_source == TypeSource::Xtream && s.active)
            .ok_or_else(|| Erreur::Base(format!("source Xtream {source} inconnue ou coupée")))
    }
}

#[cfg(test)]
#[path = "films_tests.rs"]
mod tests;
