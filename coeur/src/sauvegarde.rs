// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Sauvegarde (choisie le 2026-12-12) : ce que l'utilisateur a fait à la main et qui ne se
//! recalcule pas (sources sans identifiants, corrections, favoris, chaînes masquées, choix de
//! qualité et de fournisseur, guides choisis, guides externes, réglages durables), dans un JSON
//! lisible de quelques Ko. Le fichier est rangé par l'application ; ici on l'écrit et on le relit.
//! Une source est reconnue par son genre et son adresse (puis sa référence du Trousseau et son nom
//! si un serveur porte plusieurs comptes), jamais par son numéro interne.
//! Relire n'efface rien : on ajoute ce qui manque, les choix manuels de guide l'emportent.

use crate::Erreur;
use crate::api::Coeur;
use crate::base::Base;
use crate::reglages_lecture::ReglagesLecture;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

const FORMAT: &str = "teloche-sauvegarde";
const VERSION: u64 = 1;
const BRUT_MAX: usize = 64 * 1024;
const TAILLE_MAX: usize = 5 * 1024 * 1024;
/// Réglages choisis par l'utilisateur ; les autres (démarrage, analyse en cours…) sont internes.
const REGLAGES: [&str; 12] = [
    "pays_affiches",
    "qualite_preferee",
    "themes_evenements",
    "validite_mesure_jours",
    "epg_fenetre_jours",
    "epg_actualisation_heures",
    "liste_actualisation_heures",
    "absences_avant_retrait",
    "langue_sous_titres",
    "anti_divulgachage",
    "enchainer_episodes",
    "passer_intro",
];
const TYPES_CORRECTION: [&str; 4] = ["associer", "dissocier", "ignorer", "ignorer_groupe"];

/// Ce que contient une sauvegarde (avant restauration), ou ce qu'une restauration a ajouté.
#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct ResumeSauvegarde {
    pub sources: u32,
    pub corrections: u32,
    /// Chaînes créées, renommées, déplacées ou changées de catégorie.
    pub chaines: u32,
    pub favoris: u32,
    pub masquees: u32,
    pub preferences: u32,
    pub guides: u32,
    pub reglages: u32,
    /// Films commencés, vus ou favoris.
    #[uniffi(default)]
    pub films: u32,
    /// Séries favorites, commencées ou vues.
    #[uniffi(default)]
    pub series: u32,
}

#[uniffi::export]
impl Coeur {
    /// Sauvegarde au format JSON. Deux sauvegardes d'une base inchangée sont identiques.
    /// Relue aussitôt : une sauvegarde impossible à restaurer ne prend jamais la place d'une bonne.
    pub fn exporter_sauvegarde(&self) -> Result<String, Erreur> {
        let json = exporter(&self.base.lock().unwrap())?;
        lire(&json)?;
        Ok(json)
    }

    /// Ce que contient une sauvegarde, sans rien changer (à montrer avant de restaurer).
    pub fn lire_sauvegarde(&self, json: String) -> Result<ResumeSauvegarde, Erreur> {
        let s = lire(&json)?;
        Ok(ResumeSauvegarde {
            sources: s.sources.len() as u32,
            corrections: s.corrections.len() as u32,
            chaines: s.chaines.len() as u32,
            favoris: s.favoris.len() as u32,
            masquees: s.masquees.len() as u32,
            preferences: s.preferences.len() as u32,
            guides: (s.externes.len() + s.liens.len()) as u32,
            reglages: s.reglages.len() as u32,
            films: s.films.len() as u32,
            series: s.series.len() as u32,
        })
    }

    /// Ajoute à la base ce que la sauvegarde contient et qui manque, puis réassocie les sources.
    /// Renvoie ce qui a été ajouté. L'application actualise ensuite les sources.
    pub fn restaurer_sauvegarde(&self, json: String) -> Result<ResumeSauvegarde, Erreur> {
        let s = lire(&json)?;
        restaurer(&mut self.base.lock().unwrap(), &s)
    }
}

// ---------- Écriture ----------

fn exporter(base: &Base) -> Result<String, Erreur> {
    let c = &base.cnx;
    // Si la migration locale a été interrompue, ne jamais exporter une ancienne adresse.
    if c.query_row("SELECT EXISTS(SELECT 1 FROM correction c JOIN source s ON s.id=c.source
        WHERE s.type='m3u' AND s.adresse LIKE '/%' AND instr(c.cle_stable, char(10))>0)", [], |r| r.get::<_, bool>(0))? {
        return Err(Erreur::IdentifiantsManquants);
    }
    // Playlist web pas encore passée au Trousseau : son adresse peut contenir un mot de passe.
    let en_clair: Vec<String> = c
        .prepare("SELECT adresse FROM source WHERE type='m3u' AND reference_trousseau IS NULL AND adresse LIKE 'http%'")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    if en_clair.iter().any(|a| crate::masque::separer_identifiants(a).1.is_none()) {
        return Err(Erreur::IdentifiantsManquants);
    }
    let sources: Vec<(i64, Value)> = c
        .prepare("SELECT id, nom, type, adresse, reference_trousseau, priorite, limite_forcee, agent, guide_parallele, active FROM source ORDER BY priorite, id")?
        .query_map([], |r| {
            let adresse: String = r.get(3)?;
            Ok((
                r.get(0)?,
                json!({
                    "nom": crate::api::nom_de_source(&r.get::<_, String>(1)?).unwrap_or_else(|| "Source".into()),
                    "type": r.get::<_, String>(2)?,
                    // Par prudence : une adresse ancienne pourrait encore porter ses identifiants.
                    "adresse": crate::masque::separer_identifiants(&adresse).0,
                    "reference_trousseau": r.get::<_, Option<String>>(4)?,
                    "priorite": r.get::<_, i64>(5)?,
                    "limite_forcee": r.get::<_, Option<i64>>(6)?,
                    "agent": r.get::<_, Option<String>>(7)?,
                    "guide_pendant_lecture": r.get::<_, bool>(8)?,
                    "active": r.get::<_, bool>(9)?,
                }),
            ))
        })?
        .collect::<Result<_, _>>()?;
    let rang = |id: Option<i64>| id.and_then(|id| sources.iter().position(|(s, _)| *s == id));
    let mut liste_sources = Vec::new();
    for (id, mut v) in sources.iter().cloned() {
        let guide: Option<(i64, i64)> = c
            .query_row("SELECT priorite, decalage_minutes FROM epg_source WHERE source = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        if let Some((priorite, decalage)) = guide {
            v["guide"] = json!({ "priorite": priorite, "decalage_minutes": decalage });
        }
        liste_sources.push(v);
    }
    let corrections: Vec<Value> = c
        .prepare("SELECT source, cle_stable, groupe, type, valeur FROM correction ORDER BY source, type, cle_stable, groupe")?
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?)))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter_map(|(s, cle, groupe, t, valeur)| {
            rang(Some(s)).map(|s| json!({ "source": s, "cle_stable": cle, "groupe": groupe, "type": t, "valeur": valeur }))
        })
        .collect();
    let textes = |sql: &str| -> Result<Vec<String>, Erreur> { Ok(c.prepare(sql)?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?) };
    let favoris = textes("SELECT chaine FROM favori ORDER BY chaine")?;
    // Films : reprise, vu et favori réunis par (source, vod_id).
    let films: Vec<Value> = c
        .prepare(
            "SELECT source, vod_id, max(position_s), max(duree_s), max(vu), max(favori) FROM (
                SELECT source, vod_id, position_s, duree_s, vu, 0 AS favori FROM film_suivi
                UNION ALL SELECT source, vod_id, 0, 0, 0, 1 FROM film_favori
             ) GROUP BY source, vod_id ORDER BY source, vod_id",
        )?
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, bool>(4)?, r.get::<_, bool>(5)?)))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter_map(|(s, id, position, duree, vu, favori)| {
            rang(Some(s)).map(|s| json!({ "source": s, "vod_id": id, "position_s": position, "duree_s": duree, "vu": vu, "favori": favori }))
        })
        .collect();
    let chaines_perso: Vec<Value> = c
        .prepare(
            "SELECT id, origine = 'perso', nom, categorie, nom_perso, categorie_perso, rang FROM chaine
             WHERE origine = 'perso' OR nom_perso IS NOT NULL OR categorie_perso IS NOT NULL OR rang IS NOT NULL ORDER BY id",
        )?
        .query_map([], |r| {
            let mut v = serde_json::Map::new();
            v.insert("id".into(), json!(r.get::<_, String>(0)?));
            if r.get::<_, bool>(1)? {
                v.insert("creee".into(), json!(true));
                v.insert("nom".into(), json!(r.get::<_, String>(2)?));
                v.insert("categorie".into(), json!(r.get::<_, Option<String>>(3)?));
            }
            for (i, cle) in [(4, "nom_perso"), (5, "categorie_perso")] {
                if let Some(x) = r.get::<_, Option<String>>(i)? {
                    v.insert(cle.into(), json!(x));
                }
            }
            if let Some(x) = r.get::<_, Option<f64>>(6)? {
                v.insert("rang".into(), json!(x));
            }
            Ok(Value::Object(v))
        })?
        .collect::<Result<_, _>>()?;
    // Les éditions (régions, différés) sont masquées par défaut : seules les chaînes principales comptent.
    let masquees = textes("SELECT id FROM chaine WHERE visible = 0 AND parent IS NULL ORDER BY id")?;
    let preferences: Vec<Value> = c
        .prepare("SELECT chaine, source, qualite, format, decalage_son_ms, volume_egalise FROM preference ORDER BY chaine")?
        .query_map([], |r| {
            let (chaine, s, q): (String, Option<i64>, Option<String>) = (r.get(0)?, r.get(1)?, r.get(2)?);
            let lecture = ReglagesLecture { format: r.get(3)?, decalage_son_ms: r.get(4)?, volume_egalise: r.get(5)? };
            Ok((chaine, s, q, lecture))
        })?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|(chaine, s, q, l)| {
            let mut v = json!({ "chaine": chaine, "source": rang(s), "qualite": q });
            // Réglages du lecteur seulement s'ils ont été choisis (rien d'office).
            if l != ReglagesLecture::default() {
                v["format"] = json!(l.format);
                v["decalage_son_ms"] = json!(l.decalage_son_ms);
                v["volume_egalise"] = json!(l.volume_egalise);
            }
            v
        })
        .collect();
    let externes: Vec<(i64, Value)> = c
        .prepare("SELECT id, reference_trousseau, adresse_masquee, priorite, decalage_minutes FROM epg_source WHERE type = 'externe' ORDER BY priorite, id")?
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                json!({
                    "reference_trousseau": r.get::<_, Option<String>>(1)?,
                    "adresse_masquee": r.get::<_, Option<String>>(2)?,
                    "priorite": r.get::<_, i64>(3)?,
                    "decalage_minutes": r.get::<_, i64>(4)?,
                }),
            ))
        })?
        .collect::<Result<_, _>>()?;
    let liens: Vec<Value> = c
        .prepare(
            "SELECT l.chaine, l.epg_source, g.source, l.identifiant FROM epg_lien l JOIN epg_source g ON g.id = l.epg_source
             WHERE l.origine = 'manuel' ORDER BY l.chaine",
        )?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<i64>>(2)?, r.get::<_, String>(3)?)))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter_map(|(chaine, g, source, identifiant)| {
            let guide = match source {
                Some(s) => json!({ "source": rang(Some(s))? }),
                None => json!({ "externe": externes.iter().position(|(id, _)| *id == g)? }),
            };
            Some(json!({ "chaine": chaine, "guide": guide, "identifiant": identifiant }))
        })
        .collect();
    let mut reglages = serde_json::Map::new();
    let mut choix = c.prepare("SELECT cle, valeur FROM reglage WHERE cle GLOB 'logo:*'")?;
    for ligne in choix.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (cle, valeur) = ligne?;
        reglages.insert(cle, Value::String(valeur));
    }
    for cle in REGLAGES {
        if let Some(v) = c.query_row("SELECT valeur FROM reglage WHERE cle = ?1", [cle], |r| r.get::<_, String>(0)).optional()? {
            reglages.insert(cle.to_owned(), Value::String(v));
        }
    }
    let tout = json!({
        "format": FORMAT,
        "version": VERSION,
        "sources": liste_sources,
        "corrections": corrections,
        "chaines": chaines_perso,
        "favoris": favoris,
        "films": films,
        "series": crate::sauvegarde_series::exporter(c)?,
        "masquees": masquees,
        "preferences": preferences,
        "guides_externes": externes.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
        "guides_choisis": liens,
        "reglages": reglages,
    });
    serde_json::to_string_pretty(&tout).map_err(|e| Erreur::Base(e.to_string()))
}

// ---------- Lecture (le fichier est une donnée non sûre : tout est contrôlé) ----------

struct SourceS {
    nom: String,
    genre: String,
    adresse: String,
    reference: Option<String>,
    priorite: i64,
    limite_forcee: Option<i64>,
    agent: Option<String>,
    guide_parallele: bool,
    active: bool,
    guide: Option<(i64, i64)>,
}
struct CorrectionS {
    source: usize,
    cle_stable: Option<String>,
    groupe: Option<String>,
    genre: String,
    valeur: Option<String>,
}
struct PreferenceS {
    chaine: String,
    source: Option<usize>,
    qualite: Option<String>,
    lecture: ReglagesLecture,
}
struct ExterneS {
    reference: String,
    affichage: Option<String>,
    priorite: i64,
    decalage: i64,
}
enum GuideS {
    Source(usize),
    Externe(usize),
}
struct LienS {
    chaine: String,
    guide: GuideS,
    identifiant: String,
}
/// Chaîne créée (`creee`, avec `nom` et `categorie`) ou modifiée par l'utilisateur (`*_perso`, `rang`).
struct ChaineS {
    id: String,
    creee: bool,
    nom: Option<String>,
    categorie: Option<String>,
    nom_perso: Option<String>,
    categorie_perso: Option<String>,
    rang: Option<f64>,
}
struct FilmS {
    source: usize,
    vod_id: i64,
    position_s: i64,
    duree_s: i64,
    vu: bool,
    favori: bool,
}
struct Sauvegarde {
    films: Vec<FilmS>,
    series: Vec<crate::sauvegarde_series::SerieS>,
    sources: Vec<SourceS>,
    corrections: Vec<CorrectionS>,
    chaines: Vec<ChaineS>,
    favoris: Vec<String>,
    masquees: Vec<String>,
    preferences: Vec<PreferenceS>,
    externes: Vec<ExterneS>,
    liens: Vec<LienS>,
    reglages: Vec<(String, String)>,
}

pub(crate) fn refus(quoi: &str) -> Erreur {
    Erreur::ReponseInvalide(format!("sauvegarde illisible : {quoi}"))
}

pub(crate) fn texte(v: &Value, cle: &str) -> Result<Option<String>, Erreur> {
    match &v[cle] {
        Value::Null => Ok(None),
        Value::String(s) if !s.is_empty() && s.len() <= 2000 && !s.chars().any(char::is_control) => Ok(Some(s.clone())),
        _ => Err(refus(cle)),
    }
}

/// Texte recopié du fournisseur (nom, groupe, clé d'un flux) ou saisi : tabulation, texte vide et
/// adresse très longue existent dans de vraies listes, les refuser perdrait toute la sauvegarde.
fn brut(v: &Value, cle: &str) -> Result<Option<String>, Erreur> {
    match &v[cle] {
        Value::Null => Ok(None),
        Value::String(s) if s.len() <= BRUT_MAX => Ok(Some(s.clone())),
        _ => Err(refus(cle)),
    }
}

pub(crate) fn requis(v: &Value, cle: &str) -> Result<String, Erreur> {
    texte(v, cle)?.ok_or_else(|| refus(cle))
}

pub(crate) fn entier(v: &Value, cle: &str, min: i64, max: i64) -> Result<Option<i64>, Erreur> {
    match &v[cle] {
        Value::Null => Ok(None),
        n => n.as_i64().filter(|n| (min..=max).contains(n)).map(Some).ok_or_else(|| refus(cle)),
    }
}

pub(crate) fn liste<'a>(v: &'a Value, cle: &str) -> Result<&'a [Value], Erreur> {
    match &v[cle] {
        Value::Null => Ok(&[]),
        Value::Array(a) => Ok(a),
        _ => Err(refus(cle)),
    }
}

fn indice(v: &Value, cle: &str, n: usize) -> Result<Option<usize>, Erreur> {
    Ok(entier(v, cle, 0, n as i64 - 1)?.map(|i| i as usize))
}

fn lire(json: &str) -> Result<Sauvegarde, Erreur> {
    if json.len() > TAILLE_MAX {
        return Err(refus("fichier trop gros"));
    }
    let v: Value = serde_json::from_str(json).map_err(|_| refus("ce n'est pas un fichier JSON"))?;
    if v["format"] != FORMAT {
        return Err(refus("ce n'est pas une sauvegarde de Téloche"));
    }
    if v["version"].as_u64() != Some(VERSION) {
        return Err(refus("version inconnue (sauvegarde faite par une version plus récente ?)"));
    }
    let mut sources = Vec::new();
    for s in liste(&v, "sources")? {
        let genre = requis(s, "type")?;
        if genre != "m3u" && genre != "xtream" {
            return Err(refus("type de source"));
        }
        let agent = texte(s, "agent")?;
        if agent.as_deref().is_some_and(|a| a.len() > 200 || !a.chars().all(|c| c.is_ascii_graphic() || c == ' ')) {
            return Err(refus("agent"));
        }
        let guide = match &s["guide"] {
            Value::Null => None,
            g => Some((entier(g, "priorite", 0, 100_000)?.unwrap_or(0), entier(g, "decalage_minutes", -14 * 60, 14 * 60)?.unwrap_or(0))),
        };
        // Absent : permis. L'ancienne clé « guide_parallele » est ignorée, son « false » n'était que le défaut.
        let guide_parallele = match &s["guide_pendant_lecture"] {
            Value::Null => true,
            Value::Bool(valeur) => *valeur,
            _ => return Err(refus("guide_pendant_lecture")),
        };
        // Absent (sauvegarde d'avant le 18 déc.) : active.
        let active = match &s["active"] {
            Value::Null => true,
            Value::Bool(valeur) => *valeur,
            _ => return Err(refus("active")),
        };
        sources.push(SourceS {
            // Vide dans une sauvegarde d'avant le 22 déc. 2026 : ne pas refuser tout le fichier.
            nom: if s["nom"] == "" { "Source".into() } else { requis(s, "nom")? },
            adresse: crate::masque::separer_identifiants(&requis(s, "adresse")?).0,
            genre,
            reference: texte(s, "reference_trousseau")?,
            priorite: entier(s, "priorite", 0, 100_000)?.unwrap_or(0),
            limite_forcee: entier(s, "limite_forcee", 1, 100)?,
            agent,
            guide_parallele,
            active,
            guide,
        });
    }
    let n = sources.len();
    let mut corrections = Vec::new();
    for c in liste(&v, "corrections")? {
        let genre = requis(c, "type")?;
        let source = indice(c, "source", n)?.ok_or_else(|| refus("source d'une correction"))?;
        let cle_stable = brut(c, "cle_stable")?.filter(|v| !v.is_empty());
        let groupe = brut(c, "groupe")?;
        if !TYPES_CORRECTION.contains(&genre.as_str()) || cle_stable.is_some() == groupe.is_some() {
            return Err(refus("correction"));
        }
        corrections.push(CorrectionS { source, cle_stable, groupe, genre, valeur: brut(c, "valeur")? });
    }
    let mut chaines_s = Vec::new();
    for c in liste(&v, "chaines")? {
        let id = brut(c, "id")?.unwrap_or_default();
        let creee = c["creee"].as_bool().unwrap_or(false);
        let nom = brut(c, "nom")?;
        if id.is_empty() || (creee && (!id.starts_with("perso:") || nom.is_none())) {
            return Err(refus("chaîne"));
        }
        chaines_s.push(ChaineS {
            id,
            creee,
            nom,
            categorie: brut(c, "categorie")?,
            nom_perso: brut(c, "nom_perso")?,
            categorie_perso: brut(c, "categorie_perso")?,
            rang: match &c["rang"] {
                Value::Null => None,
                x => Some(x.as_f64().filter(|r| r.abs() <= 100_000.0).ok_or_else(|| refus("rang"))?),
            },
        });
    }
    let chaines = |cle: &str| -> Result<Vec<String>, Erreur> {
        liste(&v, cle)?.iter().map(|c| c.as_str().filter(|s| !s.is_empty() && s.len() <= BRUT_MAX).map(str::to_owned).ok_or_else(|| refus(cle))).collect()
    };
    let (favoris, masquees) = (chaines("favoris")?, chaines("masquees")?);
    let mut films = Vec::new();
    for f in liste(&v, "films")? {
        let duree = entier(f, "duree_s", 0, 100_000)?.unwrap_or(0);
        films.push(FilmS {
            source: indice(f, "source", n)?.ok_or_else(|| refus("film"))?,
            vod_id: entier(f, "vod_id", 0, i64::MAX)?.ok_or_else(|| refus("film"))?,
            position_s: entier(f, "position_s", 0, duree.max(100_000))?.unwrap_or(0),
            duree_s: duree,
            vu: f["vu"].as_bool().unwrap_or(false),
            favori: f["favori"].as_bool().unwrap_or(false),
        });
    }
    let mut preferences = Vec::new();
    for p in liste(&v, "preferences")? {
        let qualite = texte(p, "qualite")?;
        if qualite.as_deref().is_some_and(|q| !["SD", "HD", "FHD", "UHD"].contains(&q)) {
            return Err(refus("qualité"));
        }
        let lecture = ReglagesLecture {
            format: texte(p, "format")?,
            decalage_son_ms: entier(p, "decalage_son_ms", -2000, 2000)?.unwrap_or(0) as i32,
            volume_egalise: p["volume_egalise"].as_bool().unwrap_or(false),
        };
        if !crate::reglages_lecture::valides(&lecture) {
            return Err(refus("réglage du lecteur"));
        }
        preferences.push(PreferenceS { chaine: brut(p, "chaine")?.ok_or_else(|| refus("chaine"))?, source: indice(p, "source", n)?, qualite, lecture });
    }
    let mut externes = Vec::new();
    for g in liste(&v, "guides_externes")? {
        externes.push(ExterneS {
            reference: requis(g, "reference_trousseau")?,
            affichage: texte(g, "adresse_masquee")?,
            priorite: entier(g, "priorite", 0, 100_000)?.unwrap_or(0),
            decalage: entier(g, "decalage_minutes", -14 * 60, 14 * 60)?.unwrap_or(0),
        });
    }
    let mut liens = Vec::new();
    for l in liste(&v, "guides_choisis")? {
        let g = &l["guide"];
        let guide = match (indice(g, "source", n)?, indice(g, "externe", externes.len())?) {
            (Some(s), None) => GuideS::Source(s),
            (None, Some(e)) => GuideS::Externe(e),
            _ => return Err(refus("guide choisi")),
        };
        liens.push(LienS { chaine: requis(l, "chaine")?, guide, identifiant: brut(l, "identifiant")?.ok_or_else(|| refus("identifiant"))? });
    }
    let mut reglages = Vec::new();
    if let Value::Object(m) = &v["reglages"] {
        for (cle, valeur) in m {
            if let Some(id) = cle.strip_prefix("logo:") {
                let choix = valeur.as_str().ok_or_else(|| refus("logo"))?;
                if !crate::logos::valide(id, choix) { return Err(refus("logo")); }
                reglages.push((cle.clone(), choix.to_owned()));
                continue;
            }
            // Un réglage inconnu (version future) est ignoré, pas refusé.
            if let (Some(cle), Some(valeur)) = (REGLAGES.iter().find(|c| *c == cle), valeur.as_str()) {
                if valeur.len() > 2000 {
                    return Err(refus("réglage"));
                }
                reglages.push((cle.to_string(), valeur.to_owned()));
            }
        }
    }
    Ok(Sauvegarde { films, series: crate::sauvegarde_series::lire(&v)?, sources, corrections, chaines: chaines_s, favoris, masquees, preferences, externes, liens, reglages })
}

// ---------- Restauration ----------

struct Presente {
    id: i64,
    genre: String,
    adresse: String,
    reference: Option<String>,
    nom: String,
}

/// Source de l'appareil qui correspond à chaque source de la sauvegarde. Deux comptes d'un même
/// serveur ont la même adresse : le Trousseau les départage, puis le nom ; chacune ne sert qu'une fois.
fn reconnaitre(sources: &[SourceS], presentes: &[Presente]) -> Vec<Option<i64>> {
    let mut trouvees = vec![None; sources.len()];
    let criteres: [fn(&SourceS, &Presente) -> bool; 3] =
        [|s, p| s.reference.is_some() && s.reference == p.reference, |s, p| s.nom == p.nom, |_, _| true];
    for critere in criteres {
        for (i, s) in sources.iter().enumerate() {
            if trouvees[i].is_none() {
                trouvees[i] = presentes
                    .iter()
                    .find(|p| p.genre == s.genre && p.adresse == s.adresse && critere(s, p) && !trouvees.contains(&Some(p.id)))
                    .map(|p| p.id);
            }
        }
    }
    trouvees
}

/// Ligne « Autre » (flux non reconnu, `~catégorie~nom`) : elle n'existe qu'une fois la source
/// téléchargée. Créée d'avance pour recevoir le choix ; l'association complétera nom et ordre.
fn preparer_ligne(tx: &rusqlite::Transaction, id: &str) -> Result<(), Erreur> {
    if let Some((categorie, nom)) = id.strip_prefix('~').and_then(|r| r.split_once('~')) {
        tx.execute(
            "INSERT OR IGNORE INTO chaine (id, nom, categorie, visible, origine) VALUES (?1, ?2, ?3, 1, 'rubrique')",
            params![id, nom, categorie],
        )?;
    }
    Ok(())
}

fn restaurer(base: &mut Base, s: &Sauvegarde) -> Result<ResumeSauvegarde, Erreur> {
    let mut r = ResumeSauvegarde::default();
    let tx = base.cnx.transaction()?;
    let presentes: Vec<Presente> = tx
        .prepare("SELECT id, type, adresse, reference_trousseau, nom FROM source ORDER BY priorite, id")?
        .query_map([], |x| Ok(Presente { id: x.get(0)?, genre: x.get(1)?, adresse: x.get(2)?, reference: x.get(3)?, nom: x.get(4)? }))?
        .collect::<Result<_, _>>()?;
    // Sauvegarde d'avant : adresse web complète. Comparée à celle du Trousseau, pas à la forme publique.
    let presentes: Vec<Presente> = presentes
        .into_iter()
        .map(|p| match base.adresses_web.get(&p.id) {
            Some(a) if s.sources.iter().any(|x| crate::masque::separer_identifiants(a).0 == x.adresse) => {
                Presente { adresse: crate::masque::separer_identifiants(a).0, ..p }
            }
            _ => p,
        })
        .collect();
    let reconnues = reconnaitre(&s.sources, &presentes);
    let mut ids = Vec::new();
    for (src, existe) in s.sources.iter().zip(reconnues) {
        let id = match existe {
            Some(id) => id,
            None => {
                tx.execute(
                    "INSERT INTO source (nom, type, adresse, reference_trousseau, priorite, limite_forcee, agent, guide_parallele, active)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![src.nom, src.genre, src.adresse, src.reference, src.priorite, src.limite_forcee, src.agent, src.guide_parallele, src.active],
                )?;
                r.sources += 1;
                tx.last_insert_rowid()
            }
        };
        // Le guide d'une source n'existe qu'après sa première actualisation : réglé seulement s'il est là.
        if let Some((priorite, decalage)) = src.guide {
            tx.execute("UPDATE epg_source SET priorite = ?2, decalage_minutes = ?3 WHERE source = ?1", params![id, priorite, decalage])?;
        }
        ids.push(id);
    }
    for c in &s.corrections {
        let cle = match c.cle_stable.as_deref() {
            // Anciennes copies locales : « adresse + retour à la ligne + nom », converties ici.
            Some(v) if v.contains('\n') && s.sources[c.source].genre == "m3u" && s.sources[c.source].adresse.starts_with('/') => {
                let cle = base.cles_locales.get(&ids[c.source]).ok_or(Erreur::IdentifiantsManquants)?;
                Some(cle.identifiant(v))
            }
            // Playlist web déjà protégée sur cet appareil.
            Some(v) if v.contains('\n') && base.adresses_web.contains_key(&ids[c.source]) => {
                base.cles_locales.get(&ids[c.source]).map(|cle| cle.identifiant(v))
            }
            _ => c.cle_stable.clone(),
        };
        r.corrections += tx.execute(
            "INSERT INTO correction (source, cle_stable, groupe, type, valeur) SELECT ?1, ?2, ?3, ?4, ?5
             WHERE NOT EXISTS (SELECT 1 FROM correction WHERE source = ?1 AND (cle_stable = ?2 OR (groupe = ?3 AND type = ?4)))",
            params![ids[c.source], cle, c.groupe, c.genre, c.valeur],
        )? as u32;
    }
    for c in &s.chaines {
        preparer_ligne(&tx, &c.id)?;
        let creee = c.creee
            && tx.execute(
                "INSERT OR IGNORE INTO chaine (id, nom, categorie, visible, origine) VALUES (?1, ?2, ?3, 1, 'perso')",
                params![c.id, c.nom, c.categorie],
            )? > 0;
        // Un choix déjà fait sur cette base l'emporte sur la sauvegarde.
        let modifiee = (c.nom_perso.is_some() || c.categorie_perso.is_some() || c.rang.is_some())
            && tx.execute(
                "UPDATE chaine SET nom_perso = ?2, categorie_perso = ?3, rang = ?4
                 WHERE id = ?1 AND nom_perso IS NULL AND categorie_perso IS NULL AND rang IS NULL",
                params![c.id, c.nom_perso, c.categorie_perso, c.rang],
            )? > 0;
        r.chaines += (creee || modifiee) as u32;
    }
    for f in &s.favoris {
        r.favoris += tx.execute("INSERT OR IGNORE INTO favori (chaine) VALUES (?1)", [f])? as u32;
    }
    // Ce que l'appareil sait déjà d'un film l'emporte sur la sauvegarde.
    for f in &s.films {
        let (source, id) = (ids[f.source], f.vod_id);
        let suivi = (f.position_s > 0 || f.vu)
            && tx.execute(
                "INSERT OR IGNORE INTO film_suivi (source, vod_id, position_s, duree_s, vu, maj_le) VALUES (?1, ?2, ?3, ?4, ?5, strftime('%s','now'))",
                params![source, id, f.position_s, f.duree_s, f.vu],
            )? > 0;
        let favori = f.favori
            && tx.execute("INSERT OR IGNORE INTO film_favori (source, vod_id, ajoute_le) VALUES (?1, ?2, strftime('%s','now'))", params![source, id])? > 0;
        r.films += (suivi || favori) as u32;
    }
    if !s.series.is_empty() {
        r.series = crate::sauvegarde_series::restaurer(&tx, &s.series)?;
    }
    for m in &s.masquees {
        preparer_ligne(&tx, m)?;
        r.masquees += tx.execute("UPDATE chaine SET visible = 0 WHERE id = ?1 AND visible = 1", [m])? as u32;
    }
    for p in &s.preferences {
        preparer_ligne(&tx, &p.chaine)?;
        r.preferences += tx.execute(
            "INSERT OR IGNORE INTO preference (chaine, source, qualite, format, decalage_son_ms, volume_egalise)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6 WHERE EXISTS (SELECT 1 FROM chaine WHERE id = ?1)",
            params![p.chaine, p.source.map(|i| ids[i]), p.qualite, p.lecture.format, p.lecture.decalage_son_ms, p.lecture.volume_egalise],
        )? as u32;
    }
    let mut guides = Vec::new();
    for g in &s.externes {
        let existe: Option<i64> =
            tx.query_row("SELECT id FROM epg_source WHERE type = 'externe' AND reference_trousseau = ?1", [&g.reference], |x| x.get(0)).optional()?;
        guides.push(match existe {
            Some(id) => id,
            None => {
                tx.execute(
                    "INSERT INTO epg_source (type, reference_trousseau, adresse_masquee, priorite, decalage_minutes) VALUES ('externe', ?1, ?2, ?3, ?4)",
                    params![g.reference, g.affichage, g.priorite, g.decalage],
                )?;
                r.guides += 1;
                tx.last_insert_rowid()
            }
        });
    }
    for l in &s.liens {
        let guide: Option<i64> = match l.guide {
            GuideS::Externe(i) => Some(guides[i]),
            GuideS::Source(i) => tx.query_row("SELECT id FROM epg_source WHERE source = ?1", [ids[i]], |x| x.get(0)).optional()?,
        };
        if let Some(g) = guide {
            // Un choix manuel l'emporte sur le rattachement automatique.
            r.guides += tx.execute(
                "INSERT INTO epg_lien (chaine, epg_source, identifiant, origine) SELECT ?1, ?2, ?3, 'manuel'
                 WHERE EXISTS (SELECT 1 FROM chaine WHERE id = ?1)
                 ON CONFLICT (chaine) DO UPDATE SET epg_source = excluded.epg_source, identifiant = excluded.identifiant, origine = 'manuel'
                 WHERE origine <> 'manuel' OR epg_source <> excluded.epg_source OR identifiant <> excluded.identifiant",
                params![l.chaine, g, l.identifiant],
            )? as u32;
        }
    }
    for (cle, valeur) in &s.reglages {
        r.reglages += tx.execute(
            "INSERT INTO reglage (cle, valeur) VALUES (?1, ?2) ON CONFLICT (cle) DO UPDATE SET valeur = excluded.valeur WHERE valeur <> excluded.valeur",
            params![cle, valeur],
        )? as u32;
    }
    tx.commit()?;
    // Les corrections s'appliquent aux flux déjà là (rien à faire pour une source neuve, encore vide).
    for id in ids {
        crate::association::associer_source(base, id)?;
    }
    Ok(r)
}

#[cfg(test)]
#[path = "sauvegarde_tests.rs"]
mod audit;

#[cfg(test)]
mod tests {
    use super::*;

    /// Base avec un peu de tout ce qu'un utilisateur peut faire à la main.
    fn base_remplie() -> Base {
        let b = Base::en_memoire().unwrap();
        b.cnx
            .execute_batch(
                "INSERT INTO source (id, nom, type, adresse, reference_trousseau, priorite, limite_forcee, agent, epg_annonce)
                   VALUES (7, 'Maison', 'xtream', 'http://serveur.test', 'ref-1', 0, 1, 'Lecteur/1', 'http://serveur.test/xmltv.php?username={utilisateur}'),
                          (9, 'Liste', 'm3u', 'http://liste.test/get.php?username=jean&password=s3cret&type=m3u', NULL, 1, NULL, NULL, NULL);
                 INSERT INTO variante (source, cle_stable, nom_brut) VALUES (7, 'k1', 'TF 1 HD');
                 INSERT INTO correction (source, cle_stable, type, valeur) VALUES (7, 'k1', 'associer', 'TF1.fr');
                 INSERT INTO correction (source, groupe, type) VALUES (9, 'XXX | ADULTES', 'ignorer_groupe');
                 INSERT INTO favori (chaine) VALUES ('France2.fr');
                 UPDATE chaine SET visible = 0 WHERE id = 'M6.fr';
                 INSERT INTO chaine (id, nom, categorie, origine) VALUES ('perso:matele', 'Ma télé', 'Locales', 'perso');
                 INSERT INTO correction (source, cle_stable, type, valeur) VALUES (9, 'k9', 'associer', 'perso:matele');
                 UPDATE chaine SET nom_perso = 'La Une', rang = 0.5 WHERE id = 'TF1.fr';
                 INSERT INTO preference (chaine, source, qualite) VALUES ('TF1.fr', 7, 'FHD');
                 INSERT INTO preference (chaine, format, decalage_son_ms, volume_egalise) VALUES ('arte.fr', '4:3', -100, 1);
                 INSERT INTO epg_source (id, type, source, priorite, decalage_minutes) VALUES (1, 'xtream', 7, 1, 60);
                 INSERT INTO epg_source (id, type, reference_trousseau, adresse_masquee, priorite) VALUES (2, 'externe', 'ref-g', 'guide.test · epg.xml', 0);
                 INSERT INTO epg_lien (chaine, epg_source, identifiant, origine) VALUES ('TF1.fr', 2, 'tf1', 'manuel'), ('France2.fr', 1, 'f2', 'auto');
                 INSERT INTO reglage (cle, valeur) VALUES ('pays_affiches', 'FR,BE'), ('demarrage', '2026-12-12 10:00:00');",
            )
            .unwrap();
        b
    }

    #[test]
    fn films_suivis_et_favoris_sauvegardes() {
        let b = base_remplie();
        b.cnx
            .execute_batch(
                "INSERT INTO film_suivi (source, vod_id, position_s, duree_s, vu, maj_le) VALUES (7, 101, 2040, 6000, 0, 1), (7, 102, 0, 6000, 1, 1);
                 INSERT INTO film_favori (source, vod_id, ajoute_le) VALUES (7, 102, 1), (7, 103, 1);",
            )
            .unwrap();
        let json = exporter(&b).unwrap();
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["films"][0], json!({ "source": 0, "vod_id": 101, "position_s": 2040, "duree_s": 6000, "vu": false, "favori": false }));
        assert_eq!(v["films"][1], json!({ "source": 0, "vod_id": 102, "position_s": 0, "duree_s": 6000, "vu": true, "favori": true }));
        assert_eq!(v["films"].as_array().unwrap().len(), 3);

        let mut neuve = Base::en_memoire().unwrap();
        let r = restaurer(&mut neuve, &lire(&json).unwrap()).unwrap();
        assert_eq!(r.films, 3);
        let s: i64 = neuve.cnx.query_row("SELECT id FROM source WHERE adresse = 'http://serveur.test'", [], |r| r.get(0)).unwrap();
        assert_eq!(crate::films::suivi(&neuve, s, 101).unwrap().position_s, 2040);
        assert!(crate::films::suivi(&neuve, s, 102).unwrap().vu && crate::films::suivi(&neuve, s, 102).unwrap().favori);
        assert_eq!(restaurer(&mut neuve, &lire(&json).unwrap()).unwrap().films, 0, "deuxième restauration : rien de neuf");

        let mut faux = v.clone();
        faux["films"][0]["source"] = json!(5);
        assert!(lire(&faux.to_string()).is_err(), "source hors liste refusée");
    }

    #[test]
    fn choix_logo_sauvegarde() {
        let b = base_remplie();
        b.definir_reglage("logo:TF1.fr", "pack").unwrap();
        let mut autre = Base::en_memoire().unwrap();
        restaurer(&mut autre, &lire(&exporter(&b).unwrap()).unwrap()).unwrap();
        assert_eq!(autre.reglage("logo:TF1.fr").unwrap().as_deref(), Some("pack"));
    }

    #[test]
    fn la_sauvegarde_garde_ce_qui_est_fait_a_la_main() {
        let v: Value = serde_json::from_str(&exporter(&base_remplie()).unwrap()).unwrap();
        assert_eq!(v["format"], FORMAT);
        assert_eq!(v["sources"].as_array().unwrap().len(), 2);
        assert_eq!(v["sources"][0]["guide"]["decalage_minutes"], 60);
        assert_eq!(v["corrections"].as_array().unwrap().len(), 3);
        assert_eq!(v["favoris"], json!(["France2.fr"]));
        assert_eq!(v["masquees"], json!(["M6.fr"]));
        assert_eq!(
            v["chaines"],
            json!([
                { "id": "TF1.fr", "nom_perso": "La Une", "rang": 0.5 },
                { "id": "perso:matele", "creee": true, "nom": "Ma télé", "categorie": "Locales" }
            ])
        );
        assert_eq!(v["preferences"][0], json!({ "chaine": "TF1.fr", "source": 0, "qualite": "FHD" }));
        assert_eq!(
            v["preferences"][1],
            json!({ "chaine": "arte.fr", "source": null, "qualite": null, "format": "4:3", "decalage_son_ms": -100, "volume_egalise": true })
        );
        assert_eq!(v["guides_choisis"], json!([{ "chaine": "TF1.fr", "guide": { "externe": 0 }, "identifiant": "tf1" }]));
        // Réglages internes et rattachements automatiques exclus.
        assert_eq!(v["reglages"], json!({ "pays_affiches": "FR,BE" }));
    }

    #[test]
    fn restaure_le_mode_du_guide_et_garde_les_anciennes_sauvegardes_strictes() {
        let base = base_remplie();
        base.cnx.execute("UPDATE source SET guide_parallele = 1 WHERE id = 7", []).unwrap();
        base.cnx.execute("UPDATE source SET guide_parallele = 0 WHERE id = 9", []).unwrap();
        let mut fichier: Value = serde_json::from_str(&exporter(&base).unwrap()).unwrap();
        let verifier = |fichier: &Value, modes: [bool; 2]| {
            let mut cible = Base::en_memoire().unwrap();
            restaurer(&mut cible, &lire(&fichier.to_string()).unwrap()).unwrap();
            let export: Value = serde_json::from_str(&exporter(&cible).unwrap()).unwrap();
            assert_eq!(export["sources"][0]["guide_pendant_lecture"], modes[0]);
            assert_eq!(export["sources"][1]["guide_pendant_lecture"], modes[1]);
        };
        verifier(&fichier, [true, false]);
        for source in fichier["sources"].as_array_mut().unwrap() {
            let source = source.as_object_mut().unwrap();
            source.remove("guide_pendant_lecture");
            source.insert("guide_parallele".into(), json!(false)); // ancien défaut, pas un choix
        }
        verifier(&fichier, [true, true]);
    }

    #[test]
    fn restaure_une_source_desactivee_et_active_par_defaut() {
        let base = base_remplie();
        base.cnx.execute("UPDATE source SET active = 0 WHERE id = 7", []).unwrap();
        let mut fichier: Value = serde_json::from_str(&exporter(&base).unwrap()).unwrap();
        let verifier = |fichier: &Value, actives: [bool; 2]| {
            let mut cible = Base::en_memoire().unwrap();
            restaurer(&mut cible, &lire(&fichier.to_string()).unwrap()).unwrap();
            let export: Value = serde_json::from_str(&exporter(&cible).unwrap()).unwrap();
            assert_eq!([export["sources"][0]["active"].clone(), export["sources"][1]["active"].clone()], actives.map(Value::Bool));
        };
        verifier(&fichier, [false, true]);
        for source in fichier["sources"].as_array_mut().unwrap() {
            source.as_object_mut().unwrap().remove("active");
        }
        verifier(&fichier, [true, true]);
    }

    #[test]
    fn jamais_d_identifiant_dans_la_sauvegarde() {
        let texte = exporter(&base_remplie()).unwrap();
        assert!(!texte.contains("jean") && !texte.contains("s3cret"), "{texte}");
    }

    #[test]
    fn deux_sauvegardes_d_une_base_inchangee_sont_identiques() {
        let b = base_remplie();
        assert_eq!(exporter(&b).unwrap(), exporter(&b).unwrap());
    }

    #[test]
    fn aller_retour_sur_une_base_neuve() {
        let texte = exporter(&base_remplie()).unwrap();
        let mut neuve = Base::en_memoire().unwrap();
        let r = restaurer(&mut neuve, &lire(&texte).unwrap()).unwrap();
        assert_eq!(
            r,
            ResumeSauvegarde { sources: 2, corrections: 3, chaines: 2, favoris: 1, masquees: 1, preferences: 2, guides: 2, reglages: 1, films: 0, series: 0 }
        );
        // Le guide de la source n'existe qu'après actualisation : seul son réglage manque.
        let mut attendu: Value = serde_json::from_str(&texte).unwrap();
        attendu["sources"][0].as_object_mut().unwrap().remove("guide");
        assert_eq!(serde_json::from_str::<Value>(&exporter(&neuve).unwrap()).unwrap(), attendu);
    }

    #[test]
    fn restaurer_deux_fois_n_ajoute_rien() {
        let texte = exporter(&base_remplie()).unwrap();
        let mut b = Base::en_memoire().unwrap();
        restaurer(&mut b, &lire(&texte).unwrap()).unwrap();
        assert_eq!(restaurer(&mut b, &lire(&texte).unwrap()).unwrap(), ResumeSauvegarde::default());
    }

    #[test]
    fn la_correction_restauree_s_applique_aux_flux_presents() {
        let texte = exporter(&base_remplie()).unwrap();
        let mut b = base_remplie();
        b.cnx.execute_batch("DELETE FROM correction; UPDATE variante SET chaine = NULL, statut = 'non_associee'").unwrap();
        restaurer(&mut b, &lire(&texte).unwrap()).unwrap();
        let (chaine, statut): (String, String) =
            b.cnx.query_row("SELECT chaine, statut FROM variante WHERE cle_stable = 'k1'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((chaine.as_str(), statut.as_str()), ("TF1.fr", "manuel"));
    }

    #[test]
    fn fichier_abime_refuse_sans_rien_changer() {
        for mauvais in [
            "pas du json",
            r#"{"format":"autre","version":1}"#,
            r#"{"format":"teloche-sauvegarde","version":2}"#,
            r#"{"format":"teloche-sauvegarde","version":1,"sources":[{"nom":"x","type":"ftp","adresse":"a"}]}"#,
            r#"{"format":"teloche-sauvegarde","version":1,"corrections":[{"source":0,"cle_stable":"k","type":"associer"}]}"#,
            r#"{"format":"teloche-sauvegarde","version":1,"preferences":[{"chaine":"TF1.fr","qualite":"8K"}]}"#,
        ] {
            assert!(lire(mauvais).is_err(), "{mauvais}");
        }
        assert!(lire(&" ".repeat(TAILLE_MAX + 1)).is_err());
    }
}
