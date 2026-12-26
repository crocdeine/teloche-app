// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Sous-titres d'OpenSubtitles.com pour les films et les épisodes : recherche par numéro TMDB dans la langue choisie aux Réglages, téléchargement au geste
//! seulement, fichier gardé sur l'appareil. La clé de l'utilisateur vient du Trousseau, voyage en
//! en-tête, n'est ni stockée ni écrite dans une erreur.
//! Limite : sans compte (5 téléchargements par jour et par adresse) ; ajouter /login si ça ne suffit pas.

use crate::Erreur;
use crate::api::Coeur;
use crate::xtream::{entier, json, texte};
use std::path::Path;
use std::time::Duration;

const RACINE: &str = "https://api.opensubtitles.com/api/v1";
/// Exigé par le service : nom de l'app et version.
const AGENT: &str = "Teloche v1.0";
/// Un sous-titre de film pèse 50 à 200 Ko.
const TAILLE_MAX: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SousTitre {
    /// Numéro du fichier, à donner à `telecharger_sous_titre`.
    pub fichier: i64,
    pub langue: String,
    /// Version visée (« Breaking.Bad.S01E01.1080p.BluRay ») : la plus proche du flux est la mieux calée.
    pub version: String,
    pub telechargements: u32,
    pub malentendants: bool,
    /// Traduit par une machine : à signaler.
    pub automatique: bool,
}

#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct SousTitreRecu {
    /// Fichier .srt sur l'appareil ; absent : plus de téléchargement possible pour l'instant.
    pub chemin: Option<String>,
    /// Téléchargements restants, si le service l'a dit.
    pub restants: Option<u32>,
    /// Quand le compte repart, « 2026-12-23T00:00:00.000Z ».
    pub retour: Option<String>,
}

/// Réponse de `/subtitles` : traductions humaines d'abord, puis les plus téléchargées. Un
/// sous-titre en plusieurs fichiers (vieux films sur deux CD) est écarté.
fn lire_recherche(reponse: &str) -> Result<Vec<SousTitre>, Erreur> {
    let v = json(reponse)?;
    let liste = v["data"].as_array().ok_or_else(|| Erreur::ReponseInvalide("liste de sous-titres absente".into()))?;
    let mut l: Vec<SousTitre> = liste
        .iter()
        .filter_map(|x| {
            let a = &x["attributes"];
            let [f] = a["files"].as_array()?.as_slice() else { return None };
            let vrai = |c: &str| a[c].as_bool() == Some(true);
            Some(SousTitre {
                fichier: entier(&f["file_id"])?,
                langue: texte(&a["language"])?,
                version: texte(&a["release"]).or_else(|| texte(&f["file_name"])).unwrap_or_default(),
                telechargements: entier(&a["download_count"]).and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
                malentendants: vrai("hearing_impaired"),
                automatique: vrai("ai_translated") || vrai("machine_translated"),
            })
        })
        .collect();
    l.sort_by_key(|s| (s.automatique, std::cmp::Reverse(s.telechargements)));
    Ok(l)
}

/// Un fichier .srt lisible (« 00:00:01,000 --> 00:00:03,000 »), pas une page d'erreur.
fn verifier(octets: &[u8]) -> Result<(), Erreur> {
    if octets.len() > TAILLE_MAX {
        return Err(Erreur::ReponseInvalide("fichier de sous-titres trop gros".into()));
    }
    if !octets.windows(3).any(|w| w == b"-->") {
        return Err(Erreur::ReponseInvalide("fichier de sous-titres illisible".into()));
    }
    Ok(())
}

/// Statut et corps ; clé refusée (401, 403) et « trop de requêtes » (429) à part.
async fn demander(requete: reqwest::RequestBuilder, cle: &str) -> Result<(u16, String), Erreur> {
    let masque = |e: reqwest::Error| Erreur::Reseau(crate::reseau::en_clair(&e));
    let r = requete.header("Api-Key", cle.trim()).header("User-Agent", AGENT).header("Accept", "application/json").timeout(Duration::from_secs(30)).send().await.map_err(masque)?;
    match r.status().as_u16() {
        401 | 403 => Err(Erreur::IdentifiantsRefuses),
        429 => Err(Erreur::LimiteAtteinte),
        s @ (200 | 406) => Ok((s, r.text().await.map_err(masque)?)),
        s => Err(Erreur::Reseau(format!("réponse HTTP {s}"))),
    }
}

async fn chercher(client: &reqwest::Client, racine: &str, tmdb: i64, episode: Option<(u32, u32)>, langue: &str, cle: &str) -> Result<Vec<SousTitre>, Erreur> {
    // Paramètres dans l'ordre alphabétique et en minuscules : le service redirige sinon.
    let langue = crate::masque::encoder(&langue.to_ascii_lowercase());
    let adresse = match episode {
        Some((saison, numero)) => format!("{racine}/subtitles?episode_number={numero}&languages={langue}&parent_tmdb_id={tmdb}&season_number={saison}"),
        None => format!("{racine}/subtitles?languages={langue}&tmdb_id={tmdb}&type=movie"),
    };
    lire_recherche(&demander(client.get(adresse), cle).await?.1)
}

async fn telecharger(client: &reqwest::Client, racine: &str, fichier: i64, cle: &str, dossier: &Path) -> Result<SousTitreRecu, Erreur> {
    let chemin = dossier.join(format!("opensubtitles-{fichier}.srt"));
    let local = Some(chemin.to_string_lossy().into_owned());
    if chemin.is_file() {
        return Ok(SousTitreRecu { chemin: local, ..Default::default() }); // déjà reçu : ne compte pas
    }
    let corps = serde_json::json!({ "file_id": fichier, "sub_format": "srt" }).to_string();
    let (statut, t) = demander(client.post(format!("{racine}/download")).header("Content-Type", "application/json").body(corps), cle).await?;
    let v = json(&t)?;
    let recu = SousTitreRecu { chemin: None, restants: entier(&v["remaining"]).map(|n| u32::try_from(n).unwrap_or(0)), retour: texte(&v["reset_time_utc"]) };
    if statut == 406 {
        return Ok(SousTitreRecu { restants: Some(0), ..recu });
    }
    // Le lien donné mène à un autre serveur : la clé n'y va pas, et jamais en clair.
    let protocole = racine.split_inclusive("://").next().unwrap_or("https://");
    let lien = texte(&v["link"]).filter(|l| l.starts_with(protocole)).ok_or_else(|| Erreur::ReponseInvalide("lien de sous-titres absent".into()))?;
    let octets = crate::reseau::telecharger(client, &lien, Some(AGENT), "", "").await?;
    verifier(&octets)?;
    let disque = |e: std::io::Error| Erreur::Reseau(format!("écriture des sous-titres impossible (disque plein ?) : {}", e.kind()));
    std::fs::create_dir_all(dossier).map_err(disque)?;
    // Écrit à côté puis renommé : une coupure ne laisse pas de fichier tronqué pris pour bon.
    let partiel = chemin.with_extension("partiel");
    std::fs::write(&partiel, &octets).and_then(|()| std::fs::rename(&partiel, &chemin)).map_err(disque)?;
    Ok(SousTitreRecu { chemin: local, ..recu })
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    /// Sous-titres d'un film (`tmdb` du film) dans `langue` (« fr », « pt-br »). Recherche illimitée.
    pub async fn sous_titres_film(&self, tmdb: i64, langue: String, cle: String) -> Result<Vec<SousTitre>, Erreur> {
        chercher(&self.client, RACINE, tmdb, None, &langue, &cle).await
    }

    /// Sous-titres d'un épisode (`tmdb` de la série).
    pub async fn sous_titres_episode(&self, tmdb: i64, saison: u32, numero: u32, langue: String, cle: String) -> Result<Vec<SousTitre>, Erreur> {
        chercher(&self.client, RACINE, tmdb, Some((saison, numero)), &langue, &cle).await
    }

    /// Télécharge un sous-titre dans `dossier`, ou le reprend s'il y est déjà. Jamais appelé sans un geste.
    pub async fn telecharger_sous_titre(&self, fichier: i64, cle: String, dossier: String) -> Result<SousTitreRecu, Erreur> {
        telecharger(&self.client, RACINE, fichier, &cle, Path::new(&dossier)).await
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};

    const LISTE: &str = r#"{"data":[
        {"attributes":{"language":"fr","release":"Machine","download_count":9000,"ai_translated":true,"files":[{"file_id":1}]}},
        {"attributes":{"language":"fr","release":"BluRay","download_count":50,"hearing_impaired":true,"files":[{"file_id":2,"file_name":"x"}]}},
        {"attributes":{"language":"fr","release":null,"download_count":80,"files":[{"file_id":3,"file_name":"WEB"}]}},
        {"attributes":{"language":"fr","release":"2CD","files":[{"file_id":4},{"file_id":5}]}},
        {"attributes":{"language":"fr","files":[]}}]}"#;
    const SRT: &str = "1\n00:00:01,000 --> 00:00:03,000\nBonjour\n";

    /// Petit serveur local : une réponse par connexion, dans l'ordre ; note les demandes reçues.
    pub(crate) fn serveur(reponses: Vec<(u16, String)>) -> (String, Arc<Mutex<Vec<String>>>) {
        let s = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let racine = format!("http://{}", s.local_addr().unwrap());
        let (demandes, copie, base) = (Arc::new(Mutex::new(Vec::new())), racine.clone(), racine.clone());
        let notes = demandes.clone();
        std::thread::spawn(move || {
            for (statut, corps) in reponses {
                let (mut c, _) = s.accept().unwrap();
                let mut lu = [0; 8192];
                let n = c.read(&mut lu).unwrap();
                notes.lock().unwrap().push(String::from_utf8_lossy(&lu[..n]).into_owned());
                let corps = corps.replace("RACINE", &base);
                write!(c, "HTTP/1.1 {statut} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corps}", corps.len()).unwrap();
            }
        });
        (copie, demandes)
    }

    #[test]
    fn liste_triee_et_doutes_ecartes() {
        let l = lire_recherche(LISTE).unwrap();
        assert_eq!(l.iter().map(|s| (s.fichier, s.version.as_str(), s.malentendants, s.automatique)).collect::<Vec<_>>(), [(3, "WEB", false, false), (2, "BluRay", true, false), (1, "Machine", false, true)]);
        assert!(lire_recherche(r#"{"data":[]}"#).unwrap().is_empty());
        assert!(lire_recherche("{}").is_err() && lire_recherche("<html>").is_err());
        assert!(verifier(SRT.as_bytes()).is_ok() && verifier(b"<html>").is_err() && verifier(&SRT.repeat(60_000).into_bytes()).is_err());
    }

    #[tokio::test]
    async fn recherche_puis_telechargement_garde() {
        let (racine, demandes) = serveur(vec![(200, LISTE.into()), (200, r#"{"link":"RACINE/f.srt","remaining":4,"reset_time_utc":"2026-12-23T00:00:00.000Z"}"#.into()), (200, SRT.into())]);
        let d = std::env::temp_dir().join(format!("teloche-st-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let c = reqwest::Client::new();
        assert_eq!(chercher(&c, &racine, 1396, Some((2, 4)), "FR", "secrete").await.unwrap().len(), 3);
        let r = telecharger(&c, &racine, 3, "secrete", &d).await.unwrap();
        assert_eq!((r.restants, r.retour.as_deref()), (Some(4), Some("2026-12-23T00:00:00.000Z")));
        assert_eq!(std::fs::read_to_string(r.chemin.as_ref().unwrap()).unwrap(), SRT);
        // Le serveur ne répond plus : le fichier gardé suffit.
        assert_eq!(telecharger(&c, &racine, 3, "secrete", &d).await.unwrap(), SousTitreRecu { chemin: r.chemin, ..Default::default() });
        let l = demandes.lock().unwrap().iter().map(|x| x.to_lowercase()).collect::<Vec<_>>();
        assert!(l[0].starts_with("get /subtitles?episode_number=4&languages=fr&parent_tmdb_id=1396&season_number=2 "), "{}", l[0]);
        assert!(l[0].contains("api-key: secrete") && l[0].contains("user-agent: teloche v1.0"));
        assert!(!l[2].contains("secrete"), "la clé ne suit pas le lien");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[tokio::test]
    async fn cle_refusee_quota_et_fichier_illisible() {
        let (racine, _) = serveur(vec![(401, "{}".into()), (406, r#"{"remaining":-1,"reset_time_utc":"demain"}"#.into()), (200, r#"{"link":"RACINE/f"}"#.into()), (200, "<html>".into()), (200, r#"{"link":"ftp://x"}"#.into())]);
        let c = reqwest::Client::new();
        let d = std::env::temp_dir().join(format!("teloche-st-non-{}", std::process::id()));
        assert!(matches!(chercher(&c, &racine, 1, None, "fr", "secrete").await, Err(Erreur::IdentifiantsRefuses)));
        assert_eq!(telecharger(&c, &racine, 1, "secrete", &d).await.unwrap(), SousTitreRecu { chemin: None, restants: Some(0), retour: Some("demain".into()) });
        assert!(matches!(telecharger(&c, &racine, 1, "secrete", &d).await, Err(Erreur::ReponseInvalide(_))));
        assert!(!d.exists(), "rien d'écrit");
        assert!(telecharger(&c, &racine, 1, "secrete", &d).await.is_err(), "lien douteux");
        // Serveur injoignable.
        let e = chercher(&c, "http://127.0.0.1:9", 1, None, "fr", "secrete").await.unwrap_err();
        assert!(!e.to_string().contains("secrete"), "{e}");
    }
}
