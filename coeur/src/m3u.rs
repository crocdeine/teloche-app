// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Lecture d'une playlist M3U en flux, ligne par ligne.

use std::io::BufRead;

#[derive(Debug, Default, PartialEq)]
pub struct EntreeM3u {
    pub nom: String,
    pub tvg_id: Option<String>,
    pub tvg_name: Option<String>,
    pub tvg_logo: Option<String>,
    pub groupe: Option<String>,
    pub adresse: String,
}

/// Itère sur les entrées ; `epg` est l'adresse du guide annoncée dans `#EXTM3U`.
pub struct LecteurM3u<R> {
    lecteur: R,
    tampon: Vec<u8>,
    en_attente: Option<EntreeM3u>,
    pub epg: Option<String>,
}

pub fn lire_m3u<R: BufRead>(lecteur: R) -> LecteurM3u<R> {
    let mut l = LecteurM3u { lecteur, tampon: Vec::new(), en_attente: None, epg: None };
    // Lit l'en-tête tout de suite pour que `epg` soit connu avant la première entrée.
    while let Some(ligne) = l.ligne_suivante() {
        if ligne.is_empty() {
            continue;
        }
        if ligne.starts_with("#EXTM3U") {
            let attributs = attributs(&ligne);
            l.epg = valeur(&attributs, "url-tvg").or_else(|| valeur(&attributs, "x-tvg-url"));
        } else {
            l.traiter(ligne);
        }
        break;
    }
    l
}

impl<R: BufRead> LecteurM3u<R> {
    /// Ligne suivante sans fin de ligne ni BOM ; Latin-1 si ce n'est pas de l'UTF-8.
    fn ligne_suivante(&mut self) -> Option<String> {
        self.tampon.clear();
        // Limite : une erreur de lecture termine la liste ; à remonter si un cas réel le demande.
        if self.lecteur.read_until(b'\n', &mut self.tampon).ok()? == 0 {
            return None;
        }
        let octets = self.tampon.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&self.tampon);
        let texte = match std::str::from_utf8(octets) {
            Ok(t) => t.to_string(),
            Err(_) => octets.iter().map(|&o| o as char).collect(),
        };
        Some(texte.trim().to_string())
    }

    /// Traite une ligne ; renvoie une entrée complète quand une adresse suit un `#EXTINF`.
    fn traiter(&mut self, ligne: String) -> Option<EntreeM3u> {
        if let Some(reste) = ligne.strip_prefix("#EXTINF:") {
            self.en_attente = Some(lire_extinf(reste));
        } else if !ligne.is_empty() && !ligne.starts_with('#') {
            if let Some(mut entree) = self.en_attente.take() {
                entree.adresse = ligne;
                return Some(entree);
            }
        }
        None
    }
}

impl<R: BufRead> Iterator for LecteurM3u<R> {
    type Item = EntreeM3u;
    fn next(&mut self) -> Option<EntreeM3u> {
        loop {
            let ligne = self.ligne_suivante()?;
            if let Some(entree) = self.traiter(ligne) {
                return Some(entree);
            }
        }
    }
}

fn lire_extinf(reste: &str) -> EntreeM3u {
    // Le nom suit la première virgule hors guillemets.
    let mut entre_guillemets = false;
    let coupure = reste.char_indices().find(|&(_, c)| {
        if c == '"' {
            entre_guillemets = !entre_guillemets;
        }
        c == ',' && !entre_guillemets
    });
    let (tete, nom) = match coupure {
        Some((i, _)) => (&reste[..i], reste[i + 1..].trim()),
        None => (reste, ""),
    };
    let a = attributs(tete);
    EntreeM3u {
        nom: nom.to_string(),
        tvg_id: valeur(&a, "tvg-id"),
        tvg_name: valeur(&a, "tvg-name"),
        tvg_logo: valeur(&a, "tvg-logo"),
        groupe: valeur(&a, "group-title"),
        adresse: String::new(),
    }
}

/// Paires `cle="valeur"` d'une ligne.
fn attributs(texte: &str) -> Vec<(String, String)> {
    let mut paires = Vec::new();
    let mut reste = texte;
    while let Some(i) = reste.find("=\"") {
        let cle = reste[..i].rsplit(|c: char| c.is_whitespace() || c == ',').next().unwrap_or("");
        let apres = &reste[i + 2..];
        let Some(fin) = apres.find('"') else { break };
        paires.push((cle.to_ascii_lowercase(), apres[..fin].to_string()));
        reste = &apres[fin + 1..];
    }
    paires
}

fn valeur(attributs: &[(String, String)], cle: &str) -> Option<String> {
    attributs.iter().find(|(c, v)| c == cle && !v.is_empty()).map(|(_, v)| v.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lire(texte: &[u8]) -> (Option<String>, Vec<EntreeM3u>) {
        let mut l = lire_m3u(texte);
        let epg = l.epg.take();
        (epg, l.collect())
    }

    #[test]
    fn extrait_propre() {
        let (epg, e) = lire(
            b"#EXTM3U url-tvg=\"http://guide/epg.xml\"\n\
              #EXTINF:-1 tvg-id=\"TF1.fr\" tvg-name=\"TF1\" tvg-logo=\"http://l/tf1.png\" group-title=\"France\",TF1 HD\n\
              http://h/1.ts\n",
        );
        assert_eq!(epg.as_deref(), Some("http://guide/epg.xml"));
        assert_eq!(
            e,
            [EntreeM3u {
                nom: "TF1 HD".into(),
                tvg_id: Some("TF1.fr".into()),
                tvg_name: Some("TF1".into()),
                tvg_logo: Some("http://l/tf1.png".into()),
                groupe: Some("France".into()),
                adresse: "http://h/1.ts".into(),
            }]
        );
    }

    #[test]
    fn bom_crlf_et_lignes_vides() {
        let (epg, e) = lire(b"\xEF\xBB\xBF#EXTM3U x-tvg-url=\"g\"\r\n\r\n#EXTINF:-1,France 2\r\n\r\nhttp://h/2.ts\r\n");
        assert_eq!(epg.as_deref(), Some("g"));
        assert_eq!(e.len(), 1);
        assert_eq!((e[0].nom.as_str(), e[0].adresse.as_str()), ("France 2", "http://h/2.ts"));
    }

    #[test]
    fn ligne_latin1() {
        let (_, e) = lire(b"#EXTM3U\n#EXTINF:-1,T\xE9l\xE9\nhttp://h/3.ts\n");
        assert_eq!(e[0].nom, "Télé");
    }

    #[test]
    fn attribut_inconnu_et_virgule_dans_le_nom() {
        let (_, e) = lire(b"#EXTM3U\n#EXTINF:-1 catchup=\"a,b\" tvg-id=\"x\",Info, en continu\nhttp://h/4.ts\n");
        assert_eq!(e[0].nom, "Info, en continu");
        assert_eq!(e[0].tvg_id.as_deref(), Some("x"));
    }

    #[test]
    fn extinf_sans_adresse_ignore_et_sans_entete() {
        let (_, e) = lire(b"#EXTINF:-1,Perdue\n#EXTINF:-1,Bonne\n#EXTVLCOPT:x=y\nhttp://h/5.ts\n#EXTINF:-1,Fin\n");
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].nom, "Bonne");
    }

    #[test]
    fn cent_mille_lignes_rapidement() {
        let mut texte = String::from("#EXTM3U\n");
        for i in 0..50_000 {
            texte.push_str(&format!("#EXTINF:-1 tvg-id=\"c{i}\" group-title=\"G\",Chaine {i}\nhttp://h/{i}.ts\n"));
        }
        let debut = std::time::Instant::now();
        let n = lire_m3u(texte.as_bytes()).count();
        let duree = debut.elapsed();
        assert_eq!(n, 50_000);
        let limite = if cfg!(debug_assertions) { 10 } else { 2 };
        assert!(duree.as_secs() < limite, "{duree:?}");
    }
}
