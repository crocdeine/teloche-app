// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Notes des films et séries : TMDB, demandée à l'ouverture de la fiche avec la clé
//! de l'utilisateur (Trousseau, passée par l'app, jamais stockée ni écrite dans un journal) ; IMDb,
//! lue dans le fichier public `title.ratings.tsv.gz` (usage non commercial), copié dans la base.

use crate::Erreur;
use crate::api::Coeur;
use crate::base::Base;
use crate::xtream::json;
use rusqlite::{OptionalExtension, params};
use std::io::{BufRead, BufReader, Read};

const IMDB_NOTES: &str = "https://datasets.imdbws.com/title.ratings.tsv.gz";
/// Le fichier IMDb change chaque jour ; une semaine suffit pour des notes.
const IMDB_DELAI_S: i64 = 7 * 24 * 3600;
/// Réponses TMDB gardées une semaine : une fiche rouverte ne redemande rien (clé ménagée).
const TMDB_DELAI_S: i64 = 7 * 24 * 3600;

/// Réponse de TMDB (ou de TheIntroDB) déjà reçue il y a moins de `TMDB_DELAI_S`.
pub(crate) fn en_reserve(base: &Base, cle: &str) -> Result<Option<String>, Erreur> {
    Ok(base
        .cnx
        .query_row("SELECT json FROM tmdb_reserve WHERE cle = ?1 AND maj > strftime('%s','now') - ?2", params![cle, TMDB_DELAI_S], |r| r.get(0))
        .optional()?)
}

/// Réponses périmées effacées au passage : la réserve ne grossit pas au fil des fiches ouvertes.
pub(crate) fn garder_en_reserve(base: &Base, cle: &str, json: &str) -> Result<(), Erreur> {
    base.cnx.execute("DELETE FROM tmdb_reserve WHERE maj <= strftime('%s','now') - ?1", [TMDB_DELAI_S])?;
    base.cnx.execute("INSERT OR REPLACE INTO tmdb_reserve (cle, json, maj) VALUES (?1, ?2, strftime('%s','now'))", params![cle, json])?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct NotesFilm {
    /// Note TMDB sur 10 et nombre de votes.
    pub tmdb: Option<f64>,
    pub tmdb_votes: Option<u32>,
    /// Identifiant IMDb (« tt0133093 ») : sert aussi au lien « Voir sur IMDb ».
    pub imdb_id: Option<String>,
    pub imdb: Option<f64>,
    pub imdb_votes: Option<u32>,
}

/// Réponse de `/movie/{id}` ou `/tv/{id}?append_to_response=external_ids`.
pub fn lire_tmdb(reponse: &str) -> Result<NotesFilm, Erreur> {
    let v = json(reponse)?;
    let votes = v["vote_count"].as_u64().and_then(|n| u32::try_from(n).ok()).filter(|&n| n > 0);
    let imdb = v["imdb_id"].as_str().or_else(|| v["external_ids"]["imdb_id"].as_str());
    Ok(NotesFilm {
        tmdb: votes.and(v["vote_average"].as_f64()).filter(|n| *n > 0.0 && *n <= 10.0),
        tmdb_votes: votes,
        imdb_id: imdb.filter(|i| imdb_numero(i).is_some()).map(str::to_owned),
        ..Default::default()
    })
}

/// « tt0133093 » → 133093.
fn imdb_numero(id: &str) -> Option<i64> {
    id.strip_prefix("tt")?.parse().ok()
}

/// Lignes « tconst \t averageRating \t numVotes » (en-tête et lignes illisibles ignorés).
pub fn lire_imdb(fichier: impl Read) -> impl Iterator<Item = (i64, f64, u32)> {
    BufReader::new(fichier).lines().map_while(Result::ok).filter_map(|l| {
        let mut c = l.split('\t');
        Some((imdb_numero(c.next()?)?, c.next()?.parse().ok()?, c.next()?.parse().ok()?))
    })
}

/// Remplace la table des notes IMDb ; une liste vide n'efface rien.
pub(crate) fn enregistrer_imdb(base: &mut Base, notes: impl Iterator<Item = (i64, f64, u32)>) -> Result<u32, Erreur> {
    let tx = base.cnx.transaction()?;
    tx.execute("DELETE FROM imdb_note", [])?;
    let mut n = 0;
    {
        let mut req = tx.prepare("INSERT OR REPLACE INTO imdb_note (id, note, votes) VALUES (?1, ?2, ?3)")?;
        for (id, note, votes) in notes {
            req.execute(params![id, note, votes])?;
            n += 1;
        }
    }
    if n == 0 {
        return Ok(0); // la transaction est annulée : on garde les anciennes notes
    }
    tx.execute(
        "INSERT INTO reglage (cle, valeur) VALUES ('imdb_maj', strftime('%s','now')) ON CONFLICT (cle) DO UPDATE SET valeur = excluded.valeur",
        [],
    )?;
    tx.commit()?;
    Ok(n)
}

pub fn note_imdb(base: &Base, imdb_id: &str) -> Result<Option<(f64, u32)>, Erreur> {
    let Some(id) = imdb_numero(imdb_id) else { return Ok(None) };
    Ok(base.cnx.query_row("SELECT note, votes FROM imdb_note WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
}

impl Coeur {
    /// Réponse TMDB à `chemin` (« movie/603?append_to_response=… »), gardée une semaine dans
    /// `tmdb_reserve` : une fiche rouverte ne rappelle pas TMDB. La clé n'est jamais gardée.
    pub(crate) async fn tmdb_en_reserve(&self, chemin: &str, cle_tmdb: &str) -> Result<String, Erreur> {
        if let Some(t) = en_reserve(&self.base.lock().unwrap(), chemin)? {
            return Ok(t);
        }
        let t = self.tmdb(chemin, cle_tmdb).await?;
        json(&t)?; // réponse illisible : pas gardée
        garder_en_reserve(&self.base.lock().unwrap(), chemin, &t)?;
        Ok(t)
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    /// Notes TMDB et IMDb d'un film (`serie` : d'une série), à l'ouverture de la fiche. `cle_tmdb`
    /// vient du Trousseau. Sans réseau, la note IMDb déjà connue reste rendue si on a l'identifiant.
    pub async fn notes_film(&self, tmdb: i64, serie: bool, cle_tmdb: String) -> Result<NotesFilm, Erreur> {
        let genre = if serie { "tv" } else { "movie" };
        let texte = self.tmdb_en_reserve(&format!("{genre}/{tmdb}?append_to_response=external_ids"), &cle_tmdb).await?;
        let mut notes = lire_tmdb(&texte)?;
        if let Some(i) = notes.imdb_id.as_deref() {
            if let Some((note, votes)) = note_imdb(&self.base.lock().unwrap(), i)? {
                (notes.imdb, notes.imdb_votes) = (Some(note), Some(votes));
            }
        }
        Ok(notes)
    }

    /// Recopie les notes IMDb (fichier public, ~8 Mo) si la dernière copie a plus d'une semaine,
    /// ou si `forcer`. Rend le nombre de notes copiées (0 : rien à faire).
    pub async fn actualiser_notes_imdb(&self, forcer: bool) -> Result<u32, Erreur> {
        let derniere: i64 = self.base.lock().unwrap().reglage("imdb_maj")?.and_then(|v| v.parse().ok()).unwrap_or(0);
        let maintenant = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        if !forcer && maintenant - derniere < IMDB_DELAI_S {
            return Ok(0);
        }
        let octets = crate::reseau::telecharger(&self.client, IMDB_NOTES, None, "", "").await?;
        let notes = lire_imdb(flate2::read::GzDecoder::new(&octets[..]));
        enregistrer_imdb(&mut self.base.lock().unwrap(), notes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserve_tmdb_une_semaine() {
        let b = Base::en_memoire().unwrap();
        b.cnx.execute_batch("INSERT INTO tmdb_reserve VALUES ('movie/1', '{}', strftime('%s','now')), ('movie/2', '{}', strftime('%s','now') - 8 * 86400)").unwrap();
        assert_eq!(en_reserve(&b, "movie/1").unwrap().as_deref(), Some("{}"));
        assert_eq!(en_reserve(&b, "movie/2").unwrap(), None, "trop vieille : redemandée");
    }

    #[test]
    fn note_tmdb_film_et_serie() {
        let f = lire_tmdb(r#"{"id":603,"imdb_id":"tt0133093","vote_average":8.2,"vote_count":26000}"#).unwrap();
        assert_eq!((f.tmdb, f.tmdb_votes, f.imdb_id.as_deref()), (Some(8.2), Some(26000), Some("tt0133093")));
        let s = lire_tmdb(r#"{"vote_average":8.9,"vote_count":15,"external_ids":{"imdb_id":"tt0903747"}}"#).unwrap();
        assert_eq!(s.imdb_id.as_deref(), Some("tt0903747"), "série : identifiant dans external_ids");
        let vide = lire_tmdb(r#"{"vote_average":0,"vote_count":0,"imdb_id":""}"#).unwrap();
        assert_eq!(vide, NotesFilm::default(), "sans votes, pas de note");
    }

    #[test]
    fn fichier_imdb() {
        let texte = "tconst\taverageRating\tnumVotes\ntt0133093\t8.7\t2200000\nabc\t1\t1\ntt0000001\t5.7\t2100\n";
        let mut b = Base::en_memoire().unwrap();
        assert_eq!(enregistrer_imdb(&mut b, lire_imdb(texte.as_bytes())).unwrap(), 2);
        assert_eq!(note_imdb(&b, "tt0133093").unwrap(), Some((8.7, 2_200_000)));
        assert_eq!(note_imdb(&b, "tt9999999").unwrap(), None);
        assert_eq!(enregistrer_imdb(&mut b, lire_imdb("".as_bytes())).unwrap(), 0);
        assert!(note_imdb(&b, "tt0133093").unwrap().is_some(), "un fichier vide n'efface rien");
        assert!(b.reglage("imdb_maj").unwrap().is_some());
    }
}
