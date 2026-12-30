// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Dictionnaires et préconfigurations : même format JSON.
//! Le format refuse tout champ inconnu et toute valeur qui ressemble à une adresse ou à un identifiant.

use crate::Erreur;
use crate::base::Base;
use crate::nettoyage::{Cle, Regles, cle};
use rusqlite::params;
use serde_json::{Map, Value};
use std::collections::HashMap;

/// Dictionnaire TNT fourni, embarqué dans le cœur.
pub const TNT: &str = include_str!("../../donnees/dictionnaires/tnt.json");

/// Noms bruts déjà rencontrés et validés par le porteur du projet : nom exact → chaîne, ou `null`
/// (piège connu : ne doit être associé à aucune chaîne). Consultée avant toute règle.
/// Dictionnaire de l'application (TNT comprise, avec bouquets) ; tnt.json reste un outil de test.
pub const FRANCE: &str = include_str!("../../donnees/dictionnaires/france.json");
/// Dictionnaires des autres pays (code, contenu), chargés sous l'origine `dictionnaire:<code>` ;
/// le pays de la liste choisit où chercher.
pub const AUTRES_PAYS: &[(&str, &str)] = &[
    ("BE", include_str!("../../donnees/dictionnaires/belgique.json")),
    ("CH", include_str!("../../donnees/dictionnaires/suisse.json")),
    ("CA", include_str!("../../donnees/dictionnaires/canada.json")),
    ("US", include_str!("../../donnees/dictionnaires/etats-unis.json")),
    ("UK", include_str!("../../donnees/dictionnaires/royaume-uni.json")),
    ("ES", include_str!("../../donnees/dictionnaires/espagne.json")),
    ("NL", include_str!("../../donnees/dictionnaires/pays-bas.json")),
    ("SE", include_str!("../../donnees/dictionnaires/suede.json")),
    ("DE", include_str!("../../donnees/dictionnaires/allemagne.json")),
    ("IT", include_str!("../../donnees/dictionnaires/italie.json")),
    ("PT", include_str!("../../donnees/dictionnaires/portugal.json")),
    ("DK", include_str!("../../donnees/dictionnaires/danemark.json")),
    ("NO", include_str!("../../donnees/dictionnaires/norvege.json")),
    ("FI", include_str!("../../donnees/dictionnaires/finlande.json")),
    ("TR", include_str!("../../donnees/dictionnaires/turquie.json")),
    ("MX", include_str!("../../donnees/dictionnaires/mexique.json")),
    ("PL", include_str!("../../donnees/dictionnaires/pologne.json")),
    ("GR", include_str!("../../donnees/dictionnaires/grece.json")),
    ("RU", include_str!("../../donnees/dictionnaires/russie.json")),
    ("BR", include_str!("../../donnees/dictionnaires/bresil.json")),
    ("AT", include_str!("../../donnees/dictionnaires/autriche.json")),
    ("AU", include_str!("../../donnees/dictionnaires/australie.json")),
    ("CZ", include_str!("../../donnees/dictionnaires/tchequie.json")),
    ("HU", include_str!("../../donnees/dictionnaires/hongrie.json")),
    ("RO", include_str!("../../donnees/dictionnaires/roumanie.json")),
    ("BG", include_str!("../../donnees/dictionnaires/bulgarie.json")),
    ("HR", include_str!("../../donnees/dictionnaires/croatie.json")),
    ("RS", include_str!("../../donnees/dictionnaires/serbie.json")),
    ("AL", include_str!("../../donnees/dictionnaires/albanie.json")),
    ("IN", include_str!("../../donnees/dictionnaires/inde.json")),
    ("PK", include_str!("../../donnees/dictionnaires/pakistan.json")),
    ("IR", include_str!("../../donnees/dictionnaires/iran.json")),
    ("IL", include_str!("../../donnees/dictionnaires/israel.json")),
    ("ZA", include_str!("../../donnees/dictionnaires/afrique-du-sud.json")),
    ("AR", include_str!("../../donnees/dictionnaires/monde-arabe.json")),
    ("AF", include_str!("../../donnees/dictionnaires/afrique.json")),
    ("KU", include_str!("../../donnees/dictionnaires/kurdistan.json")),
    ("AFG", include_str!("../../donnees/dictionnaires/afghanistan.json")),
    ("CL", include_str!("../../donnees/dictionnaires/chili.json")),
    ("CO", include_str!("../../donnees/dictionnaires/colombie.json")),
    ("EXYU", include_str!("../../donnees/dictionnaires/ex-yougoslavie.json")),
    ("ARG", include_str!("../../donnees/dictionnaires/argentine.json")),
    ("MK", include_str!("../../donnees/dictionnaires/macedoine-du-nord.json")),
    ("EG", include_str!("../../donnees/dictionnaires/egypte.json")),
    ("PH", include_str!("../../donnees/dictionnaires/philippines.json")),
    ("MY", include_str!("../../donnees/dictionnaires/malaisie.json")),
    ("ID", include_str!("../../donnees/dictionnaires/indonesie.json")),
    ("VN", include_str!("../../donnees/dictionnaires/vietnam.json")),
    ("TH", include_str!("../../donnees/dictionnaires/thailande.json")),
    ("CAR", include_str!("../../donnees/dictionnaires/caraibes.json")),
    ("LAT", include_str!("../../donnees/dictionnaires/amerique-latine.json")),
    ("IE", include_str!("../../donnees/dictionnaires/irlande.json")),
    ("MT", include_str!("../../donnees/dictionnaires/malte.json")),
    ("UA", include_str!("../../donnees/dictionnaires/ukraine.json")),
    ("PE", include_str!("../../donnees/dictionnaires/perou.json")),
    ("AM", include_str!("../../donnees/dictionnaires/armenie.json")),
    ("IQ", include_str!("../../donnees/dictionnaires/irak.json")),
    ("UY", include_str!("../../donnees/dictionnaires/uruguay.json")),
    ("CR", include_str!("../../donnees/dictionnaires/costa-rica.json")),
    ("SI", include_str!("../../donnees/dictionnaires/slovenie.json")),
    ("SK", include_str!("../../donnees/dictionnaires/slovaquie.json")),
    ("LT", include_str!("../../donnees/dictionnaires/lituanie.json")),
    ("LV", include_str!("../../donnees/dictionnaires/lettonie.json")),
    ("EE", include_str!("../../donnees/dictionnaires/estonie.json")),
    ("SA", include_str!("../../donnees/dictionnaires/arabie-saoudite.json")),
    ("AE", include_str!("../../donnees/dictionnaires/emirats.json")),
    ("MA", include_str!("../../donnees/dictionnaires/maroc.json")),
    ("NZ", include_str!("../../donnees/dictionnaires/nouvelle-zelande.json")),
    ("EC", include_str!("../../donnees/dictionnaires/equateur.json")),
    ("AZ", include_str!("../../donnees/dictionnaires/azerbaidjan.json")),
    ("CY", include_str!("../../donnees/dictionnaires/chypre.json")),
    ("LB", include_str!("../../donnees/dictionnaires/liban.json")),
    ("SG", include_str!("../../donnees/dictionnaires/singapour.json")),
    ("BD", include_str!("../../donnees/dictionnaires/bangladesh.json")),
    ("VE", include_str!("../../donnees/dictionnaires/venezuela.json")),
    ("DO", include_str!("../../donnees/dictionnaires/republique-dominicaine.json")),
    ("CU", include_str!("../../donnees/dictionnaires/cuba.json")),
    ("PA", include_str!("../../donnees/dictionnaires/panama.json")),
    ("JP", include_str!("../../donnees/dictionnaires/japon.json")),
    ("KR", include_str!("../../donnees/dictionnaires/coree-du-sud.json")),
    ("CN", include_str!("../../donnees/dictionnaires/chine.json")),
    ("HK", include_str!("../../donnees/dictionnaires/hong-kong.json")),
    ("NP", include_str!("../../donnees/dictionnaires/nepal.json")),
    ("LK", include_str!("../../donnees/dictionnaires/sri-lanka.json")),
    ("GE", include_str!("../../donnees/dictionnaires/georgie.json")),
    ("KZ", include_str!("../../donnees/dictionnaires/kazakhstan.json")),
    ("UZ", include_str!("../../donnees/dictionnaires/ouzbekistan.json")),
    ("TJ", include_str!("../../donnees/dictionnaires/tadjikistan.json")),
    ("TM", include_str!("../../donnees/dictionnaires/turkmenistan.json")),
    ("KG", include_str!("../../donnees/dictionnaires/kirghizistan.json")),
    ("BY", include_str!("../../donnees/dictionnaires/bielorussie.json")),
    ("LU", include_str!("../../donnees/dictionnaires/luxembourg.json")),
    ("IS", include_str!("../../donnees/dictionnaires/islande.json")),
    ("HT", include_str!("../../donnees/dictionnaires/haiti.json")),
    ("TW", include_str!("../../donnees/dictionnaires/taiwan.json")),
    ("KH", include_str!("../../donnees/dictionnaires/cambodge.json")),
    ("PY", include_str!("../../donnees/dictionnaires/paraguay.json")),
    ("HN", include_str!("../../donnees/dictionnaires/honduras.json")),
    ("GT", include_str!("../../donnees/dictionnaires/guatemala.json")),
    ("SV", include_str!("../../donnees/dictionnaires/salvador.json")),
    ("NI", include_str!("../../donnees/dictionnaires/nicaragua.json")),
    ("PR", include_str!("../../donnees/dictionnaires/porto-rico.json")),
    ("BA", include_str!("../../donnees/dictionnaires/bosnie-herzegovine.json")),
    ("ME", include_str!("../../donnees/dictionnaires/montenegro.json")),
    ("BO", include_str!("../../donnees/dictionnaires/bolivie.json")),
];
pub const NOMS_CONNUS: &str = include_str!("../../donnees/dictionnaires/noms-connus.json");

/// Table des noms connus, lue une fois. Un fichier illisible est une erreur de construction
/// (il est embarqué et vérifié par les tests), d'où le `expect`.
pub fn noms_connus() -> &'static HashMap<String, Option<String>> {
    static TABLE: std::sync::OnceLock<HashMap<String, Option<String>>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let v: Value = serde_json::from_str(NOMS_CONNUS).expect("noms-connus.json illisible");
        assert_eq!(v["format"], "noms-connus", "noms-connus.json : format inattendu");
        v["noms"]
            .as_object()
            .expect("noms-connus.json : « noms » attendu")
            .iter()
            .map(|(nom, c)| (nom.trim().to_owned(), c.as_str().map(str::to_owned)))
            .collect()
    })
}

const CHAMPS_RACINE: &[&str] = &["format", "version", "nom", "mise_a_jour", "sources", "explication", "regles", "chaines", "editions", "bouquets", "categories_a_part", "pays"];
const CHAMPS_ENTREE: &[&str] = &["id", "nom", "numero", "categorie", "parent", "alias", "anciens_noms", "payante", "bouquet"];
const CHAMPS_REGLES: &[&str] = &[
    "prefixes_pays_acceptes",
    "prefixes_pays_refuses",
    "prefixes_outre_mer",
    "radios",
    "groupes_canada",
    "groupes_caraibes",
    "groupes_afrique",
    "separateurs_de_prefixe",
    "mentions_qualite",
    "mentions_techniques",
    "mentions_numerotees",
    "marqueurs_distinctifs",
    "groupes_ignores",
    "groupes_adultes",
    "flux_continu",
    "evenements",
    "ignores",
    "note",
];

/// Une chaîne ou une édition.
#[derive(Debug, Clone, PartialEq)]
pub struct Entree {
    pub id: String,
    /// Absent dans une préconfiguration qui ajoute seulement des alias à une chaîne existante.
    pub nom: Option<String>,
    pub numero: Option<i64>,
    pub categorie: Option<String>,
    pub parent: Option<String>,
    pub alias: Vec<String>,
    pub anciens_noms: Vec<String>,
    /// Bouquet (France : `general`, `canalplus`, `outre-mer`…) ; absent dans les dictionnaires sans bouquets.
    pub bouquet: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Dictionnaire {
    pub version: i64,
    /// Pays du dictionnaire (« BE ») ; absent pour la France et les préconfigurations.
    pub pays: Option<String>,
    /// Bloc `regles` tel quel (validé), conservé pour être fusionné avec les autres.
    pub regles: Value,
    /// Bouquets (identifiant, nom) dans l'ordre d'affichage, « Général » en premier ; vide dans une préconfiguration.
    pub bouquets: Vec<(String, String)>,
    pub entrees: Vec<Entree>,
}

fn erreur(m: impl Into<String>) -> Erreur {
    Erreur::Dictionnaire(m.into())
}

/// Lit et valide un dictionnaire ou une préconfiguration.
pub fn lire(json: &str) -> Result<Dictionnaire, Erreur> {
    let racine: Value = serde_json::from_str(json).map_err(|e| erreur(format!("JSON illisible (ligne {}, colonne {})", e.line(), e.column())))?;
    interdire_adresses(&racine, "")?;
    let racine = objet(&racine, "le fichier", CHAMPS_RACINE)?;
    if racine.get("format").and_then(Value::as_str) != Some("dictionnaire-chaines") {
        return Err(erreur("champ « format » : « dictionnaire-chaines » attendu"));
    }
    let version = racine.get("version").and_then(Value::as_i64).ok_or_else(|| erreur("champ « version » : nombre entier attendu"))?;
    let pays = racine.get("pays").and_then(Value::as_str).map(str::to_owned);
    if pays.as_ref().is_some_and(|p| !(2..=4).contains(&p.len()) || !p.chars().all(|c| c.is_ascii_uppercase())) {
        // Deux lettres ISO, ou un code des listes IPTV (« EXYU », « ARG ») quand l'ISO y a un autre sens.
        return Err(erreur("champ « pays » : code de deux à quatre lettres majuscules attendu (« BE », « EXYU »)"));
    }
    let regles = racine.get("regles").cloned().unwrap_or(Value::Object(Map::new()));
    objet(&regles, "regles", CHAMPS_REGLES)?;
    let bouquets = racine.get("bouquets").and_then(Value::as_array).into_iter().flatten()
        .filter_map(|b| Some((b["id"].as_str()?.to_owned(), b["nom"].as_str()?.to_owned())))
        .collect();
    let mut entrees = Vec::new();
    for cle in ["chaines", "editions"] {
        let liste = match racine.get(cle) {
            None => continue,
            Some(Value::Array(l)) => l,
            Some(_) => return Err(erreur(format!("« {cle} » : liste attendue"))),
        };
        for e in liste {
            entrees.push(entree(e)?);
        }
    }
    // Les clés sont calculées avec les règles du fichier ajoutées à celles du dictionnaire TNT.
    let mut toutes = vec![regles.clone()];
    if json != TNT {
        toutes.push(serde_json::from_str::<Value>(TNT).map_err(|e| erreur(e.to_string()))?["regles"].clone());
    }
    verifier_cles(&entrees, &Regles::depuis_json(&fusionner(&toutes)))?;
    Ok(Dictionnaire { version, pays, regles, bouquets, entrees })
}

fn objet<'a>(v: &'a Value, ou: &str, permis: &[&str]) -> Result<&'a Map<String, Value>, Erreur> {
    let o = v.as_object().ok_or_else(|| erreur(format!("{ou} : objet attendu")))?;
    match o.keys().find(|k| !permis.contains(&k.as_str())) {
        Some(k) => Err(erreur(format!("{ou} : champ inconnu « {k} »"))),
        None => Ok(o),
    }
}

/// Vrai si le texte ressemble à une adresse ou contient un identifiant : `://`, `username`, `password`,
/// `@`, `/live/`, `.php`, `.m3u`, ou `hôte:port/`.
pub fn suspect(s: &str) -> bool {
    let m = s.to_lowercase();
    let hote_port = m.match_indices(':').any(|(i, _)| {
        let chiffres = m[i + 1..].chars().take_while(char::is_ascii_digit).count();
        chiffres > 0 && m[i + 1 + chiffres..].starts_with('/')
    });
    hote_port || ["://", "username", "password", "@", "/live/", ".php", ".m3u"].iter().any(|x| m.contains(x))
}

/// Identifiant de chaîne ou d'édition : `TF1.fr` ou `France3.fr@Alpes`.
fn identifiant_valide(id: &str) -> bool {
    let (base, edition) = id.split_once('@').unwrap_or((id, "x"));
    !base.is_empty()
        && !base.contains([':', '/', '@'])
        && !base.chars().any(char::is_whitespace)
        && !edition.is_empty()
        && edition.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Aucune adresse ni identifiant, dans les valeurs comme dans les noms de champ ; `@` permis seulement
/// dans un `id` ou un `parent` bien formé. Le message ne recopie jamais le texte fautif.
fn interdire_adresses(v: &Value, champ: &str) -> Result<(), Erreur> {
    let refus = || erreur(format!("adresse ou identifiant interdit dans le champ « {champ} »"));
    match v {
        Value::String(s) => {
            let identifiant = (champ == "id" || champ == "parent") && identifiant_valide(s);
            if suspect(s) && !identifiant {
                return Err(refus());
            }
        }
        Value::Array(l) => l.iter().try_for_each(|x| interdire_adresses(x, champ))?,
        Value::Object(o) => {
            for (k, x) in o {
                if suspect(k) {
                    return Err(erreur("adresse ou identifiant interdit dans un nom de champ"));
                }
                interdire_adresses(x, k)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn entree(v: &Value) -> Result<Entree, Erreur> {
    let o = objet(v, "une chaîne", CHAMPS_ENTREE)?;
    let texte = |k: &str| o.get(k).and_then(Value::as_str).map(str::to_owned);
    let liste = |k: &str| -> Vec<String> { o.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect() };
    let id = texte("id").ok_or_else(|| erreur("une chaîne sans « id »"))?;
    for x in [Some(&id), texte("parent").as_ref()].into_iter().flatten() {
        if !identifiant_valide(x) {
            return Err(erreur("une chaîne : identifiant mal formé (attendu : « TF1.fr » ou « France3.fr@Alpes »)"));
        }
    }
    Ok(Entree {
        nom: texte("nom"),
        numero: o.get("numero").and_then(Value::as_i64),
        categorie: texte("categorie"),
        parent: texte("parent"),
        alias: liste("alias"),
        anciens_noms: liste("anciens_noms"),
        bouquet: texte("bouquet"),
        id,
    })
}

/// Chaque nom doit donner une clé utilisable, et deux chaînes ne peuvent pas partager une clé.
fn verifier_cles(entrees: &[Entree], r: &Regles) -> Result<(), Erreur> {
    let mut vues: HashMap<String, &str> = HashMap::new();
    for e in entrees {
        for nom in e.nom.iter().chain(&e.alias).chain(&e.anciens_noms) {
            let Cle::Nom(k) = cle(nom, r) else {
                return Err(erreur(format!("{} : le nom « {nom} » ne donne aucune clé utilisable", e.id)));
            };
            match vues.insert(k, &e.id) {
                Some(autre) if autre != e.id => {
                    return Err(erreur(format!("{} et {autre} : « {nom} » donne la même clé", e.id)));
                }
                _ => {}
            }
        }
    }
    Ok(())
}

/// Réunit plusieurs blocs `regles` : les listes s'additionnent, sans doublon ; les sous-blocs
/// (`flux_continu`, `ignores`…) se réunissent de la même façon.
fn fusionner(blocs: &[Value]) -> Value {
    let mut tout = Map::new();
    for b in blocs {
        ajouter(&mut tout, b);
    }
    Value::Object(tout)
}

fn ajouter(tout: &mut Map<String, Value>, b: &Value) {
    for (k, v) in b.as_object().into_iter().flatten() {
        match v {
            Value::Array(l) => {
                let Value::Array(cible) = tout.entry(k.clone()).or_insert_with(|| Value::Array(Vec::new())) else { continue };
                for x in l {
                    if !cible.contains(x) {
                        cible.push(x.clone());
                    }
                }
            }
            Value::Object(_) => {
                if let Value::Object(cible) = tout.entry(k.clone()).or_insert_with(|| Value::Object(Map::new())) {
                    ajouter(cible, v);
                }
            }
            _ => {}
        }
    }
}

/// Charge un dictionnaire sous une origine (`dictionnaire` ou `preconfig:<nom>`), en remplaçant
/// ce que cette origine avait chargé avant. Les chaînes existantes gardent leur origine et leur visibilité.
/// Vérifie qu'un dictionnaire, ajouté à ce qui est déjà chargé (hors son origine, qu'il remplacera),
/// ne crée aucune collision de clés avec les règles fusionnées.
pub fn verifier_avec_base(base: &Base, d: &Dictionnaire, origine: &str) -> Result<(), Erreur> {
    let mut entrees: Vec<Entree> = d.entrees.clone();
    let mut req = base.cnx.prepare(
        "SELECT id, nom FROM chaine WHERE origine <> 'rubrique' AND origine NOT LIKE 'dictionnaire:%'
         UNION ALL SELECT chaine, texte FROM alias WHERE origine <> ?1 AND origine NOT LIKE 'dictionnaire:%'",
    )?;
    for l in req.query_map([origine], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (id, texte) = l?;
        entrees.push(Entree { id, nom: None, numero: None, categorie: None, parent: None, alias: vec![texte], anciens_noms: vec![], bouquet: None });
    }
    let mut req = base.cnx.prepare("SELECT valeur FROM reglage WHERE cle LIKE 'regles:%' AND cle <> ?1")?;
    let mut blocs: Vec<Value> = req
        .query_map([format!("regles:{origine}")], |r| r.get::<_, String>(0))?
        .filter_map(|v| v.ok())
        .filter_map(|v| serde_json::from_str(&v).ok())
        .collect();
    blocs.push(d.regles.clone());
    verifier_cles(&entrees, &Regles::depuis_json(&fusionner(&blocs)))
}

pub fn charger(base: &mut Base, d: &Dictionnaire, origine: &str) -> Result<(), Erreur> {
    let tx = base.cnx.transaction()?;
    tx.execute("DELETE FROM alias WHERE origine = ?1", [origine])?;
    tx.execute("DELETE FROM bouquet WHERE origine = ?1", [origine])?;
    for (rang, (id, nom)) in d.bouquets.iter().enumerate() {
        tx.execute("INSERT OR REPLACE INTO bouquet (origine, id, nom, rang) VALUES (?1, ?2, ?3, ?4)", params![origine, id, nom, rang as i64])?;
    }
    for e in &d.entrees {
        match &e.nom {
            Some(nom) => {
                tx.execute(
                    "INSERT INTO chaine (id, nom, numero, categorie, parent, visible, origine, bouquet)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?5 IS NULL, ?6, ?7)
                     ON CONFLICT (id) DO UPDATE SET nom = excluded.nom, numero = excluded.numero,
                       categorie = excluded.categorie, parent = excluded.parent, bouquet = excluded.bouquet,
                       -- Une édition devenue chaîne principale (ou l'inverse) prend la visibilité de son nouveau rang.
                       visible = CASE WHEN (parent IS NULL) = (excluded.parent IS NULL) THEN visible ELSE excluded.visible END",
                    params![e.id, nom, e.numero, e.categorie, e.parent, origine, e.bouquet],
                )
                .map_err(|x| erreur(format!("{} : {x}", e.id)))?;
            }
            None => {
                let existe: bool = tx.query_row("SELECT EXISTS (SELECT 1 FROM chaine WHERE id = ?1)", [&e.id], |r| r.get(0))?;
                if !existe {
                    return Err(erreur(format!("{} : chaîne inconnue ; ajoutez son « nom » pour la créer", e.id)));
                }
            }
        }
        let mut alias = tx.prepare("INSERT INTO alias (chaine, texte, cle, origine, type) VALUES (?1, ?2, '', ?3, ?4)")?;
        for a in &e.alias {
            alias.execute(params![e.id, a, origine, "alias"])?;
        }
        for a in &e.anciens_noms {
            alias.execute(params![e.id, a, origine, "ancien_nom"])?;
        }
    }
    tx.execute(
        "INSERT INTO reglage (cle, valeur) VALUES (?1, ?2) ON CONFLICT (cle) DO UPDATE SET valeur = excluded.valeur",
        params![format!("regles:{origine}"), d.regles.to_string()],
    )?;
    tx.commit()?;
    Ok(())
}

/// Règles fusionnées de tout ce qui est chargé (dictionnaire et préconfigurations).
pub fn regles(base: &Base) -> Result<Regles, Erreur> {
    let mut req = base.cnx.prepare("SELECT valeur FROM reglage WHERE cle LIKE 'regles:%'")?;
    let blocs: Vec<Value> =
        req.query_map([], |r| r.get::<_, String>(0))?.filter_map(|v| v.ok()).filter_map(|v| serde_json::from_str(&v).ok()).collect();
    Ok(Regles::depuis_json(&fusionner(&blocs)))
}

/// Après une mise à jour, laisse les fiches comme sur une installation neuve : celles qui ne sont plus
/// dans aucun dictionnaire partent (elles attiraient encore des flux), les autres prennent leur pays actuel.
/// Une fiche dont l'utilisateur se sert (favori, correction, nom, masquage, réglage, guide choisi) reste.
fn retirer_fiches_disparues(base: &mut Base, origines: &HashMap<String, String>) -> Result<(), Erreur> {
    let tx = base.cnx.transaction()?;
    let fiches: Vec<(String, String)> = tx
        .prepare("SELECT id, origine FROM chaine WHERE origine = 'dictionnaire' OR origine LIKE 'dictionnaire:%' ORDER BY parent IS NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (id, origine) in fiches {
        match origines.get(&id) {
            Some(o) if *o == origine => {}
            Some(o) => {
                tx.execute("UPDATE chaine SET origine = ?2 WHERE id = ?1", params![id, o])?;
            }
            None => {
                let utilisee: bool = tx.query_row(
                    "SELECT nom_perso IS NOT NULL OR categorie_perso IS NOT NULL OR rang IS NOT NULL OR (visible = 0 AND parent IS NULL)
                        OR EXISTS (SELECT 1 FROM favori WHERE chaine = c.id)
                        OR EXISTS (SELECT 1 FROM correction WHERE type = 'associer' AND valeur = c.id)
                        OR EXISTS (SELECT 1 FROM preference WHERE chaine = c.id)
                        OR EXISTS (SELECT 1 FROM epg_lien WHERE chaine = c.id AND origine = 'manuel')
                        OR EXISTS (SELECT 1 FROM reglage WHERE cle = 'logo:' || c.id)
                        OR EXISTS (SELECT 1 FROM alias WHERE chaine = c.id AND origine NOT LIKE 'dictionnaire%')
                        OR EXISTS (SELECT 1 FROM chaine e WHERE e.parent = c.id)
                     FROM chaine c WHERE id = ?1",
                    [&id],
                    |r| r.get(0),
                )?;
                if !utilisee {
                    // Ses flux sont rangés de nouveau au lancement (réglage `reclasser:`).
                    tx.execute("UPDATE variante SET chaine = NULL, statut = 'non_associee' WHERE chaine = ?1", [&id])?;
                    tx.execute("DELETE FROM chaine WHERE id = ?1", [&id])?;
                }
            }
        }
    }
    tx.commit()?;
    Ok(())
}

/// À augmenter quand une règle d'association écrite dans le code change : les listes déjà là sont alors reclassées.
pub(crate) const VERSION_DES_REGLES: u32 = 2;

pub(crate) fn empreinte(regles: u32) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    FRANCE.hash(&mut h);
    AUTRES_PAYS.hash(&mut h);
    regles.hash(&mut h);
    h.finish().to_string()
}

/// Installe ou met à jour les dictionnaires embarqués (France, puis les autres pays) s'ils ont changé
/// depuis la dernière ouverture.
pub fn installer_dictionnaire(base: &mut Base) -> Result<(), Erreur> {
    let empreinte = empreinte(VERSION_DES_REGLES);
    if base.reglage("dictionnaire_empreinte")?.as_deref() == Some(empreinte.as_str()) {
        return Ok(());
    }
    // Premier dictionnaire qui décrit chaque fiche : c'est son origine sur une installation neuve.
    let mut origines: HashMap<String, String> = HashMap::new();
    let pays = AUTRES_PAYS.iter().map(|(code, json)| (format!("dictionnaire:{code}"), *json));
    for (origine, json) in std::iter::once(("dictionnaire".to_owned(), FRANCE)).chain(pays) {
        let d = lire(json)?;
        charger(base, &d, &origine)?;
        for e in d.entrees {
            origines.entry(e.id).or_insert_with(|| origine.clone());
        }
    }
    retirer_fiches_disparues(base, &origines)?;
    // Motifs chargés à part par une version précédente : ils sont maintenant dans les règles du dictionnaire.
    base.cnx.execute("DELETE FROM reglage WHERE cle = 'regles:rubriques'", [])?;
    // Les listes déjà téléchargées gardaient l'ancien rangement jusqu'à leur prochaine actualisation : voir `association::reclasser`.
    base.cnx.execute("INSERT OR REPLACE INTO reglage (cle, valeur) SELECT 'reclasser:' || id, '1' FROM source", [])?;
    base.definir_reglage("dictionnaire_empreinte", &empreinte)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compter(base: &Base, sql: &str) -> i64 {
        base.cnx.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    fn message(r: Result<Dictionnaire, Erreur>) -> String {
        match r {
            Err(Erreur::Dictionnaire(m)) => m,
            autre => panic!("erreur attendue, obtenu {autre:?}"),
        }
    }

    #[test]
    fn chaque_chaine_de_chaque_pays_a_un_bouquet_declare() {
        assert!(lire(FRANCE).unwrap().entrees.len() > 54);
        for json in AUTRES_PAYS.iter().map(|(_, j)| *j).chain([FRANCE]) {
            let v: Value = serde_json::from_str(json).unwrap();
            let bouquets: Vec<&str> = v["bouquets"].as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap()).collect();
            assert_eq!(bouquets[0], "general", "{} : Général en premier", v["nom"]);
            for e in v["chaines"].as_array().unwrap().iter().chain(v["editions"].as_array().into_iter().flatten()) {
                let b = e["bouquet"].as_str().unwrap_or_else(|| panic!("{} : bouquet manquant", e["id"]));
                assert!(bouquets.contains(&b), "{} : bouquet inconnu {b}", e["id"]);
            }
        }
    }

    /// Chaque chaîne trouve le nom de son bouquet en base, et un bouquet retiré d'un dictionnaire en part.
    #[test]
    fn les_bouquets_arrivent_en_base() {
        let mut base = Base::en_memoire().unwrap();
        let sans_nom = "SELECT COUNT(*) FROM chaine c LEFT JOIN bouquet b ON b.origine = c.origine AND b.id = c.bouquet WHERE b.id IS NULL";
        assert_eq!(compter(&base, sans_nom), 0);
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM bouquet WHERE rang = 0 AND id <> 'general'"), 0);
        base.cnx
            .execute_batch(
                "INSERT INTO bouquet (origine, id, nom, rang) VALUES ('dictionnaire', 'ancien', 'Ancien', 99);
                 DELETE FROM reglage WHERE cle = 'dictionnaire_empreinte';",
            )
            .unwrap();
        installer_dictionnaire(&mut base).unwrap();
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM bouquet WHERE id = 'ancien'"), 0);
    }

    /// « Sport › Sport » venait d'un import : les catégories françaises n'ont pas de sous-niveau.
    #[test]
    fn categories_francaises_sans_sous_niveau() {
        let l: Vec<String> = lire(FRANCE).unwrap().entrees.into_iter().filter(|e| e.categorie.as_ref().is_some_and(|c| c.contains('›'))).map(|e| e.id).collect();
        assert!(l.is_empty(), "{l:?}");
    }

    #[test]
    fn tnt_se_lit() {
        let d = lire(TNT).unwrap();
        assert_eq!(d.entrees.iter().filter(|e| e.parent.is_none()).count(), 27);
        assert_eq!(d.entrees.iter().filter(|e| e.parent.is_some()).count(), 27);
    }

    #[test]
    fn la_base_recoit_le_dictionnaire_une_seule_fois() {
        let base = Base::en_memoire().unwrap();
        let attendu = lire(FRANCE).unwrap().entrees.len() + AUTRES_PAYS.iter().map(|(_, j)| lire(j).unwrap().entrees.len()).sum::<usize>();
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM chaine") as usize, attendu);
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM chaine WHERE id = 'LaUne.be' AND origine = 'dictionnaire:BE'"), 1);
        let alias = compter(&base, "SELECT COUNT(*) FROM alias");
        assert!(alias > 0);
        let mut base = base;
        installer_dictionnaire(&mut base).unwrap();
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM alias"), alias);
        assert!(regles(&base).unwrap().bruit.contains("HD"));
    }

    /// Fiche retirée d'un dictionnaire : elle part avec la mise à jour, sauf si l'utilisateur s'en sert.
    #[test]
    fn fiches_retirees_effacees_sauf_celles_choisies() {
        let mut base = Base::en_memoire().unwrap();
        let attendu = compter(&base, "SELECT COUNT(*) FROM chaine");
        base.cnx
            .execute_batch(
                "INSERT INTO chaine (id, nom, parent, visible, origine) VALUES
                   ('Vieille.fr', 'Vieille', NULL, 1, 'dictionnaire'), ('Vieille.fr@Sud', 'Vieille Sud', 'Vieille.fr', 0, 'dictionnaire'),
                   ('Favorite.fr', 'Favorite', NULL, 1, 'dictionnaire:BE'), ('Corrigee.fr', 'Corrigée', NULL, 1, 'dictionnaire'),
                   ('Masquee.fr', 'Masquée', NULL, 0, 'dictionnaire'), ('perso:moi', 'Moi', NULL, 1, 'perso');
                 INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a');
                 INSERT INTO variante (source, cle_stable, nom_brut, chaine, statut) VALUES (1, '1', 'FR: TF1 HD', 'Vieille.fr', 'auto'), (1, '2', 'x', 'Corrigee.fr', 'manuel');
                 INSERT INTO correction (source, cle_stable, type, valeur) VALUES (1, '2', 'associer', 'Corrigee.fr');
                 INSERT INTO favori VALUES ('Favorite.fr');
                 UPDATE chaine SET origine = 'dictionnaire:US' WHERE id = 'LaUne.be';
                 UPDATE chaine SET parent = 'TF1.fr', visible = 0 WHERE id = 'France2.fr';
                 UPDATE chaine SET visible = 0 WHERE id = 'M6.fr';
                 DELETE FROM reglage WHERE cle = 'dictionnaire_empreinte';",
            )
            .unwrap();
        installer_dictionnaire(&mut base).unwrap();
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM chaine WHERE id LIKE 'Vieille.fr%'"), 0);
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM chaine WHERE id IN ('Favorite.fr', 'Corrigee.fr', 'Masquee.fr', 'perso:moi')"), 4);
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM chaine"), attendu + 4);
        // Même résultat qu'une installation neuve : pays, chaîne principale redevenue visible, choix gardé.
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM chaine WHERE id = 'LaUne.be' AND origine = 'dictionnaire:BE'"), 1);
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM chaine WHERE id = 'France2.fr' AND parent IS NULL AND visible = 1"), 1);
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM chaine WHERE id = 'M6.fr' AND visible = 0"), 1);
        // Le flux de la fiche partie est rangé de nouveau au lancement.
        crate::association::reclasser(&mut base).unwrap();
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM variante WHERE cle_stable = '1' AND chaine = 'TF1.fr'"), 1);
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM variante WHERE cle_stable = '2' AND chaine = 'Corrigee.fr'"), 1);
    }

    #[test]
    fn collision_de_cles_refusee() {
        let json = r#"{"format":"dictionnaire-chaines","version":1,"chaines":[
            {"id":"A.fr","nom":"TF1"},{"id":"B.fr","nom":"TF 1","alias":["TF1 HD"]}]}"#;
        let m = message(lire(json));
        assert!(m.contains("A.fr") && m.contains("B.fr"), "{m}");
    }

    #[test]
    fn champ_inconnu_refuse() {
        let m = message(lire(r#"{"format":"dictionnaire-chaines","version":1,"chaines":[{"id":"A.fr","nom":"A","flux":"x"}]}"#));
        assert!(m.contains("flux"), "{m}");
        let m = message(lire(r#"{"format":"dictionnaire-chaines","version":1,"serveur":"x"}"#));
        assert!(m.contains("serveur"), "{m}");
    }

    #[test]
    fn adresse_ou_identifiant_refuses() {
        for valeur in ["http://exemple.test/live/u/p/1.ts", "x?username=u", "PASSWORD=p", "u@exemple.test", "h.test:8080/live/u/p/1.ts", "h.test/get.php?x=1"] {
            let json = format!(r#"{{"format":"dictionnaire-chaines","version":1,"chaines":[{{"id":"TF1.fr","alias":["{valeur}"]}}]}}"#);
            let m = message(lire(&json));
            assert!(m.contains("adresse ou identifiant interdit"), "{valeur} : {m}");
            assert!(!m.contains(valeur), "le message ne doit pas recopier la valeur : {m}");
        }
    }

    #[test]
    fn champ_inconnu_qui_ressemble_a_une_adresse_non_recopie() {
        let m = message(lire(r#"{"format":"dictionnaire-chaines","version":1,"http://u:p@h/x":1}"#));
        assert!(!m.contains("u:p@h"), "{m}");
    }

    #[test]
    fn identifiant_de_chaine_mal_forme_refuse() {
        let m = message(lire(r#"{"format":"dictionnaire-chaines","version":1,"chaines":[{"id":"u:secret@h.test","nom":"X"}]}"#));
        assert!(!m.contains("secret"), "{m}");
    }

    #[test]
    fn preconfiguration_en_collision_avec_le_dictionnaire_refusee() {
        let base = Base::en_memoire().unwrap();
        let p = lire(r#"{"format":"dictionnaire-chaines","version":1,"chaines":[{"id":"France5.fr","alias":["TF1 HD"]}]}"#).unwrap();
        let m = match verifier_avec_base(&base, &p, "preconfig:x") {
            Err(Erreur::Dictionnaire(m)) => m,
            autre => panic!("{autre:?}"),
        };
        assert!(m.contains("France5.fr") && m.contains("TF1.fr"), "{m}");
        let ok = lire(r#"{"format":"dictionnaire-chaines","version":1,"chaines":[{"id":"TF1.fr","alias":["La Une"]}]}"#).unwrap();
        verifier_avec_base(&base, &ok, "preconfig:x").unwrap();
    }

    #[test]
    fn nom_inutilisable_refuse() {
        let m = message(lire(r#"{"format":"dictionnaire-chaines","version":1,"chaines":[{"id":"A.fr","nom":"BE | A"}]}"#));
        assert!(m.contains("A.fr"), "{m}");
    }

    #[test]
    fn preconfiguration_ajoute_un_alias_sans_toucher_au_dictionnaire() {
        let mut base = Base::en_memoire().unwrap();
        let avant = compter(&base, "SELECT COUNT(*) FROM alias WHERE origine = 'dictionnaire'");
        let p = lire(r#"{"format":"dictionnaire-chaines","version":1,"chaines":[{"id":"TF1.fr","alias":["La Une"]}]}"#).unwrap();
        charger(&mut base, &p, "preconfig:essai").unwrap();
        charger(&mut base, &p, "preconfig:essai").unwrap();
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM alias WHERE origine = 'dictionnaire'"), avant);
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM alias WHERE origine = 'preconfig:essai' AND chaine = 'TF1.fr'"), 1);
        assert_eq!(compter(&base, "SELECT COUNT(*) FROM chaine WHERE id = 'TF1.fr' AND nom = 'TF1' AND origine = 'dictionnaire'"), 1);
    }

    #[test]
    fn preconfiguration_sur_chaine_inconnue_sans_nom_refusee() {
        let mut base = Base::en_memoire().unwrap();
        let p = lire(r#"{"format":"dictionnaire-chaines","version":1,"chaines":[{"id":"Inconnue.fr","alias":["X"]}]}"#).unwrap();
        assert!(matches!(charger(&mut base, &p, "preconfig:essai"), Err(Erreur::Dictionnaire(m)) if m.contains("Inconnue.fr")));
    }
}
