// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Ce que TMDB dit d'un film pour une fiche vivante : fonds,
//! logo du titre, résumé traduit, acteurs, bandes-annonces. Une seule requête par film et par
//! langue, gardée une semaine (`tmdb_reserve`). Les images restent chez TMDB (adresses seulement).

use crate::Erreur;
use crate::api::Coeur;
use crate::xtream::json;
use serde_json::Value;

const IMAGES: &str = "https://image.tmdb.org/t/p/";

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Acteur {
    pub nom: String,
    pub role: Option<String>,
    pub photo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BandeAnnonce {
    pub nom: String,
    /// Identifiant YouTube : `https://www.youtube.com/watch?v=…`.
    pub youtube: String,
}

#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct MediasFilm {
    pub titre: Option<String>,
    pub resume: Option<String>,
    pub slogan: Option<String>,
    /// Fonds sans texte, du mieux noté au moins bien (1280 px).
    pub fonds: Vec<String>,
    /// Logo du titre (image détourée), dans la langue de l'app sinon en anglais.
    pub logo: Option<String>,
    pub affiche: Option<String>,
    /// Dix premiers rôles.
    pub acteurs: Vec<Acteur>,
    /// Bandes-annonces YouTube, dans la langue de l'app d'abord.
    pub bandes_annonces: Vec<BandeAnnonce>,
    /// Langue d'origine (`original_language`, « ta ») et pays d'origine (`origin_country`, puis
    /// `production_countries`) : tranchent la langue des versions d'un rayon à plusieurs langues.
    pub langue_originale: Option<String>,
    pub pays: Vec<String>,
}

fn texte(v: &Value) -> Option<String> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

fn image(v: &Value, taille: &str) -> Option<String> {
    texte(v).map(|c| format!("{IMAGES}{taille}{c}"))
}

/// Réponse de `/movie/{id}?append_to_response=images,videos,credits`, ou de `/tv/{id}` avec
/// `aggregate_credits` (distribution de toutes les saisons) ; `langue` : « fr » de « fr-FR ».
pub fn lire_medias(reponse: &str, langue: &str) -> Result<MediasFilm, Erreur> {
    let v = json(reponse)?;
    let liste = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let mut logos = liste(&v["images"]["logos"]);
    // Langue de l'app d'abord, puis anglais ; l'ordre de TMDB (note) départage.
    logos.sort_by_key(|l| match l["iso_639_1"].as_str() {
        Some(x) if x == langue => 0,
        Some("en") => 1,
        _ => 2,
    });
    let mut videos: Vec<Value> = liste(&v["videos"]["results"])
        .into_iter()
        .filter(|x| x["site"] == "YouTube" && matches!(x["type"].as_str(), Some("Trailer" | "Teaser")))
        .collect();
    videos.sort_by_key(|x| (x["iso_639_1"].as_str() != Some(langue), x["type"] != "Trailer"));
    let mut pays: Vec<String> = liste(&v["origin_country"]).iter().filter_map(texte).collect();
    pays.extend(liste(&v["production_countries"]).iter().filter_map(|p| texte(&p["iso_3166_1"])));
    Ok(MediasFilm {
        langue_originale: texte(&v["original_language"]),
        pays,
        titre: texte(&v["title"]).or_else(|| texte(&v["name"])),
        resume: texte(&v["overview"]),
        slogan: texte(&v["tagline"]),
        fonds: liste(&v["images"]["backdrops"])
            .iter()
            .filter(|b| b["iso_639_1"].is_null())
            .chain(liste(&v["images"]["backdrops"]).iter().filter(|b| !b["iso_639_1"].is_null()))
            .filter_map(|b| image(&b["file_path"], "w1280"))
            .chain(image(&v["backdrop_path"], "w1280"))
            .fold(Vec::new(), |mut l, x| {
                if !l.contains(&x) && l.len() < 8 {
                    l.push(x);
                }
                l
            }),
        logo: logos.first().and_then(|l| image(&l["file_path"], "w500")),
        affiche: image(&v["poster_path"], "w500"),
        acteurs: liste(&v["credits"]["cast"])
            .iter()
            .chain(&liste(&v["aggregate_credits"]["cast"]))
            .take(10)
            .filter_map(|a| Some(Acteur { nom: texte(&a["name"])?, role: texte(&a["character"]).or_else(|| texte(&a["roles"][0]["character"])), photo: image(&a["profile_path"], "w185") }))
            .collect(),
        bandes_annonces: videos
            .iter()
            .filter_map(|x| Some(BandeAnnonce { nom: texte(&x["name"])?, youtube: texte(&x["key"])? }))
            .collect(),
    })
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    /// Fonds, logo du titre, résumé, acteurs et bandes-annonces d'un film, dans `langue` (« fr-FR »).
    /// Une requête TMDB par film et par langue, gardée une semaine.
    pub async fn medias_film(&self, tmdb: i64, cle_tmdb: String, langue: String) -> Result<MediasFilm, Erreur> {
        let court = langue.split('-').next().unwrap_or("en").to_string();
        let chemin = format!(
            "movie/{tmdb}?language={}&append_to_response=images,videos,credits&include_image_language={court},en,null&include_video_language={court},en",
            crate::masque::encoder(&langue)
        );
        lire_medias(&self.tmdb_en_reserve(&chemin, &cle_tmdb).await?, &court)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fiche_tmdb_lue() {
        let r = r#"{"original_language":"en","origin_country":["US"],"production_countries":[{"iso_3166_1":"AU"}],"title":"Matrix","overview":"Un pirate…","tagline":"","poster_path":"/p.jpg","backdrop_path":"/b0.jpg",
            "images":{"backdrops":[{"file_path":"/b1.jpg","iso_639_1":"en"},{"file_path":"/b2.jpg","iso_639_1":null}],
                      "logos":[{"file_path":"/en.png","iso_639_1":"en"},{"file_path":"/fr.png","iso_639_1":"fr"}]},
            "videos":{"results":[{"name":"Teaser","key":"t","site":"YouTube","type":"Teaser","iso_639_1":"fr"},
                                 {"name":"Trailer EN","key":"e","site":"YouTube","type":"Trailer","iso_639_1":"en"},
                                 {"name":"Making of","key":"m","site":"YouTube","type":"Featurette","iso_639_1":"fr"},
                                 {"name":"Bande-annonce","key":"f","site":"YouTube","type":"Trailer","iso_639_1":"fr"}]},
            "credits":{"cast":[{"name":"Keanu Reeves","character":"Neo","profile_path":"/k.jpg"},{"name":"","character":"x"}]}}"#;
        let m = lire_medias(r, "fr").unwrap();
        assert_eq!(m.slogan, None, "texte vide ignoré");
        assert_eq!((m.langue_originale.as_deref(), m.pays.clone()), (Some("en"), vec!["US".to_string(), "AU".to_string()]));
        assert_eq!(m.fonds, ["https://image.tmdb.org/t/p/w1280/b2.jpg", "https://image.tmdb.org/t/p/w1280/b1.jpg", "https://image.tmdb.org/t/p/w1280/b0.jpg"], "fonds sans texte d'abord");
        assert_eq!(m.logo.as_deref(), Some("https://image.tmdb.org/t/p/w500/fr.png"), "logo français d'abord");
        assert_eq!(m.bandes_annonces.iter().map(|b| b.youtube.as_str()).collect::<Vec<_>>(), ["f", "t", "e"], "français, bande-annonce avant teaser, pas de making of");
        assert_eq!(m.acteurs, [Acteur { nom: "Keanu Reeves".into(), role: Some("Neo".into()), photo: Some("https://image.tmdb.org/t/p/w185/k.jpg".into()) }]);
    }
}
