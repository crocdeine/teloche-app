// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Lecture des réponses Xtream Codes. Les serveurs renvoient
//! les nombres tantôt en texte, tantôt en nombre : on accepte les deux.

use crate::Erreur;
use crate::masque::encoder;
use serde_json::Value;

#[derive(Debug, PartialEq)]
pub struct CompteXtream {
    pub actif: bool,
    /// Expiration en secondes Unix ; `None` si illimité.
    pub expiration: Option<i64>,
    pub max_connexions: Option<u32>,
    /// Connexions ouvertes chez le fournisseur au moment de la demande.
    pub connexions_actives: Option<u32>,
    /// Statut annoncé (« Active », « Expired », « Banned »…).
    pub statut: Option<String>,
    pub essai: bool,
    /// Fuseau horaire du serveur (`server_info.timezone`), pour les adresses de rattrapage.
    pub fuseau: Option<String>,
    /// `ts` et/ou `m3u8`, dans cet ordre ; `ts` seul si rien n'est annoncé.
    pub formats: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub struct FluxXtream {
    pub stream_id: i64,
    pub nom: String,
    pub categorie_id: Option<String>,
    pub epg_channel_id: Option<String>,
    pub logo: Option<String>,
    /// Rattrapage : jours d'archives que le fournisseur garde (`tv_archive` = 1), sinon `None`.
    pub archive_jours: Option<u32>,
}

pub(crate) fn json(texte: &str) -> Result<Value, Erreur> {
    serde_json::from_str(texte).map_err(|e| Erreur::ReponseInvalide(e.to_string()))
}

pub(crate) fn entier(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

pub(crate) fn texte(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Lit la réponse de `player_api.php` (sans action).
pub fn lire_compte(reponse: &str) -> Result<CompteXtream, Erreur> {
    let v = json(reponse)?;
    let u = &v["user_info"];
    if !u.is_object() {
        return Err(Erreur::ReponseInvalide("user_info absent".into()));
    }
    if entier(&u["auth"]) != Some(1) {
        return Err(Erreur::IdentifiantsRefuses);
    }
    let annonces: Vec<String> = u["allowed_output_formats"]
        .as_array()
        .map(|a| a.iter().filter_map(texte).collect())
        .unwrap_or_default();
    let mut formats: Vec<String> =
        ["ts", "m3u8"].iter().filter(|f| annonces.iter().any(|a| a == *f)).map(|f| f.to_string()).collect();
    if formats.is_empty() {
        formats.push("ts".into());
    }
    Ok(CompteXtream {
        actif: texte(&u["status"]).is_some_and(|s| s.eq_ignore_ascii_case("active")),
        expiration: entier(&u["exp_date"]),
        max_connexions: entier(&u["max_connections"]).and_then(|n| u32::try_from(n).ok()).filter(|&n| n > 0),
        connexions_actives: entier(&u["active_cons"]).and_then(|n| u32::try_from(n).ok()),
        statut: texte(&u["status"]).map(|s| s.chars().take(40).collect()),
        essai: entier(&u["is_trial"]) == Some(1),
        fuseau: texte(&v["server_info"]["timezone"]).filter(|f| f.len() <= 64),
        formats,
    })
}

/// Lit `get_live_streams`. Une entrée sans `stream_id` est ignorée.
pub fn lire_flux(reponse: &str) -> Result<Vec<FluxXtream>, Erreur> {
    let v = json(reponse)?;
    let liste = v.as_array().ok_or_else(|| Erreur::ReponseInvalide("liste de flux attendue".into()))?;
    Ok(liste
        .iter()
        .filter_map(|f| {
            Some(FluxXtream {
                stream_id: entier(&f["stream_id"])?,
                nom: texte(&f["name"]).unwrap_or_default(),
                categorie_id: texte(&f["category_id"]),
                epg_channel_id: texte(&f["epg_channel_id"]),
                logo: texte(&f["stream_icon"]),
                archive_jours: (entier(&f["tv_archive"]) == Some(1))
                    .then(|| entier(&f["tv_archive_duration"]).and_then(|j| u32::try_from(j).ok()).filter(|&j| j > 0))
                    .flatten(),
            })
        })
        .collect())
}

/// Lit `get_live_categories` : paires (identifiant, nom).
pub fn lire_categories(reponse: &str) -> Result<Vec<(String, String)>, Erreur> {
    let v = json(reponse)?;
    let liste = v.as_array().ok_or_else(|| Erreur::ReponseInvalide("liste de catégories attendue".into()))?;
    Ok(liste
        .iter()
        .filter_map(|c| Some((texte(&c["category_id"])?, texte(&c["category_name"]).unwrap_or_default())))
        .collect())
}

/// `{serveur}/player_api.php?username=…&password=…[&action=…]`.
pub fn adresse_api(serveur: &str, utilisateur: &str, mot_de_passe: &str, action: Option<&str>) -> String {
    let mut a = format!(
        "{}/player_api.php?username={}&password={}",
        serveur.trim_end_matches('/'),
        encoder(utilisateur),
        encoder(mot_de_passe)
    );
    if let Some(action) = action {
        a.push_str("&action=");
        a.push_str(action);
    }
    a
}

/// `{serveur}/live/{utilisateur}/{mot_de_passe}/{stream_id}.{format}`.
/// Adresse d'un programme passé (rattrapage, voir `rattrapage.rs`).
pub fn adresse_rattrapage(serveur: &str, utilisateur: &str, mot_de_passe: &str, minutes: u32, debut: &str, stream_id: i64) -> String {
    format!(
        "{}/timeshift/{}/{}/{minutes}/{debut}/{stream_id}.ts",
        serveur.trim_end_matches('/'),
        encoder(utilisateur),
        encoder(mot_de_passe)
    )
}

pub fn adresse_flux(serveur: &str, utilisateur: &str, mot_de_passe: &str, stream_id: i64, format: &str) -> String {
    format!(
        "{}/live/{}/{}/{stream_id}.{format}",
        serveur.trim_end_matches('/'),
        encoder(utilisateur),
        encoder(mot_de_passe)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compte_avec_nombres_en_texte() {
        let c = lire_compte(
            r#"{"user_info":{"auth":1,"status":"Active","exp_date":"1767225600","max_connections":"2",
               "active_cons":"0","allowed_output_formats":["m3u8","ts","rtmp"]},"server_info":{}}"#,
        )
        .unwrap();
        assert_eq!(
            c,
            CompteXtream {
                actif: true,
                expiration: Some(1767225600),
                max_connexions: Some(2),
                connexions_actives: Some(0),
                statut: Some("Active".into()),
                essai: false,
                fuseau: None,
                formats: vec!["ts".into(), "m3u8".into()]
            }
        );
    }

    #[test]
    fn compte_avec_nombres_et_valeurs_absentes() {
        let c = lire_compte(r#"{"user_info":{"auth":"1","status":"Expired","exp_date":null,"max_connections":1}}"#)
            .unwrap();
        assert_eq!((c.actif, c.expiration, c.max_connexions), (false, None, Some(1)));
        assert_eq!(c.formats, ["ts"]);
    }

    #[test]
    fn identifiants_refuses() {
        assert_eq!(lire_compte(r#"{"user_info":{"auth":0}}"#), Err(Erreur::IdentifiantsRefuses));
        assert!(matches!(lire_compte("<html>"), Err(Erreur::ReponseInvalide(_))));
    }

    #[test]
    fn flux_et_categories() {
        let f = lire_flux(
            r#"[{"num":1,"name":"TF1 HD","stream_id":"12","category_id":5,"epg_channel_id":"tf1.fr","stream_icon":""},
                {"name":"sans identifiant"}]"#,
        )
        .unwrap();
        assert_eq!(
            f,
            [FluxXtream {
                stream_id: 12,
                nom: "TF1 HD".into(),
                categorie_id: Some("5".into()),
                epg_channel_id: Some("tf1.fr".into()),
                logo: None,
                archive_jours: None
            }]
        );
        assert_eq!(
            lire_categories(r#"[{"category_id":"5","category_name":"France"}]"#).unwrap(),
            [("5".to_string(), "France".to_string())]
        );
    }

    #[test]
    fn adresses() {
        assert_eq!(adresse_flux("http://h:80/", "u", "p&q", 12, "m3u8"), "http://h:80/live/u/p%26q/12.m3u8");
        assert_eq!(
            adresse_api("http://h", "u", "p", Some("get_live_streams")),
            "http://h/player_api.php?username=u&password=p&action=get_live_streams"
        );
    }
}
