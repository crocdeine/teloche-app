// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Lecture d'une variante : adresse démasquée au dernier moment, seulement vers
//! l'hôte de la source, et observations rendues par le lecteur.

use crate::Erreur;
use crate::api::Identifiants;
use crate::base::Base;
use crate::masque::demasquer;
use crate::reseau::Jeton;
use crate::xtream::adresse_flux;
use rusqlite::{OptionalExtension, params};
use std::sync::Mutex;

/// Ce que le lecteur a relevé sur le flux en cours (sans connexion en plus).
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct ObservationLecture {
    pub reussite: bool,
    pub largeur: Option<u32>,
    pub hauteur: Option<u32>,
    pub images_s: Option<f64>,
    pub codec_video: Option<String>,
    pub codec_audio: Option<String>,
    pub pistes_audio: Option<u32>,
    pub raison_echec: Option<String>,
    pub debit_kbps: Option<u32>,
    pub demarrage_ms: Option<u32>,
    pub canaux_audio: Option<u32>,
    pub frequence_audio: Option<u32>,
    /// Blocs audio perdus pendant la mesure (son haché).
    pub pertes_audio: Option<u32>,
}

/// Lecture ouverte : garde une place de connexion de la source jusqu'à `fermer()`
/// ou jusqu'à sa disparition côté application.
#[derive(uniffi::Object)]
pub struct Lecture {
    pub(crate) variante: i64,
    pub(crate) adresse: String,
    pub(crate) jeton: Mutex<Option<Jeton>>,
}

#[uniffi::export]
impl Lecture {
    /// Adresse en clair, à passer au moteur vidéo seulement (jamais affichée ni journalisée).
    pub fn adresse(&self) -> String {
        self.adresse.clone()
    }

    pub fn variante(&self) -> i64 {
        self.variante
    }

    /// Rend la place de connexion. À appeler avant d'ouvrir une autre variante.
    pub fn fermer(&self) {
        self.jeton.lock().unwrap().take();
    }
}

/// Protocole, hôte et port d'une adresse `http(s)` ; `None` pour un chemin de fichier.
/// Le protocole compte : jamais d'identifiants d'une source `https` envoyés en clair.
pub(crate) fn hote(adresse: &str) -> Option<(String, String, Option<u16>)> {
    let url = reqwest::Url::parse(adresse).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    Some((url.scheme().to_string(), url.host_str()?.to_ascii_lowercase(), url.port_or_known_default()))
}

/// Source de la variante et son adresse en clair, sans toucher au réseau.
pub(crate) fn adresse_variante(base: &Base, variante: i64, id: Option<&Identifiants>) -> Result<(i64, String), Erreur> {
    let (source, type_source, adresse_source, cle, format, adresse): (i64, String, String, String, Option<String>, Option<String>) = base
        .cnx
        .query_row(
            "SELECT s.id, s.type, s.adresse, v.cle_stable, v.format, v.adresse
             FROM variante v JOIN source s ON s.id = v.source WHERE v.id = ?1",
            [variante],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()?
        .ok_or_else(|| Erreur::Base(format!("variante {variante} inconnue")))?;

    if type_source == "xtream" {
        let id = id.ok_or(Erreur::IdentifiantsManquants)?;
        let stream_id: i64 = cle
            .split('.')
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| Erreur::ReponseInvalide(format!("variante {variante} sans numéro de flux")))?;
        let format = format.unwrap_or_else(|| "ts".into());
        return Ok((source, adresse_flux(&adresse_source, &id.utilisateur, &id.mot_de_passe, stream_id, &format)));
    }

    let adresse = adresse.ok_or_else(|| Erreur::ReponseInvalide(format!("variante {variante} sans adresse")))?;
    if !adresse.contains("{utilisateur}") && !adresse.contains("{mot_de_passe}") {
        return Ok((source, base.adresse_locale(source, b"direct", adresse)?));
    }
    // Identifiants à remettre : seulement vers le serveur qui les a fournis.
    match (hote(&adresse), hote(&adresse_source)) {
        (Some(a), Some(b)) if a == b => {}
        _ => return Err(Erreur::HoteDifferent),
    }
    let id = id.ok_or(Erreur::IdentifiantsManquants)?;
    Ok((source, demasquer(&adresse, &id.utilisateur, &id.mot_de_passe)))
}

pub(crate) fn observer(base: &Base, variante: i64, o: &ObservationLecture) -> Result<(), Erreur> {
    base.cnx.execute(
        "INSERT INTO mesure (variante, reussite, largeur, hauteur, images_s, codec_video, codec_audio, pistes_audio, raison_echec, debit_kbps, demarrage_ms, canaux_audio, frequence_audio, pertes_audio)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            variante,
            o.reussite,
            o.largeur,
            o.hauteur,
            o.images_s,
            o.codec_video,
            o.codec_audio,
            o.pistes_audio,
            o.raison_echec,
            o.debit_kbps,
            o.demarrage_ms,
            o.canaux_audio,
            o.frequence_audio,
            o.pertes_audio
        ],
    )?;
    // Historique borné ; la dernière mesure réussie donne la qualité affichée, elle reste toujours.
    base.cnx.execute(
        "DELETE FROM mesure WHERE variante = ?1
           AND id NOT IN (SELECT id FROM mesure WHERE variante = ?1 ORDER BY date DESC, id DESC LIMIT 20)
           AND id IS NOT (SELECT id FROM mesure WHERE variante = ?1 AND reussite = 1 ORDER BY date DESC, id DESC LIMIT 1)",
        [variante],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jean() -> Identifiants {
        Identifiants { utilisateur: "jean".into(), mot_de_passe: "s3cret".into() }
    }

    fn base() -> Base {
        let base = Base::en_memoire().unwrap();
        base.cnx
            .execute_batch(
                "INSERT INTO source (id, nom, type, adresse) VALUES
                   (1, 'X', 'xtream', 'http://h.example:8080'),
                   (4, 'S', 'm3u', 'https://h.example/get.php?username={utilisateur}&password={mot_de_passe}'),
                   (2, 'M', 'm3u', 'http://h.example/get.php?username={utilisateur}&password={mot_de_passe}'),
                   (3, 'F', 'm3u', '/Users/x/liste.m3u');
                 INSERT INTO variante (id, source, cle_stable, nom_brut, format, adresse) VALUES
                   (10, 1, '123.m3u8', 'TF1', 'm3u8', NULL),
                   (20, 2, 'a', 'TF1', 'ts', 'http://h.example/live/{utilisateur}/{mot_de_passe}/1.ts'),
                   (21, 2, 'b', 'TF1', 'ts', 'http://ailleurs.example/live/{utilisateur}/{mot_de_passe}/1.ts'),
                   (22, 2, 'c', 'TF1', 'ts', 'http://libre.example/tf1.m3u8'),
                   (40, 4, 'e', 'TF1', 'ts', 'http://h.example:443/live/{utilisateur}/{mot_de_passe}/1.ts'),
                   (30, 3, 'd', 'TF1', 'ts', 'http://h.example/live/{utilisateur}/{mot_de_passe}/1.ts');",
            )
            .unwrap();
        base
    }

    /// Historique borné : les 20 dernières mesures de chaque flux, et toujours la dernière réussie.
    #[test]
    fn historique_des_mesures_borne() {
        let base = Base::en_memoire().unwrap();
        base.cnx
            .execute_batch(
                "INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a');
                 INSERT INTO variante (id, source, cle_stable, nom_brut) VALUES (1, 1, '1', 'x'), (2, 1, '2', 'y');
                 INSERT INTO mesure (variante, reussite, hauteur) VALUES (1, 1, 1080), (2, 1, 720);",
            )
            .unwrap();
        let echec = ObservationLecture { reussite: false, ..Default::default() };
        for _ in 0..50 { observer(&base, 1, &echec).unwrap(); }
        let n = |v: i64| base.cnx.query_row("SELECT COUNT(*) FROM mesure WHERE variante = ?1", [v], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!((n(1), n(2)), (21, 1));
        assert_eq!(base.cnx.query_row("SELECT hauteur FROM mesure WHERE variante = 1 AND reussite = 1", [], |r| r.get::<_, i64>(0)).unwrap(), 1080);
    }

    #[test]
    fn xtream_reconstruite_depuis_le_stream_id() {
        let (source, a) = adresse_variante(&base(), 10, Some(&jean())).unwrap();
        assert_eq!((source, a.as_str()), (1, "http://h.example:8080/live/jean/s3cret/123.m3u8"));
        assert_eq!(adresse_variante(&base(), 10, None), Err(Erreur::IdentifiantsManquants));
    }

    #[test]
    fn m3u_meme_hote_demasquee() {
        let (_, a) = adresse_variante(&base(), 20, Some(&jean())).unwrap();
        assert_eq!(a, "http://h.example/live/jean/s3cret/1.ts");
    }

    #[test]
    fn m3u_autre_hote_refusee() {
        assert_eq!(adresse_variante(&base(), 21, Some(&jean())), Err(Erreur::HoteDifferent));
        assert_eq!(adresse_variante(&base(), 30, Some(&jean())), Err(Erreur::HoteDifferent), "source fichier : aucun hôte de confiance");
        assert_eq!(adresse_variante(&base(), 40, Some(&jean())), Err(Erreur::HoteDifferent), "jamais de https vers http en clair");
    }

    #[test]
    fn m3u_sans_identifiant_lisible_partout() {
        assert_eq!(adresse_variante(&base(), 22, None).unwrap().1, "http://libre.example/tf1.m3u8");
    }

    #[test]
    fn aucune_erreur_ne_montre_d_adresse() {
        let b = base();
        let erreurs = [
            adresse_variante(&b, 21, Some(&jean())).unwrap_err(),
            adresse_variante(&b, 10, None).unwrap_err(),
            adresse_variante(&b, 99, Some(&jean())).unwrap_err(),
        ];
        for e in erreurs {
            let t = e.to_string();
            assert!(!t.contains("://") && !t.contains("s3cret") && !t.contains("jean"), "{t}");
        }
    }

    #[test]
    fn observation_donne_la_qualite() {
        let b = base();
        b.cnx.execute("UPDATE variante SET chaine = 'TF1.fr', statut = 'auto' WHERE id = 10", []).unwrap();
        let o = ObservationLecture {
            reussite: true,
            largeur: Some(1920),
            hauteur: Some(1080),
            images_s: Some(50.0),
            codec_video: Some("hevc".into()),
            codec_audio: Some("aac".into()),
            pistes_audio: Some(2),
            raison_echec: None,
            debit_kbps: Some(8000),
            demarrage_ms: Some(900),
            canaux_audio: Some(2),
            frequence_audio: Some(48000),
            pertes_audio: Some(0),
        };
        observer(&b, 10, &o).unwrap();
        let v = crate::catalogue::variantes(&b, "TF1.fr").unwrap();
        assert_eq!(v[0].qualite, Some(crate::catalogue::Qualite::Fhd));
    }
}
