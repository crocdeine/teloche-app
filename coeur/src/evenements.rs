// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Événements en direct (choisis le 2026-12-11) : parmi les lignes « Événements PPV », celles
//! qui annoncent un vrai événement en cours ou dans les 24 heures. Les fournisseurs écrivent
//! l'heure dans le nom du flux ; on ne la lit que si le fuseau est écrit (GMT, CET, -02…) :
//! une heure fausse est pire qu'une heure absente. Les emplacements vides (« NO EVENT
//! STREAMING », « EVENTO 06 ») et les événements finis ne sont pas montrés.

use crate::Erreur;
use crate::api::Coeur;
use crate::rubrique::EVENEMENTS;
use crate::xmltv::jours_depuis_1970;
use std::sync::OnceLock;

/// Thèmes des événements : règles générales versionnées (`donnees/themes-evenements.json`).
const THEMES: &str = include_str!("../../donnees/themes-evenements.json");
/// Thème des flux qu'aucun motif ne reconnaît (surtout des emplacements vides).
pub const AUTRES: &str = "autres";
const CLE_REGLAGE: &str = "themes_evenements";

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ThemeEvenement {
    pub id: String,
    /// Thème qui le contient (« foot » pour « foot-ldc ») ; `None` en tête d'arbre.
    pub parent: Option<String>,
    pub nom: String,
    /// Coché au premier choix.
    pub defaut: bool,
}

struct Theme {
    public: ThemeEvenement,
    /// Motifs simplifiés, entourés d'espaces (« ` CHAMPIONS LEAGUE ` »).
    motifs: Vec<String>,
}

fn themes() -> &'static [Theme] {
    static T: OnceLock<Vec<Theme>> = OnceLock::new();
    T.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(THEMES).expect("themes-evenements.json valide");
        let mut liste: Vec<Theme> = v["themes"]
            .as_array()
            .expect("liste de thèmes")
            .iter()
            .map(|t| Theme {
                public: ThemeEvenement {
                    id: t["id"].as_str().unwrap_or_default().to_owned(),
                    parent: t["parent"].as_str().map(str::to_owned),
                    nom: t["nom"].as_str().unwrap_or_default().to_owned(),
                    defaut: t["defaut"].as_bool().unwrap_or(false),
                },
                motifs: t["motifs"].as_array().map(|m| m.iter().filter_map(|x| x.as_str()).map(|x| format!(" {} ", mots(x))).collect()).unwrap_or_default(),
            })
            .collect();
        liste.push(Theme { public: ThemeEvenement { id: AUTRES.into(), parent: None, nom: "Autres".into(), defaut: false }, motifs: Vec::new() });
        liste
    })
}

/// Majuscules sans accents, mots séparés par une espace (« Atlético-Madrid » → « ATLETICO MADRID »).
fn mots(texte: &str) -> String {
    crate::nettoyage::simplifier(texte).split(|c: char| !c.is_alphanumeric()).filter(|m| !m.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Premier thème (ordre du fichier) dont un motif est dans le nom, sinon « autres ».
/// La queue « EXCLUSIVE … SOCCER PPV » décrit le canal du fournisseur, pas l'événement.
fn theme(nom: &str) -> &'static str {
    let n = format!(" {} ", mots(nom.split(" EXCLUSIVE").next().unwrap_or(nom)));
    themes().iter().find(|t| t.motifs.iter().any(|m| n.contains(m.as_str()))).map_or(AUTRES, |t| t.public.id.as_str())
}

/// Vrai si `id` ou l'un de ses parents est choisi.
fn choisi(id: &str, choix: &[String]) -> bool {
    let mut courant = Some(id);
    while let Some(c) = courant {
        if choix.iter().any(|x| x == c) {
            return true;
        }
        courant = themes().iter().find(|t| t.public.id == c).and_then(|t| t.public.parent.as_deref());
    }
    false
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EvenementDirect {
    /// Ligne de la liste à lancer.
    pub chaine: String,
    /// Nom du flux sans les mentions du fournisseur (« LIVE », « EXCLUSIVE … »).
    pub titre: String,
    /// Début en secondes Unix, seulement si le nom donne la date, l'heure et le fuseau.
    pub debut: Option<i64>,
    /// Annoncé « LIVE » par le fournisseur à la dernière actualisation de la liste.
    pub en_cours: bool,
    /// Thème le plus précis (« foot-ldc »), ou « autres ».
    pub theme: String,
}

const AVANT: i64 = 3 * 3600;
const APRES: i64 = 24 * 3600;

#[uniffi::export]
impl Coeur {
    /// Arbre des thèmes, dans l'ordre d'affichage du fichier, « Autres » en dernier.
    pub fn themes_evenements(&self) -> Vec<ThemeEvenement> {
        themes().iter().map(|t| t.public.clone()).collect()
    }

    /// Thèmes choisis ; `None` : jamais choisis (proposer le choix à la première ouverture des événements).
    pub fn themes_evenements_choisis(&self) -> Result<Option<Vec<String>>, Erreur> {
        let base = self.base.lock().unwrap();
        Ok(base.reglage(CLE_REGLAGE)?.map(|v| v.split(',').filter(|t| !t.is_empty()).map(str::to_owned).collect()))
    }

    /// Thèmes à montrer (un thème coché montre aussi ses sous-thèmes). Liste vide permise.
    pub fn choisir_themes_evenements(&self, themes: Vec<String>) -> Result<(), Erreur> {
        let connus: Vec<String> = themes.into_iter().filter(|t| self::themes().iter().any(|x| &x.public.id == t)).collect();
        self.base.lock().unwrap().definir_reglage(CLE_REGLAGE, &connus.join(","))?;
        Ok(())
    }

    /// Événements en cours ou à venir (24 h) des thèmes choisis : heure connue d'abord, par heure de début.
    pub fn evenements_en_direct(&self, maintenant: i64) -> Result<Vec<EvenementDirect>, Erreur> {
        let choix = self.themes_evenements_choisis()?;
        let base = self.base.lock().unwrap();
        let mut req = base.cnx.prepare_cached("SELECT id, nom FROM chaine WHERE (categorie = ?1 OR categorie LIKE ?1 || ' › %') AND visible = 1")?;
        let lignes = req.query_map([EVENEMENTS], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut v = Vec::new();
        for l in lignes {
            let (id, nom) = l?;
            if let Some(e) = lire(&id, &nom, maintenant).filter(|e| choix.as_ref().is_none_or(|c| choisi(&e.theme, c))) {
                v.push(e);
            }
        }
        // Heure connue d'abord, puis le reste ; les « LIVE » sans date (fraîcheur inconnue) à la fin.
        v.sort_by(|a, b| (a.debut.is_none(), a.debut, a.en_cours, &a.titre).cmp(&(b.debut.is_none(), b.debut, b.en_cours, &b.titre)));
        v.truncate(300);
        Ok(v)
    }
}

fn lire(chaine: &str, nom: &str, maintenant: i64) -> Option<EvenementDirect> {
    let bas = nom.to_lowercase();
    let mots: Vec<&str> = nom.split(|c: char| c.is_whitespace() || "|()[],".contains(c)).filter(|m| !m.is_empty()).collect();
    let premier = mots.first()?.to_lowercase();
    if bas.contains("no event") || bas.contains("no stream") || premier == "end" {
        return None;
    }
    let en_cours = premier == "live";
    let (debut, jour) = date(&mots, maintenant);
    let proche = |t: i64| t >= maintenant - AVANT && t <= maintenant + APRES;
    let aujourdhui = maintenant.div_euclid(86_400) * 86_400;
    if vide(&titre(nom)) {
        return None;
    }
    // « LIVE » date de la dernière actualisation : une heure écrite l'emporte toujours.
    let garde = match (debut, jour) {
        (Some(t), _) => proche(t),
        (None, Some(j)) => j == aujourdhui || j == aujourdhui + 86_400,
        (None, None) => en_cours,
    };
    garde.then(|| EvenementDirect { chaine: chaine.to_owned(), titre: titre(nom), debut, en_cours, theme: theme(nom).to_owned() })
}

/// Emplacement sans nom d'événement (« EVENT 33 »).
fn vide(titre: &str) -> bool {
    titre.split_whitespace().all(|m| m.chars().all(|c| c.is_ascii_digit()) || ["event", "evento"].contains(&m.to_lowercase().as_str()))
}

/// Titre lisible tiré du nom du flux : sans codes du fournisseur (« FLSP 864) »,
/// « EXCLUSIVE … »), sans dates ni pays entre parenthèses (l'heure s'affiche à part), sans
/// majuscules criardes, « vs » remplacé par un tiret (« Racing 92 – Gloucester »).
fn titre(nom: &str) -> String {
    let mut t = nom.trim();
    for coupe in [" EXCLUSIVE", " :"] {
        if let Some(i) = t.find(coupe) {
            t = &t[..i];
        }
    }
    let mut t = t.replace('`', "'").replace('_', " ");
    // Marque « LIVE » ou « NEXT » en tête.
    loop {
        let premier = t.split_whitespace().next().unwrap_or("").trim_end_matches(':').to_lowercase();
        if !["live", "next"].contains(&premier.as_str()) {
            break;
        }
        t = t.trim_start()[premier.len()..].trim_start_matches(':').trim_start().to_owned();
    }
    // Code en tête terminé par « ) », « | » ou « : » juste après un numéro (« FLSP 864) », « D+ AR 013| »).
    if let Some((i, _)) = t.char_indices().take(20).find(|&(i, c)| {
        ")|:".contains(c) && t[..i].trim_end().ends_with(|d: char| d.is_ascii_digit()) && !t[i + 1..].starts_with(|d: char| d.is_ascii_digit())
    }) {
        t = t[i + 1..].to_owned();
    }
    // Groupes entre parenthèses ou crochets (doublons, dates, pays, numéros).
    let mut propre = String::new();
    let mut profondeur = 0;
    for c in t.chars() {
        match c {
            '(' | '[' => profondeur += 1,
            ')' | ']' => profondeur = (profondeur - 1).max(0),
            _ if profondeur == 0 => propre.push(c),
            _ => {}
        }
    }
    // Plusieurs morceaux séparés par « | » : celui qui annonce un match, sinon le plus long.
    let morceaux: Vec<&str> = propre.split('|').map(str::trim).filter(|m| m.chars().any(char::is_alphabetic)).collect();
    let morceau = morceaux
        .iter()
        .find(|m| m.split_whitespace().any(|w| est_vs(w)))
        .or_else(|| morceaux.iter().max_by_key(|m| m.chars().filter(|c| c.is_alphabetic()).count()))
        .copied()
        .unwrap_or("");
    let mut mots: Vec<String> = Vec::new();
    for (i, w) in morceau.split_whitespace().enumerate() {
        // Code d'emplacement (« UEFA 04 », « NFL 04 ») : majuscules puis numéro à deux chiffres.
        if i == 1 && w.len() == 2 && w.chars().all(|c| c.is_ascii_digit()) && mots.len() == 1 && mots[0].chars().all(|c| c.is_ascii_uppercase() || c == '+') {
            mots.clear();
            continue;
        }
        // Étiquette de sport en tête (« rugby: », « hoops: »).
        if mots.is_empty() && w.ends_with(':') {
            continue;
        }
        if est_date(w) {
            if mots.len() >= 2 {
                break;
            }
            continue;
        }
        mots.push(if est_vs(w) { "–".to_owned() } else { w.to_owned() });
    }
    // Queue du fournisseur : « all PRIME-NL », « Dual », code pays (« SE », « FR »).
    if let Some(i) = mots.iter().position(|m| m == "all") {
        mots.truncate(i);
    }
    const CLUBS: [&str; 8] = ["FC", "CF", "SC", "AC", "FK", "SK", "BK", "IF"];
    while mots.last().is_some_and(|m| {
        ["–", "-", ",", ":", "@", "Dual", "TOD"].contains(&m.as_str())
            || m.contains("PRIME")
            || (m.len() == 2 && m.chars().all(|c| c.is_ascii_uppercase()) && !CLUBS.contains(&m.as_str()))
    }) {
        mots.pop();
    }
    let texte = mots.join(" ");
    if texte.chars().any(char::is_lowercase) { texte } else { casse_titre(&texte) }
}

fn est_vs(mot: &str) -> bool {
    ["vs", "vs.", "v"].contains(&mot.to_lowercase().as_str())
}

/// Jour de la semaine, mois, heure (« 20:45 », « 8pm »), date ISO, fuseau ou « @ ».
fn est_date(mot: &str) -> bool {
    const JOURS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    let bas = mot.trim_matches(|c: char| c == ',' || c == '.').to_lowercase();
    let chiffre_en_tete = bas.starts_with(|c: char| c.is_ascii_digit());
    mot == "@"
        || JOURS.iter().any(|j| bas == *j || (bas.starts_with(j) && bas.ends_with("day")))
        || (bas.len() == 3 && mois(&bas).is_some())
        || ["january", "february", "march", "april", "june", "july", "august", "september", "october", "november", "december"].contains(&bas.as_str())
        || (chiffre_en_tete && (bas.contains(':') || bas.ends_with("am") || bas.ends_with("pm")))
        || ["am", "pm"].contains(&bas.as_str())
        || iso(&bas).is_some()
        || (fuseau(mot).is_some() && !mot.starts_with('+'))
}

/// « BAYER LEVERKUSEN » → « Bayer Leverkusen » ; sigles de trois lettres ou moins gardés (PSG, UFC).
fn casse_titre(texte: &str) -> String {
    texte
        .split(' ')
        .map(|m| {
            const SIGLES: [&str; 7] = ["UEFA", "FIFA", "NCAA", "NCAAF", "NCAAB", "WNBA", "CONCACAF"];
            const MOTS: [&str; 9] = ["CUP", "THE", "AND", "OF", "DE", "LA", "LE", "DU", "ST"];
            if (m.chars().count() <= 3 && !MOTS.contains(&m)) || m.chars().any(|c| c.is_ascii_digit()) || SIGLES.contains(&m) {
                return m.to_owned();
            }
            let mut c = m.chars();
            c.next().map(|p| p.to_string() + &c.as_str().to_lowercase()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// (début avec fuseau écrit, jour seul en UTC) lus dans les mots du nom.
fn date(mots: &[&str], maintenant: i64) -> (Option<i64>, Option<i64>) {
    for (i, m) in mots.iter().enumerate() {
        // « 2026-12-12 08:00:00 » ou « 2026-12-13 07:55 GMT ».
        if let Some((an, mo, j)) = iso(m) {
            let jour = jours_depuis_1970(an, mo, j) * 86_400;
            let heure = mots.get(i + 1).and_then(|h| heure(h));
            let fuseau = mots.get(i + 2).and_then(|f| fuseau(f));
            return match (heure, fuseau) {
                (Some(h), Some(f)) => (Some(jour + h - f), Some(jour)),
                (Some(_), None) => (None, Some(jour)),
                _ => (None, None),
            };
        }
        // « Thu 10 Dec 20:45 CET » (année devinée : la plus proche de maintenant).
        if let (Ok(j @ 1..=31), Some(mo), Some(h), Some(f)) = (
            m.parse::<i64>(),
            mots.get(i + 1).and_then(|x| mois(x)),
            mots.get(i + 2).and_then(|x| heure(x)),
            mots.get(i + 3).and_then(|x| fuseau(x)),
        ) {
            let an = 1970 + maintenant.div_euclid(86_400 * 365);
            let instant = (an - 1..=an + 1).map(|a| jours_depuis_1970(a, mo, j) * 86_400 + h - f).min_by_key(|t| (t - maintenant).abs());
            return (instant, None);
        }
    }
    (None, None)
}

fn iso(m: &str) -> Option<(i64, i64, i64)> {
    let p: Vec<&str> = m.split('-').collect();
    if p.len() != 3 || p[0].len() != 4 || p[1].len() != 2 || p[2].len() != 2 {
        return None;
    }
    let (a, mo, j) = (p[0].parse().ok()?, p[1].parse().ok()?, p[2].parse().ok()?);
    ((1..=12).contains(&mo) && (1..=31).contains(&j)).then_some((a, mo, j))
}

/// « 20:45 » ou « 08:00:00 » → secondes depuis minuit.
fn heure(m: &str) -> Option<i64> {
    let mut p = m.split(':');
    let h: i64 = p.next()?.parse().ok()?;
    let mi: i64 = p.next()?.parse().ok()?;
    (h < 24 && mi < 60 && m.len() >= 4).then_some(h * 3600 + mi * 60)
}

fn mois(m: &str) -> Option<i64> {
    const MOIS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let m = m.to_lowercase();
    MOIS.iter().position(|x| m == *x).map(|i| i as i64 + 1)
}

/// Décalage du fuseau écrit, en secondes (heure locale = UTC + décalage).
fn fuseau(m: &str) -> Option<i64> {
    match m.to_uppercase().as_str() {
        "GMT" | "UTC" | "Z" => Some(0),
        "CET" | "BST" | "WAT" => Some(3600),
        "CEST" | "EET" => Some(7200),
        "EEST" => Some(10_800),
        f if (f.starts_with('+') || f.starts_with('-')) && (f.len() == 3 || f.len() == 5) => {
            let v: i64 = f[1..].parse().ok()?;
            let s = if f.len() == 3 { v * 3600 } else { (v / 100) * 3600 + (v % 100) * 60 };
            Some(if f.starts_with('-') { -s } else { s })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Jeudi 10/12/2026 à 19:00 UTC.
    const MAINTENANT: i64 = 1_796_860_800 + 19 * 3600;

    fn e(nom: &str) -> Option<(Option<i64>, bool, String)> {
        lire("x", nom, MAINTENANT).map(|e| (e.debut, e.en_cours, e.titre))
    }

    #[test]
    fn titres_lisibles() {
        let cas = [
            ("FLSP 864) rugby: Racing 92 vs Gloucester Rugby (Racing 92 vs Gloucester) (2026-12-13 12:30:00)", "Racing 92 – Gloucester Rugby"),
            ("NEXT UEFA EUROPA LEAGUE LEVERKUSEN BEŞIKTAŞ Thu 10 Dec 19:55 GMT (IS) EXCLUSIVE IS: VIAPLAY PPV 34", "UEFA Europa League Leverkusen Beşiktaş"),
            ("UEFA 04 Celje vs Olympiakos 5:45 PM", "Celje – Olympiakos"),
            ("Hockey: Boston Bruins vs Tampa Bay Lightning (Lightning Broadcast) Dec 10 4:30 PM :Disney+ USA 25", "Boston Bruins – Tampa Bay Lightning"),
            ("EC-DAZN 14: National League| Solihull Moors vs. Oldham| Sat 08 Feb 11:00 AM", "Solihull Moors – Oldham"),
            ("Next | 2026-12-13 | 07:55 (GMT) | NM Padel, lag | Padel | NO", "NM Padel, lag"),
            ("NCAAM: Southern Miss vs McNeese @ Dec 10 7:30 PM :NCAAB  09", "Southern Miss – McNeese"),
            ("LIVE EVENT 21 Leeds vs Plymouth", "Leeds – Plymouth"),
            ("LIGUE 1 MONACO RENNES Sat 31 Jan 21:00", "Ligue 1 Monaco Rennes"),
            ("Next 2026-12-11 17:50 (GMT) Grótta Víkingur 2 handball IS", "Grótta Víkingur 2 handball"),
            ("Live Jagiellonia vs. Crystal Palace all EXCLUSIVE US: SOCCER PPV 16", "Jagiellonia – Crystal Palace"),
            ("Live Olympique Marseille vs Celta de Vigo Dual UEFA Europa League TOD", "Olympique Marseille – Celta de Vigo Dual UEFA Europa League"),
            ("PRIME FR 22| Al Kholood Club vs. Al Hilal FC (2026-12-11 14:33:00)", "Al Kholood Club – Al Hilal FC"),
            ("NEXT WORLD CUP STAVANGER Fri 11 Dec 16:55 CET (FR)", "World Cup Stavanger"),
        ];
        for (nom, attendu) in cas {
            assert_eq!(titre(nom), attendu, "{nom}");
        }
        assert!(vide(&titre("LIVE EVENT 33")));
    }

    #[test]
    fn themes_du_plus_precis_au_plus_large() {
        assert_eq!(theme("NEXT EHF MENS CHAMPIONS LEAGUE DINAMO BUCURESTI GOG Thu 10 Dec 20:40 CET"), "handball", "le sport précis avant le foot");
        assert_eq!(theme("NEXT UEFA EUROPA LEAGUE LEVERKUSEN BEŞIKTAŞ Thu 10 Dec 19:55 GMT"), "foot-europa");
        assert_eq!(theme("UEFA CHAMPIONS LEAGUE PSG BAYERN"), "foot-ldc");
        assert_eq!(theme("LIGUE 1 MONACO RENNES Sat 31 Jan 21:00"), "foot-france");
        assert_eq!(theme("UEFA 04 Celje vs Olympiakos 5:45 PM"), "foot-autres");
        assert_eq!(theme("FLSP 864) rugby: Racing 92 vs Gloucester Rugby"), "rugby");
        assert_eq!(theme("F1 FORMULA 1 EVENT 1"), "moteur");
        assert_eq!(theme("FLSP 819) Thailand U19 vs Indonesia U19"), AUTRES);
        assert_eq!(theme("SCFC Fans"), AUTRES, "« FC » seulement comme mot entier");
    }

    #[test]
    fn un_theme_coche_montre_ses_sous_themes() {
        let choix = vec!["foot".to_string(), "rugby".to_string()];
        assert!(choisi("foot-ldc", &choix));
        assert!(choisi("rugby", &choix));
        assert!(!choisi("handball", &choix));
        assert!(!choisi(AUTRES, &choix));
        assert!(themes().iter().all(|t| t.public.parent.as_ref().is_none_or(|p| themes().iter().any(|x| &x.public.id == p))), "chaque parent existe");
    }

    #[test]
    fn emplacements_vides_et_fins_ecartes() {
        assert_eq!(e("NO EVENT STREAMING NOW EXCLUSIVE SE: DAZN PPV 59"), None);
        assert_eq!(e("RFEF EVENTO 20 No event"), None);
        assert_eq!(e("End Shoot Out 1:a omgången all PRIME-SE"), None);
        assert_eq!(e("Peacock Event 03"), None, "ni direct ni date : rien à montrer");
        assert_eq!(e("LIVE EVENT 33"), None, "emplacement vide même annoncé en direct");
        assert_eq!(e("LIVE WISLA PLOCK FÜCHSE BERLIN Wed 9 Dec 18:35 CET (DE)"), None, "direct d'hier : fini");
        assert_eq!(e("LIVE CLIPMYHORSE TV Tue 07 Apr 03:40 CEST (NL)"), None, "date lointaine : « LIVE » périmé");
    }

    #[test]
    fn heure_lue_seulement_avec_son_fuseau() {
        let debut = MAINTENANT + 3600 + 45 * 60 - 3600; // 20:45 CET = 19:45 UTC
        assert_eq!(e("NEXT BAYER LEVERKUSEN BESIKTAS ISTANBUL Thu 10 Dec 20:45 CET (DE) EXCLUSIVE DE: RTL+ PPV 7"),
                   Some((Some(debut), false, "Bayer Leverkusen Besiktas Istanbul".into())));
        assert_eq!(e("NEXT PHX SUNS VS OKC THUNDER Thu 10 Dec 23:00 -02 (BR) EXCLUSIVE BR: NBA PASS PPV 9").unwrap().0,
                   Some(1_796_860_800 + 25 * 3600), "23:00 à -02 = 01:00 UTC le lendemain");
        let flsp = e("FLSP 620) rugby: MIE Honda Heat vs Toshiba Brave Lupus (2026-12-11 00:35:00)").unwrap();
        assert_eq!(flsp.0, None, "date sans fuseau : gardé pour demain, sans heure");
        assert_eq!(e("Next Grand Prix 2026-07-04 17:00 (GMT) EXCLUSIVE DK: VIAPLAY PPV 69"), None, "passé depuis longtemps");
        assert_eq!(e("Next | 2026-12-11 | 07:55 (GMT) | NM Padel").unwrap().0, Some(1_796_860_800 + 86_400 + 7 * 3600 + 55 * 60));
    }

    #[test]
    fn direct_annonce_garde_meme_sans_heure() {
        let l = e("LIVE NK CELJE VS. OLYMPIACOS FC Thu 10 Dec 18:35 CET (DK) EXCLUSIVE DK: DISNEY+ PPV 19").unwrap();
        assert!(l.1);
        assert_eq!(l.2, "NK Celje – Olympiacos FC");
    }
}
