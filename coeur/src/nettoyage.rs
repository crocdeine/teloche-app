// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Nettoyage d'un nom brut en clé de comparaison.
//! Fonctions pures.

use serde_json::Value;
use std::collections::HashSet;

/// Bloc `regles` d'un dictionnaire ou d'une préconfiguration.
#[derive(Debug, Clone, Default)]
pub struct Regles {
    pub pays_acceptes: Vec<String>,
    pub pays_refuses: Vec<String>,
    /// Mentions de qualité et techniques : ignorées, la qualité vient de la mesure.
    pub bruit: HashSet<String>,
    /// Mentions de secours suivies d'un numéro (`BACKUP 1`, `BK1`) : la mention et son numéro sont retirés,
    /// sans quoi le numéro se collerait au nom (`CANAL+ LIVE 1 (backup 1)` deviendrait Canal+ Live 11).
    pub secours: Vec<String>,
    /// Groupes dont toutes les variantes sont ignorées (texte exact).
    pub groupes_ignores: HashSet<String>,
    /// Flux non reconnus : motifs (texte simplifié) qui les rangent en flux en continu ou en événement,
    /// et lignes à ne jamais montrer (décor, chaînes fermées ou étrangères dans une liste du pays).
    /// Radios : mots entiers (`RADIO`, `FM`), motifs du nom (`FRANCE BLEU`) et du groupe.
    pub radios_mots: Vec<String>,
    pub radios_noms: Vec<String>,
    /// Cherchés dans « GROUPE > NOM », pour tous les pays.
    pub radios_partout: Vec<String>,
    pub radios_groupes: Vec<String>,
    /// Motifs de groupe qui désignent le Canada (`QUEBEC`) même sous un préfixe `FR`.
    pub canada_groupes: Vec<String>,
    /// Groupes des Caraïbes françaises et d'Afrique : jamais la fiche de métropole.
    pub caraibes_groupes: Vec<String>,
    pub afrique_groupes: Vec<String>,
    /// Groupes pour adultes (« FOR ADULTS ») ; jamais d'après le nom (« La Sexta », « Adult Swim »).
    pub adultes_groupes: Vec<String>,
    pub flux_noms: Vec<String>,
    pub flux_groupes: Vec<String>,
    pub evenements_noms: Vec<String>,
    pub evenements_groupes: Vec<String>,
    /// Mots entiers qui annoncent un événement (« NBA », « REPLAY »).
    pub evenements_mots: Vec<String>,
    /// Mots qui, seuls, ne désignent aucune chaîne : « LIVE 3 », « SPORT EVENT » (événements), « KIDS MOVIES 2 » (flux).
    pub evenements_vagues: Vec<String>,
    pub flux_vagues: Vec<String>,
    /// Genre derrière une marque inconnue (« … COMEDY »), et rayon numéroté (« … MOVIES 12 ») : des sélections en boucle.
    pub flux_genres: Vec<String>,
    pub flux_catalogues: Vec<String>,
    pub ignores_motifs: Vec<String>,
    pub ignores_noms: Vec<String>,
    /// Préfixes des versions d'outre-mer (`FR-CAR`, `C+ REU`…) et leur catégorie (`Caraïbes`, `Réunion`) :
    /// une version d'outre-mer n'est jamais rattachée à la chaîne de métropole.
    pub outre_mer: Vec<(String, String)>,
}

/// Résultat du nettoyage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cle {
    Nom(String),
    /// Le nom vise un autre pays (`BE | TF1`) : pas de rattachement à la chaîne française.
    PaysRefuse,
    /// Rien d'utile après nettoyage (`HD`, `FR | 4K`).
    Vide,
}

impl Regles {
    /// Lit le bloc `regles` ; un champ absent vaut une liste vide.
    pub fn depuis_json(r: &Value) -> Regles {
        let liste = |cle: &str| -> Vec<String> {
            r[cle].as_array().into_iter().flatten().filter_map(|v| v.as_str()).map(str::to_uppercase).collect()
        };
        let sous = |bloc: &str, cle: &str| -> Vec<String> {
            r[bloc][cle].as_array().into_iter().flatten().filter_map(|v| v.as_str()).map(simplifier).collect()
        };
        let mut outre_mer: Vec<(String, String)> = r["prefixes_outre_mer"]
            .as_object()
            .into_iter()
            .flatten()
            .flat_map(|(cat, codes)| codes.as_array().into_iter().flatten().filter_map(|c| c.as_str()).map(move |c| (simplifier(c), cat.clone())))
            .collect();
        outre_mer.sort_by_key(|(c, _)| std::cmp::Reverse(c.len()));
        Regles {
            pays_refuses: liste("prefixes_pays_refuses").into_iter().chain(outre_mer.iter().map(|(c, _)| c.clone())).collect(),
            outre_mer,
            radios_mots: sous("radios", "mots"),
            radios_noms: sous("radios", "motifs_nom"),
            radios_partout: sous("radios", "motifs_partout"),
            radios_groupes: sous("radios", "motifs_groupe"),
            canada_groupes: liste("groupes_canada").iter().map(|m| simplifier(m)).collect(),
            caraibes_groupes: liste("groupes_caraibes").iter().map(|m| simplifier(m)).collect(),
            afrique_groupes: liste("groupes_afrique").iter().map(|m| simplifier(m)).collect(),
            adultes_groupes: liste("groupes_adultes").iter().map(|m| simplifier(m)).collect(),
            flux_noms: sous("flux_continu", "motifs_nom"),
            flux_groupes: sous("flux_continu", "motifs_groupe"),
            evenements_noms: sous("evenements", "motifs_nom"),
            evenements_groupes: sous("evenements", "motifs_groupe"),
            evenements_mots: sous("evenements", "mots"),
            evenements_vagues: sous("evenements", "passe_partout"),
            flux_vagues: sous("flux_continu", "passe_partout"),
            flux_genres: sous("flux_continu", "genres"),
            flux_catalogues: sous("flux_continu", "catalogues"),
            ignores_motifs: sous("ignores", "motifs_nom"),
            ignores_noms: r["ignores"]["noms"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).map(str::to_owned).collect(),
            pays_acceptes: liste("prefixes_pays_acceptes"),
            bruit: liste("mentions_qualite").into_iter().chain(liste("mentions_techniques")).collect(),
            secours: liste("mentions_numerotees"),
            groupes_ignores: r["groupes_ignores"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).map(str::to_owned).collect(),
        }
    }

    pub(crate) fn est_accepte(&self, code: &str) -> bool {
        self.pays_acceptes.iter().any(|p| p == code)
    }

    /// Catégorie d'outre-mer d'un nom (`FR-CAR| TF1` → `Caraïbes`) et le nom sans ce préfixe.
    pub fn outre_mer<'a>(&self, nom: &'a str) -> Option<(&str, &'a str)> {
        let t = nom.trim_start_matches(|c: char| !c.is_alphanumeric());
        let s = simplifier(t);
        self.outre_mer.iter().find_map(|(code, cat)| {
            let reste = s.strip_prefix(code.as_str())?;
            let apres = reste.trim_start();
            if !(apres.starts_with(est_separateur) || reste.starts_with(char::is_whitespace)) {
                return None;
            }
            let suite = apres.trim_start_matches(|c: char| est_separateur(c) || c.is_whitespace());
            let garde = suite.chars().count();
            let total = t.chars().count();
            Some((cat.as_str(), &t[t.char_indices().nth(total - garde).map_or(t.len(), |(i, _)| i)..]))
        })
    }

    pub(crate) fn est_refuse(&self, code: &str) -> bool {
        self.pays_refuses.iter().any(|p| p == code)
    }
}

/// Sans accents, majuscules, caractères décoratifs ramenés à leur forme simple (`ᴴᴰ` → `HD`).
pub(crate) fn simplifier(nom: &str) -> String {
    use unicode_normalization::{UnicodeNormalization, char::canonical_combining_class};
    // UTF-8 relu en Windows-1252 par certaines listes (« Ã‰vasion » pour « Évasion »).
    // Limite : table des accents français courants ; un vrai décodage cp1252 si d'autres langues en souffrent.
    let repare;
    let nom = if nom.contains('Ã') {
        const MAL: [(&str, &str); 10] =
            [("Ã‰", "É"), ("Ã©", "é"), ("Ã¨", "è"), ("Ãª", "ê"), ("Ã«", "ë"), ("Ã§", "ç"), ("Ã´", "ô"), ("Ã®", "î"), ("Ã¢", "â"), ("Ã ", "à")];
        repare = MAL.iter().fold(nom.to_owned(), |n, (a, b)| n.replace(a, b));
        repare.as_str()
    } else {
        nom
    };
    nom.nfkd().filter(|c| canonical_combining_class(*c) == 0).map(petite_capitale).collect::<String>().to_uppercase()
}

/// Petites capitales décoratives (`ʜᴅ`, `ꜰʜᴅ`) : Unicode ne les ramène pas aux lettres latines.
fn petite_capitale(c: char) -> char {
    const DE: &str = "ᴀʙᴄᴅᴇꜰɢʜɪᴊᴋʟᴍɴᴏᴘꞯʀꜱᴛᴜᴠᴡʏᴢ";
    const VERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWYZ";
    DE.chars().position(|x| x == c).and_then(|i| VERS.chars().nth(i)).unwrap_or(c)
}

/// Un séparateur de préfixe : tout signe qui n'est ni lettre, ni chiffre, ni espace, ni `+`.
pub(crate) fn est_separateur(c: char) -> bool {
    !c.is_alphanumeric() && !c.is_whitespace() && c != '+'
}

/// Codes qui, suivis d'un simple espace, sont un mot du nom : l'article arabe (« Al Jazeera »),
/// « My Zen TV », « ID » (Investigation Discovery), « ME Sat », « TM 1 ». Avec un séparateur (« MY| »), ils restent des pays.
pub const PAS_PAYS_SANS_SEPARATEUR: &[&str] = &["AL", "MY", "ID", "ME", "TM", "IS"];

/// Codes qui, en fin de nom, sont un mot du nom : « BBC One NI », « ABC Me », « Asianet ME » (Middle East).
const PAS_PAYS_EN_FIN: &[&str] = &["ID", "NI", "ME", "IS", "TM", "BY"];

/// Retire un préfixe pays (`FR |`, `[FR]`, `FR➤`, `FR ` pour un code de deux lettres, sauf `AL `,
/// l'article arabe d'« Al Jazeera »).
/// Renvoie `Err(())` si le préfixe vise un pays refusé.
fn sans_prefixe<'a>(s: &'a str, r: &Regles) -> Result<&'a str, ()> {
    let t = s.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    let mut codes: Vec<&String> = r.pays_acceptes.iter().chain(&r.pays_refuses).collect();
    codes.sort_by_key(|c| std::cmp::Reverse(c.len()));
    for code in codes {
        let Some(reste) = t.strip_prefix(code.as_str()) else { continue };
        let apres_espaces = reste.trim_start();
        let apres_sep = apres_espaces.trim_start_matches(est_separateur);
        let suite = if apres_sep.len() < apres_espaces.len() {
            apres_sep.trim_start()
        } else if code.len() == 2 && !PAS_PAYS_SANS_SEPARATEUR.contains(&code.as_str()) && reste.starts_with(char::is_whitespace) && apres_espaces.starts_with(|c: char| c.is_ascii_alphanumeric()) {
            apres_espaces
        } else {
            continue;
        };
        return if r.est_refuse(code) { Err(()) } else { Ok(suite) };
    }
    Ok(s)
}

/// Retire un pays entre parenthèses ou crochets en fin de nom (`TF1 (FR)`).
fn sans_suffixe<'a>(s: &'a str, r: &Regles) -> Result<&'a str, ()> {
    let t = s.trim_end();
    let ouvrante = match t.chars().last() {
        Some(')') => '(',
        Some(']') => '[',
        _ => return Ok(s),
    };
    let Some(debut) = t.rfind(ouvrante) else { return Ok(s) };
    let code = t[debut + 1..t.len() - 1].trim();
    if r.est_refuse(code) {
        Err(())
    } else if r.est_accepte(code) {
        Ok(&t[..debut])
    } else {
        Ok(s)
    }
}

/// Mots en lettres et chiffres (toutes écritures : un mot non latin reste dans la clé, il distingue),
/// les marqueurs `+1` (espaces retirés) et un `+` sans chiffre (`M6+` n'est pas `M6`).
fn mots(s: &str) -> Vec<String> {
    let mut mots = Vec::new();
    let mut c = s.chars().peekable();
    while let Some(x) = c.next() {
        if x.is_alphanumeric() {
            let mut m = x.to_string();
            while let Some(&y) = c.peek().filter(|y| y.is_alphanumeric()) {
                m.push(y);
                c.next();
            }
            mots.push(m);
        } else if x == '+' {
            let mut suite = c.clone();
            while suite.next_if(|y| y.is_whitespace()).is_some() {}
            let mut m = String::from("+");
            while let Some(y) = suite.next_if(|y| y.is_ascii_digit()) {
                m.push(y);
            }
            if m.len() > 1 {
                c = suite;
            }
            mots.push(m);
        }
    }
    mots
}

/// Retire les mentions de secours et le numéro qui les suit ou qui leur est collé (`BACKUP 1`, `BK1`).
fn sans_secours(mots: Vec<String>, r: &Regles) -> Vec<String> {
    let est_secours = |m: &str| {
        r.secours.iter().any(|s| m.strip_prefix(s.as_str()).is_some_and(|reste| reste.chars().all(|c| c.is_ascii_digit())))
    };
    let mut garde = Vec::with_capacity(mots.len());
    let mut i = 0;
    while i < mots.len() {
        if est_secours(&mots[i]) {
            i += 1;
            if mots.get(i).is_some_and(|m| m.chars().all(|c| c.is_ascii_digit())) {
                i += 1;
            }
            continue;
        }
        garde.push(mots[i].clone());
        i += 1;
    }
    garde
}

/// Nettoie un nom brut en clé de comparaison.
pub fn cle(nom: &str, r: &Regles) -> Cle {
    // « MTV [MULTI-SUB] » : des sous-titres, pas la chaîne « MTV Sub ».
    let s = simplifier(nom).replace("MULTI-SUB", "MULTI").replace("FULL HD", "FHD");
    let Ok(s) = sans_prefixe(&s, r) else { return Cle::PaysRefuse };
    let Ok(s) = sans_suffixe(s, r) else { return Cle::PaysRefuse };
    // Un `+` collé à une mention (`HD+`, `4K+`) fait partie de la mention.
    let bruts: Vec<String> = sans_secours(mots(s), r);
    let mut m: Vec<String> = bruts
        .iter()
        .enumerate()
        .filter(|(i, m)| !r.bruit.contains(*m) && !(*m == "+" && *i > 0 && r.bruit.contains(&bruts[i - 1])))
        // « SKY SPORT 01 » : la chaîne « Sky Sport 1 ».
        .map(|(_, m)| match m.strip_prefix('+').unwrap_or(m).strip_prefix('0') {
            Some(n) if n.len() == 1 && n != "0" => m.replacen('0', "", 1),
            _ => m.clone(),
        })
        .collect();
    // Code pays accepté de deux lettres, nu, en fin de nom (`ARTE FR`). Un code refusé nu reste :
    // « M6 CH » est un alias de M6 Suisse. « ID » final est Investigation Discovery (« Discovery ID »).
    // « Discovery ID », « NU 9 VE » (Nu9ve) : ces deux lettres font partie du nom.
    if m.last().is_some_and(|d| d.len() == 2 && r.est_accepte(d) && !PAS_PAYS_EN_FIN.contains(&d.as_str())) && !m.ends_with(&["9".to_owned(), "VE".to_owned()]) {
        m.pop();
    }
    if m.is_empty() { Cle::Vide } else { Cle::Nom(m.concat()) }
}

/// Vrai si le nettoyage retire quelque chose du nom : préfixe de pays, qualité, secours (« FR - M6 FHD »).
pub fn a_une_mention(nom: &str, r: &Regles) -> bool {
    cle(nom, r) != Cle::Nom(mots(&simplifier(nom)).concat())
}

/// Ratio de ressemblance de Ratcliff-Obershelp, identique à `difflib.SequenceMatcher(None, a, b).ratio()`
/// pour des clés de moins de 200 caractères.
pub fn ressemblance(a: &str, b: &str) -> f64 {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    2.0 * communs(a, b) as f64 / (a.len() + b.len()) as f64
}

/// Plus long bloc commun (le premier en cas d'égalité, comme difflib), puis récursion de part et d'autre.
fn communs(a: &[u8], b: &[u8]) -> usize {
    let (mut taille, mut ia, mut ib) = (0, 0, 0);
    let mut precedent = vec![0usize; b.len() + 1];
    let mut courant = vec![0usize; b.len() + 1];
    for i in 0..a.len() {
        courant.fill(0);
        for j in 0..b.len() {
            if a[i] == b[j] {
                let k = precedent[j] + 1;
                courant[j + 1] = k;
                if k > taille {
                    (taille, ia, ib) = (k, i + 1 - k, j + 1 - k);
                }
            }
        }
        std::mem::swap(&mut precedent, &mut courant);
    }
    if taille == 0 {
        return 0;
    }
    taille + communs(&a[..ia], &b[..ib]) + communs(&a[ia + taille..], &b[ib + taille..])
}

#[cfg(test)]
mod tests {
    #[test]
    fn petites_capitales() {
        assert_eq!(super::simplifier("Canal+ ꜰʜᴅ"), "CANAL+ FHD");
    }

    use super::*;

    fn regles() -> Regles {
        let d: Value = serde_json::from_str(include_str!("../../donnees/dictionnaires/tnt.json")).unwrap();
        Regles::depuis_json(&d["regles"])
    }

    fn c(nom: &str) -> Cle {
        cle(nom, &regles())
    }

    fn n(s: &str) -> Cle {
        Cle::Nom(s.into())
    }

    #[test]
    fn ecritures_vues_chez_un_fournisseur() {
        // « TS: » reste un marqueur inconnu : jeu étiqueté, à faire vérifier, pas à effacer.
        assert_eq!(c("TS: TF1 ᴿᴬᵂ"), n("TSTF1"));
        assert_eq!(c("4K: TF1 ᵁᴴᴰ ³⁸⁴⁰ᴾ"), n("TF1"));
        assert_eq!(c("|FR| TF1 ULTRA ᵁᴴᴰ"), n("TF1"));
    }

    #[test]
    fn comme_le_prototype() {
        assert_eq!(c("FR | TF1 HD"), n("TF1"));
        assert_eq!(c("ᴴᴰ TF1"), n("TF1"));
        assert_eq!(c("[FR] France 3"), n("FRANCE3"));
        assert_eq!(c("•FR• Chérie 25"), n("CHERIE25"));
        assert_eq!(c("TF1 +1"), n("TF1+1"));
        assert_eq!(c("BE | TF1"), Cle::PaysRefuse);
        assert_ne!(c("France 2"), c("France 24"));
        assert_eq!(c("France 2"), n("FRANCE2"));
    }

    #[test]
    fn numero_de_secours_ne_change_pas_la_chaine() {
        // « Canal+ Live 1 (backup 1) » n'est pas Canal+ Live 11 : le numéro suit la mention de secours.
        assert_eq!(c("FR- CANAL+ LIVE 1 (backup 1)"), n("CANAL+LIVE1"));
        assert_eq!(c("FR| LIGUE 1+ 01 [BK1]"), n("LIGUE1+1"));
        assert_eq!(c("|FR| BEIN SPORTS 1 HD BKP"), n("BEINSPORTS1"));
        assert_eq!(c("CANAL+ SPORT FHD [BK2]"), n("CANAL+SPORT"));
    }

    #[test]
    fn noms_sans_contenu() {
        assert_eq!(c("HD"), Cle::Vide);
        assert_eq!(c("FR | 4K"), Cle::Vide);
        assert_eq!(c(""), Cle::Vide);
        assert_eq!(c("   ★★★   "), Cle::Vide);
    }

    #[test]
    fn pays_en_suffixe() {
        assert_eq!(c("TF1 (FR)"), n("TF1"));
        assert_eq!(c("Arte (VF)"), n("ARTE"));
        assert_eq!(c("TF1 [BE]"), Cle::PaysRefuse);
        assert_eq!(c("ARTE FR"), n("ARTE"));
        assert_eq!(c("TF1 FR HD"), n("TF1"));
        // Un code refusé nu en fin de nom reste dans la clé : « M6 CH » est un alias de M6 Suisse.
        assert_eq!(c("M6 CH"), n("M6CH"));
        assert_eq!(c("FR"), Cle::Vide);
    }

    #[test]
    fn pays_en_prefixe_sans_separateur() {
        assert_eq!(c("FR TF1"), n("TF1"));
        assert_eq!(c("BE TF1"), Cle::PaysRefuse);
        // Les codes longs exigent un séparateur : « France 2 » n'est pas « FRANCE » + « 2 ».
        assert_eq!(c("FRANCE 2"), n("FRANCE2"));
        assert_eq!(c("Arte"), n("ARTE"));
        assert_eq!(c("Canal+"), n("CANAL+"));
    }

    #[test]
    fn separateurs_decoratifs() {
        assert_eq!(c("|FR| TF1 4K HDR"), n("TF1"));
        assert_eq!(c("FR ▎TFX"), n("TFX"));
        assert_eq!(c("FR➤ France 5"), n("FRANCE5"));
        assert_eq!(c("FR» M6"), n("M6"));
    }

    #[test]
    fn mentions_ignorees() {
        assert_eq!(c("TF1 [Multi-Audio]"), n("TF1"));
        assert_eq!(c("TF1 [MULTI-SUB]"), n("TF1"));
        assert_eq!(c("M6 HDR"), n("M6"));
        assert_eq!(c("TF1 HEVC BACKUP"), n("TF1"));
    }

    #[test]
    fn mots_non_latins_et_plus_final_gardes() {
        assert_ne!(c("TF1 (Россия)"), n("TF1"));
        assert_ne!(c("TF1 تركيا"), n("TF1"));
        assert_ne!(c("TF1+"), n("TF1"));
        assert_ne!(c("M6+"), n("M6"));
        assert_eq!(c("TMC HD+"), n("TMC"));
    }

    #[test]
    fn ressemblance_comme_difflib() {
        assert!((ressemblance("FRANCE5", "FRANCES") - 0.8571428571428571).abs() < 1e-12);
        assert!((ressemblance("TF1SERIESFILMS", "TF1SF") - 0.5263157894736842).abs() < 1e-12);
        assert!((ressemblance("FRANCE3PARISIDF", "FRANCE3PARISILEDEFRANCE") - 0.7894736842105263).abs() < 1e-12);
        assert_eq!(ressemblance("", ""), 1.0);
    }
}
