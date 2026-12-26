//! Page d'une plateforme : rangées sans doublons d'une rangée à l'autre, et grille
//! filtrable de tout son catalogue. Seuils : moins de 12 films, grille seule ; carrousel dès 50.

use std::collections::HashSet;

use rusqlite::params;

use crate::base::Base;
use crate::films::{Film, RangeeFilms, ligne};
use crate::Erreur;
use crate::api::Coeur;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, uniffi::Enum)]
pub enum TriPlateforme {
    /// Rang de popularité TMDB dans la plateforme.
    #[default]
    Populaires,
    /// Ajout chez le fournisseur, le plus récent d'abord.
    Ajoutes,
    /// Note TMDB, films à moins de 100 votes après les autres.
    MieuxNotes,
    Annee,
    Titre,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, uniffi::Enum)]
pub enum StatutFilm {
    #[default]
    Tous,
    NonVus,
    EnCours,
    Favoris,
}

/// Filtres de la grille (et lien « Voir tout » d'une rangée).
#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct FiltresPlateforme {
    pub plateforme: String,
    pub genre: Option<String>,
    /// Première année de la décennie (1990 pour les années 1990).
    pub decennie: Option<u32>,
    /// Note TMDB minimale.
    pub note_min: Option<f64>,
    pub statut: StatutFilm,
    pub tri: TriPlateforme,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RangeePlateforme {
    pub titre: String,
    pub films: Vec<Film>,
    /// Filtres de la grille ouverte par « Voir tout ».
    pub voir_tout: FiltresPlateforme,
    /// Rangée « Reprendre » (cartes larges avec progression).
    pub reprise: bool,
}

#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct PagePlateforme {
    pub nombre: u32,
    pub vedettes: Vec<Film>,
    pub rangees: Vec<RangeePlateforme>,
    /// Décennies présentes (`nom` : « 1990 »), la plus récente d'abord.
    pub decennies: Vec<RangeeFilms>,
}

const RANGEE: usize = 15;
const RANGEE_MIN: usize = 6;

/// Relève une fois les films de la plateforme, sources actives (table temporaire, propre à la
/// connexion) ; les requêtes qui suivent n'y lisent qu'eux. Chercher à partir du numéro TMDB, du
/// fournisseur puis de la reconnaissance, passe par les index : tout le catalogue était relu à chaque rangée.
pub(crate) fn relever(base: &Base, plateforme: &str) -> Result<(), Erreur> {
    const LUES: &str = "f.source, f.vod_id, coalesce(r.titre, f.titre) AS titre, f.categorie, coalesce(r.affiche, f.affiche) AS affiche, f.note, f.annee,
        f.ajoute_le, f.extension, coalesce(r.genre, f.genre) AS genre, f.langue, f.qualite, t.tmdb, f.versions, t.rang, coalesce(t.note, f.note) AS note_tri, t.votes";
    base.cnx.execute_batch("DROP TABLE IF EXISTS temp.plateforme_ouverte")?;
    base.cnx.execute(
        &format!(
            "CREATE TEMP TABLE plateforme_ouverte AS
             SELECT {LUES} FROM tmdb_plateforme t CROSS JOIN film f ON f.tmdb = t.tmdb JOIN source s ON s.id = f.source AND s.active = 1
             LEFT JOIN film_reconnu r ON r.groupe = f.groupe WHERE t.plateforme = ?1 AND f.principal = 1
             UNION ALL
             SELECT {LUES} FROM tmdb_plateforme t CROSS JOIN film_reconnu r ON r.tmdb = t.tmdb CROSS JOIN film f ON f.groupe = r.groupe
             JOIN source s ON s.id = f.source AND s.active = 1 WHERE t.plateforme = ?1 AND f.tmdb IS NULL AND f.principal = 1"
        ),
        [plateforme],
    )?;
    Ok(())
}

/// Genres des films relevés, dans l'ordre d'affichage.
fn genres_releves(base: &Base) -> Result<Vec<RangeeFilms>, Erreur> {
    let mut req = base.cnx.prepare("SELECT genre, count(*) FROM temp.plateforme_ouverte WHERE genre IS NOT NULL GROUP BY genre ORDER BY 2 DESC, 1")?;
    let mut l: Vec<RangeeFilms> = req.query_map([], |r| Ok(RangeeFilms { nom: r.get(0)?, nombre: r.get(1)? }))?.collect::<Result<_, _>>()?;
    l.sort_by_key(|r| crate::genres_films::rang_genre(&r.nom));
    Ok(l)
}

pub(crate) fn genres(base: &Base, plateforme: &str) -> Result<Vec<RangeeFilms>, Erreur> {
    relever(base, plateforme)?;
    genres_releves(base)
}

/// Films de la plateforme selon les filtres.
pub fn films_plateforme(base: &Base, f: &FiltresPlateforme, limite: u32) -> Result<Vec<Film>, Erreur> {
    relever(base, &f.plateforme)?;
    films_releves(base, f, limite)
}

fn films_releves(base: &Base, f: &FiltresPlateforme, limite: u32) -> Result<Vec<Film>, Erreur> {
    let statut = match f.statut {
        StatutFilm::Tous => "1",
        StatutFilm::NonVus => "coalesce(u.vu, 0) = 0",
        StatutFilm::EnCours => "u.vu = 0 AND u.position_s > 0",
        StatutFilm::Favoris => "EXISTS (SELECT 1 FROM film_favori v WHERE v.source = f.source AND v.vod_id = f.vod_id)",
    };
    let tri = match f.tri {
        TriPlateforme::Populaires => "f.rang IS NULL, f.rang",
        TriPlateforme::Ajoutes => "f.ajoute_le IS NULL, f.ajoute_le DESC",
        TriPlateforme::MieuxNotes => "coalesce(f.votes, 0) < 100, f.note_tri IS NULL, f.note_tri DESC",
        TriPlateforme::Annee => "f.annee IS NULL, f.annee DESC",
        TriPlateforme::Titre => "3 COLLATE NOCASE",
    };
    let mut req = base.cnx.prepare(&format!(
        "SELECT f.source, f.vod_id, f.titre, f.categorie, f.affiche, f.note, f.annee, f.ajoute_le, f.extension, f.genre,
            (SELECT min(t.plateforme) FROM tmdb_plateforme t WHERE t.tmdb = f.tmdb), f.langue, f.qualite, f.tmdb, f.versions
         FROM temp.plateforme_ouverte f LEFT JOIN film_suivi u ON u.source = f.source AND u.vod_id = f.vod_id
         WHERE (?1 IS NULL OR f.genre = ?1) AND (?2 IS NULL OR f.annee / 10 * 10 = ?2) AND (?3 IS NULL OR f.note_tri >= ?3) AND {statut}
         ORDER BY {tri}, 3 COLLATE NOCASE LIMIT ?4"
    ))?;
    let l = req.query_map(params![f.genre, f.decennie, f.note_min, limite], ligne)?.collect::<Result<_, _>>()?;
    Ok(l)
}

fn cle(f: &Film) -> (i64, i64, i64) {
    f.tmdb.map_or((0, f.source, f.vod_id), |t| (t, 0, 0))
}

/// Rangée composée, films ou séries.
pub(crate) struct Rangee<T> {
    pub titre: String,
    pub elements: Vec<T>,
    pub voir_tout: FiltresPlateforme,
}

/// Carrousel et rangées d'une plateforme, communs aux films et aux séries. `lire` rend les
/// éléments d'un filtre, `cle` leur identité, `ajoute` leur date d'ajout.
pub(crate) fn composer<T>(
    plateforme: &str,
    nombre: u32,
    mut genres: Vec<RangeeFilms>,
    lire: impl Fn(&FiltresPlateforme, u32) -> Result<Vec<T>, Erreur>,
    cle: impl Fn(&T) -> (i64, i64, i64),
    ajoute: impl Fn(&T) -> Option<i64>,
) -> Result<(Vec<T>, Vec<Rangee<T>>), Erreur> {
    if nombre < 12 {
        return Ok((Vec::new(), Vec::new())); // petite plateforme : grille seule
    }
    let base_filtres = FiltresPlateforme { plateforme: plateforme.into(), ..Default::default() };
    let mut vus = HashSet::new();
    // Les `n` premiers éléments pas encore montrés plus haut dans la page.
    let mut prendre = |f: &FiltresPlateforme, n: usize| -> Result<Vec<T>, Erreur> {
        let l: Vec<T> = lire(f, (n * 4) as u32)?.into_iter().filter(|x| !vus.contains(&cle(x))).take(n).collect();
        vus.extend(l.iter().map(&cle));
        Ok(l)
    };
    let vedettes = if nombre >= 50 { prendre(&base_filtres, 5)? } else { Vec::new() };
    let mut rangees = Vec::new();
    let mut ajouter = |titre: String, voir_tout: FiltresPlateforme, elements: Vec<T>| {
        if elements.len() >= RANGEE_MIN {
            rangees.push(Rangee { titre, elements, voir_tout });
        }
    };
    ajouter("Populaires (TMDB)".into(), base_filtres.clone(), prendre(&base_filtres, RANGEE)?);
    let ajoutes = FiltresPlateforme { tri: TriPlateforme::Ajoutes, ..base_filtres.clone() };
    let recents = prendre(&ajoutes, RANGEE)?;
    // Tout ajouté le même jour (import d'un bloc) : la rangée ne dirait rien.
    let jours: HashSet<i64> = recents.iter().filter_map(|f| ajoute(f).map(|t| t / 86_400)).collect();
    if jours.len() > 1 {
        ajouter("Ajoutés récemment".into(), ajoutes, recents);
    }
    let notes = FiltresPlateforme { tri: TriPlateforme::MieuxNotes, ..base_filtres.clone() };
    ajouter("Mieux notés (TMDB)".into(), notes.clone(), prendre(&notes, RANGEE)?);
    // Les 4 genres les plus fournis (au moins 8 éléments).
    genres.sort_by(|a, b| b.nombre.cmp(&a.nombre));
    for g in genres.into_iter().filter(|g| g.nombre >= 8).take(4) {
        let f = FiltresPlateforme { genre: Some(g.nom.clone()), ..base_filtres.clone() };
        ajouter(g.nom, f.clone(), prendre(&f, RANGEE)?);
    }
    Ok((vedettes, rangees))
}

pub fn page_plateforme(base: &Base, plateforme: &str) -> Result<PagePlateforme, Erreur> {
    relever(base, plateforme)?;
    let nombre: u32 = base.cnx.query_row("SELECT count(*) FROM temp.plateforme_ouverte", [], |r| r.get(0))?;
    let mut page = PagePlateforme { nombre, ..Default::default() };
    if nombre < 12 {
        return Ok(page);
    }
    // Reprendre : état personnel, hors déduplication.
    let en_cours = FiltresPlateforme { plateforme: plateforme.into(), statut: StatutFilm::EnCours, tri: TriPlateforme::Ajoutes, ..Default::default() };
    let reprise = films_releves(base, &en_cours, RANGEE as u32)?;
    if !reprise.is_empty() {
        page.rangees.push(RangeePlateforme { titre: "Reprendre".into(), films: reprise, voir_tout: en_cours, reprise: true });
    }
    let genres = genres_releves(base)?;
    let (vedettes, rangees) = composer(plateforme, nombre, genres, |f, n| films_releves(base, f, n), cle, |f| f.ajoute_le)?;
    page.vedettes = vedettes;
    page.rangees.extend(rangees.into_iter().map(|r| RangeePlateforme { titre: r.titre, films: r.elements, voir_tout: r.voir_tout, reprise: false }));
    let mut req = base.cnx.prepare("SELECT annee / 10 * 10 AS d, count(*) FROM temp.plateforme_ouverte WHERE annee IS NOT NULL GROUP BY d ORDER BY d DESC")?;
    page.decennies = req.query_map([], |r| Ok(RangeeFilms { nom: r.get::<_, i64>(0)?.to_string(), nombre: r.get(1)? }))?.collect::<Result<_, _>>()?;
    if page.decennies.len() < 2 {
        page.decennies.clear();
    }
    Ok(page)
}

#[uniffi::export]
impl Coeur {
    /// Page d'une plateforme : carrousel, rangées sans doublons, décennies.
    pub fn page_plateforme(&self, plateforme: String) -> Result<PagePlateforme, Erreur> {
        page_plateforme(&self.base.lock().unwrap(), &plateforme)
    }

    /// Grille filtrée de la plateforme.
    pub fn films_plateforme(&self, filtres: FiltresPlateforme, limite: u32) -> Result<Vec<Film>, Erreur> {
        films_plateforme(&self.base.lock().unwrap(), &filtres, limite)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_sans_doublons_et_seuils() {
        let mut b = Base::en_memoire().unwrap();
        b.cnx.execute_batch("INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a')").unwrap();
        let films: Vec<Film> = (1..=60)
            .map(|i| Film { source: 1, vod_id: i, titre: format!("Film {i} ({})", 1960 + i), tmdb: Some(i), ..Default::default() })
            .collect();
        crate::films::enregistrer_films(&mut b, 1, &films[..10]).unwrap();
        for i in 1..=60 {
            b.cnx.execute("INSERT INTO tmdb_plateforme (tmdb, plateforme, rang, note, votes) VALUES (?1, 'Netflix', ?1, ?2, 500)", params![i, i as f64 / 10.0]).unwrap();
        }
        // 10 films : grille seule.
        let p = page_plateforme(&b, "Netflix").unwrap();
        assert_eq!((p.nombre, p.vedettes.len(), p.rangees.len()), (10, 0, 0));
        crate::films::enregistrer_films(&mut b, 1, &films).unwrap();
        b.cnx.execute_batch("UPDATE film SET genre = 'Action', ajoute_le = vod_id * 86400").unwrap();
        let p = page_plateforme(&b, "Netflix").unwrap();
        assert_eq!(p.nombre, 60);
        assert_eq!(p.vedettes.iter().map(|f| f.vod_id).collect::<Vec<_>>(), [1, 2, 3, 4, 5], "les plus populaires");
        let titres: Vec<&str> = p.rangees.iter().map(|r| r.titre.as_str()).collect();
        assert_eq!(titres, ["Populaires (TMDB)", "Ajoutés récemment", "Mieux notés (TMDB)", "Action"]);
        assert_eq!(p.rangees[3].films.len(), 10, "seuls les 10 films pas encore montrés");
        assert_eq!(p.rangees[2].films[0].vod_id, 45, "le mieux noté pas encore montré (60 à 46 déjà dans « Ajoutés »)");
        let mut tous: Vec<i64> = p.vedettes.iter().chain(p.rangees.iter().flat_map(|r| &r.films)).map(|f| f.vod_id).collect();
        let n = tous.len();
        tous.sort();
        tous.dedup();
        assert_eq!(tous.len(), n, "aucun film deux fois");
        assert_eq!(p.decennies.first().map(|d| d.nom.as_str()), Some("2020"));
        // Une autre plateforme ouverte ensuite : rien ne reste de la première. Film sans numéro du
        // fournisseur : trouvé par sa reconnaissance ; numéro du fournisseur : lui seul compte.
        b.cnx.execute_batch("UPDATE film SET tmdb = NULL WHERE vod_id = 1;
            INSERT OR REPLACE INTO film_reconnu (groupe, tmdb, titre, essai) SELECT groupe, 901, 'Reconnu', 0 FROM film WHERE vod_id IN (1, 2);
            INSERT INTO tmdb_plateforme (tmdb, plateforme) VALUES (901, 'Max')").unwrap();
        let max = FiltresPlateforme { plateforme: "Max".into(), ..Default::default() };
        assert_eq!(films_plateforme(&b, &max, 9).unwrap().iter().map(|f| f.vod_id).collect::<Vec<_>>(), [1]);
        assert_eq!(genres(&b, "Max").unwrap(), [RangeeFilms { nom: "Action".into(), nombre: 1 }]);
        assert_eq!(page_plateforme(&b, "Netflix").unwrap().nombre, 59);
        b.cnx.execute_batch("UPDATE film SET genre = 'Drame' WHERE vod_id = 3; UPDATE film SET genre = NULL WHERE vod_id = 4").unwrap();
        let mut g = genres(&b, "Netflix").unwrap();
        g.sort_by_key(|g| g.nombre);
        assert_eq!(g, [RangeeFilms { nom: "Drame".into(), nombre: 1 }, RangeeFilms { nom: "Action".into(), nombre: 57 }], "un film sans genre ne compte pas");
        b.cnx.execute_batch("UPDATE source SET active = 0").unwrap();
        assert_eq!(films_plateforme(&b, &max, 9).unwrap(), [], "source coupée");
        b.cnx.execute_batch("UPDATE source SET active = 1").unwrap();
        // Grille filtrée : décennie et note.
        let f = FiltresPlateforme { plateforme: "Netflix".into(), decennie: Some(1970), note_min: Some(1.5), tri: TriPlateforme::Titre, ..Default::default() };
        let l = films_plateforme(&b, &f, 50).unwrap();
        assert_eq!(l.iter().map(|f| f.annee).collect::<Vec<_>>(), [Some(1975), Some(1976), Some(1977), Some(1978), Some(1979)]);
    }
}
