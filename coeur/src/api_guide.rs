// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Interface du guide TV (UniFFI). Comme pour les sources, le cœur ne garde aucun identifiant :
//! l'application passe ceux des sources et les adresses des guides externes, lus dans le Trousseau.

use rusqlite::params;

use crate::Erreur;
use crate::api::{Coeur, Identifiants};
use crate::avancement::{RATTACHEMENT, Suivi};
use crate::base::Base;
use crate::guide::{self, EnCoursEtSuivant, ProgrammeTv};
use crate::lecture::hote;
use crate::masque::{demasquer, masquer, separer_identifiants};
use crate::reseau::telecharger_vers;

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum TypeGuide {
    M3u,
    Xtream,
    Externe,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Guide {
    pub id: i64,
    pub type_guide: TypeGuide,
    /// Source qui annonce ce guide (rien pour un guide externe).
    pub source: Option<i64>,
    /// Nom de la source, ou adresse masquée d'un guide externe.
    pub nom: String,
    pub reference_trousseau: Option<String>,
    pub priorite: i64,
    pub derniere_maj: Option<String>,
    /// `ok`, ou le message d'échec (masqué) de la dernière actualisation.
    pub etat: Option<String>,
    /// Chaînes dont le programme vient de ce guide.
    pub chaines_couvertes: u32,
    /// Décalage horaire appliqué à ses programmes, en minutes (guide en retard ou en avance).
    pub decalage_minutes: i32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct IdentifiantsSource {
    pub source: i64,
    pub identifiants: Identifiants,
}

/// Adresse complète (lue dans le Trousseau) d'un guide externe.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AdresseGuide {
    pub guide: i64,
    pub adresse: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RapportGuides {
    pub guides: Vec<Guide>,
    pub chaines_sans_programme: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CanalGuide {
    pub identifiant: String,
    pub nom: Option<String>,
}

pub(crate) fn maintenant() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Un guide par source qui en annonce un ; retiré si la source n'en annonce plus.
pub(crate) fn synchroniser_guide_de_source(base: &Base, source: i64) -> Result<(), Erreur> {
    base.cnx.execute(
        "DELETE FROM epg_source WHERE source = ?1 AND (SELECT epg_annonce FROM source WHERE id = ?1) IS NULL",
        [source],
    )?;
    base.cnx.execute(
        "INSERT INTO epg_source (type, source, priorite)
         SELECT s.type, s.id, (SELECT COALESCE(max(priorite) + 1, 0) FROM epg_source) FROM source s
         WHERE s.id = ?1 AND s.epg_annonce IS NOT NULL AND NOT EXISTS (SELECT 1 FROM epg_source WHERE source = ?1)",
        [source],
    )?;
    Ok(())
}

fn type_guide(t: &str) -> TypeGuide {
    match t {
        "m3u" => TypeGuide::M3u,
        "xtream" => TypeGuide::Xtream,
        _ => TypeGuide::Externe,
    }
}

fn guides(base: &Base) -> Result<Vec<Guide>, Erreur> {
    let mut req = base.cnx.prepare(
        "SELECT g.id, g.type, g.source, COALESCE(s.nom, g.adresse_masquee, ''), g.reference_trousseau, g.priorite,
                g.derniere_maj, g.etat, (SELECT count(*) FROM epg_lien l WHERE l.epg_source = g.id), g.decalage_minutes
         FROM epg_source g LEFT JOIN source s ON s.id = g.source ORDER BY g.priorite, g.id",
    )?;
    let v = req
        .query_map([], |r| {
            Ok(Guide {
                id: r.get(0)?,
                type_guide: type_guide(&r.get::<_, String>(1)?),
                source: r.get(2)?,
                nom: r.get(3)?,
                reference_trousseau: r.get(4)?,
                priorite: r.get(5)?,
                derniere_maj: r.get(6)?,
                etat: r.get(7)?,
                chaines_couvertes: r.get(8)?,
                decalage_minutes: r.get(9)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

/// Adresse en clair d'un guide et identifiants (pour masquer les erreurs), sans toucher au réseau.
/// Les identifiants d'une source ne partent que vers le serveur de cette source.
fn adresse_guide(
    base: &Base,
    guide: &Guide,
    identifiants: &[IdentifiantsSource],
    externes: &[AdresseGuide],
) -> Result<(String, String, String), Erreur> {
    let Some(source) = guide.source else {
        let adresse = externes.iter().find(|a| a.guide == guide.id).map(|a| a.adresse.clone()).ok_or(Erreur::IdentifiantsManquants)?;
        let (u, p) = separer_identifiants(&adresse).1.unwrap_or_default();
        return Ok((adresse, u, p));
    };
    let (adresse_source, modele): (String, String) =
        base.cnx.query_row("SELECT adresse, epg_annonce FROM source WHERE id = ?1", [source], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let modele = base.adresse_locale(source, b"guide", modele)?;
    // Guide annoncé par la source : jamais un fichier du Mac, seulement une adresse web.
    if hote(&modele).is_none() {
        return Err(Erreur::ReponseInvalide("adresse de guide annoncée invalide (http ou https attendu)".into()));
    }
    if !modele.contains("{utilisateur}") && !modele.contains("{mot_de_passe}") {
        return Ok((modele, String::new(), String::new()));
    }
    let id = identifiants.iter().find(|i| i.source == source).ok_or(Erreur::IdentifiantsManquants)?;
    let (u, p) = (id.identifiants.utilisateur.clone(), id.identifiants.mot_de_passe.clone());
    let adresse = demasquer(&modele, &u, &p);
    match (hote(&adresse), hote(&adresse_source)) {
        (Some(a), Some(b)) if a == b => Ok((adresse, u, p)),
        _ => Err(Erreur::HoteDifferent),
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    /// Guides connus, dans l'ordre de priorité.
    pub fn guides(&self) -> Result<Vec<Guide>, Erreur> {
        let sources = self.sources()?;
        let base = self.base.lock().unwrap();
        for s in sources {
            synchroniser_guide_de_source(&base, s.id)?;
        }
        guides(&base)
    }

    /// `adresse_masquee` : pour l'affichage ; l'adresse complète est dans le Trousseau sous `reference_trousseau`.
    pub fn ajouter_guide_externe(&self, reference_trousseau: String, adresse_masquee: String) -> Result<i64, Erreur> {
        let base = self.base.lock().unwrap();
        base.cnx.execute(
            "INSERT INTO epg_source (type, reference_trousseau, adresse_masquee, priorite)
             VALUES ('externe', ?1, ?2, (SELECT COALESCE(max(priorite) + 1, 0) FROM epg_source))",
            params![reference_trousseau, adresse_masquee],
        )?;
        Ok(base.cnx.last_insert_rowid())
    }

    /// Retire un guide externe et ses programmes. Le Trousseau est vidé par l'application.
    pub fn retirer_guide_externe(&self, guide: i64) -> Result<(), Erreur> {
        let base = self.base.lock().unwrap();
        base.cnx.execute("DELETE FROM epg_source WHERE id = ?1 AND type = 'externe'", [guide])?;
        Ok(())
    }

    /// Nouvel ordre d'essai des guides (le premier d'abord).
    pub fn ordonner_guides(&self, ordre: Vec<i64>) -> Result<(), Erreur> {
        let base = self.base.lock().unwrap();
        for (rang, id) in ordre.iter().enumerate() {
            base.cnx.execute("UPDATE epg_source SET priorite = ?2 WHERE id = ?1", params![id, rang as i64])?;
        }
        Ok(())
    }

    /// Télécharge les guides `seulement` (tous si absent), un par un (un seul fichier temporaire à la fois), puis
    /// rattache chaque chaîne. Un guide en échec est noté et n'arrête pas les autres.
    #[uniffi::method(default(seulement = None))]
    pub async fn actualiser_guides(
        &self,
        identifiants: Vec<IdentifiantsSource>,
        externes: Vec<AdresseGuide>,
        seulement: Option<Vec<i64>>,
    ) -> Result<RapportGuides, Erreur> {
        self.actualiser_guides_a(identifiants, externes, seulement, maintenant(), &std::env::temp_dir()).await
    }

    pub fn programmes(&self, chaine: String, depuis: i64, jusqua: i64) -> Result<Vec<ProgrammeTv>, Erreur> {
        guide::programmes(&self.base.lock().unwrap(), &chaine, depuis, jusqua)
    }

    pub fn en_cours_et_suivant(&self, chaines: Vec<String>, maintenant: i64) -> Result<Vec<EnCoursEtSuivant>, Erreur> {
        guide::en_cours_et_suivant(&self.base.lock().unwrap(), &chaines, maintenant)
    }

    /// Chaînes annoncées par un guide (choix manuel dans la page Édition).
    pub fn canaux_guide(&self, guide: i64) -> Result<Vec<CanalGuide>, Erreur> {
        let base = self.base.lock().unwrap();
        let mut req = base.cnx.prepare("SELECT identifiant, nom FROM epg_canal WHERE epg_source = ?1 ORDER BY nom, identifiant")?;
        let v = req
            .query_map([guide], |r| Ok(CanalGuide { identifiant: r.get(0)?, nom: r.get(1)? }))?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Choix manuel du guide d'une chaîne, conservé ; `None` rend la main au choix automatique.
    pub fn lier_guide(&self, chaine: String, guide: Option<i64>, identifiant: Option<String>) -> Result<(), Erreur> {
        let mut base = self.base.lock().unwrap();
        guide::lier(&base, &chaine, guide.zip(identifiant.as_deref()))?;
        guide::relier(&mut base, maintenant())
    }
}

impl Coeur {
    pub(crate) async fn actualiser_guides_a(
        &self,
        identifiants: Vec<IdentifiantsSource>,
        externes: Vec<AdresseGuide>,
        seulement: Option<Vec<i64>>,
        maintenant: i64,
        dossier_temporaire: &std::path::Path,
    ) -> Result<RapportGuides, Erreur> {
        let liste = self.guides()?;
        let sources = self.sources()?;
        // Guide d'une source coupée : ni téléchargé ni noté en échec.
        let coupe = |g: &Guide| g.source.is_some_and(|s| sources.iter().any(|x| x.id == s && !x.active));
        let choisis: Vec<&Guide> =
            liste.iter().filter(|g| seulement.as_ref().is_none_or(|s| s.contains(&g.id)) && !coupe(g)).collect();
        // Étapes : téléchargement puis lecture de chaque guide, et le rattachement final aux chaînes.
        let total = 2 * choisis.len() as u32 + 1;
        for (rang, g) in choisis.into_iter().enumerate() {
            let suivi = Suivi::nouveau(&self.avancements_guides, g.id, total);
            let premiere = 2 * rang as u32 + 1;
            let resultat = async {
                let (adresse, u, p) = adresse_guide(&self.base.lock().unwrap(), g, &identifiants, &externes)?;
                let a_distance = adresse.starts_with("http://") || adresse.starts_with("https://");
                let temporaire = dossier_temporaire.join(format!("teloche-guide-{}-{}.tmp", std::process::id(), g.id));
                let chemin = if a_distance {
                    let de_source = g.source.and_then(|s| sources.iter().find(|x| x.id == s));
                    let _jeton = de_source.map(|s| self.reserver_guide(s)).transpose()?;
                    let agent = de_source.and_then(|s| s.agent.as_deref());
                    suivi.etape(premiere, "Téléchargement des programmes");
                    telecharger_vers(&self.client, &adresse, agent, &u, &p, &temporaire, |n| suivi.octets(n)).await?;
                    temporaire.clone()
                } else {
                    std::path::PathBuf::from(&adresse)
                };
                // Lecture (longue) et écriture hors du fil appelant, sur une connexion à part : l'écran ne se fige pas.
                suivi.etape(premiere + 1, "Lecture des programmes");
                let (fichier, epg) = (chemin.clone(), g.id);
                let lu = crate::api::en_arriere_plan(self.chemin.clone(), move |base| {
                    let filtre = guide::filtre(base, maintenant)?;
                    let c = std::fs::File::open(&fichier)
                        .map_err(|e| Erreur::Reseau(format!("guide illisible : {}", e.kind())))
                        .and_then(|f| guide::lire(&filtre, f))?;
                    guide::ecrire(base, epg, &c)
                })
                .await;
                if a_distance {
                    let _ = std::fs::remove_file(&temporaire);
                }
                lu.map_err(|e| Erreur::Reseau(masquer(&e.to_string(), &u, &p)))
            }
            .await;
            suivi.fin();
            if let Err(e) = resultat {
                let base = self.base.lock().unwrap();
                base.cnx.execute("UPDATE epg_source SET etat = ?2 WHERE id = ?1", params![g.id, format!("échec : {e}")])?;
            }
        }
        let suivi = Suivi::nouveau(&self.avancements_guides, RATTACHEMENT, total);
        suivi.etape(total, "Rattachement aux chaînes");
        // Hors du fil appelant et sur une connexion à part : une chaîne ou un film s'ouvre pendant ce temps.
        let rapport = crate::api::en_arriere_plan(self.chemin.clone(), move |base| {
            guide::relier(base, maintenant)?;
            Ok(RapportGuides { guides: guides(base)?, chaines_sans_programme: guide::chaines_sans_programme(base, maintenant)? })
        })
        .await;
        suivi.fin();
        rapport
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::TypeSource;

    /// 10/12/2026 à 20:15 UTC.
    const MAINTENANT: i64 = 1_796_860_800 + 20 * 3600 + 900;

    fn dossier(nom: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("teloche-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn guide_xml(id: &str, titre: &str) -> String {
        format!(
            "<tv><channel id=\"{id}\"/><programme start=\"20261210200000\" stop=\"20261210210000\" channel=\"{id}\"><title>{titre}</title></programme></tv>"
        )
    }

    fn titre(c: &Coeur, chaine: &str) -> Option<String> {
        c.en_cours_et_suivant(vec![chaine.into()], MAINTENANT).unwrap()[0].en_cours.as_ref().map(|p| p.titre.clone())
    }

    #[tokio::test]
    async fn guide_en_echec_n_arrete_pas_les_autres() {
        let d = dossier("guides");
        let c = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        std::fs::write(d.join("bon.xml"), guide_xml("TF1.fr", "Journal")).unwrap();
        std::fs::write(d.join("casse.xml"), "<tv><programme").unwrap();
        let casse = c.ajouter_guide_externe("k1".into(), "casse".into()).unwrap();
        let absent = c.ajouter_guide_externe("k2".into(), "absent".into()).unwrap();
        let bon = c.ajouter_guide_externe("k3".into(), "bon".into()).unwrap();
        let adresse = |g, f: &str| AdresseGuide { guide: g, adresse: d.join(f).to_string_lossy().into() };
        let externes = vec![adresse(casse, "casse.xml"), adresse(bon, "bon.xml")];
        let r = c.actualiser_guides_a(vec![], externes, None, MAINTENANT, &d).await.unwrap();
        let etat = |g: i64| r.guides.iter().find(|x| x.id == g).unwrap().etat.clone().unwrap();
        assert!(etat(casse).starts_with("échec"), "{}", etat(casse));
        assert!(etat(absent).starts_with("échec"), "adresse absente du Trousseau");
        assert_eq!(etat(bon), "ok");
        assert_eq!(r.guides.iter().find(|x| x.id == bon).unwrap().chaines_couvertes, 1);
        assert_eq!(titre(&c, "TF1.fr").as_deref(), Some("Journal"));
        assert_eq!(std::fs::read_dir(&d).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().ends_with(".tmp")).count(), 0);
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Pour voir quel guide se charge, à quelle étape et combien est reçu.
    #[tokio::test]
    async fn l_avancement_dit_quel_guide_et_combien() {
        use std::io::{Read, Write};
        let d = dossier("guide-avancement");
        let c = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let xml = guide_xml("TF1.fr", "Journal");
        std::fs::write(d.join("a.xml"), &xml).unwrap();
        let a = c.ajouter_guide_externe("a".into(), "a".into()).unwrap();
        let b = c.ajouter_guide_externe("b".into(), "b".into()).unwrap();
        // Serveur local : la moitié du guide, puis il attend le feu vert avant d'envoyer la suite.
        let serveur = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let adresse = format!("http://{}/b.xml", serveur.local_addr().unwrap());
        let (feu_vert, attente) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            let (mut flux, _) = serveur.accept().unwrap();
            let _ = flux.read(&mut [0; 4096]);
            let (debut, suite) = xml.as_bytes().split_at(40);
            write!(flux, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", xml.len()).unwrap();
            flux.write_all(debut).unwrap();
            let _ = attente.recv_timeout(std::time::Duration::from_secs(10));
            let _ = flux.write_all(suite);
        });
        let externes = vec![
            AdresseGuide { guide: a, adresse: d.join("a.xml").to_string_lossy().into() },
            AdresseGuide { guide: b, adresse },
        ];
        assert_eq!(c.avancement_guides(), None);
        let observer = async {
            for _ in 0..500 {
                if let Some(v) = c.avancement_guides().filter(|v| v.avancement.octets > 0) {
                    feu_vert.send(()).unwrap();
                    return Some(v);
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            None
        };
        let (r, vu) = tokio::join!(c.actualiser_guides_a(vec![], externes, None, MAINTENANT, &d), observer);
        assert!(r.unwrap().guides.iter().all(|g| g.etat.as_deref() == Some("ok")));
        let vu = vu.expect("aucun octet annoncé");
        assert_eq!(vu.guide, Some(b));
        let v = vu.avancement;
        assert_eq!((v.etape.as_str(), v.numero, v.total, v.octets), ("Téléchargement des programmes", 3, 5, 40));
        assert_eq!(c.avancement_guides(), None, "plus rien une fois fini");
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Le guide ne bloque pas les chaînes. Le rattachement final, long sur
    /// un gros guide, laisse la main à l'app : la base répond pendant ce temps.
    #[tokio::test]
    async fn la_base_repond_pendant_le_rattachement() {
        let d = dossier("guide-rattachement");
        let c = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let canaux: String = (0..8000).map(|i| format!("<channel id=\"c{i}\"><display-name>FR: Chaine {i} FHD</display-name></channel>")).collect();
        std::fs::write(d.join("g.xml"), format!("<tv>{canaux}</tv>")).unwrap();
        let guide = c.ajouter_guide_externe("g".into(), "g".into()).unwrap();
        let externes = vec![AdresseGuide { guide, adresse: d.join("g.xml").to_string_lossy().into() }];
        let fini = std::cell::Cell::new(false);
        let actualiser = async {
            let r = c.actualiser_guides_a(vec![], externes, None, MAINTENANT, &d).await;
            fini.set(true);
            r
        };
        let observer = async {
            let mut vu = false;
            while !fini.get() {
                if c.avancement_guides().is_some_and(|v| v.guide.is_none()) {
                    vu = true;
                    let t = std::time::Instant::now();
                    c.sources().unwrap();
                    assert!(t.elapsed() < std::time::Duration::from_millis(500), "base bloquée {:?}", t.elapsed());
                }
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            }
            vu
        };
        let (r, vu) = tokio::join!(actualiser, observer);
        assert_eq!(r.unwrap().guides[0].etat.as_deref(), Some("ok"));
        assert!(vu, "l'app n'a pas eu la main pendant le rattachement");
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Un guide à jour n'est pas retéléchargé parce qu'un autre est en échec.
    #[tokio::test]
    async fn seuls_les_guides_demandes_sont_lus() {
        let d = dossier("guide-choisis");
        let c = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        std::fs::write(d.join("g.xml"), guide_xml("TF1.fr", "Journal")).unwrap();
        let [a, b] = ["a", "b"].map(|n| c.ajouter_guide_externe(n.into(), n.into()).unwrap());
        let externes = [a, b].map(|guide| AdresseGuide { guide, adresse: d.join("g.xml").to_string_lossy().into() }).to_vec();
        let r = c.actualiser_guides_a(vec![], externes, Some(vec![b]), MAINTENANT, &d).await.unwrap();
        let etat = |g: i64| r.guides.iter().find(|x| x.id == g).unwrap().etat.clone();
        assert_eq!((etat(a), etat(b).as_deref()), (None, Some("ok")));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[tokio::test]
    async fn xtream_adresse_jamais_en_clair() {
        let d = dossier("guide-xtream");
        let c = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        // Port 9 local : connexion refusée tout de suite.
        let s = c.ajouter_source("X".into(), TypeSource::Xtream, "http://127.0.0.1:9".into(), None).unwrap();
        c.base
            .lock()
            .unwrap()
            .cnx
            .execute("UPDATE source SET epg_annonce = 'http://127.0.0.1:9/xmltv.php?username={utilisateur}&password={mot_de_passe}' WHERE id = ?1", [s])
            .unwrap();
        let ids = vec![IdentifiantsSource { source: s, identifiants: Identifiants { utilisateur: "jeanmichel".into(), mot_de_passe: "s3cretXYZ".into() } }];
        let r = c.actualiser_guides_a(ids, vec![], None, MAINTENANT, &d).await.unwrap();
        let etat = r.guides[0].etat.clone().unwrap();
        assert!(etat.starts_with("échec"), "{etat}");
        let tout = format!("{r:?}");
        assert!(!tout.contains("jeanmichel") && !tout.contains("s3cretXYZ"), "{tout}");
        // Sans identifiants : refus, rien n'est envoyé.
        let r = c.actualiser_guides_a(vec![], vec![], None, MAINTENANT, &d).await.unwrap();
        assert!(r.guides[0].etat.as_deref().unwrap().contains("ressaisir"), "{:?}", r.guides[0].etat);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn identifiants_jamais_vers_un_autre_serveur() {
        let base = Base::en_memoire().unwrap();
        base.cnx
            .execute_batch(
                "INSERT INTO source (id, nom, type, adresse, epg_annonce) VALUES
                   (1, 'A', 'm3u', 'http://a.example/get.php?username={utilisateur}', 'http://autre.example/epg?u={utilisateur}'),
                   (2, 'B', 'm3u', 'http://a.example/x.m3u', 'http://libre.example/epg.xml');",
            )
            .unwrap();
        synchroniser_guide_de_source(&base, 1).unwrap();
        synchroniser_guide_de_source(&base, 2).unwrap();
        let g = guides(&base).unwrap();
        let ids = vec![IdentifiantsSource { source: 1, identifiants: Identifiants { utilisateur: "u".into(), mot_de_passe: "p".into() } }];
        assert_eq!(adresse_guide(&base, &g[0], &ids, &[]), Err(Erreur::HoteDifferent));
        assert_eq!(adresse_guide(&base, &g[1], &[], &[]).unwrap().0, "http://libre.example/epg.xml", "guide public : sans identifiants");
        base.cnx.execute("UPDATE source SET epg_annonce = '/Users/x/fichier.xml' WHERE id = 2", []).unwrap();
        assert!(adresse_guide(&base, &g[1], &[], &[]).is_err(), "jamais un fichier local annoncé par une playlist");
    }

    #[test]
    fn guide_suit_la_source() {
        let base = Base::en_memoire().unwrap();
        base.cnx.execute("INSERT INTO source (id, nom, type, adresse, epg_annonce) VALUES (1, 'A', 'm3u', 'x', 'http://g/e.xml')", []).unwrap();
        synchroniser_guide_de_source(&base, 1).unwrap();
        synchroniser_guide_de_source(&base, 1).unwrap();
        assert_eq!(guides(&base).unwrap().len(), 1, "jamais deux fois");
        base.cnx.execute("UPDATE source SET epg_annonce = NULL", []).unwrap();
        synchroniser_guide_de_source(&base, 1).unwrap();
        assert!(guides(&base).unwrap().is_empty());
    }

    /// Un film s'ouvre pendant la mise à jour du guide, même avec une
    /// seule connexion, sans réglage à toucher ; y compris pour une source ajoutée avant ce changement.
    #[test]
    fn un_film_s_ouvre_pendant_la_mise_a_jour_du_guide() {
        let d = dossier("guide-film");
        let chemin = d.join("b.sqlite");
        let c = Coeur::new(chemin.to_string_lossy().into()).unwrap();
        let s = c.ajouter_source("X".into(), TypeSource::Xtream, "http://127.0.0.1:9".into(), None).unwrap();
        let ouvrir = |c: &Coeur| {
            let src = &c.sources().unwrap()[0];
            let _guide = c.reserver_guide(src).unwrap();
            c.connexions_de(s, 1).prendre().map(|_| ())
        };
        assert!(ouvrir(&c).is_ok());
        c.base.lock().unwrap().cnx.execute_batch("UPDATE source SET guide_parallele = 0; PRAGMA user_version = 41").unwrap();
        drop(c);
        assert!(ouvrir(&Coeur::new(chemin.to_string_lossy().into()).unwrap()).is_ok(), "ancienne base");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[tokio::test]
    async fn guide_attend_si_la_source_est_pleine() {
        let d = dossier("guide-limite");
        let c = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let s = c.ajouter_source("X".into(), TypeSource::Xtream, "http://127.0.0.1:9".into(), None).unwrap();
        c.base.lock().unwrap().cnx.execute("UPDATE source SET epg_annonce = 'http://127.0.0.1:9/e.xml' WHERE id = ?1", [s]).unwrap();
        c.definir_guide_parallele(s, false).unwrap();
        // Une lecture occupe la seule place de la source : le guide attend la prochaine fois.
        let src = &c.sources().unwrap()[0];
        let _lecture = c.connexions_de(s, src.limite_connexions).prendre().unwrap();
        let r = c.actualiser_guides_a(vec![], vec![], None, MAINTENANT, &d).await.unwrap();
        assert!(r.guides[0].etat.as_deref().unwrap().contains("limite"), "{:?}", r.guides[0].etat);
        c.definir_guide_parallele(s, true).unwrap();
        let guide = c.reserver_guide(src).unwrap();
        assert!(c.sources().unwrap()[0].guide_parallele);
        drop(guide);
        c.definir_guide_parallele(s, false).unwrap();
        assert!(matches!(c.reserver_guide(src), Err(Erreur::LimiteAtteinte)));
        std::fs::remove_dir_all(d).unwrap();
    }
}
