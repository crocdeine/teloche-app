// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Pack de logos en .zip : chaque image s'appelle comme la chaîne dans le
//! dictionnaire (`TF1.fr.png`, `France3.fr@Alpes.png`), ou comme la plateforme (`plateforme-netflix.png`). Manifeste `pack.json` facultatif (nom, version,
//! alias). Plusieurs packs : le dernier importé remplace les logos de même nom.
//! Lecture du .zip avec `flate2` (déjà utilisé pour les guides) : une archive peut être piégée, donc
//! seul le nom du fichier est gardé (jamais son dossier), images PNG/JPEG/WebP vérifiées par leur
//! en-tête, taille de chaque image bornée, somme de contrôle vérifiée. Pas de limite au poids du pack : l'archive est lue morceau par morceau, jamais chargée entière en mémoire.

use crate::Erreur;
use crate::api::Coeur;
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::os::unix::fs::FileExt;
use std::path::Path;

const TAILLE_MAX_IMAGE: u64 = 4 * 1024 * 1024;
/// Maximum du format ZIP classique.
const ENTREES_MAX: usize = 65_534;

/// Taille permise une fois ouverte : des images ne se compriment presque pas, une archive qui gonfle
/// plus de dix fois est piégée (elle remplirait le disque).
fn taille_max_ouverte(archive: u64) -> u64 {
    archive.saturating_mul(10).saturating_add(64 * 1024 * 1024)
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct BilanPack {
    /// Nom du pack (manifeste), sinon vide.
    pub nom: String,
    pub fichiers: Vec<FichierPack>,
    pub version: String,
    pub reconnus: u32,
    pub inconnus: Vec<String>,
    /// Fichiers écartés (pas une image, trop gros, chiffrés, abîmés).
    pub ecartes: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FichierPack {
    pub chaine: String,
    pub fichier: String,
}

struct Entree {
    nom: String,
    methode: u16,
    chiffree: bool,
    crc: u32,
    taille: u64,
    taille_comprimee: u64,
    debut_local: u64,
}

fn u16_a(o: &[u8], i: usize) -> Option<u16> {
    o.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}
fn u32_a(o: &[u8], i: usize) -> Option<u32> {
    o.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn invalide(m: &str) -> Erreur {
    Erreur::ReponseInvalide(format!("pack de logos : {m}"))
}

fn morceau(f: &File, debut: u64, taille: usize) -> Option<Vec<u8>> {
    let mut o = vec![0; taille];
    f.read_exact_at(&mut o, debut).ok().map(|_| o)
}

/// Répertoire central de l'archive (format ZIP classique, sans ZIP64).
fn entrees(f: &File, taille: u64) -> Result<Vec<Entree>, Erreur> {
    let queue = taille.min(22 + 65_535);
    let o = morceau(f, taille - queue, queue as usize).ok_or_else(|| invalide("fichier illisible"))?;
    let fin = (0..o.len().saturating_sub(21))
        .rev()
        .find(|&i| u32_a(&o, i) == Some(0x0605_4b50))
        .ok_or_else(|| invalide("ce n'est pas un fichier .zip"))?;
    let nombre = u16_a(&o, fin + 10).unwrap_or(0) as usize;
    let debut = u32_a(&o, fin + 16).unwrap_or(u32::MAX);
    if nombre > ENTREES_MAX || debut == u32::MAX {
        return Err(invalide("archive de plus de 4 Go ou de 65 534 fichiers (format ZIP64)"));
    }
    // Le répertoire va jusqu'à l'enregistrement de fin.
    let taille_repertoire = (taille - queue + fin as u64).checked_sub(debut as u64).ok_or_else(|| invalide("répertoire abîmé"))?;
    // 46 octets et trois champs de 65 535 au plus par entrée ; 64 Mo suffisent à 65 534 noms ordinaires.
    if taille_repertoire > 64 * 1024 * 1024 {
        return Err(invalide("répertoire abîmé"));
    }
    let o = &morceau(f, debut as u64, taille_repertoire as usize).ok_or_else(|| invalide("répertoire abîmé"))?[..];
    let mut i = 0;
    let mut liste = Vec::with_capacity(nombre);
    for _ in 0..nombre {
        let lire = |d: usize| u32_a(o, i + d).ok_or_else(|| invalide("répertoire abîmé"));
        if lire(0)? != 0x0201_4b50 {
            return Err(invalide("répertoire abîmé"));
        }
        let court = |d: usize| u16_a(o, i + d).map(usize::from).ok_or_else(|| invalide("répertoire abîmé"));
        let (n, e, c) = (court(28)?, court(30)?, court(32)?);
        let nom = o.get(i + 46..i + 46 + n).ok_or_else(|| invalide("répertoire abîmé"))?;
        liste.push(Entree {
            nom: String::from_utf8_lossy(nom).into_owned(),
            methode: court(10)? as u16,
            chiffree: court(8)? & 1 == 1,
            crc: lire(16)?,
            taille_comprimee: lire(20)? as u64,
            taille: lire(24)? as u64,
            debut_local: lire(42)? as u64,
        });
        i += 46 + n + e + c;
    }
    Ok(liste)
}

/// Contenu décompressé d'une entrée, `None` si elle est refusée (méthode, taille, somme de contrôle).
fn contenu(f: &File, e: &Entree) -> Option<Vec<u8>> {
    if e.chiffree || e.taille > TAILLE_MAX_IMAGE || e.taille_comprimee > TAILLE_MAX_IMAGE + 65_536 {
        return None;
    }
    let local = morceau(f, e.debut_local, 30)?;
    if u32_a(&local, 0)? != 0x0403_4b50 {
        return None;
    }
    let debut = e.debut_local + 30 + u16_a(&local, 26)? as u64 + u16_a(&local, 28)? as u64;
    let brut = &morceau(f, debut, e.taille_comprimee as usize)?[..];
    let mut sortie = Vec::new();
    match e.methode {
        0 if e.taille_comprimee == e.taille => sortie.extend_from_slice(brut),
        8 => {
            flate2::read::DeflateDecoder::new(brut).take(e.taille + 1).read_to_end(&mut sortie).ok()?;
        }
        _ => return None,
    }
    let mut crc = flate2::Crc::new();
    crc.update(&sortie);
    (sortie.len() as u64 == e.taille && crc.sum() == e.crc).then_some(sortie)
}

/// Extension sûre déduite des premiers octets, jamais du nom.
fn format_image(o: &[u8]) -> Option<&'static str> {
    if o.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if o.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if o.len() > 12 && &o[..4] == b"RIFF" && &o[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// Identifiant de chaîne tiré du nom de fichier (`dossier/TF1.fr.png` → `TF1.fr`), `None` si suspect.
fn identifiant(nom: &str) -> Option<String> {
    let fichier = nom.rsplit(['/', '\\']).next()?;
    let (base, ext) = fichier.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    let ok = !base.is_empty()
        && !base.starts_with('.')
        && !nom.starts_with("__MACOSX")
        && ["png", "jpg", "jpeg", "webp"].contains(&ext.as_str())
        && base.chars().all(|c| c.is_alphanumeric() || "._-@+&'!".contains(c));
    ok.then(|| base.to_owned())
}

/// Prépare les images dans un dossier temporaire, sans écraser les doublons ni les logos installés.
pub fn preparer_pack(zip: &Path, dossier: &Path, connues: &HashSet<String>) -> Result<BilanPack, Erreur> {
    let o = File::open(zip).map_err(|_| invalide("fichier inaccessible"))?;
    let taille = o.metadata().map_err(|_| invalide("fichier inaccessible"))?.len();
    let maximum = taille_max_ouverte(taille);
    let liste = entrees(&o, taille)?;
    if liste.iter().map(|e| e.taille).sum::<u64>() > maximum {
        return Err(invalide("archive anormale : bien plus grosse une fois ouverte"));
    }
    let mut bilan = BilanPack::default();
    let mut alias: Vec<(String, Vec<String>)> = Vec::new();
    let mut manifestes = liste.iter().filter(|e| e.nom.rsplit('/').next() == Some("pack.json"));
    if let Some(entree) = manifestes.next() {
        if manifestes.next().is_some() { return Err(invalide("plusieurs manifestes")); }
        let m = contenu(&o, entree).ok_or_else(|| invalide("manifeste endommagé"))?;
        let v: serde_json::Value = serde_json::from_slice(&m).map_err(|e| invalide(&format!("pack.json illisible ({e})")))?;
        bilan.version = v["version"].as_str().unwrap_or_default().chars().take(80).collect();
        bilan.nom = v["nom"].as_str().unwrap_or_default().chars().take(80).collect();
        if let Some(a) = v["alias"].as_object() {
            alias = a
                .iter()
                .map(|(k, l)| (k.clone(), l.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect()))
                .collect();
        }
    }
    std::fs::create_dir_all(dossier).map_err(|e| invalide(&e.to_string()))?;
    let mut total = 0u64;
    for (index, e) in liste.iter().enumerate().filter(|(_, e)| !e.nom.ends_with('/') && e.nom.rsplit('/').next() != Some("pack.json")) {
        let (Some(id), Some(octets)) = (identifiant(&e.nom), contenu(&o, e)) else {
            bilan.ecartes += 1;
            continue;
        };
        let Some(ext) = format_image(&octets) else {
            bilan.ecartes += 1;
            continue;
        };
        let mut ids = vec![id.clone()];
        ids.extend(alias.iter().filter(|(k, _)| *k == id).flat_map(|(_, l)| l.iter().filter_map(|x| identifiant(&format!("{x}.png")))));
        let fichier = format!("{index}.{ext}");
        let mut ecrit = false;
        for id in ids {
            if bilan.fichiers.len() + bilan.inconnus.len() >= ENTREES_MAX {
                return Err(invalide("trop de correspondances"));
            }
            if !connues.contains(&id) {
                bilan.inconnus.push(id);
                continue;
            }
            // Les alias peuvent multiplier la taille installée sans agrandir le ZIP.
            total += octets.len() as u64;
            if total > maximum {
                return Err(invalide("trop volumineux avec les alias"));
            }
            if !ecrit {
                std::fs::write(dossier.join(&fichier), &octets).map_err(|_| invalide("copie impossible, vérifiez la place libre sur l'appareil"))?;
                ecrit = true;
            }
            bilan.fichiers.push(FichierPack { chaine: id, fichier: fichier.clone() });
            bilan.reconnus += 1;
        }
    }
    bilan.inconnus.sort();
    Ok(bilan)
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    /// Prépare un pack de logos .zip dans un dossier temporaire, hors du fil appelant.
    /// `plateformes` : identifiants acceptés en plus des chaînes de la base.
    pub async fn preparer_pack_logos(&self, zip: String, dossier_logos: String, plateformes: Vec<String>) -> Result<BilanPack, Erreur> {
        let mut connues: HashSet<String> = {
            let base = self.base.lock().unwrap();
            let mut req = base.cnx.prepare("SELECT id FROM chaine WHERE origine <> 'rubrique'")?;
            req.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?
        };
        connues.extend(plateformes);
        tokio::task::spawn_blocking(move || preparer_pack(Path::new(&zip), Path::new(&dossier_logos), &connues))
            .await
            .map_err(|e| Erreur::Base(format!("import interrompu : {e}")))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n0000";

    /// Archive ZIP minimale (entrées non compressées ou compressées) pour les tests.
    fn zip(fichiers: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let (mut corps, mut central) = (Vec::new(), Vec::new());
        for (nom, octets, comprimer) in fichiers {
            let mut crc = flate2::Crc::new();
            crc.update(octets);
            let donnees = if *comprimer {
                let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                std::io::Write::write_all(&mut e, octets).unwrap();
                e.finish().unwrap()
            } else {
                octets.to_vec()
            };
            let methode: u16 = if *comprimer { 8 } else { 0 };
            let debut = corps.len() as u32;
            let entete = |sig: u32, central: bool| {
                let mut h = sig.to_le_bytes().to_vec();
                if central {
                    h.extend(20u16.to_le_bytes());
                }
                h.extend(20u16.to_le_bytes());
                h.extend(0u16.to_le_bytes());
                h.extend(methode.to_le_bytes());
                h.extend([0u8; 4]);
                h.extend(crc.sum().to_le_bytes());
                h.extend((donnees.len() as u32).to_le_bytes());
                h.extend((octets.len() as u32).to_le_bytes());
                h.extend((nom.len() as u16).to_le_bytes());
                h.extend(0u16.to_le_bytes());
                if central {
                    h.extend([0u8; 6]);
                    h.extend([0u8; 4]);
                    h.extend(debut.to_le_bytes());
                }
                h.extend(nom.as_bytes());
                h
            };
            corps.extend(entete(0x0403_4b50, false));
            corps.extend(&donnees);
            central.extend(entete(0x0201_4b50, true));
        }
        let debut_central = corps.len() as u32;
        let n = fichiers.len() as u16;
        let mut fin = 0x0605_4b50u32.to_le_bytes().to_vec();
        fin.extend([0u8; 4]);
        fin.extend(n.to_le_bytes());
        fin.extend(n.to_le_bytes());
        fin.extend((central.len() as u32).to_le_bytes());
        fin.extend(debut_central.to_le_bytes());
        fin.extend(0u16.to_le_bytes());
        [corps, central, fin].concat()
    }

    #[test]
    fn pack_importe_avec_securite() {
        let d = std::env::temp_dir().join(format!("teloche-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let archive = zip(&[
            ("pack.json", br#"{"nom":"Essai","alias":{"TF1.fr":["TF1.fr@Plus1"]}}"#, false),
            ("logos/TF1.fr.png", PNG, true),
            ("../../echappe.fr.png", PNG, false),
            ("Inconnue.xx.png", PNG, false),
            ("faux.fr.png", b"pas une image", false),
            ("__MACOSX/._TF1.fr.png", PNG, false),
            ("notes.txt", b"x", false),
        ]);
        std::fs::write(d.join("p.zip"), archive).unwrap();
        let connues: HashSet<String> = ["TF1.fr", "TF1.fr@Plus1", "echappe.fr"].map(String::from).into();
        let logos = d.join("logos");
        let b = preparer_pack(&d.join("p.zip"), &logos, &connues).unwrap();
        assert_eq!(b.nom, "Essai");
        assert_eq!(b.reconnus, 3, "TF1, son alias +1, et le fichier au chemin piégé ramené à son nom");
        assert_eq!(b.inconnus, ["Inconnue.xx"]);
        assert!(!logos.join("Inconnue.xx.png").exists());
        assert_eq!(b.ecartes, 3);
        assert_eq!(b.fichiers[1].chaine, "TF1.fr@Plus1");
        assert_eq!(std::fs::read_dir(&logos).unwrap().count(), 2);
        assert!(b.fichiers.iter().all(|f| logos.join(&f.fichier).exists()));
        assert!(!d.join("echappe.fr.png").exists() && !std::env::temp_dir().join("echappe.fr.png").exists());
        assert!(preparer_pack(&d.join("pack.json-absent"), &logos, &connues).is_err());
        std::fs::write(d.join("x.zip"), b"pas un zip").unwrap();
        assert!(preparer_pack(&d.join("x.zip"), &logos, &connues).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Un logo par chaîne et par plateforme dépasse vite 300 Mo.
    #[test]
    fn pack_de_plus_de_300_mo() {
        let d = std::env::temp_dir().join(format!("teloche-pack-gros-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut image = PNG.to_vec();
        image.resize(4 * 1024 * 1024, 7);
        let noms: Vec<String> = (0..80).map(|i| format!("Chaine{i}.fr.png")).collect();
        let archive = zip(&noms.iter().map(|n| (n.as_str(), image.as_slice(), false)).collect::<Vec<_>>());
        std::fs::write(d.join("p.zip"), archive).unwrap();
        let connues: HashSet<String> = noms.iter().map(|n| n.trim_end_matches(".png").to_owned()).collect();
        let b = preparer_pack(&d.join("p.zip"), &d.join("logos"), &connues);
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(b.unwrap().reconnus, 80);
    }

    /// Petite archive qui gonfle énormément une fois ouverte : refusée avant d'écrire quoi que ce soit.
    #[test]
    fn archive_piegee_refusee() {
        let d = std::env::temp_dir().join(format!("teloche-pack-piege-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut image = PNG.to_vec();
        image.resize(4 * 1024 * 1024, 0);
        let noms: Vec<String> = (0..30).map(|i| format!("Chaine{i}.fr.png")).collect();
        std::fs::write(d.join("p.zip"), zip(&noms.iter().map(|n| (n.as_str(), image.as_slice(), true)).collect::<Vec<_>>())).unwrap();
        let connues: HashSet<String> = noms.iter().map(|n| n.trim_end_matches(".png").to_owned()).collect();
        let refusee = preparer_pack(&d.join("p.zip"), &d.join("logos"), &connues).is_err();
        let rien = !d.join("logos").exists();
        std::fs::remove_dir_all(&d).unwrap();
        assert!(refusee && rien);
    }
}
