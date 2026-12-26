// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Lecture progressive d'un guide XMLTV (format public), compressé en gzip ou non.
//! Rien n'est gardé en mémoire : chaque chaîne et chaque programme sont rendus un par un.

use std::io::{BufRead, BufReader, Read};

use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

/// Chaîne annoncée par le guide (`<channel id>` et ses `<display-name>`).
#[derive(Debug, Clone, PartialEq)]
pub struct Canal {
    pub identifiant: String,
    pub noms: Vec<String>,
}

/// Programme, heures en secondes UTC depuis 1970.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Programme {
    pub identifiant: String,
    pub debut: i64,
    pub fin: i64,
    pub titre: String,
    pub sous_titre: Option<String>,
    pub description: Option<String>,
    pub categorie: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Element {
    Canal(Canal),
    Programme(Programme),
}

/// Lit le guide et rend chaque élément à `rendre`. Les programmes hors de `[debut, fin[`
/// (secondes UTC) sont ignorés. Une erreur (fichier tronqué, XML cassé) est rendue telle quelle :
/// c'est à l'appelant de garder l'ancien guide.
pub fn lire(source: impl Read, fenetre: (i64, i64), mut rendre: impl FnMut(Element)) -> Result<(), String> {
    let mut entree = BufReader::new(source);
    // Gzip reconnu à sa signature (1f 8b), pas au nom du fichier.
    let gzip = entree.fill_buf().map_err(|e| e.to_string())?.starts_with(&[0x1f, 0x8b]);
    if gzip {
        lire_xml(BufReader::new(flate2::bufread::MultiGzDecoder::new(entree)), fenetre, &mut rendre)
    } else {
        lire_xml(entree, fenetre, &mut rendre)
    }
}

/// Champ texte en cours de lecture dans un `<channel>` ou un `<programme>`.
#[derive(Clone, Copy, PartialEq)]
enum Champ {
    Aucun,
    Nom,
    Titre,
    SousTitre,
    Description,
    Categorie,
}

fn lire_xml(entree: impl BufRead, fenetre: (i64, i64), rendre: &mut impl FnMut(Element)) -> Result<(), String> {
    let mut lecteur = Reader::from_reader(entree);
    let mut tampon = Vec::new();
    let mut canal: Option<Canal> = None;
    let mut programme: Option<Programme> = None;
    let mut champ = Champ::Aucun;
    let mut texte = String::new();
    // `<tv>` ouvert puis fermé : sinon le fichier est tronqué ou n'est pas un guide (page d'erreur…).
    let (mut tv_ouvert, mut tv_ferme) = (false, false);
    loop {
        let evenement = lecteur
            .read_event_into(&mut tampon)
            .map_err(|e| format!("guide illisible vers l'octet {} : {e}", lecteur.error_position()))?;
        match evenement {
            Event::Eof => break,
            // `<channel id="…"/>` : chaîne annoncée sans nom.
            Event::Empty(e) if e.name().as_ref() == "channel" => {
                if let Some(identifiant) = attribut(&e, "id") {
                    rendre(Element::Canal(Canal { identifiant, noms: Vec::new() }));
                }
            }
            Event::Start(e) => match e.name().as_ref() {
                "tv" => tv_ouvert = true,
                "channel" => {
                    canal = attribut(&e, "id").map(|identifiant| Canal { identifiant, noms: Vec::new() });
                }
                "programme" => programme = debut_programme(&e),
                nom => {
                    champ = match nom {
                        "display-name" if canal.is_some() => Champ::Nom,
                        "title" if programme.is_some() => Champ::Titre,
                        "sub-title" if programme.is_some() => Champ::SousTitre,
                        "desc" if programme.is_some() => Champ::Description,
                        "category" if programme.is_some() => Champ::Categorie,
                        _ => Champ::Aucun,
                    };
                    texte.clear();
                }
            },
            Event::Text(t) if champ != Champ::Aucun => {
                texte.push_str(&t.xml10_content());
            }
            Event::CData(t) if champ != Champ::Aucun => {
                texte.push_str(&t.into_inner());
            }
            Event::GeneralRef(r) if champ != Champ::Aucun => {
                if let Some(c) = r.resolve_char_ref().map_err(|e| e.to_string())? {
                    texte.push(c);
                } else {
                    texte.push_str(quick_xml::escape::resolve_xml_entity(&r).unwrap_or(""));
                }
            }
            Event::End(e) => match e.name().as_ref() {
                "tv" => tv_ferme = true,
                "channel" => {
                    if let Some(c) = canal.take() {
                        rendre(Element::Canal(c));
                    }
                }
                "programme" => {
                    if let Some(p) = programme.take() {
                        if !p.titre.is_empty() && p.fin > fenetre.0 && p.debut < fenetre.1 {
                            rendre(Element::Programme(p));
                        }
                    }
                }
                _ => {
                    let valeur = texte.trim().to_string();
                    // On garde la première valeur de chaque champ (la première langue proposée).
                    match (champ, canal.as_mut(), programme.as_mut()) {
                        (Champ::Nom, Some(c), _) if !valeur.is_empty() => c.noms.push(valeur),
                        (Champ::Titre, _, Some(p)) if p.titre.is_empty() => p.titre = valeur,
                        (Champ::SousTitre, _, Some(p)) => p.sous_titre = p.sous_titre.take().or(Some(valeur)),
                        (Champ::Description, _, Some(p)) => p.description = p.description.take().or(Some(valeur)),
                        (Champ::Categorie, _, Some(p)) => p.categorie = p.categorie.take().or(Some(valeur)),
                        _ => {}
                    }
                    champ = Champ::Aucun;
                }
            },
            _ => {}
        }
        tampon.clear();
    }
    if tv_ouvert && tv_ferme { Ok(()) } else { Err("guide tronqué ou au mauvais format".into()) }
}

fn attribut(e: &BytesStart, nom: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == nom)
        .and_then(|a| a.normalized_value(quick_xml::XmlVersion::Implicit1_0).ok().map(|v| v.trim().to_string()))
        .filter(|v| !v.is_empty())
}

/// `<programme start stop channel>` ; sans heure de fin lisible, le programme est ignoré.
// Limite : un programme sans `stop` est ignoré ; le déduire du suivant si des guides réels en manquent.
fn debut_programme(e: &BytesStart) -> Option<Programme> {
    let debut = heure_utc(&attribut(e, "start")?)?;
    let fin = heure_utc(&attribut(e, "stop")?)?;
    (fin > debut).then(|| Programme {
        identifiant: attribut(e, "channel").unwrap_or_default(),
        debut,
        fin,
        ..Default::default()
    })
    .filter(|p| !p.identifiant.is_empty())
}

/// Heure XMLTV `AAAAMMJJhhmmss ±hhmm` (secondes et décalage facultatifs ; sans décalage : UTC)
/// en secondes UTC depuis 1970.
pub fn heure_utc(texte: &str) -> Option<i64> {
    let mut parties = texte.split_whitespace();
    let date = parties.next()?;
    let chiffre = |a: usize, b: usize| date.get(a..b).filter(|s| s.bytes().all(|c| c.is_ascii_digit()))?.parse::<i64>().ok();
    let (an, mois, jour) = (chiffre(0, 4)?, chiffre(4, 6)?, chiffre(6, 8)?);
    let (h, min) = (chiffre(8, 10).unwrap_or(0), chiffre(10, 12).unwrap_or(0));
    let s = chiffre(12, 14).unwrap_or(0);
    if !(1..=12).contains(&mois) || !(1..=31).contains(&jour) || h > 23 || min > 59 || s > 60 {
        return None;
    }
    let decalage = match parties.next() {
        Some(d) if d.len() == 5 && (d.starts_with('+') || d.starts_with('-')) => {
            let v: i64 = d[1..].parse().ok()?;
            let secondes = (v / 100) * 3600 + (v % 100) * 60;
            if d.starts_with('-') { -secondes } else { secondes }
        }
        Some(_) => return None,
        None => 0,
    };
    Some(jours_depuis_1970(an, mois, jour) * 86_400 + h * 3600 + min * 60 + s - decalage)
}

/// Nombre de jours entre le 1er janvier 1970 et la date (calendrier grégorien).
pub(crate) fn jours_depuis_1970(an: i64, mois: i64, jour: i64) -> i64 {
    let a = if mois <= 2 { an - 1 } else { an };
    let ere = a.div_euclid(400);
    let annee_ere = a - ere * 400;
    let jour_annee = (153 * ((mois + 9) % 12) + 2) / 5 + jour - 1;
    let jour_ere = annee_ere * 365 + annee_ere / 4 - annee_ere / 100 + jour_annee;
    ere * 146_097 + jour_ere - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const GUIDE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<tv>
  <channel id="TF1.fr"><display-name lang="fr">TF1</display-name><display-name>TF1 HD</display-name></channel>
  <channel id="sans-nom"></channel>
  <channel id="vide"/>
  <programme start="20261210200000 +0100" stop="20261210203000 +0100" channel="TF1.fr">
    <title lang="fr">Journal de 20 h</title><title lang="en">News</title>
    <sub-title>Édition du soir</sub-title>
    <desc>Infos &amp; météo &#233;</desc>
    <category>Information</category>
  </programme>
  <programme start="20261210203000 +0000" stop="20261210220000 +0000" channel="TF1.fr"><title><![CDATA[Film <inédit>]]></title></programme>
  <programme start="20261210220000 +0200" stop="20261210230000 +0200" channel="TF1.fr"><title>Été</title></programme>
  <programme start="20300101000000 +0000" stop="20300101010000 +0000" channel="TF1.fr"><title>Trop tard</title></programme>
  <programme start="20261210230000" channel="TF1.fr"><title>Sans fin</title></programme>
</tv>"#;

    /// Le 10/12/2026 à 00:00 UTC, et une fenêtre de deux jours.
    const MINUIT: i64 = 1_796_860_800;
    const FENETRE: (i64, i64) = (MINUIT, MINUIT + 2 * 86_400);

    fn tout(octets: &[u8]) -> Result<Vec<Element>, String> {
        let mut v = Vec::new();
        lire(octets, FENETRE, |e| v.push(e))?;
        Ok(v)
    }

    fn programmes(v: &[Element]) -> Vec<&Programme> {
        v.iter().filter_map(|e| if let Element::Programme(p) = e { Some(p) } else { None }).collect()
    }

    #[test]
    fn minuit_de_reference_juste() {
        assert_eq!(heure_utc("20261210000000 +0000"), Some(MINUIT));
        assert_eq!(heure_utc("19700101000000"), Some(0));
        assert_eq!(heure_utc("20240229120000 +0000"), Some(1_709_208_000));
        assert_eq!(heure_utc("2026121"), None);
        assert_eq!(heure_utc("20261310000000"), None);
        assert_eq!(heure_utc("20261210000000 Europe"), None);
    }

    #[test]
    fn heures_converties_en_utc() {
        let v = tout(GUIDE.as_bytes()).unwrap();
        let p = programmes(&v);
        // 20:00 à Paris (+0100) = 19:00 UTC ; 20:30 +0000 = 20:30 UTC ; 22:00 +0200 = 20:00 UTC.
        assert_eq!(p[0].debut, MINUIT + 19 * 3600);
        assert_eq!(p[0].fin, MINUIT + 19 * 3600 + 1800);
        assert_eq!(p[1].debut, MINUIT + 20 * 3600 + 1800);
        assert_eq!(p[2].debut, MINUIT + 20 * 3600);
    }

    #[test]
    fn champs_et_caracteres_speciaux() {
        let v = tout(GUIDE.as_bytes()).unwrap();
        assert_eq!(v[0], Element::Canal(Canal { identifiant: "TF1.fr".into(), noms: vec!["TF1".into(), "TF1 HD".into()] }));
        assert_eq!(v[1], Element::Canal(Canal { identifiant: "sans-nom".into(), noms: vec![] }));
        assert_eq!(v[2], Element::Canal(Canal { identifiant: "vide".into(), noms: vec![] }));
        let p = programmes(&v);
        assert_eq!(p[0].titre, "Journal de 20 h");
        assert_eq!(p[0].sous_titre.as_deref(), Some("Édition du soir"));
        assert_eq!(p[0].description.as_deref(), Some("Infos & météo é"));
        assert_eq!(p[0].categorie.as_deref(), Some("Information"));
        assert_eq!(p[1].titre, "Film <inédit>");
    }

    #[test]
    fn hors_fenetre_ignore() {
        let v = tout(GUIDE.as_bytes()).unwrap();
        let titres: Vec<_> = programmes(&v).iter().map(|p| p.titre.clone()).collect();
        assert_eq!(titres, ["Journal de 20 h", "Film <inédit>", "Été"]);
    }

    #[test]
    fn gzip_lu_comme_le_texte() {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(GUIDE.as_bytes()).unwrap();
        assert_eq!(tout(&gz.finish().unwrap()).unwrap(), tout(GUIDE.as_bytes()).unwrap());
    }

    #[test]
    fn guide_casse_rend_une_erreur() {
        let tronque = &GUIDE.as_bytes()[..GUIDE.len() / 2];
        assert!(tout(tronque).is_err());
        assert!(tout(b"<tv><programme></tv>").is_err());
        assert!(tout(b"<html>Erreur 404</html>").is_err());
        assert!(tout(b"").is_err());
    }
}
