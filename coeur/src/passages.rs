// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Résumé, intro et générique d'un épisode, d'après TheIntroDB (base collaborative, sans compte ni
//! clé). Le service ne reçoit que le numéro TMDB, la saison, l'épisode et la durée du fichier. Les
//! repères sont ceux d'un autre fichier : gardés seulement si les durées concordent, sinon rien.

use crate::Erreur;
use crate::api::Coeur;
use crate::notes_films::{en_reserve, garder_en_reserve};
use crate::xtream::json;
use serde_json::Value;
use std::time::Duration;

const RACINE: &str = "https://api.theintrodb.org/v4";
/// Écart accepté avec la durée des fichiers mesurés (logo de chaîne, fin rognée).
// Limite : écart fixe ; au-delà, un décalage au début rendrait les repères faux sans qu'on le voie.
const ECART_S: f64 = 10.0;
/// Film à 24 images par seconde accéléré à 25 pour la télévision européenne : 4 % plus court.
const ACCELERE: f64 = 23.976 / 25.0;
/// En dessous, le repère n'est qu'une marque « pas de résumé » (0 à 0).
const MINIMUM_S: f64 = 5.0;
/// Un générique de fin commence dans le dernier cinquième ; plus tôt, le repère est mal rangé.
const DEBUT_GENERIQUE: f64 = 0.8;

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum GenrePassage {
    Resume,
    Intro,
    Generique,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Passage {
    pub genre: GenrePassage,
    pub debut_s: u32,
    /// Absent : générique qui va jusqu'au bout du fichier.
    pub fin_s: Option<u32>,
}

/// Ce qui multiplie les repères pour les caler sur ce fichier ; `None` : pas le même montage.
fn echelle(duree: f64, mesuree: f64) -> Option<f64> {
    [1.0, ACCELERE, 1.0 / ACCELERE].into_iter().find(|k| (duree - mesuree * k).abs() <= ECART_S)
}

fn lire(reponse: &str, duree_s: u32) -> Result<Vec<Passage>, Erreur> {
    let v = json(reponse)?;
    let duree = f64::from(duree_s);
    let Some(k) = v["group_duration_ms"].as_f64().and_then(|m| echelle(duree, m / 1000.0)) else { return Ok(Vec::new()) };
    let mut l = Vec::new();
    for (nom, genre) in [("recap", GenrePassage::Resume), ("intro", GenrePassage::Intro), ("credits", GenrePassage::Generique)] {
        for r in v[nom].as_array().map(Vec::as_slice).unwrap_or_default() {
            let lu = |x: &Value| x.as_f64().map(|ms| ms * k / 1000.0);
            let debut = lu(&r["start_ms"]).unwrap_or(0.0).max(0.0);
            // Un générique qui s'arrête aux dernières secondes va jusqu'au bout.
            let fin = lu(&r["end_ms"]).filter(|&f| genre != GenrePassage::Generique || f < duree - ECART_S);
            let place = match genre {
                GenrePassage::Generique => debut >= duree * DEBUT_GENERIQUE,
                _ => fin.is_some_and(|f| f <= duree / 2.0),
            };
            if place && fin.unwrap_or(duree) - debut >= MINIMUM_S {
                l.push(Passage { genre, debut_s: debut.round() as u32, fin_s: fin.map(|f| f.round() as u32) });
            }
        }
    }
    l.sort_by_key(|p| p.debut_s);
    Ok(l)
}

/// Réponse du service, « {} » s'il ne connaît pas l'épisode.
async fn demander(client: &reqwest::Client, racine: &str, chemin: &str) -> Result<String, Erreur> {
    let reseau = |e: reqwest::Error| Erreur::Reseau(crate::reseau::en_clair(&e));
    let r = client.get(format!("{racine}/{chemin}")).timeout(Duration::from_secs(10)).send().await.map_err(reseau)?;
    match r.status().as_u16() {
        200 => r.text().await.map_err(reseau),
        404 => Ok("{}".into()),
        429 => Err(Erreur::LimiteAtteinte),
        s => Err(Erreur::Reseau(format!("réponse HTTP {s}"))),
    }
}

impl Coeur {
    async fn passages(&self, racine: &str, tmdb: i64, saison: u32, numero: u32, duree_s: u32) -> Result<Vec<Passage>, Erreur> {
        let voulu = self.base.lock().unwrap().reglage("passer_intro")?.as_deref() != Some("non");
        if !voulu || saison == 0 || duree_s == 0 {
            return Ok(Vec::new());
        }
        let chemin = format!("media?tmdb_id={tmdb}&season={saison}&episode={numero}&duration_ms={}&details=true", u64::from(duree_s) * 1000);
        let cle = format!("theintrodb/{chemin}");
        let gardee = en_reserve(&self.base.lock().unwrap(), &cle)?;
        if let Some(r) = gardee {
            return lire(&r, duree_s);
        }
        let r = demander(&self.client, racine, &chemin).await?;
        let l = lire(&r, duree_s)?; // réponse illisible : pas gardée
        garder_en_reserve(&self.base.lock().unwrap(), &cle, &r)?;
        Ok(l)
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    /// Passages que l'on peut sauter, dans l'ordre ; vide si le réglage est coupé, si l'épisode est
    /// inconnu ou si `duree_s` (celle du fichier ouvert) ne correspond pas. Gardés une semaine.
    pub async fn passages_episode(&self, tmdb: i64, saison: u32, numero: u32, duree_s: u32) -> Result<Vec<Passage>, Erreur> {
        self.passages(RACINE, tmdb, saison, numero, duree_s).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sous_titres::tests::serveur;

    fn dit(reponse: &str, duree: u32) -> Vec<(GenrePassage, u32, Option<u32>)> {
        lire(reponse, duree).unwrap().into_iter().map(|p| (p.genre, p.debut_s, p.fin_s)).collect()
    }

    /// Réponses réelles du service, relevées le 22 déc. 2026.
    const POLICIER: &str = r#"{"tvdb_id":81189,"type":"tv","season":1,"episode":2,"group_duration_ms":2901000,"intro":[{"start_ms":314499,"end_ms":331126,"confidence":0.85,"submission_count":31}],"credits":[{"start_ms":2848809,"end_ms":null,"confidence":0.7,"submission_count":20}]}"#;
    const DESSIN_ANIME: &str = r#"{"group_duration_ms":1421000,"intro":[{"start_ms":57850,"end_ms":146844}],"recap":[{"start_ms":0,"end_ms":0}],"credits":[{"start_ms":1290224,"end_ms":1380130}]}"#;

    #[test]
    fn reperes_cales_sur_le_fichier() {
        use GenrePassage::*;
        assert_eq!(dit(POLICIER, 2892), [(Intro, 314, Some(331)), (Generique, 2849, None)]);
        assert_eq!(dit(POLICIER, 2775), [(Intro, 302, Some(318)), (Generique, 2732, None)], "version accélérée à 25 images par seconde");
        assert!(dit(POLICIER, 2850).is_empty() && dit(POLICIER, 1400).is_empty(), "autre montage : rien plutôt que faux");
        assert_eq!(dit(DESSIN_ANIME, 1420), [(Intro, 58, Some(147)), (Generique, 1290, Some(1380))], "scène après le générique gardée, résumé vide écarté");
    }

    #[test]
    fn reperes_douteux_ecartes() {
        use GenrePassage::*;
        // Générique rangé au début (vu sur un dessin animé), intro sans fin, intro trop tardive.
        assert_eq!(dit(r#"{"group_duration_ms":1475000,"intro":[{"start_ms":null,"end_ms":110077}],"credits":[{"start_ms":0,"end_ms":124500}]}"#, 1475), [(Intro, 0, Some(110))]);
        assert!(dit(r#"{"group_duration_ms":1000000,"intro":[{"start_ms":10000,"end_ms":null},{"start_ms":700000,"end_ms":760000}]}"#, 1000).is_empty());
        // Générique qui finit aux dernières secondes, plusieurs résumés.
        assert_eq!(dit(r#"{"group_duration_ms":1000000,"credits":[{"start_ms":900000,"end_ms":995000}]}"#, 1000), [(Generique, 900, None)]);
        assert_eq!(dit(r#"{"group_duration_ms":1000000,"intro":[{"start_ms":60000,"end_ms":90000}],"recap":[{"start_ms":100000,"end_ms":120000},{"start_ms":0,"end_ms":50000}]}"#, 1000),
            [(Resume, 0, Some(50)), (Intro, 60, Some(90)), (Resume, 100, Some(120))]);
        // Durée mesurée absente : rien à vérifier, donc rien.
        assert!(dit(r#"{"intro":[{"start_ms":0,"end_ms":60000}]}"#, 1000).is_empty() && dit("{}", 1000).is_empty());
        assert!(lire("<html>", 1000).is_err());
    }

    #[tokio::test]
    async fn demande_une_seule_fois_et_respecte_le_reglage() {
        let d = std::env::temp_dir().join(format!("teloche-passages-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let c = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let (racine, demandes) = serveur(vec![(200, POLICIER.into()), (404, r#"{"error":"x"}"#.into()), (500, "{}".into())]);
        assert_eq!(c.passages(&racine, 1396, 1, 2, 2892).await.unwrap().len(), 2);
        assert_eq!(c.passages(&racine, 1396, 1, 2, 2892).await.unwrap().len(), 2, "gardé");
        assert!(c.passages(&racine, 1396, 1, 3, 2892).await.unwrap().is_empty(), "inconnu du service");
        assert!(c.passages(&racine, 1396, 1, 3, 2892).await.unwrap().is_empty());
        assert!(c.passages(&racine, 1396, 1, 4, 2892).await.is_err(), "panne : pas gardée");
        assert!(c.passages(&racine, 1396, 0, 1, 2892).await.unwrap().is_empty(), "épisode spécial : rien demandé");
        c.regler_passer_intro(false).unwrap();
        assert!(c.passages(&racine, 1396, 1, 2, 2892).await.unwrap().is_empty());
        let l = demandes.lock().unwrap();
        assert_eq!(l.len(), 3);
        assert!(l[0].starts_with("GET /media?tmdb_id=1396&season=1&episode=2&duration_ms=2892000&details=true "), "{}", l[0]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
