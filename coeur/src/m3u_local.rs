// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! M3U importées par fichier ou par adresse web. Une clé par liste, jamais enregistrée par le cœur.
//! Fichier : clé tirée au hasard. Web : clé calculée depuis l'adresse, que seul le Trousseau garde ;
//! ressaisir la même adresse sur un autre appareil redonne la même clé, donc les mêmes corrections.
use crate::{Erreur, api::Coeur, base::Base, import::VarianteBrute};
use aws_lc_rs::{
    aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey},
    hmac, pbkdf2,
};
use base64::prelude::*;
use rusqlite::params;
use std::sync::Arc;

const ENTETE: &[u8] = b"Teloche-M3U-v1\0";
pub(crate) const PREFIXE: &str = "m3u-local:";
pub(crate) const PREFIXE_WEB: &str = "m3u-web:";
fn invalide() -> Erreur {
    Erreur::ReponseInvalide("liste locale protégée inaccessible ou endommagée".into())
}

#[uniffi::export]
pub fn nouvelle_cle_m3u() -> Result<Vec<u8>, Erreur> {
    let mut cle = vec![0; 64];
    aws_lc_rs::rand::fill(&mut cle).map_err(|_| invalide())?;
    Ok(cle)
}

/// Ce que la base retient d'une adresse de playlist : le serveur, jamais le chemin ni les paramètres.
#[uniffi::export]
pub fn adresse_publique(adresse: String) -> String {
    let url = reqwest::Url::parse(&adresse).ok();
    let hote = url.as_ref().and_then(|u| {
        Some(format!("{}://{}{}", u.scheme(), u.host_str()?, u.port().map(|p| format!(":{p}")).unwrap_or_default()))
    });
    hote.unwrap_or_else(|| "http://inconnu".into())
}

pub(crate) struct Cle {
    chiffrement: RandomizedNonceKey,
    index: hmac::Key,
}

impl Cle {
    fn new(secret: &[u8]) -> Result<Self, Erreur> {
        if secret.len() != 64 {
            return Err(invalide());
        }
        Ok(Self {
            chiffrement: RandomizedNonceKey::new(&AES_256_GCM, &secret[..32]).map_err(|_| invalide())?,
            index: hmac::Key::new(hmac::HMAC_SHA256, &secret[32..]),
        })
    }

    /// Calcul volontairement lent : la base ou une sauvegarde volée n'aide pas à deviner l'adresse.
    fn web(adresse: &str) -> Result<Self, Erreur> {
        let mut secret = [0; 64];
        let tours = std::num::NonZeroU32::new(210_000).unwrap();
        pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA512, tours, b"Teloche-M3U-web-v1", adresse.as_bytes(), &mut secret);
        Self::new(&secret)
    }

    fn sceller(&self, usage: &[u8], mut donnees: Vec<u8>) -> Result<Vec<u8>, Erreur> {
        let nonce = self.chiffrement.seal_in_place_append_tag(Aad::from(usage), &mut donnees).map_err(|_| invalide())?;
        donnees.extend_from_slice(nonce.as_ref());
        Ok(donnees)
    }

    fn ouvrir(&self, usage: &[u8], mut donnees: Vec<u8>) -> Result<Vec<u8>, Erreur> {
        let taille = donnees.len().checked_sub(12).ok_or_else(invalide)?;
        let nonce = Nonce::try_assume_unique_for_key(&donnees[taille..]).map_err(|_| invalide())?;
        let n =
            self.chiffrement.open_in_place(nonce, Aad::from(usage), &mut donnees[..taille]).map_err(|_| invalide())?.len();
        donnees.truncate(n);
        Ok(donnees)
    }

    pub(crate) fn liste(&self, mut octets: Vec<u8>) -> Result<Vec<u8>, Erreur> {
        if !octets.ends_with(ENTETE) {
            return Err(invalide());
        }
        octets.truncate(octets.len() - ENTETE.len());
        self.ouvrir(ENTETE, octets)
    }

    pub(crate) fn empreinte(&self, octets: &[u8]) -> String {
        BASE64_STANDARD.encode(hmac::sign(&self.index, octets).as_ref())
    }

    pub(crate) fn identifiant(&self, cle: &str) -> String {
        BASE64_STANDARD.encode(hmac::sign(&self.index, cle.as_bytes()).as_ref())
    }

    fn champ(&self, usage: &[u8], texte: Option<String>) -> Result<Option<String>, Erreur> {
        texte
            .map(|t| self.sceller(usage, t.into_bytes()).map(|b| format!("{PREFIXE}{}", BASE64_STANDARD.encode(b))))
            .transpose()
    }

    pub(crate) fn proteger(&self, variantes: &mut [VarianteBrute], epg: &mut Option<String>) -> Result<(), Erreur> {
        for v in variantes {
            v.cle_stable = self.identifiant(&v.cle_stable);
            v.adresse = self.champ(b"direct", v.adresse.take())?;
            v.logo = self.champ(b"logo", v.logo.take())?;
        }
        *epg = self.champ(b"guide", epg.take())?;
        Ok(())
    }
}

#[uniffi::export]
pub fn chiffrer_m3u(cle: Vec<u8>, contenu: Vec<u8>) -> Result<Vec<u8>, Erreur> {
    let cle = Cle::new(&cle)?;
    // Reprise après interruption entre le remplacement atomique et la transaction SQLite.
    if contenu.ends_with(ENTETE) {
        cle.liste(contenu.clone())?;
        return Ok(contenu);
    }
    let mut resultat = cle.sceller(ENTETE, contenu)?;
    resultat.extend_from_slice(ENTETE);
    Ok(resultat)
}

impl Base {
    pub(crate) fn adresse_locale(&self, source: i64, usage: &[u8], adresse: String) -> Result<String, Erreur> {
        let Some(code) = adresse.strip_prefix(PREFIXE) else { return Ok(adresse) };
        let cle = self.cles_locales.get(&source).ok_or(Erreur::IdentifiantsManquants)?;
        let octets = BASE64_STANDARD.decode(code).map_err(|_| invalide())?;
        String::from_utf8(cle.ouvrir(usage, octets)?).map_err(|_| invalide())
    }
}

#[uniffi::export]
impl Coeur {
    /// La copie privée a déjà été remplacée de façon atomique par l'application.
    pub fn ouvrir_m3u_local(&self, source: i64, reference: String, cle: Vec<u8>) -> Result<(), Erreur> {
        let cle = Arc::new(Cle::new(&cle)?);
        let mut base = self.base.lock().unwrap();
        let ancienne: Option<String> =
            base.cnx
                .query_row("SELECT reference_trousseau FROM source WHERE id=?1 AND type='m3u'", [source], |r| r.get(0))?;
        if !reference.starts_with(PREFIXE) || ancienne.as_ref().is_some_and(|a| a != &reference) {
            return Err(invalide());
        }
        if ancienne.is_none() {
            migrer(&mut base, source, &reference, &cle, None)?;
        }
        nettoyer(&base)?;
        // Le conteneur iOS peut changer de chemin. Ne rouvrir que la copie privée courante.
        let nom = reference.strip_prefix(PREFIXE).ok_or_else(invalide)?;
        if nom.len() == 36 && nom.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
            let fichier = self.chemin.with_file_name("listes").join(format!("{nom}.m3u"));
            let chemin = fichier.to_str().ok_or_else(invalide)?;
            base.cnx.execute("UPDATE source SET adresse=?1 WHERE id=?2 AND adresse<>?1", params![chemin, source])?;
        }
        base.cles_locales.insert(source, cle);
        Ok(())
    }

    /// Playlist par adresse : le Trousseau garde l'adresse, la base seulement son serveur. Une source
    /// d'avant (adresse en clair, sans référence) est convertie sur place.
    pub fn ouvrir_m3u_web(&self, source: i64, reference: String, adresse: String) -> Result<(), Erreur> {
        let cle = Arc::new(Cle::web(&adresse)?);
        let mut base = self.base.lock().unwrap();
        let ancienne: Option<String> =
            base.cnx
                .query_row("SELECT reference_trousseau FROM source WHERE id=?1 AND type='m3u'", [source], |r| r.get(0))?;
        if !reference.starts_with(PREFIXE_WEB) || ancienne.as_ref().is_some_and(|a| a != &reference) {
            return Err(invalide());
        }
        let publique = adresse_publique(adresse.clone());
        if ancienne.is_none() {
            migrer(&mut base, source, &reference, &cle, Some(&publique))?;
        }
        nettoyer(&base)?;
        base.cnx.execute("UPDATE source SET adresse=?1 WHERE id=?2 AND adresse<>?1", params![publique, source])?;
        base.cles_locales.insert(source, cle);
        base.adresses_web.insert(source, adresse);
        Ok(())
    }
}

/// Une interruption après COMMIT ne doit pas oublier le nettoyage des anciennes pages.
fn nettoyer(base: &Base) -> Result<(), Erreur> {
    if base.reglage("nettoyage-m3u")?.is_some() {
        base.cnx.execute_batch("VACUUM;")?;
        let occupe: i32 = base.cnx.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
        if occupe != 0 {
            return Err(Erreur::Base("nettoyage de la liste à reprendre".into()));
        }
        base.cnx.execute("DELETE FROM reglage WHERE cle='nettoyage-m3u'", [])?;
    }
    Ok(())
}

fn migrer(base: &mut Base, source: i64, reference: &str, cle: &Cle, publique: Option<&str>) -> Result<(), Erreur> {
    base.cnx.execute_batch("PRAGMA secure_delete=ON;")?;
    let tx = base.cnx.transaction()?;
    // Modifier les lignes en place conserve les identifiants, mesures, choix et associations.
    let mut dernier = 0i64;
    loop {
        let lignes = tx
            .prepare("SELECT id,cle_stable,adresse,logo FROM variante WHERE source=?1 AND id>?2 ORDER BY id LIMIT 512")?
            .query_map(params![source, dernier], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        if lignes.is_empty() {
            break;
        }
        let mut maj = tx.prepare("UPDATE variante SET cle_stable=?1,adresse=?2,logo=?3 WHERE id=?4")?;
        for (id, stable, adresse, logo) in lignes {
            maj.execute(params![cle.identifiant(&stable), cle.champ(b"direct", adresse)?, cle.champ(b"logo", logo)?, id])?;
            dernier = id;
        }
    }
    let corrections = tx
        .prepare("SELECT rowid,cle_stable FROM correction WHERE source=?1 AND cle_stable IS NOT NULL")?
        .query_map([source], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    for (id, stable) in corrections {
        tx.execute("UPDATE correction SET cle_stable=?1 WHERE rowid=?2", params![cle.identifiant(&stable), id])?;
    }
    let epg = tx.query_row("SELECT epg_annonce FROM source WHERE id=?1", [source], |r| r.get(0))?;
    tx.execute(
        "UPDATE source SET reference_trousseau=?1,epg_annonce=?2,adresse=COALESCE(?4,adresse) WHERE id=?3",
        params![reference, cle.champ(b"guide", epg)?, source, publique],
    )?;
    tx.execute("INSERT OR REPLACE INTO reglage(cle,valeur) VALUES ('nettoyage-m3u','1')", [])?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{api::TypeSource, association::Correction};
    use std::fs;

    #[test]
    fn authentification_et_reprise() {
        let k = nouvelle_cle_m3u().unwrap();
        let original = b"#EXTM3U".to_vec();
        let mut code = chiffrer_m3u(k.clone(), original.clone()).unwrap();
        assert_ne!(code, chiffrer_m3u(k.clone(), original.clone()).unwrap());
        assert_eq!(code, chiffrer_m3u(k.clone(), code.clone()).unwrap());
        assert!(Cle::new(&nouvelle_cle_m3u().unwrap()).unwrap().liste(code.clone()).is_err());
        let cle = Cle::new(&k).unwrap();
        assert_eq!(cle.liste(code.clone()).unwrap(), original);
        code[0] ^= 1;
        assert!(cle.liste(code).is_err());
        assert!(cle.ouvrir(b"direct", cle.sceller(b"logo", vec![1]).unwrap()).is_err());
    }

    #[tokio::test]
    async fn migration_et_reouverture() {
        let dir = std::env::temp_dir().join(format!("ancienne-m3u-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let db = dir.join("test.sqlite").to_string_lossy().to_string();
        let fichier = dir.join("liste.m3u");
        let marqueur = "marqueur-fictif-unique";
        let url = format!("http://localhost/live/{marqueur}/1.ts");
        let logo = format!("http://localhost/{marqueur}/logo");
        let guide = format!("http://localhost/{marqueur}/epg");
        let texte = format!("#EXTM3U url-tvg=\"{guide}\"\n#EXTINF:-1 tvg-logo=\"{logo}\",TF1\n{url}\n");
        fs::write(&fichier, &texte).unwrap();
        let c = Coeur::new(db.clone()).unwrap();
        let id = c.ajouter_source("Essai".into(), TypeSource::M3u, fichier.to_string_lossy().into(), None).unwrap();
        c.actualiser_source(id, None).await.unwrap();
        let v = c.variantes("TF1.fr".into()).unwrap()[0].id;
        c.corriger_variante(v, Correction::Associer { chaine: "TF1.fr".into() }).unwrap();
        c.marquer_favori("TF1.fr".into(), true).unwrap();
        assert!(c.exporter_sauvegarde().is_err());
        let ancienne_sauvegarde = serde_json::json!({
            "format":"teloche-sauvegarde", "version":1,
            "sources":[{"nom":"Essai","type":"m3u","adresse":fichier}],
            "corrections":[{"source":0,"cle_stable":format!("{url}\nTF1"),"type":"associer","valeur":"TF1.fr"}]
        })
        .to_string();
        let k = nouvelle_cle_m3u().unwrap();
        let reference = format!("{PREFIXE}test");
        fs::write(&fichier, chiffrer_m3u(k.clone(), texte.into_bytes()).unwrap()).unwrap();
        c.ouvrir_m3u_local(id, reference.clone(), k.clone()).unwrap();
        assert_eq!(c.restaurer_sauvegarde(ancienne_sauvegarde).unwrap().corrections, 0);
        assert!(!c.exporter_sauvegarde().unwrap().contains(marqueur));
        drop(c);
        for f in fs::read_dir(&dir).unwrap() {
            let contenu = fs::read(f.unwrap().path()).unwrap();
            assert!(!contenu.windows(marqueur.len()).any(|w| w == marqueur.as_bytes()));
        }
        let c = Coeur::new(db).unwrap();
        assert!(c.ouvrir_lecture(v, None).is_err());
        assert!(c.actualiser_source(id, None).await.is_err());
        c.ouvrir_m3u_local(id, reference, k).unwrap();
        assert_eq!(c.actualiser_source(id, None).await.unwrap().conservees, 1);
        assert!(c.ouvrir_lecture(v, None).unwrap().adresse() == url);
        assert!(c.pistes_logo("TF1.fr".into()).unwrap()[0].adresse == logo);
        let epg = c.sources().unwrap()[0].epg_annonce.clone().unwrap();
        assert!(c.base.lock().unwrap().adresse_locale(id, b"guide", epg).unwrap() == guide);
        assert_eq!(c.rapport(id).unwrap().manuelles, 1);
        let avant = c.variantes_brutes();
        assert_eq!(c.actualiser_source(id, None).await.unwrap().conservees, 1);
        assert!(avant == c.variantes_brutes());
        fs::write(&fichier, b"fichier altere").unwrap();
        assert!(c.actualiser_source(id, None).await.is_err());
        assert!(c.ouvrir_lecture(v, None).unwrap().adresse() == url);
        assert!(c.chaines().unwrap().iter().any(|ch| ch.id == "TF1.fr" && ch.favori));
        fs::remove_dir_all(dir).unwrap();
    }

    /// Audit du 25 déc. 2026, défaut 3 : identifiants dans le chemin, donc impossibles à reconnaître.
    #[tokio::test]
    async fn adresse_web_jamais_en_clair() {
        use std::io::{Read, Write};
        let dir = std::env::temp_dir().join(format!("web-m3u-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let marqueur = "motdepasse-fictif-unique";
        let serveur = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let racine = format!("http://{}", serveur.local_addr().unwrap());
        let url = format!("{racine}/live/jean/{marqueur}/1.ts");
        let liste = format!("#EXTM3U url-tvg=\"{racine}/{marqueur}/epg\"\n#EXTINF:-1 tvg-logo=\"{racine}/{marqueur}/logo\",TF1\n{url}\n");
        std::thread::spawn(move || {
            for flux in serveur.incoming() {
                let mut flux = flux.unwrap();
                let _ = flux.read(&mut [0; 4096]);
                let _ = write!(flux, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{liste}", liste.len());
            }
        });
        let adresse = format!("{racine}/playlist/jean/{marqueur}/m3u");
        let reference = format!("{PREFIXE_WEB}test");
        let base = |nom: &str| Coeur::new(dir.join(nom).to_string_lossy().into()).unwrap();

        // Source d'avant : adresse en clair, puis convertie.
        let c = base("a.sqlite");
        let id = c.ajouter_source("Essai".into(), TypeSource::M3u, adresse.clone(), None).unwrap();
        c.actualiser_source(id, None).await.unwrap();
        let v = c.variantes("TF1.fr".into()).unwrap()[0].id;
        c.corriger_variante(v, Correction::Associer { chaine: "TF1.fr".into() }).unwrap();
        assert!(c.exporter_sauvegarde().is_err(), "jamais d'adresse en clair dans une sauvegarde");
        c.ouvrir_m3u_web(id, reference.clone(), adresse.clone()).unwrap();
        assert_eq!(c.sources().unwrap()[0].adresse, racine);
        assert!(c.ouvrir_lecture(v, None).unwrap().adresse() == url);
        assert_eq!(c.actualiser_source(id, None).await.unwrap().conservees, 1, "mesures et choix gardés");
        let sauvegarde = c.exporter_sauvegarde().unwrap();
        assert!(!sauvegarde.contains(marqueur));
        // Une sauvegarde d'avant retrouve la source et ses corrections au lieu de la doubler.
        let ancienne = serde_json::json!({
            "format":"teloche-sauvegarde", "version":1,
            "sources":[{"nom":"Essai","type":"m3u","adresse":adresse}],
            "corrections":[{"source":0,"cle_stable":format!("{url}\nTF1"),"type":"associer","valeur":"TF1.fr"}]
        });
        let r = c.restaurer_sauvegarde(ancienne.to_string()).unwrap();
        assert_eq!((r.sources, r.corrections), (0, 0));
        drop(c);
        for f in fs::read_dir(&dir).unwrap() {
            let contenu = fs::read(f.unwrap().path()).unwrap();
            assert!(!contenu.windows(marqueur.len()).any(|w| w == marqueur.as_bytes()));
        }

        // Autre appareil : rien ne se lit tant que l'adresse n'est pas ressaisie, puis tout revient.
        let c = base("b.sqlite");
        c.restaurer_sauvegarde(sauvegarde).unwrap();
        let id = c.sources().unwrap()[0].id;
        assert!(matches!(c.actualiser_source(id, None).await, Err(Erreur::IdentifiantsManquants)));
        c.ouvrir_m3u_web(id, reference, adresse).unwrap();
        c.actualiser_source(id, None).await.unwrap();
        assert_eq!(c.rapport(id).unwrap().manuelles, 1, "la correction restaurée s'applique");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn adresse_publique_sans_secret() {
        for (a, attendu) in [
            ("https://u:p@h.example:8443/a/b?token=x", "https://h.example:8443"),
            ("http://h/get.php?username=u&password=p", "http://h"),
            ("n'importe quoi", "http://inconnu"),
        ] {
            assert_eq!(adresse_publique(a.into()), attendu);
        }
    }
}
