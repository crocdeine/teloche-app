// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Plateformes où un film est disponible par abonnement dans le pays de l'app. Données « où regarder » de TMDB, fournies par JustWatch (mention obligatoire
//! dans l'app). Plutôt qu'un appel par film, on demande une fois par semaine à TMDB la liste des
//! films de chaque plateforme (`/discover/movie`), et on la croise avec les films reconnus.

use crate::Erreur;
use crate::api::Coeur;
use crate::genres_films::plateforme;
use crate::xtream::json;
use rusqlite::params;
use std::collections::BTreeMap;

const DELAI_S: i64 = 7 * 24 * 3600;
/// TMDB ne sert pas plus de 500 pages (10 000 films) par recherche.
const PAGES_MAX: u32 = 500;

/// Réponse de `/watch/providers/movie` : numéros TMDB de chaque plateforme connue de l'app
/// (plusieurs numéros possibles, « Netflix » et « Netflix basic with Ads »).
pub fn lire_fournisseurs(reponse: &str) -> Result<BTreeMap<&'static str, Vec<i64>>, Erreur> {
    let v = json(reponse)?;
    let mut l: BTreeMap<&'static str, Vec<i64>> = BTreeMap::new();
    for p in v["results"].as_array().map(Vec::as_slice).unwrap_or_default() {
        if let (Some(id), Some(nom)) = (p["provider_id"].as_i64(), p["provider_name"].as_str().and_then(plateforme)) {
            l.entry(nom).or_default().push(id);
        }
    }
    Ok(l)
}

/// Logo officiel de chaque plateforme connue (`logo_path` du premier service qui la désigne,
/// le mieux classé par TMDB), adresse complète en 300 pixels de large.
pub fn lire_logos(reponse: &str) -> Result<BTreeMap<&'static str, String>, Erreur> {
    let v = json(reponse)?;
    let mut l: BTreeMap<&'static str, String> = BTreeMap::new();
    for p in v["results"].as_array().map(Vec::as_slice).unwrap_or_default() {
        if let (Some(chemin), Some(nom)) = (p["logo_path"].as_str(), p["provider_name"].as_str().and_then(plateforme)) {
            l.entry(nom).or_insert_with(|| format!("https://image.tmdb.org/t/p/w300{chemin}"));
        }
    }
    Ok(l)
}

/// Film d'une page de `/discover/movie`, ou série de `/discover/tv` : numéro, titre (langue de l'app), titre original, année, genre.
#[derive(Debug, Clone, PartialEq)]
pub struct FilmPlateforme {
    pub tmdb: i64,
    pub titre: String,
    pub original: String,
    pub annee: Option<i32>,
    pub genre: Option<&'static str>,
    /// Adresse de l'affiche TMDB (langue de l'app).
    pub affiche: Option<String>,
    /// Note TMDB sur 10 et nombre de votes (rangée « Mieux notés »).
    pub note: Option<f64>,
    pub votes: Option<u32>,
}

/// Réponse d'une page de `/discover/movie` ou `/discover/tv` : films ou séries, et nombre de pages.
pub fn lire_page(reponse: &str) -> Result<(Vec<FilmPlateforme>, u32), Erreur> {
    let v = json(reponse)?;
    let films = v["results"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|f| {
            Some(FilmPlateforme {
                tmdb: f["id"].as_i64()?,
                titre: f["title"].as_str().or_else(|| f["name"].as_str())?.to_string(),
                original: f["original_title"].as_str().or_else(|| f["original_name"].as_str()).unwrap_or("").to_string(),
                annee: f["release_date"].as_str().or_else(|| f["first_air_date"].as_str()).and_then(|d| d.get(..4)?.parse().ok()),
                genre: f["genre_ids"].as_array().and_then(|l| l.iter().filter_map(|g| crate::genres_films::genre_tmdb(g.as_i64()?)).next()),
                affiche: crate::reconnaissance_films::affiche(&f["poster_path"]),
                note: f["vote_average"].as_f64(),
                votes: f["vote_count"].as_u64().map(|n| n as u32),
            })
        })
        .collect();
    Ok((films, v["total_pages"].as_u64().map_or(1, |n| n as u32)))
}

/// Remplace les listes de chaque plateforme. Une plateforme `incompletes` (page en échec) garde son
/// ancienne liste, sauf si le début reçu en contient déjà davantage.
fn remplacer(cnx: &rusqlite::Connection, serie: bool, liens: &[(FilmPlateforme, &str)], incompletes: &[&str]) -> Result<(), Erreur> {
    let suffixe = if serie { "_serie" } else { "" };
    let mut gardees: Vec<&str> = Vec::new();
    for nom in incompletes {
        let avant: i64 = cnx.query_row(&format!("SELECT count(*) FROM tmdb_plateforme{suffixe} WHERE plateforme = ?1"), [nom], |r| r.get(0))?;
        if avant >= liens.iter().filter(|(_, n)| n == nom).count() as i64 {
            gardees.push(nom);
        }
    }
    let plateformes: Vec<String> =
        cnx.prepare(&format!("SELECT DISTINCT plateforme FROM tmdb_plateforme{suffixe}"))?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    for p in plateformes.iter().filter(|p| !gardees.contains(&p.as_str())) {
        cnx.execute(&format!("DELETE FROM tmdb_plateforme{suffixe} WHERE plateforme = ?1"), [p])?;
    }
    // Le catalogue des titres ne dit pas de quelle plateforme il vient : gardé si une liste l'est.
    if gardees.is_empty() {
        cnx.execute(&format!("DELETE FROM tmdb_catalogue{suffixe}"), [])?;
    }
    // Rang : ordre de popularité dans la plateforme (les pages arrivent triées par popularité).
    let mut req = cnx.prepare(&format!("INSERT OR IGNORE INTO tmdb_plateforme{suffixe} (tmdb, plateforme, rang, note, votes) VALUES (?1, ?2, ?3, ?4, ?5)"))?;
    let mut rangs: std::collections::HashMap<&str, i64> = Default::default();
    let mut cat = cnx.prepare(&format!("INSERT OR REPLACE INTO tmdb_catalogue{suffixe} (groupe, tmdb, titre, genre, affiche) VALUES (?1, ?2, ?3, ?4, ?5)"))?;
    for (f, nom) in liens {
        if !gardees.contains(nom) {
            let rang = rangs.entry(nom).or_default();
            *rang += 1;
            req.execute(params![f.tmdb, nom, *rang, f.note, f.votes])?;
        }
        let an = f.annee.map_or(String::new(), |a| a.to_string());
        for t in [&f.titre, &f.original] {
            let pli = if serie { crate::reconnaissance_series::plier(t) } else { crate::reconnaissance_films::plier(t) };
            if !pli.is_empty() {
                cat.execute(params![format!("{pli}|{an}"), f.tmdb, f.titre, f.genre, f.affiche])?;
            }
        }
    }
    Ok(())
}

impl Coeur {
    async fn recopier_plateformes(&self, serie: bool, cle_tmdb: String, region: String, langue: String, forcer: bool) -> Result<u32, Erreur> {
        let genre = if serie { "tv" } else { "movie" };
        let reglage_maj = if serie { "plateformes_series_maj" } else { "plateformes_maj" };
        let derniere: i64 = self.base.lock().unwrap().reglage(reglage_maj)?.and_then(|v| v.parse().ok()).unwrap_or(0);
        let maintenant = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        // Logos jamais encore reçus (version d'avant les logos TMDB) : liste à refaire tout de suite.
        let sans_logos = !serie && self.base.lock().unwrap().reglage("plateformes_logos")?.is_none();
        if !forcer && !sans_logos && maintenant - derniere < DELAI_S {
            return Ok(0);
        }
        let region = crate::masque::encoder(&region);
        let reponse = self.tmdb(&format!("watch/providers/{genre}?watch_region={region}"), &cle_tmdb).await?;
        let fournisseurs = lire_fournisseurs(&reponse)?;
        let logos = lire_logos(&reponse)?;
        let langue = crate::masque::encoder(&langue);
        let mut liens: Vec<(FilmPlateforme, &str)> = Vec::new();
        let mut incompletes: Vec<&str> = Vec::new();
        // Limite : une page après l'autre (~1 500 requêtes par semaine) ; en parallèle si c'est trop lent.
        for (nom, ids) in &fournisseurs {
            let ids = ids.iter().map(i64::to_string).collect::<Vec<_>>().join("|");
            let mut page = 1;
            loop {
                let chemin = format!(
                    "discover/{genre}?watch_region={region}&language={langue}&with_watch_providers={ids}&with_watch_monetization_types=flatrate&sort_by=popularity.desc&page={page}"
                );
                // Une page en échec (réseau, réponse illisible) : on passe à la plateforme suivante,
                // celle-ci garde son ancienne liste ; une clé refusée arrête tout.
                let lu = match self.tmdb(&chemin, &cle_tmdb).await {
                    Err(Erreur::IdentifiantsRefuses) => return Err(Erreur::IdentifiantsRefuses),
                    r => r.and_then(|t| lire_page(&t)),
                };
                let Ok((films, pages)) = lu else {
                    incompletes.push(nom);
                    break;
                };
                liens.extend(films.into_iter().map(|f| (f, *nom)));
                if page >= pages.min(PAGES_MAX) {
                    break;
                }
                page += 1;
            }
        }
        if liens.is_empty() {
            return Ok(0); // réponse vide : on garde l'ancienne liste
        }
        // Une coupure plus haut n'a touché à rien : tout est remplacé d'un coup.
        let mut base = self.base.lock().unwrap();
        let tx = base.cnx.transaction()?;
        remplacer(&tx, serie, &liens, &incompletes)?;
        if !serie {
            let noms: Vec<&str> = fournisseurs.keys().copied().collect();
            let logos: Vec<String> = logos.iter().map(|(n, a)| format!("{n}={a}")).collect();
            tx.execute(
                "INSERT INTO reglage (cle, valeur) VALUES ('plateformes_logos', ?1) ON CONFLICT (cle) DO UPDATE SET valeur = excluded.valeur",
                [logos.join("|")],
            )?;
            tx.execute(
                "INSERT INTO reglage (cle, valeur) VALUES ('plateformes_pays', ?1) ON CONFLICT (cle) DO UPDATE SET valeur = excluded.valeur",
                [noms.join("|")],
            )?;
        }
        tx.execute(
            "INSERT INTO reglage (cle, valeur) VALUES (?1, ?2) ON CONFLICT (cle) DO UPDATE SET valeur = excluded.valeur",
            // Liste incomplète : nouvel essai dès le lendemain au lieu d'une semaine.
            params![reglage_maj, (if incompletes.is_empty() { maintenant } else { maintenant - DELAI_S + 24 * 3600 }).to_string()],
        )?;
        tx.commit()?;
        Ok(liens.len() as u32)
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    /// Recopie, au plus une fois par semaine (ou si `forcer`), la liste des films de chaque
    /// plateforme dans `region` (« FR »), titres dans `langue`. Rend le nombre de liens
    /// film-plateforme (0 : rien à faire). Les plateformes absentes du pays n'ont plus de tuile.
    pub async fn actualiser_plateformes(&self, cle_tmdb: String, region: String, langue: String, forcer: bool) -> Result<u32, Erreur> {
        self.recopier_plateformes(false, cle_tmdb, region, langue, forcer).await
    }

    /// La même chose pour les séries (listes à part : TMDB numérote films et séries séparément).
    pub async fn actualiser_plateformes_series(&self, cle_tmdb: String, region: String, langue: String, forcer: bool) -> Result<u32, Erreur> {
        self.recopier_plateformes(true, cle_tmdb, region, langue, forcer).await
    }

    /// Logo officiel de chaque plateforme selon TMDB (adresse), affiché par défaut sur les tuiles ;
    /// un logo importé par Réglages › Logos passe devant.
    pub fn logos_plateformes(&self) -> Result<std::collections::HashMap<String, String>, Erreur> {
        let v = self.base.lock().unwrap().reglage("plateformes_logos")?.unwrap_or_default();
        Ok(v.split('|').filter_map(|x| x.split_once('=')).map(|(n, a)| (n.to_string(), a.to_string())).collect())
    }

    /// Plateformes présentes dans le pays de l'app selon TMDB (vide avant la première liste).
    pub fn plateformes_du_pays(&self) -> Result<Vec<String>, Erreur> {
        let v = self.base.lock().unwrap().reglage("plateformes_pays")?.unwrap_or_default();
        Ok(v.split('|').filter(|n| !n.is_empty()).map(str::to_string).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fournisseurs_et_pages() {
        let f = lire_fournisseurs(
            r#"{"results":[{"provider_id":8,"provider_name":"Netflix"},{"provider_id":1796,"provider_name":"Netflix basic with Ads"},
            {"provider_id":337,"provider_name":"Disney Plus"},{"provider_id":2,"provider_name":"Apple TV"},{"provider_id":99,"provider_name":"Inconnue"}]}"#,
        )
        .unwrap();
        assert_eq!(f.get("Netflix"), Some(&vec![8, 1796]));
        assert_eq!(f.get("Disney+"), Some(&vec![337]));
        assert_eq!(f.len(), 3, "plateformes inconnues de l'app ignorées");
        let l = lire_logos(
            r#"{"results":[{"provider_id":8,"provider_name":"Netflix","logo_path":"/n.jpg"},{"provider_id":1796,"provider_name":"Netflix basic with Ads","logo_path":"/pub.jpg"},{"provider_id":99,"provider_name":"Inconnue","logo_path":"/x.jpg"}]}"#,
        )
        .unwrap();
        assert_eq!(l.into_iter().collect::<Vec<_>>(), [("Netflix", "https://image.tmdb.org/t/p/w300/n.jpg".to_string())], "le premier service, le mieux classé");
        let (films, pages) = lire_page(
            r#"{"page":1,"total_pages":42,"results":[{"id":603,"title":"Matrix","original_title":"The Matrix","release_date":"1999-03-31","genre_ids":[10770,878],"poster_path":"/m.jpg","vote_average":8.2,"vote_count":26000},{"id":604}]}"#,
        )
        .unwrap();
        assert_eq!(pages, 42);
        assert_eq!(films, [FilmPlateforme { tmdb: 603, titre: "Matrix".into(), original: "The Matrix".into(), annee: Some(1999), genre: Some("Science-fiction"), affiche: Some("https://image.tmdb.org/t/p/w342/m.jpg".into()), note: Some(8.2), votes: Some(26000) }]);
        let (series, _) = lire_page(r#"{"results":[{"id":1396,"name":"Breaking Bad","original_name":"Breaking Bad","first_air_date":"2008-01-20","genre_ids":[10765]}]}"#).unwrap();
        assert_eq!((series[0].titre.as_str(), series[0].annee, series[0].genre), ("Breaking Bad", Some(2008), Some("Science-fiction")), "/discover/tv");
    }

    #[test]
    fn plateforme_incomplete_garde_son_ancienne_liste() {
        let b = crate::base::Base::en_memoire().unwrap();
        let f = |tmdb: i64| FilmPlateforme { tmdb, titre: format!("Film {tmdb}"), original: String::new(), annee: None, genre: None, affiche: None, note: None, votes: None };
        let lire = |nom: &str| -> Vec<i64> {
            let mut r = b.cnx.prepare("SELECT tmdb FROM tmdb_plateforme WHERE plateforme = ?1 ORDER BY rang").unwrap();
            r.query_map([nom], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
        };
        remplacer(&b.cnx, false, &[(f(1), "Netflix"), (f(2), "Netflix"), (f(3), "Max")], &["Max"]).unwrap();
        assert_eq!((lire("Netflix"), lire("Max")), (vec![1, 2], vec![3]), "première fois : le début reçu vaut mieux que rien");
        // Netflix tombe après une page, Max est complet.
        remplacer(&b.cnx, false, &[(f(9), "Netflix"), (f(4), "Max")], &["Netflix"]).unwrap();
        assert_eq!((lire("Netflix"), lire("Max")), (vec![1, 2], vec![4]));
        let titres = || b.cnx.query_row("SELECT count(*) FROM tmdb_catalogue", [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(titres(), 5, "titres de l'ancienne liste gardés");
        remplacer(&b.cnx, false, &[(f(7), "Max")], &[]).unwrap();
        assert_eq!((lire("Netflix"), lire("Max"), titres()), (vec![], vec![7], 1), "tout complet : tout est remplacé");
    }

    #[test]
    fn tuile_par_tmdb() {
        let mut b = crate::base::Base::en_memoire().unwrap();
        b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a')").unwrap();
        let film = |vod_id, titre: &str, tmdb| crate::films::Film { source: 1, vod_id, titre: titre.into(), tmdb, ..Default::default() };
        crate::films::enregistrer_films(&mut b, 1, &[film(1, "Matrix (1999)", Some(603)), film(2, "Dune (2021)", None)]).unwrap();
        b.cnx.execute_batch("INSERT INTO tmdb_plateforme (tmdb, plateforme) VALUES (603, 'Netflix')").unwrap();
        let tuiles = crate::films::rangees(&b, true, None).unwrap();
        assert_eq!(tuiles.iter().map(|t| (t.nom.as_str(), t.nombre)).collect::<Vec<_>>(), [("Netflix", 1)]);
        let l = crate::films::films(&b, &crate::films::FiltreFilms::Plateforme { nom: "Netflix".into() }, 10).unwrap();
        assert_eq!(l.iter().map(|f| f.vod_id).collect::<Vec<_>>(), [1]);
        // Page de la plateforme : ses genres seulement.
        b.cnx.execute_batch("UPDATE film SET genre = 'Action'").unwrap();
        let g = crate::films::rangees(&b, false, Some("Netflix")).unwrap();
        assert_eq!(g.iter().map(|t| (t.nom.as_str(), t.nombre)).collect::<Vec<_>>(), [("Action", 1)], "Dune n'est pas sur Netflix");
    }
}
