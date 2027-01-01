// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Reconnaissance des séries sur TMDB, sur le modèle des films (`reconnaissance_films.rs`) : numéro
//! de la fiche du fournisseur, puis liste hebdomadaire des plateformes, puis recherche par titre et
//! année. Au moindre doute (plusieurs candidates, année inconnue, homonyme au catalogue), une seule
//! candidate doit partager un acteur avec le fournisseur ; sinon la série reste non reconnue.
//! Aucun titre égal : les titres traduits et alternatifs des candidates de la même année sont lus.

use crate::Erreur;
use crate::api::Coeur;
use crate::base::Base;
use crate::masque::encoder;
use crate::medias_films::{MediasFilm, lire_medias};
use crate::noms_series::{acteurs, decrire_serie};
use crate::reconnaissance_films::{EtatReconnaissance, FRAICHEUR_S, affiche, sans_introuvable};
use crate::series::{Serie, rassembler};
use crate::xtream::{json, texte};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;

/// Fin de titre d'une version nationale (« Married at First Sight UK »).
const PAYS: &[&str] = &[
    "UK", "US", "USA", "AU", "NZ", "CA", "IE", "ZA", "AUSTRALIA", "AUSTRALIE", "AUSTRALIEN", "CANADA", "KANADA", "NEW ZEALAND", "NOUVELLE ZELANDE", "IRELAND",
    "IRLANDE", "SOUTH AFRICA", "INDIA", "FRANCE", "BELGIQUE", "QUEBEC", "SUISSE", "DEUTSCHLAND", "GERMANY", "NEDERLAND", "DANMARK", "SVERIGE", "NORGE", "ESPANA", "ITALIA",
    "ROYAUME UNI", "ETATS UNIS",
];

/// Au-delà, l'hésitation est trop grande pour demander la distribution de chacune.
const CANDIDATES_MAX: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Reconnue {
    pub tmdb: i64,
    pub titre: String,
    pub genre: Option<String>,
    pub affiche: Option<String>,
}

#[derive(Debug, PartialEq)]
enum Choix {
    Une(Reconnue),
    /// À départager par les acteurs.
    Hesite(Vec<Reconnue>),
    /// Aucun titre égal : à comparer aux autres titres de ces fiches (vrai : même année exactement).
    Autres(Vec<(Reconnue, bool)>),
    Aucune,
}

/// Titre plié comme dans les groupes (« The Office (US) » → « OFFICE »).
pub(crate) fn plier(titre: &str) -> String {
    decrire_serie(titre, None, None).groupe.split('|').next().unwrap_or("").to_string()
}

/// `titre` est celui de la série suivi d'un pays (titres pliés).
fn version_nationale(titre: &str, serie: &str) -> bool {
    let mots = |t: &str| t.split(|c: char| !c.is_alphanumeric()).filter(|m| !m.is_empty()).collect::<Vec<_>>().join(" ");
    mots(titre).strip_prefix(&mots(serie)).and_then(|p| p.strip_prefix(' ')).is_some_and(|p| PAYS.contains(&p))
}

/// Un des titres de la fiche (traduits, alternatifs, d'origine) est exactement `titre`.
fn porte_le_titre(fiche: &str, titre: &str) -> Result<bool, Erreur> {
    let v = json(fiche)?;
    let liste = |l: &Value| l.as_array().cloned().unwrap_or_default();
    let alternatifs = liste(&v["alternative_titles"]["results"]).into_iter().map(|t| t["title"].clone());
    let traduits = liste(&v["translations"]["translations"]).into_iter().map(|t| t["data"]["name"].clone());
    Ok([v["name"].clone(), v["original_name"].clone()].into_iter().chain(alternatifs).chain(traduits).any(|t| t.as_str().is_some_and(|t| !t.is_empty() && plier(t) == titre)))
}

/// Résultat de recherche (`genre_ids`) ou fiche (`genres`).
fn lire(v: &Value) -> Option<Reconnue> {
    let ids = v["genre_ids"].as_array().or_else(|| v["genres"].as_array())?;
    let genre = ids.iter().filter_map(|g| crate::genres_films::genre_tmdb(g.as_i64().or_else(|| g["id"].as_i64())?)).next();
    Some(Reconnue { tmdb: v["id"].as_i64()?, titre: texte(&v["name"])?, genre: genre.map(str::to_string), affiche: affiche(&v["poster_path"]) })
}

/// Dans une réponse de `/search/tv`, la série de `groupe` (« DALLAS|1978 », « DIPLOMAT|2023|… »).
fn choisir(reponse: &str, groupe: &str) -> Result<Choix, Erreur> {
    let v = json(reponse)?;
    let mut parties = groupe.split('|');
    let (titre, annee) = (parties.next().unwrap_or(""), parties.next().and_then(|a| a.parse::<i32>().ok()));
    let homonyme = parties.next().is_some();
    let (mut l, mut autres): (Vec<(Reconnue, bool)>, Vec<(Reconnue, bool)>) = (Vec::new(), Vec::new());
    let mut nationale = false;
    for r in v["results"].as_array().map(Vec::as_slice).unwrap_or_default() {
        let sortie: Option<i32> = r["first_air_date"].as_str().and_then(|d| d.get(..4)?.parse().ok());
        let est = |f: &dyn Fn(&str) -> bool| ["name", "original_name"].iter().any(|c| r[c].as_str().is_some_and(|t| f(&plier(t))));
        let meme_titre = est(&|t| t == titre);
        // Une première diffusion peut varier d'un an selon le pays.
        let meme_annee = annee.is_none_or(|a| sortie.is_some_and(|s| (a - s).abs() <= 1));
        let Some(x) = lire(r).filter(|_| meme_annee) else { continue };
        let x = (x, annee.is_some() && sortie == annee);
        if meme_titre {
            l.push(x);
        } else if est(&|t| version_nationale(t, titre)) {
            // « Married at First Sight » et « … UK », même année : le nom du fournisseur ne tranche pas.
            nationale = true;
            l.push(x);
        } else {
            autres.push(x);
        }
    }
    if l.is_empty() && !autres.is_empty() {
        autres.truncate(CANDIDATES_MAX);
        return Ok(Choix::Autres(autres));
    }
    if annee.is_some() && !homonyme && !nationale {
        let exactes: Vec<&Reconnue> = l.iter().filter(|x| x.1 || l.len() == 1).map(|x| &x.0).collect();
        if let [une] = exactes[..] {
            return Ok(Choix::Une(une.clone()));
        }
    }
    Ok(if l.is_empty() || l.len() > CANDIDATES_MAX { Choix::Aucune } else { Choix::Hesite(l.into_iter().map(|x| x.0).collect()) })
}

/// La distribution TMDB (`aggregate_credits`) partage un acteur avec celle du fournisseur.
fn acteur_commun(fiche: &str, connus: &[String]) -> Result<bool, Erreur> {
    let v = json(fiche)?;
    let noms = v["aggregate_credits"]["cast"].as_array().map(Vec::as_slice).unwrap_or_default();
    Ok(noms.iter().filter_map(|a| a["name"].as_str()).any(|n| acteurs(n).iter().any(|n| connus.contains(n))))
}

fn enregistrer(base: &Base, groupe: &str, trouvee: Option<Reconnue>) -> Result<(), Erreur> {
    let (tmdb, titre, genre, affiche) = trouvee.map_or((None, None, None, None), |r| (Some(r.tmdb), Some(r.titre), r.genre, r.affiche));
    let cle = titre.as_deref().map(crate::films::cle);
    // Un numéro déjà connu (donné par une fiche) reste : le suivi de la série y tient.
    base.cnx.execute(
        "INSERT INTO serie_reconnue (groupe, tmdb, titre, cle, genre, affiche, essai) VALUES (?1, ?2, ?3, ?4, ?5, ?6, strftime('%s','now'))
         ON CONFLICT (groupe) DO UPDATE SET tmdb = coalesce(?2, tmdb), titre = ?3, cle = ?4, genre = ?5, affiche = ?6, essai = excluded.essai",
        params![groupe, tmdb, titre, cle, genre, affiche],
    )?;
    Ok(())
}

/// Une seule série de la liste hebdomadaire des plateformes porte ce titre et cette année.
fn catalogue_local(base: &Base, groupe: &str) -> Result<Option<Reconnue>, Erreur> {
    let mut req = base.cnx.prepare("SELECT DISTINCT tmdb, titre, genre, affiche FROM tmdb_catalogue_serie WHERE groupe = ?1 LIMIT 2")?;
    let mut l: Vec<Reconnue> =
        req.query_map([groupe], |r| Ok(Reconnue { tmdb: r.get(0)?, titre: r.get(1)?, genre: r.get(2)?, affiche: r.get(3)? }))?.collect::<Result<_, _>>()?;
    Ok(if l.len() == 1 && !groupe.ends_with('|') { l.pop() } else { None })
}

/// Une série à chercher : groupe, titre du nom, numéro connu, langue du nom, acteurs.
type AChercher = (String, String, Option<i64>, Option<String>, Vec<String>);

fn a_chercher(base: &Base, series: &[Serie]) -> Result<Vec<AChercher>, Erreur> {
    let mut req = base.cnx.prepare(
        "SELECT e.groupe, e.titre, r.tmdb, e.langue, (SELECT group_concat(g.acteurs) FROM serie g WHERE g.groupe = e.groupe)
         FROM serie e LEFT JOIN serie_reconnue r ON r.groupe = e.groupe
         WHERE e.source = ?1 AND e.series_id = ?2 AND e.groupe != '' AND coalesce(r.essai, 0) <= strftime('%s','now') - ?3",
    )?;
    let mut l: Vec<AChercher> = Vec::new();
    for s in series {
        let x = req
            .query_row(params![s.source, s.series_id, FRAICHEUR_S], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, acteurs(&r.get::<_, Option<String>>(4)?.unwrap_or_default())))
            })
            .optional()?;
        l.extend(x.filter(|x: &AChercher| !l.iter().any(|y| y.0 == x.0)));
    }
    Ok(l)
}

impl Coeur {
    /// Titre traduit, genre et affiche d'un numéro connu.
    async fn serie_traduite(&self, tmdb: i64, langue: &str, cle: &str) -> Result<Option<Reconnue>, Erreur> {
        Ok(lire(&json(&self.tmdb_en_reserve(&format!("tv/{tmdb}?language={}", encoder(langue)), cle).await?)?))
    }

    /// Cherche la série dans une langue ; à défaut, sans la parenthèse de son nom (« Where the Sun
    /// Rises (Gunesin Dogdugu Yer) »).
    async fn trouver_serie(&self, s: &AChercher, langue: &str, cle: &str) -> Result<Option<Reconnue>, Erreur> {
        if let Some(x) = self.trouver_titre(s, langue, cle).await? {
            return Ok(Some(x));
        }
        let court = s.1.split(" (").next().unwrap_or("");
        let (plie, suite) = (plier(court), s.0.split_once('|').map_or("", |x| x.1));
        if court.len() == s.1.len() || plie.is_empty() {
            return Ok(None);
        }
        self.trouver_titre(&(format!("{plie}|{suite}"), court.to_string(), s.2, s.3.clone(), s.4.clone()), langue, cle).await
    }

    /// Cherche `titre` dans une langue et départage les candidates par les acteurs.
    async fn trouver_titre(&self, s: &AChercher, langue: &str, cle: &str) -> Result<Option<Reconnue>, Erreur> {
        let chemin = format!("search/tv?query={}&language={}", encoder(&s.1), encoder(langue));
        let Some(r) = sans_introuvable(self.tmdb(&chemin, cle).await.map(Some))? else { return Ok(None) };
        let l = match choisir(&r, &s.0)? {
            Choix::Une(x) => return Ok(Some(x)),
            Choix::Hesite(l) if !s.4.is_empty() => l,
            Choix::Autres(l) => return self.par_autre_titre(s, l, cle).await,
            _ => return Ok(None),
        };
        let mut retenues = Vec::new();
        for x in l {
            let chemin = format!("tv/{}?append_to_response=aggregate_credits", x.tmdb);
            let fiche = sans_introuvable(self.tmdb(&chemin, cle).await.map(Some))?;
            if fiche.is_some_and(|f| acteur_commun(&f, &s.4).unwrap_or(false)) {
                retenues.push(x);
            }
        }
        Ok(if retenues.len() == 1 { retenues.pop() } else { None })
    }

    /// La seule candidate dont un autre titre est celui du fournisseur, avec un acteur commun. Sans
    /// distribution chez le fournisseur, l'année doit être exactement la même.
    async fn par_autre_titre(&self, s: &AChercher, candidates: Vec<(Reconnue, bool)>, cle: &str) -> Result<Option<Reconnue>, Erreur> {
        let mut parties = s.0.split('|');
        let titre = parties.next().unwrap_or("");
        let homonyme = parties.nth(1).is_some();
        let mut retenues = Vec::new();
        for (x, meme_annee) in candidates {
            if s.4.is_empty() && (!meme_annee || homonyme) {
                continue;
            }
            let chemin = format!("tv/{}?append_to_response=alternative_titles,translations,aggregate_credits", x.tmdb);
            let Some(f) = sans_introuvable(self.tmdb(&chemin, cle).await.map(Some))? else { continue };
            if porte_le_titre(&f, titre)? && (s.4.is_empty() || acteur_commun(&f, &s.4)?) {
                retenues.push(x);
            }
        }
        Ok(if retenues.len() == 1 { retenues.pop() } else { None })
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    /// Reconnaît les séries données qui ne l'ont pas encore été, ou dont les données TMDB vieillissent.
    /// Si le nombre rendu dépasse 0, les listes sont à relire (titres traduits, versions réunies).
    pub async fn reconnaitre_series(&self, series: Vec<Serie>, cle_tmdb: String, langue: String) -> Result<u32, Erreur> {
        let liste = a_chercher(&self.base.lock().unwrap(), &series)?;
        let court = langue.split('-').next().unwrap_or("").to_ascii_lowercase();
        let mut trouvees = 0;
        for s in liste {
            // Une téléréalité a souvent des versions nationales, que cette liste ne montre pas toutes.
            let locale = catalogue_local(&self.base.lock().unwrap(), &s.0)?.filter(|x| x.genre.as_deref() != Some("Téléréalité"));
            let trouvee = if let Some(tmdb) = s.2 {
                sans_introuvable(self.serie_traduite(tmdb, &langue, &cle_tmdb).await)?
            } else if locale.is_some() {
                locale
            } else if let Some(x) = self.trouver_serie(&s, &langue, &cle_tmdb).await? {
                Some(x)
            } else if let Some(l) = s.3.as_ref().map(|l| l.to_ascii_lowercase()).filter(|l| l.len() == 2 && *l != court) {
                // Titre écrit dans une autre langue (« DE - … ») : cherché dans celle-ci, puis traduit.
                match self.trouver_serie(&s, &l, &cle_tmdb).await? {
                    Some(x) => sans_introuvable(self.serie_traduite(x.tmdb, &langue, &cle_tmdb).await)?,
                    None => None,
                }
            } else {
                None
            };
            trouvees += u32::from(trouvee.is_some());
            enregistrer(&self.base.lock().unwrap(), &s.0, trouvee)?;
        }
        if trouvees > 0 {
            let mut base = self.base.lock().unwrap();
            let tx = base.cnx.transaction()?;
            rassembler(&tx)?;
            crate::suivi_series::suivre_identites(&tx)?;
            tx.commit()?;
        }
        Ok(trouvees)
    }

    /// Rattrapage en arrière-plan : les `limite` séries les plus récentes pas encore cherchées.
    pub async fn reconnaitre_suite_series(&self, limite: u32, cle_tmdb: String, langue: String) -> Result<u32, Erreur> {
        let series = {
            let base = Base::ouvrir(&self.chemin)?;
            let mut req = base.cnx.prepare(
                "SELECT e.source, e.series_id FROM serie e JOIN source s ON s.id = e.source AND s.active = 1 LEFT JOIN serie_reconnue r ON r.groupe = e.groupe
                 WHERE e.principal = 1 AND e.groupe != '' AND coalesce(r.essai, 0) <= strftime('%s','now') - ?2
                 ORDER BY e.modifiee_le IS NULL, e.modifiee_le DESC LIMIT ?1",
            )?;
            req.query_map(params![limite, FRAICHEUR_S], |r| Ok(Serie { source: r.get(0)?, series_id: r.get(1)?, ..Default::default() }))?.collect::<Result<Vec<_>, _>>()?
        };
        self.reconnaitre_series(series, cle_tmdb, langue).await
    }

    /// Avancement (le champ `films` compte ici les séries).
    pub fn etat_reconnaissance_series(&self) -> Result<EtatReconnaissance, Erreur> {
        Ok(Base::ouvrir(&self.chemin)?.cnx.query_row(
            "SELECT count(DISTINCT e.groupe), count(DISTINCT CASE WHEN r.groupe IS NOT NULL THEN e.groupe END), count(DISTINCT CASE WHEN r.tmdb IS NOT NULL THEN e.groupe END)
             FROM serie e JOIN source s ON s.id = e.source AND s.active = 1
             LEFT JOIN serie_reconnue r ON r.groupe = e.groupe AND r.essai > strftime('%s','now') - ?1 WHERE e.principal = 1 AND e.groupe != ''",
            [FRAICHEUR_S],
            |r| Ok(EtatReconnaissance { films: r.get(0)?, cherches: r.get(1)?, reconnus: r.get(2)? }),
        )?)
    }

    /// Fonds, logo du titre, résumé, acteurs et bandes-annonces, comme pour un film.
    pub async fn medias_serie(&self, tmdb: i64, cle_tmdb: String, langue: String) -> Result<MediasFilm, Erreur> {
        let court = langue.split('-').next().unwrap_or("fr").to_ascii_lowercase();
        lire_medias(&self.tmdb_en_reserve(&crate::saisons_tmdb::chemin_fiche(tmdb, &langue), &cle_tmdb).await?, &court)
    }
}

#[cfg(test)]
#[path = "reconnaissance_series_tests.rs"]
mod tests;
