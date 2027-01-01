// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Reconnaissance des films sur TMDB : le titre propre et
//! l'année lus dans le nom sont cherchés sur TMDB ; un film n'est retenu que si son titre (traduit
//! ou original) et son année concordent, et s'il est le seul : une fausse reconnaissance est pire
//! qu'aucune. Le résultat est gardé par groupe (`film_reconnu`) : titre dans la langue de l'app et
//! numéro TMDB ; les groupes au même numéro deviennent une seule entrée.

use crate::Erreur;
use crate::api::Coeur;
use crate::base::Base;
use crate::films::Film;
use crate::versions_films::decrire;
use crate::xtream::json;
use rusqlite::params;


/// TMDB interdit de garder ses données plus de six mois : au bout de cinq, tout est redemandé.
// Limite : sans clé TMDB ou sans ouvrir l'app, rien n'est effacé ; à purger si ça devient un cas réel.
pub(crate) const FRAICHEUR_S: i64 = 150 * 24 * 3600;

/// Titre plié comme dans les groupes (« The Matrix » → « MATRIX »).
pub(crate) fn plier(titre: &str) -> String {
    decrire(titre, None).groupe.split('|').next().unwrap_or("").to_string()
}

/// Dans une réponse de `/search/movie`, le seul film dont le titre et l'année concordent avec
/// `groupe` (« MATRIX|1999 ») : numéro TMDB et titre dans la langue demandée.
pub fn choisir(reponse: &str, groupe: &str) -> Result<Option<(i64, String)>, Erreur> {
    let v = json(reponse)?;
    let (titre, annee) = groupe.split_once('|').unwrap_or((groupe, ""));
    let annee: Option<i32> = annee.parse().ok();
    let candidats: Vec<(i64, String, Option<i32>)> = v["results"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|r| {
            let sortie: Option<i32> = r["release_date"].as_str().and_then(|d| d.get(..4)?.parse().ok());
            let meme_titre = ["title", "original_title"].iter().any(|c| r[c].as_str().is_some_and(|t| plier(t) == titre));
            // Une sortie peut varier d'un an selon le pays.
            let meme_annee = match (annee, sortie) {
                (Some(a), Some(s)) => (a - s).abs() <= 1,
                (None, _) => true,
                (Some(_), None) => false,
            };
            (meme_titre && meme_annee).then(|| Some((r["id"].as_i64()?, r["title"].as_str()?.to_string(), sortie)))?
        })
        .collect();
    let exacts: Vec<_> = candidats.iter().filter(|c| annee.is_some() && c.2 == annee).cloned().collect();
    Ok(match (candidats.as_slice(), exacts.as_slice()) {
        ([un], _) | (_, [un]) => Some((un.0, un.1.clone())),
        _ => None,
    })
}

/// Recalcule le représentant et le nombre de versions : les groupes reconnus au même numéro TMDB
/// n'en font qu'un (français d'abord, puis le plus récent, comme `regrouper`).
/// Rend `false` si aucun film n'est reconnu (rien n'est recalculé).
pub(crate) fn rassembler(cnx: &rusqlite::Connection) -> Result<bool, Erreur> {
    if !cnx.query_row("SELECT EXISTS (SELECT 1 FROM film_reconnu WHERE tmdb IS NOT NULL)", [], |r| r.get::<_, bool>(0))? {
        return Ok(false); // rien de reconnu : `regrouper` a déjà tout fait
    }
    cnx.execute_batch(
        "WITH k AS (SELECT f.source, f.vod_id,
                ROW_NUMBER() OVER w AS n, COUNT(*) OVER (PARTITION BY f.source, coalesce('t' || r.tmdb, f.groupe)) AS c
            FROM film f LEFT JOIN film_reconnu r ON r.groupe = f.groupe
            WINDOW w AS (PARTITION BY f.source, coalesce('t' || r.tmdb, f.groupe)
                         ORDER BY f.langue IS NOT 'FR', f.ajoute_le IS NULL, f.ajoute_le DESC, f.vod_id))
         UPDATE film SET principal = (k.n = 1), versions = k.c FROM k
         WHERE film.source = k.source AND film.vod_id = k.vod_id AND (film.principal != (k.n = 1) OR film.versions != k.c)",
    )?;
    Ok(true)
}

/// Comme `rassembler`, pour les seuls films des groupes et numéros TMDB donnés (en JSON) : l'analyse
/// passe après chaque lot, et toute la base demanderait chaque fois une seconde base bloquée.
/// `tmdb` : numéros avant et après le lot, pour recompter aussi les ensembles quittés.
fn rassembler_groupes(cnx: &rusqlite::Connection, groupes: &[String], tmdb: &[i64]) -> Result<(), Erreur> {
    cnx.execute(
        "WITH g AS MATERIALIZED (SELECT value AS groupe FROM json_each(?1)
                   UNION SELECT groupe FROM film_reconnu WHERE tmdb IN (SELECT value FROM json_each(?2))),
              k AS (SELECT f.source, f.vod_id,
                ROW_NUMBER() OVER w AS n, COUNT(*) OVER (PARTITION BY f.source, coalesce('t' || r.tmdb, f.groupe)) AS c
            FROM g CROSS JOIN film f ON f.groupe = g.groupe LEFT JOIN film_reconnu r ON r.groupe = f.groupe
            WINDOW w AS (PARTITION BY f.source, coalesce('t' || r.tmdb, f.groupe)
                         ORDER BY f.langue IS NOT 'FR', f.ajoute_le IS NULL, f.ajoute_le DESC, f.vod_id))
         UPDATE film SET principal = (k.n = 1), versions = k.c FROM k
         WHERE film.source = k.source AND film.vod_id = k.vod_id AND (film.principal != (k.n = 1) OR film.versions != k.c)",
        params![serde_json::json!(groupes).to_string(), serde_json::json!(tmdb).to_string()],
    )?;
    Ok(())
}

/// Films à reconnaître (un par titre et année), déjà cherchés, et reconnus sur TMDB.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EtatReconnaissance {
    pub films: u32,
    pub cherches: u32,
    pub reconnus: u32,
}

/// Film reconnu : numéro TMDB, titre dans la langue de l'app, genre TMDB (nom de l'app), adresse de l'affiche.
pub(crate) type Reconnu = (i64, String, Option<String>, Option<String>);

/// Adresse complète d'une affiche TMDB (`poster_path` « /abc.jpg »), 342 pixels de large.
pub(crate) fn affiche(chemin: &serde_json::Value) -> Option<String> {
    chemin.as_str().filter(|c| c.starts_with('/')).map(|c| format!("https://image.tmdb.org/t/p/w342{c}"))
}

fn enregistrer(base: &Base, groupe: &str, trouve: Option<Reconnu>) -> Result<(), Erreur> {
    let (tmdb, titre, genre, affiche) = match trouve {
        Some((t, ti, g, a)) => (Some(t), Some(ti), g, a),
        None => (None, None, None, None),
    };
    let cle = titre.as_deref().map(crate::films::cle);
    base.cnx.execute(
        "INSERT OR REPLACE INTO film_reconnu (groupe, tmdb, titre, cle, essai, genre, affiche) VALUES (?1, ?2, ?3, ?4, strftime('%s','now'), ?5, ?6)",
        params![groupe, tmdb, titre, cle, genre, affiche],
    )?;
    Ok(())
}

/// Genre (nom de l'app) et affiche du résultat `id` d'une recherche.
fn details_resultat(reponse: &str, id: i64) -> (Option<String>, Option<String>) {
    let Some(v) = json(reponse).ok() else { return (None, None) };
    let Some(r) = v["results"].as_array().and_then(|l| l.iter().find(|r| r["id"].as_i64() == Some(id))) else { return (None, None) };
    let genre = r["genre_ids"].as_array().and_then(|l| l.iter().filter_map(|g| crate::genres_films::genre_tmdb(g.as_i64()?)).next());
    (genre.map(str::to_string), affiche(&r["poster_path"]))
}

/// Le groupe correspond à un seul film de la liste hebdomadaire des plateformes (titre et année exacts).
fn catalogue_local(base: &Base, groupe: &str) -> Result<Option<Reconnu>, Erreur> {
    let mut req = base.cnx.prepare("SELECT DISTINCT tmdb, titre, genre, affiche FROM tmdb_catalogue WHERE groupe = ?1 LIMIT 2")?;
    let l: Vec<Reconnu> = req.query_map([groupe], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
    Ok(if let [un] = &l[..] { Some(un.clone()) } else { None })
}

impl Coeur {
    /// Titre traduit et genre d'un numéro TMDB connu (fiche gardée une semaine, partagée avec les notes).
    async fn fiche_traduite(&self, tmdb: i64, langue: &str, cle: &str) -> Result<Option<Reconnu>, Erreur> {
        let fiche = json(&self.tmdb_en_reserve(&format!("movie/{tmdb}?language={}", crate::masque::encoder(langue)), cle).await?)?;
        let genre = fiche["genres"].as_array().and_then(|l| l.iter().filter_map(|g| crate::genres_films::genre_tmdb(g["id"].as_i64()?)).next());
        Ok(fiche["title"].as_str().map(|t| (tmdb, t.to_string(), genre.map(str::to_string), affiche(&fiche["poster_path"]))))
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    /// Reconnaît sur TMDB les films donnés (rangées affichées, fiche, recherche) qui ne l'ont pas
    /// encore été. `langue` : celle de l'app (« fr-FR »). Rend le nombre de films reconnus ; si
    /// c'est plus que 0, les listes sont à relire (titres traduits, doublons réunis).
    pub async fn reconnaitre_films(&self, films: Vec<Film>, cle_tmdb: String, langue: String) -> Result<u32, Erreur> {
        // Limite : une requête après l'autre ; quelques-unes en parallèle si l'affichage traîne.
        // Méthode de tuliprox (MIT) : d'abord le numéro TMDB donné par le fournisseur, sinon titre + année.
        // Ordre : numéro du fournisseur ; liste hebdomadaire des plateformes déjà sur l'appareil
        // (aucune requête) ; recherche dans la langue de l'app, puis dans celle du nom (« DE - … »).
        let a_chercher: Vec<(String, String, Option<i64>, Option<String>)> = {
            let base = self.base.lock().unwrap();
            let mut req = base.cnx.prepare(
                "SELECT f.groupe, f.titre, coalesce((SELECT max(g.tmdb) FROM film g WHERE g.groupe = f.groupe), r.tmdb), f.langue
                 FROM film f LEFT JOIN film_reconnu r ON r.groupe = f.groupe
                 WHERE f.source = ?1 AND f.vod_id = ?2 AND f.groupe != '' AND coalesce(r.essai, 0) <= strftime('%s','now') - ?3",
            )?;
            let mut l: Vec<(String, String, Option<i64>, Option<String>)> = Vec::new();
            for f in &films {
                if let Ok(x) = req.query_row(params![f.source, f.vod_id, FRAICHEUR_S], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))) {
                    if !l.iter().any(|y| y.0 == x.0) {
                        l.push(x);
                    }
                }
            }
            l
        };
        let court = langue.split('-').next().unwrap_or("").to_ascii_lowercase();
        let mut trouves = 0;
        let mut groupes: Vec<String> = Vec::new();
        let mut numeros: Vec<i64> = Vec::new();
        for (groupe, titre, fourni, langue_nom) in a_chercher {
            // Numéro du fournisseur inconnu de TMDB (404) : on cherche par le titre au lieu de tout arrêter.
            let fiche = match fourni {
                Some(tmdb) => sans_introuvable(self.fiche_traduite(tmdb, &langue, &cle_tmdb).await)?,
                None => None,
            };
            let trouve = if fiche.is_some() {
                fiche
            } else if let Some(t) = catalogue_local(&self.base.lock().unwrap(), &groupe)? {
                Some(t)
            } else {
                let chercher = |l: String| format!("search/movie?query={}&language={}", crate::masque::encoder(&titre), crate::masque::encoder(&l));
                // Une erreur réseau ou de clé arrête tout sans rien noter : on réessaiera plus tard.
                // Recherche refusée pour ce titre (4xx) : noté « non trouvé », on passe au suivant.
                let Some(r) = sans_introuvable(self.tmdb(&chercher(langue.clone()), &cle_tmdb).await.map(Some))? else {
                    enregistrer(&self.base.lock().unwrap(), &groupe, None)?;
                    continue;
                };
                match choisir(&r, &groupe)? {
                    Some((id, t)) => {
                        let (genre, affiche) = details_resultat(&r, id);
                        Some((id, t, genre, affiche))
                    }
                    None => match langue_nom.map(|l| l.to_ascii_lowercase()).filter(|l| l.len() == 2 && *l != court) {
                        Some(l) => {
                            let r = sans_introuvable(self.tmdb(&chercher(l), &cle_tmdb).await.map(Some))?.unwrap_or_default();
                            match choisir(&r, &groupe).unwrap_or(None) {
                                Some((id, _)) => sans_introuvable(self.fiche_traduite(id, &langue, &cle_tmdb).await)?,
                                None => None,
                            }
                        }
                        None => None,
                    },
                }
            };
            trouves += u32::from(trouve.is_some());
            let base = self.base.lock().unwrap();
            let avant: Option<i64> = base.cnx.query_row("SELECT max(tmdb) FROM film_reconnu WHERE groupe = ?1", [&groupe], |r| r.get(0))?;
            numeros.extend(avant.into_iter().chain(trouve.as_ref().map(|t| t.0)));
            enregistrer(&base, &groupe, trouve)?;
            drop(base);
            groupes.push(groupe);
        }
        if !numeros.is_empty() {
            rassembler_groupes(&self.base.lock().unwrap().cnx, &groupes, &numeros)?;
        }
        Ok(trouves)
    }

    /// Avancement de la reconnaissance (Réglages › Films et séries, analyse complète).
    /// Connexion à part, comme le choix du lot : sinon l'écran attend la fin du comptage
    /// (11 secondes constatées le 1er janv. 2027, base de 380 000 films et disque occupé).
    pub fn etat_reconnaissance(&self) -> Result<EtatReconnaissance, Erreur> {
        let base = Base::ouvrir(&self.chemin)?;
        Ok(base.cnx.query_row(
            "SELECT count(DISTINCT f.groupe), count(DISTINCT CASE WHEN r.groupe IS NOT NULL THEN f.groupe END),
                    count(DISTINCT CASE WHEN r.tmdb IS NOT NULL THEN f.groupe END)
             FROM film f JOIN source s ON s.id = f.source LEFT JOIN film_reconnu r ON r.groupe = f.groupe AND r.essai > strftime('%s','now') - ?1
             WHERE s.active = 1 AND f.principal = 1 AND f.groupe != ''",
            [FRAICHEUR_S],
            |r| Ok(EtatReconnaissance { films: r.get(0)?, cherches: r.get(1)?, reconnus: r.get(2)? }),
        )?)
    }

    /// Affiche TMDB d'un film reconnu qui n'en a pas (reconnu avant le 21 déc. 2026, ou affiche du
    /// fournisseur absente ou cassée) : adresse gardée, fiche TMDB partagée avec la reconnaissance.
    pub async fn affiche_film(&self, tmdb: i64, cle_tmdb: String, langue: String) -> Result<Option<String>, Erreur> {
        let affiche = self.fiche_traduite(tmdb, &langue, &cle_tmdb).await?.and_then(|f| f.3);
        if let Some(a) = &affiche {
            self.base.lock().unwrap().cnx.execute("UPDATE film_reconnu SET affiche = ?1 WHERE tmdb = ?2", params![a, tmdb])?;
        }
        Ok(affiche)
    }

    /// Rattrapage en arrière-plan : les `limite` films les plus récents pas encore cherchés.
    pub async fn reconnaitre_suite(&self, limite: u32, cle_tmdb: String, langue: String) -> Result<u32, Erreur> {
        let films = {
            let base = Base::ouvrir(&self.chemin)?;
            let mut req = base.cnx.prepare(
                "SELECT f.source, f.vod_id FROM film f JOIN source s ON s.id = f.source LEFT JOIN film_reconnu r ON r.groupe = f.groupe
                 WHERE s.active = 1 AND f.principal = 1 AND f.groupe != '' AND coalesce(r.essai, 0) <= strftime('%s','now') - ?2
                 ORDER BY f.ajoute_le IS NULL, f.ajoute_le DESC LIMIT ?1",
            )?;
            req.query_map(params![limite, FRAICHEUR_S], |r| {
                Ok(Film { source: r.get(0)?, vod_id: r.get(1)?, ..Film::default() })
            })?
            .collect::<Result<Vec<_>, _>>()?
        };
        self.reconnaitre_films(films, cle_tmdb, langue).await
    }
}

/// Une réponse 4xx de TMDB (film absent, requête refusée) vaut « rien trouvé » pour ce film seul ;
/// une clé refusée, la limite ou le réseau arrêtent la série (on réessaiera plus tard).
pub(crate) fn sans_introuvable<T>(r: Result<Option<T>, Erreur>) -> Result<Option<T>, Erreur> {
    match r {
        Err(Erreur::Reseau(m)) if m.contains("réponse HTTP 4") => Ok(None),
        autre => autre,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATRIX: &str = r#"{"results":[
        {"id":603,"title":"Matrix","original_title":"The Matrix","release_date":"1999-03-31"},
        {"id":604,"title":"Matrix Reloaded","original_title":"The Matrix Reloaded","release_date":"2003-05-15"},
        {"id":9999,"title":"Matrix","original_title":"Matrix","release_date":"1973-01-01"}]}"#;

    #[test]
    fn film_absent_de_tmdb_ne_bloque_pas() {
        assert_eq!(sans_introuvable::<u8>(Err(Erreur::Reseau("réponse HTTP 404 Not Found".into()))).unwrap(), None);
        assert!(sans_introuvable::<u8>(Err(Erreur::Reseau("délai dépassé".into()))).is_err());
        assert!(sans_introuvable::<u8>(Err(Erreur::IdentifiantsRefuses)).is_err());
    }

    #[test]
    fn titre_et_annee_doivent_concorder() {
        assert_eq!(choisir(MATRIX, "MATRIX|1999").unwrap(), Some((603, "Matrix".into())));
        assert_eq!(choisir(MATRIX, "MATRIX|2000").unwrap(), Some((603, "Matrix".into())), "un an d'écart toléré");
        assert_eq!(choisir(MATRIX, "MATRIX|2010").unwrap(), None, "mauvaise année : rien");
        assert_eq!(choisir(MATRIX, "MATRIX|").unwrap(), None, "sans année, deux films possibles : rien");
        assert_eq!(choisir(MATRIX, "MATRIX RELOADED|").unwrap(), Some((604, "Matrix Reloaded".into())), "sans année, un seul");
        assert_eq!(choisir(MATRIX, "MATRIX REVOLUTIONS|2003").unwrap(), None);
        let traduit = r#"{"results":[{"id":1,"title":"Joyeux anniversaire","original_title":"Crappy Birthday to You","release_date":"2026-02-01"}]}"#;
        assert_eq!(choisir(traduit, "CRAPPY BIRTHDAY TO YOU|2026").unwrap(), Some((1, "Joyeux anniversaire".into())));
    }

    #[tokio::test]
    async fn numero_du_fournisseur_d_abord() {
        let d = std::env::temp_dir().join(format!("teloche-reconnu-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let c = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        {
            let mut b = c.base.lock().unwrap();
            b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a')").unwrap();
            let f = Film { source: 1, vod_id: 1, titre: "FR - Matrix (1999)".into(), tmdb: Some(603), ..Film::default() };
            crate::films::enregistrer_films(&mut b, 1, &[f]).unwrap();
            // Fiche déjà en réserve : aucun appel réseau.
            b.cnx.execute("INSERT INTO tmdb_reserve VALUES ('movie/603?language=fr-FR', '{\"title\":\"Matrix\"}', strftime('%s','now'))", []).unwrap();
        }
        let f = Film { source: 1, vod_id: 1, ..Film::default() };
        let n = c.reconnaitre_films(vec![f], "cle".into(), "fr-FR".into()).await.unwrap();
        assert_eq!(n, 1);
        let r: (i64, String) = c.base.lock().unwrap().cnx.query_row("SELECT tmdb, titre FROM film_reconnu", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(r, (603, "Matrix".into()));
        assert_eq!(c.reconnaitre_suite(5, "cle".into(), "fr-FR".into()).await.unwrap(), 0, "déjà fait");
        // Cinq mois plus tard : redemandé, l'analyse se remet en route d'elle-même.
        c.base.lock().unwrap().cnx.execute("UPDATE film_reconnu SET essai = essai - ?1", [FRAICHEUR_S + 60]).unwrap();
        assert_eq!(c.etat_reconnaissance().unwrap(), EtatReconnaissance { films: 1, cherches: 0, reconnus: 0 });
        assert_eq!(c.reconnaitre_suite(5, "cle".into(), "fr-FR".into()).await.unwrap(), 1);
        assert_eq!(c.etat_reconnaissance().unwrap().reconnus, 1);
    }

    /// L'écran attend la base partagée pour chaque geste : les comptages de l'analyse (plusieurs
    /// secondes sur 380 000 films) ne doivent pas la tenir.
    #[test]
    fn comptages_sans_tenir_la_base() {
        let d = std::env::temp_dir().join(format!("teloche-comptages-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let c = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let _tenue = c.base.lock().unwrap();
        let (fini, attente) = std::sync::mpsc::channel();
        let autre = c.clone();
        std::thread::spawn(move || {
            autre.etat_reconnaissance().unwrap();
            autre.etat_reconnaissance_series().unwrap();
            fini.send(()).unwrap();
        });
        assert!(attente.recv_timeout(std::time::Duration::from_secs(10)).is_ok(), "l'analyse attend la base de l'écran");
    }

    #[tokio::test]
    async fn liste_des_plateformes_sans_requete() {
        let d = std::env::temp_dir().join(format!("teloche-catalogue-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let c = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        {
            let mut b = c.base.lock().unwrap();
            b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a')").unwrap();
            let f = Film { source: 1, vod_id: 1, titre: "EN - The Matrix (1999)".into(), genre: Some("Action".into()), ..Film::default() };
            crate::films::enregistrer_films(&mut b, 1, &[f]).unwrap();
            b.cnx.execute_batch("INSERT INTO tmdb_catalogue VALUES ('MATRIX|1999', 603, 'Matrix', 'Science-fiction', 'https://image.tmdb.org/t/p/w342/m.jpg')").unwrap();
        }
        // Clé fausse et aucun réseau : la liste locale suffit.
        let n = c.reconnaitre_films(vec![Film { source: 1, vod_id: 1, ..Film::default() }], "x".into(), "fr-FR".into()).await.unwrap();
        assert_eq!(n, 1);
        assert_eq!(c.etat_reconnaissance().unwrap(), EtatReconnaissance { films: 1, cherches: 1, reconnus: 1 });
        let affiche: Option<String> = c.base.lock().unwrap().cnx.query_row("SELECT affiche FROM film_reconnu", [], |r| r.get(0)).unwrap();
        assert_eq!(affiche.as_deref(), Some("https://image.tmdb.org/t/p/w342/m.jpg"), "affiche TMDB gardée (adresse seule)");
        let b = c.base.lock().unwrap();
        let l = crate::films::films(&b, &crate::films::FiltreFilms::Nouveautes, 5).unwrap();
        assert_eq!((l[0].titre.as_str(), l[0].genre.as_deref(), l[0].tmdb), ("Matrix", Some("Science-fiction"), Some(603)), "genre TMDB d'abord");
    }

    #[test]
    fn deux_titres_meme_film_reunis() {
        let mut b = Base::en_memoire().unwrap();
        b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a')").unwrap();
        let film = |vod_id, titre: &str| Film { source: 1, vod_id, titre: titre.into(), ajoute_le: Some(vod_id), ..Film::default() };
        crate::films::enregistrer_films(&mut b, 1, &[film(4, "PL - Matrix Zmartwychwstania (2021)"), film(5, "FR - Matrix Resurrections (2021)")]).unwrap();
        enregistrer(&b, "MATRIX ZMARTWYCHWSTANIA|2021", Some((624860, "Matrix Resurrections".into(), None, None))).unwrap();
        enregistrer(&b, "MATRIX RESURRECTIONS|2021", Some((624860, "Matrix Resurrections".into(), None, None))).unwrap();
        rassembler(&b.cnx).unwrap();
        let l = crate::films::films(&b, &crate::films::FiltreFilms::Nouveautes, 10).unwrap();
        assert_eq!(l.iter().map(|f| (f.vod_id, f.versions, f.tmdb)).collect::<Vec<_>>(), [(5, 2, Some(624860))]);
        assert_eq!(crate::films::chercher(&b, "resurrections", 10).unwrap().len(), 1);
    }

    /// Le regroupement d'un lot donne exactement celui de toute la base, même quand un film change de numéro.
    #[test]
    fn regroupement_cible_egal_au_complet() {
        let mut b = Base::en_memoire().unwrap();
        b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a'), (2, 'B', 'xtream', 'http://b')").unwrap();
        for s in [1, 2] {
            let film = |vod_id, titre: &str| Film { source: s, vod_id, titre: titre.into(), ajoute_le: Some(vod_id), ..Film::default() };
            crate::films::enregistrer_films(&mut b, s, &[film(1, "PL - Aaa (2021)"), film(2, "FR - Bbb (2021)"), film(3, "EN - Ccc (2021)"), film(4, "FR - Ddd (2020)")]).unwrap();
        }
        let etat = |b: &Base| -> Vec<(i64, i64, bool, i64)> {
            let mut r = b.cnx.prepare("SELECT source, vod_id, principal, versions FROM film ORDER BY 1, 2").unwrap();
            r.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap().map(Result::unwrap).collect()
        };
        let lots: [&[(&str, Option<i64>)]; 3] = [
            &[("AAA|2021", Some(7)), ("BBB|2021", Some(7))],
            &[("CCC|2021", Some(7)), ("DDD|2020", Some(9))],
            &[("BBB|2021", Some(9)), ("CCC|2021", None)],
        ];
        let mut versions = Vec::new();
        for lot in lots {
            let (mut groupes, mut numeros) = (Vec::new(), Vec::new());
            for (g, t) in lot {
                let avant: Option<i64> = b.cnx.query_row("SELECT max(tmdb) FROM film_reconnu WHERE groupe = ?1", [g], |r| r.get(0)).unwrap();
                numeros.extend(avant.into_iter().chain(*t));
                enregistrer(&b, g, t.map(|t| (t, g.to_string(), None, None))).unwrap();
                groupes.push(g.to_string());
            }
            rassembler_groupes(&b.cnx, &groupes, &numeros).unwrap();
            let cible = etat(&b);
            rassembler(&b.cnx).unwrap();
            assert_eq!(cible, etat(&b), "après {lot:?}");
            versions.push(cible.iter().filter(|f| f.0 == 1).map(|f| f.3).collect::<Vec<_>>());
        }
        assert_eq!(versions, [vec![2, 2, 1, 1], vec![3, 3, 3, 1], vec![1, 2, 1, 2]]);
    }
}
