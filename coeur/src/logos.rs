// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{Erreur, api::Coeur, catalogue::lisible_de};

#[derive(uniffi::Record)]
pub struct PisteLogo {
    pub adresse: String,
    pub priorite: i64,
    pub revision: String,
}

pub(crate) fn valide(id: &str, choix: &str) -> bool {
    !id.is_empty() && id.len() <= 512 &&
        (choix == "pack" || (choix.len() == 64 && choix.bytes().all(|c| c.is_ascii_hexdigit())))
}

#[uniffi::export]
impl Coeur {
    pub fn pistes_logo(&self, chaine: String) -> Result<Vec<PisteLogo>, Erreur> {
        let base = self.base.lock().unwrap();
        let mut req = base.cnx.prepare(&format!(
            "SELECT v.logo, MIN(s.priorite), COALESCE(MAX(s.derniere_actualisation), ''), v.source
             FROM variante v JOIN source s ON s.id = v.source
             WHERE {} AND v.logo IS NOT NULL AND v.logo <> '' GROUP BY v.logo ORDER BY 2, 1", lisible_de("?1")
        ))?;
        let lignes = req.query_map([chaine], |r| Ok((r.get(3)?, PisteLogo {
            adresse: r.get(0)?, priorite: r.get(1)?, revision: r.get(2)?,
        })))?;
        let mut pistes = Vec::new();
        for ligne in lignes {
            let (source, mut piste) = ligne?;
            if let Ok(url) = base.adresse_locale(source, b"logo", piste.adresse) {
                piste.adresse = url;
                pistes.push(piste);
            }
        }
        // Deux chiffrés distincts peuvent désigner le même logo.
        pistes.sort_by(|a, b| (a.priorite, &a.adresse).cmp(&(b.priorite, &b.adresse)));
        let mut vues = std::collections::HashSet::new();
        pistes.retain(|p| vues.insert(p.adresse.clone()));
        Ok(pistes)
    }

    /// Une adresse commune à plusieurs formats ou chaînes ne compte qu’une fois.
    pub fn adresses_logos(&self, source: i64) -> Result<Vec<String>, Erreur> {
        let base = self.base.lock().unwrap();
        let mut req = base.cnx.prepare(
            "SELECT DISTINCT logo FROM variante WHERE source = ?1 AND absences = 0
             AND logo IS NOT NULL AND logo <> '' AND (rubrique IS NOT NULL
             OR (chaine IS NOT NULL AND statut IN ('auto', 'manuel')))"
        )?;
        let mut urls = Vec::new();
        for adresse in req.query_map([source], |r| r.get(0))? {
            urls.push(base.adresse_locale(source, b"logo", adresse?)?);
        }
        urls.sort_unstable();
        urls.dedup();
        Ok(urls)
    }

    pub fn choix_logos(&self) -> Result<std::collections::HashMap<String, String>, Erreur> {
        let base = self.base.lock().unwrap();
        let mut req = base.cnx.prepare("SELECT substr(cle, 6), valeur FROM reglage WHERE cle GLOB 'logo:*'")?;
        Ok(req.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
    }

    pub fn choisir_logo(&self, chaine: String, choix: Option<String>) -> Result<(), Erreur> {
        let base = self.base.lock().unwrap();
        let cle = format!("logo:{chaine}");
        match choix {
            Some(valeur) if valide(&chaine, &valeur) => base.definir_reglage(&cle, &valeur)?,
            Some(_) => return Err(Erreur::ReponseInvalide("Choix de logo invalide".into())),
            None => { base.cnx.execute("DELETE FROM reglage WHERE cle = ?1", [cle])?; }
        }
        Ok(())
    }
}

/// Une réponse sans image représente uniquement un HTTP 304. Les erreurs donnent None.
#[derive(uniffi::Record)]
pub struct ReponseLogo {
    pub image: Option<Vec<u8>>,
    pub etiquette: Option<String>,
    pub modification: Option<String>,
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    pub async fn image_logo(&self, adresse: String, etiquette: Option<String>, modification: Option<String>) -> Option<ReponseLogo> {
        obtenir(&self.client, adresse, etiquette, modification).await
    }
}

/// Images publiques uniquement. Aucune adresse dans les erreurs ou la sauvegarde.
async fn obtenir(client: &reqwest::Client, adresse: String, etiquette: Option<String>, modification: Option<String>) -> Option<ReponseLogo> {
    use reqwest::{StatusCode, header};
    let url = reqwest::Url::parse(&adresse).ok()?;
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty()
        || url.password().is_some() || adresse.contains("{utilisateur}") || adresse.contains("{mot_de_passe}") {
        return None;
    }
    let conditionnelle = etiquette.is_some() || modification.is_some();
    let mut demande = client.get(url).timeout(std::time::Duration::from_secs(8));
    if let Some(tag) = etiquette {
        demande = demande.header(header::IF_NONE_MATCH, tag);
    }
    if let Some(date) = modification {
        demande = demande.header(header::IF_MODIFIED_SINCE, date);
    }
    let mut reponse = demande.send().await.ok()?;
    let lire = |cle: header::HeaderName| {
        let valeur = reponse.headers().get(cle)?.to_str().ok()?;
        (!valeur.is_empty() && valeur.len() <= 2048).then(|| valeur.to_owned())
    };
    let mut resultat = ReponseLogo {
        image: None,
        etiquette: lire(header::ETAG),
        modification: lire(header::LAST_MODIFIED),
    };
    match reponse.status() {
        StatusCode::NOT_MODIFIED if conditionnelle => return Some(resultat),
        StatusCode::OK => (),
        _ => return None,
    }
    let mut image = Vec::new();
    while let Some(bloc) = reponse.chunk().await.ok()? {
        if image.len() + bloc.len() > 4 * 1024 * 1024 { return None; }
        image.extend_from_slice(&bloc);
    }
    resultat.image = Some(image);
    Some(resultat)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    #[tokio::test]
    async fn validation_http_logo() {
        let serveur = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let adresse = format!("http://{}/image", serveur.local_addr().unwrap());
        let simulation = std::thread::spawn(move || {
            let (mut client, _) = serveur.accept().unwrap();
            let lignes = BufReader::new(&client).lines().map(Result::unwrap)
                .take_while(|l| !l.is_empty()).collect::<Vec<_>>().join("\n").to_lowercase();
            client.write_all(b"HTTP/1.1 304 Not Modified\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n").unwrap();
            lignes
        });
        let reponse = obtenir(&crate::reseau::client(), adresse, Some("\"v1\"".into()),
                              Some("Wed, 16 Dec 2026 10:00:00 GMT".into())).await.unwrap();
        let lignes = simulation.join().unwrap();
        assert!(lignes.contains("if-none-match: \"v1\""));
        assert!(lignes.contains("if-modified-since: wed, 16 dec 2026 10:00:00 gmt"));
        assert!(reponse.image.is_none());
        assert_eq!(reponse.etiquette.as_deref(), Some("\"v1\""));
    }
}
