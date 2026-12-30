// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Ce que l'application affiche : chaînes visibles, variantes lisibles classées, menus Qualité et Fournisseur, préférence par chaîne.
//! La qualité vient toujours d'une mesure, jamais du nom.

use crate::Erreur;
use crate::base::Base;
use rusqlite::OptionalExtension;

/// Niveau du son mesuré.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum NiveauSon {
    /// Absent, coupé pendant la mesure, mono, ou sous 32 kHz.
    Mauvais,
    /// Stéréo, 32 kHz ou plus, sans coupure.
    Correct,
    /// Pareil en 5.1 ou plus.
    TresBon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, uniffi::Enum)]
pub enum Qualite {
    Sd,
    Hd,
    Fhd,
    Uhd,
}

/// Libellé tiré de la hauteur mesurée.
pub fn qualite(hauteur: u32) -> Qualite {
    match hauteur {
        0..720 => Qualite::Sd,
        720..1080 => Qualite::Hd,
        1080..2160 => Qualite::Fhd,
        _ => Qualite::Uhd,
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChaineListe {
    pub id: String,
    pub nom: String,
    pub numero: Option<i64>,
    pub categorie: Option<String>,
    /// Chaîne parente pour une édition (« France 3 › régions »).
    pub parent: Option<String>,
    /// Variantes lisibles (`auto` ou `manuel`, présentes).
    pub nb_variantes: u32,
    pub nb_sources: u32,
    /// Meilleure qualité mesurée (dernière mesure réussie de chaque variante lisible) ; `None` : rien de mesuré.
    pub meilleure: Option<Qualite>,
    /// Chaîne mise en favori par l'utilisateur.
    pub favori: bool,
    /// Dernière fois que la chaîne a été lancée (secondes UTC depuis 1970), pour les « Récentes ».
    pub vue_le: Option<i64>,
    /// Nom choisi par l'utilisateur (« Nom d'origine » le rend).
    pub renommee: bool,
    /// Code du pays de la chaîne (`pays.rs` : « FR », « THEMES », « ? »…).
    #[uniffi(default = "FR")]
    pub pays: String,
    /// Nom de son bouquet ; `None` hors dictionnaire (flux non reconnu, chaîne créée par l'utilisateur).
    #[uniffi(default = None)]
    pub bouquet: Option<String>,
    /// Rang du bouquet dans son pays ; 0 : « Général ».
    #[uniffi(default = 0)]
    pub rang_bouquet: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct VarianteLecture {
    pub id: i64,
    pub source: i64,
    pub nom_source: String,
    pub nom_brut: String,
    pub format: Option<String>,
    /// `None` : jamais mesurée.
    pub qualite: Option<Qualite>,
    pub hauteur: Option<u32>,
    pub images_s: Option<f64>,
    /// Dernière mesure en échec (flux mort) : affichée en rouge, retentée au prochain démarrage.
    pub hors_ligne: bool,
    /// `None` : son pas encore mesuré.
    pub son: Option<NiveauSon>,
    pub canaux_audio: Option<u32>,
    /// Nom du codec audio donné par le lecteur (« A52 Audio (aka AC3) »…).
    pub codec_audio: Option<String>,
    pub largeur: Option<u32>,
    /// Nom du codec vidéo donné par le lecteur (« H264 - MPEG-4 AVC (part 10) (avc1) »…).
    pub codec_video: Option<String>,
    pub debit_kbps: Option<u32>,
    /// Date (UTC, « AAAA-MM-JJ HH:MM:SS ») de la dernière mesure réussie.
    pub mesuree_le: Option<String>,
    /// Verdict des 7 derniers jours (écran noir, instable) ; ces flux passent derrière les autres.
    pub alerte: Option<crate::stabilite::AlerteFlux>,
}

/// Variante lisible d'une ligne de la liste (`{c}` : son identifiant) : associée à la chaîne,
/// ou flux non reconnu rangé dans cette rubrique (`rubrique.rs`).
pub(crate) fn lisible_de(c: &str) -> String {
    // Les flux d'une source coupée (interrupteur de Réglages > Sources) ne sont plus lisibles.
    format!("((v.chaine = {c} AND v.statut IN ('auto', 'manuel')) OR v.rubrique = {c}) AND v.absences = 0 AND v.source IN (SELECT id FROM source WHERE active = 1)")
}

/// Chaînes visibles, avec leurs éditions (masquées par défaut au premier niveau :
/// l'application les replie sous leur parente). Masquer une parente masque ses éditions.
pub fn chaines(base: &Base) -> Result<Vec<ChaineListe>, Erreur> {
    let lisible = lisible_de("c.id");
    let edition_lisible = lisible_de("e.id");
    // Pays choisis par l'utilisateur (`pays.rs`) ; tant qu'il n'a pas choisi, tout est affiché.
    let choix = crate::pays::pays_affiches(base)?;
    let sql = |x: &String| format!("'{}'", x.replace('\'', "''"));
    let choisis = choix.iter().flatten().map(sql).collect::<Vec<_>>().join(",");
    // Une chaîne créée à la main n'est d'aucun pays : hors de France, elle va avec le premier choisi, jamais masquée.
    let vrai = |p: &&String| ![crate::rubrique::THEMATIQUES, crate::rubrique::CODE_ADULTES, crate::pays::PAYS_INCONNU].contains(&p.as_str());
    let pays_chaine = match &choix {
        Some(c) if !c.is_empty() && !c.iter().any(|p| p == crate::rubrique::PAYS_DU_DICTIONNAIRE) => format!(
            "CASE WHEN c.origine <> 'rubrique' AND c.origine NOT LIKE 'dictionnaire%' THEN {} ELSE {} END",
            sql(c.iter().find(vrai).unwrap_or(&c[0])),
            crate::pays::pays_sql("c")
        ),
        _ => crate::pays::pays_sql("c"),
    };
    let (pays, choisis_d_abord) = match choix {
        Some(_) => (format!(
            // Une chaîne d'un autre pays s'y montre aussi si une liste de ce pays la diffuse.
            "AND ({pays_chaine} IN ({choisis}) OR EXISTS (SELECT 1 FROM variante v WHERE v.pays IN ({choisis}) AND {lisible})
                  OR EXISTS (SELECT 1 FROM chaine e JOIN variante v ON {edition_lisible} WHERE e.parent = c.id AND v.pays IN ({choisis})))"
        ), format!("{pays_chaine} NOT IN ({choisis}),")),
        None => Default::default(),
    };
    let mut req = base.cnx.prepare(&format!(
        "SELECT c.id, COALESCE(c.nom_perso, c.nom), c.numero, COALESCE(c.categorie_perso, c.categorie), c.parent,
                (SELECT COUNT(*) FROM variante v WHERE {lisible}),
                (SELECT COUNT(DISTINCT v.source) FROM variante v WHERE {lisible}),
                (SELECT MAX(m.hauteur) FROM variante v
                   JOIN mesure m ON m.id = (SELECT id FROM mesure WHERE variante = v.id AND reussite = 1
                                            ORDER BY date DESC, id DESC LIMIT 1)
                   WHERE {lisible}),
                EXISTS (SELECT 1 FROM favori f WHERE f.chaine = c.id),
                CAST(strftime('%s', c.vue_le) AS INTEGER), c.nom_perso IS NOT NULL, {pays_chaine}, b.nom, COALESCE(b.rang, 0)
         FROM chaine c LEFT JOIN chaine p ON p.id = c.parent
         LEFT JOIN bouquet b ON b.origine = c.origine AND b.id = c.bouquet
         WHERE COALESCE(p.visible, c.visible) = 1
           -- Seulement les chaînes disponibles chez au moins une source (elles réapparaissent dès qu'un flux arrive) ;
           -- une parente reste si l'une de ses éditions l'est (France 3 et ses régions).
           AND (EXISTS (SELECT 1 FROM variante v WHERE {lisible})
                OR EXISTS (SELECT 1 FROM chaine e JOIN variante v ON {edition_lisible} WHERE e.parent = c.id)) {pays}
         ORDER BY {choisis_d_abord} {pays_chaine} <> '{}', COALESCE(p.ordre, c.ordre), COALESCE(p.rang, p.numero, c.rang, c.numero, 9999), COALESCE(p.nom, c.nom),
                  c.parent IS NOT NULL, c.nom",
        crate::rubrique::PAYS_DU_DICTIONNAIRE
    ))?;
    let liste = req
        .query_map([], |r| {
            Ok(ChaineListe {
                id: r.get(0)?,
                nom: r.get(1)?,
                numero: r.get(2)?,
                categorie: r.get(3)?,
                parent: r.get(4)?,
                nb_variantes: r.get(5)?,
                nb_sources: r.get(6)?,
                meilleure: r.get::<_, Option<u32>>(7)?.map(qualite),
                favori: r.get(8)?,
                vue_le: r.get(9)?,
                renommee: r.get(10)?,
                pays: r.get(11)?,
                bouquet: r.get(12)?,
                rang_bouquet: r.get(13)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(liste)
}

/// Variantes lisibles d'une chaîne, de la meilleure à la moins bonne.
/// Une variante dont la dernière mesure est un échec passe après toutes les autres ;
/// ensuite : mesure réussie, son correct (piste présente, stéréo ou plus, 32 kHz ou plus,
/// sans coupure pendant la mesure ; inconnu = correct), hauteur, images/s, son 5.1 ou plus, échecs des 7 derniers jours, débit, priorité de la source.
pub fn variantes(base: &Base, chaine: &str) -> Result<Vec<VarianteLecture>, Erreur> {
    let lisible = lisible_de("?1");
    let alerte = crate::stabilite::alerte_sql();
    let mut req = base.cnx.prepare(&format!(
        "SELECT v.id, v.source, s.nom, v.nom_brut, v.format, m.hauteur, m.images_s, m.canaux_audio, m.codec_audio,
                (SELECT COUNT(*) FROM mesure e WHERE e.variante = v.id AND e.reussite = 0
                   AND e.date > datetime('now', '-7 days')) AS echecs,
                COALESCE((SELECT NOT reussite FROM mesure d WHERE d.variante = v.id
                          ORDER BY date DESC, id DESC LIMIT 1), 0) AS en_echec,
                COALESCE(m.pistes_audio = 0 OR m.canaux_audio < 2 OR m.frequence_audio < 32000
                         OR m.pertes_audio > 0, 0) AS son_mauvais,
                m.largeur, m.codec_video, m.debit_kbps, m.date, {alerte} AS alerte
         FROM variante v JOIN source s ON s.id = v.source
         LEFT JOIN mesure m ON m.id = (SELECT id FROM mesure WHERE variante = v.id AND reussite = 1
                                       ORDER BY date DESC, id DESC LIMIT 1)
         WHERE {lisible}
         ORDER BY en_echec, alerte > 0, m.id IS NULL, son_mauvais, m.hauteur DESC, m.images_s DESC, COALESCE(m.canaux_audio >= 6, 0) DESC, echecs, m.debit_kbps DESC, s.priorite, s.id, v.id"
    ))?;
    let liste = req
        .query_map([chaine], |r| {
            let hauteur: Option<u32> = r.get(5)?;
            Ok(VarianteLecture {
                id: r.get(0)?,
                source: r.get(1)?,
                nom_source: r.get(2)?,
                nom_brut: r.get(3)?,
                format: r.get(4)?,
                qualite: hauteur.map(qualite),
                hauteur,
                images_s: r.get(6)?,
                hors_ligne: r.get(10)?,
                son: niveau_son(r.get(7)?, r.get(11)?),
                canaux_audio: r.get(7)?,
                codec_audio: r.get(8)?,
                largeur: r.get(12)?,
                codec_video: r.get(13)?,
                debit_kbps: r.get(14)?,
                mesuree_le: r.get(15)?,
                alerte: crate::stabilite::alerte(r.get(16)?),
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(liste)
}

fn niveau_son(canaux: Option<u32>, mauvais: bool) -> Option<NiveauSon> {
    match canaux {
        _ if mauvais => Some(NiveauSon::Mauvais),
        Some(c) if c >= 6 => Some(NiveauSon::TresBon),
        Some(_) => Some(NiveauSon::Correct),
        None => None,
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChoixQualite {
    /// `None` : variante pas encore mesurée.
    pub qualite: Option<Qualite>,
    pub source: i64,
    pub nom_source: String,
    pub variante: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChoixSource {
    pub source: i64,
    pub nom: String,
    pub meilleure: Option<Qualite>,
    pub variante: i64,
}

/// Contenu des menus Qualité et Fournisseur. `variante` : celle à lire.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Menus {
    pub qualites: Vec<ChoixQualite>,
    pub fournisseurs: Vec<ChoixSource>,
    pub variante: Option<i64>,
}

/// Menus pour un choix (`None` = Auto). Choisir un fournisseur filtre les qualités,
/// choisir une qualité filtre les fournisseurs. Un choix impossible retombe sur la meilleure variante.
pub fn menus(base: &Base, chaine: &str, qualite: Option<Qualite>, source: Option<i64>) -> Result<Menus, Erreur> {
    let toutes = variantes(base, chaine)?;
    let de_la_source = |v: &&VarianteLecture| source.is_none_or(|s| v.source == s);
    let de_la_qualite = |v: &&VarianteLecture| qualite.is_none_or(|q| v.qualite == Some(q));

    // La liste est classée : la première variante d'un niveau (ou d'une source) est sa meilleure.
    let mut qualites: Vec<ChoixQualite> = Vec::new();
    for v in toutes.iter().filter(de_la_source) {
        if !qualites.iter().any(|c| c.qualite == v.qualite) {
            qualites.push(ChoixQualite { qualite: v.qualite, source: v.source, nom_source: v.nom_source.clone(), variante: v.id });
        }
    }
    let mut fournisseurs: Vec<ChoixSource> = Vec::new();
    for v in toutes.iter().filter(de_la_qualite) {
        if !fournisseurs.iter().any(|c| c.source == v.source) {
            fournisseurs.push(ChoixSource { source: v.source, nom: v.nom_source.clone(), meilleure: v.qualite, variante: v.id });
        }
    }
    let variante = toutes
        .iter()
        .find(|v| de_la_source(v) && de_la_qualite(v))
        .or(toutes.first())
        .map(|v| v.id);
    Ok(Menus { qualites, fournisseurs, variante })
}

pub(crate) fn texte_qualite(q: Qualite) -> &'static str {
    match q {
        Qualite::Sd => "SD",
        Qualite::Hd => "HD",
        Qualite::Fhd => "FHD",
        Qualite::Uhd => "UHD",
    }
}

/// Dernier choix manuel de l'utilisateur pour cette chaîne (`None` = Auto).
pub fn memoriser_choix(base: &Base, chaine: &str, qualite: Option<Qualite>, source: Option<i64>) -> Result<(), Erreur> {
    base.cnx.execute(
        "INSERT INTO preference (chaine, source, qualite) VALUES (?1, ?2, ?3)
         ON CONFLICT (chaine) DO UPDATE SET source = excluded.source, qualite = excluded.qualite",
        rusqlite::params![chaine, source, qualite.map(texte_qualite)],
    )?;
    Ok(())
}

/// Réglage « qualité préférée » : plafond du choix Auto (`SD`, `HD`, `FHD` ; `meilleure` ou absent = la meilleure).
pub const QUALITE_PREFEREE: &str = "qualite_preferee";

pub(crate) fn lire_qualite(t: &str) -> Option<Qualite> {
    [Qualite::Sd, Qualite::Hd, Qualite::Fhd, Qualite::Uhd].into_iter().find(|q| texte_qualite(*q) == t)
}

/// Variante à lancer au clic sur une chaîne : préférence mémorisée, sinon la meilleure
/// sans dépasser la qualité préférée (s'il n'y en a aucune en dessous : la meilleure).
/// Note aussi la chaîne comme vue (file de mesures : chaînes récentes).
pub fn choix_initial(base: &Base, chaine: &str) -> Result<Option<i64>, Erreur> {
    // Base occupée par une actualisation : tant pis pour la date de visite, la chaîne doit partir
    // tout de suite (la lecture de la base, elle, n'attend jamais).
    base.cnx.busy_timeout(std::time::Duration::from_millis(100))?;
    let vue = base.cnx.execute("UPDATE chaine SET vue_le = CURRENT_TIMESTAMP WHERE id = ?1", [chaine]);
    base.cnx.busy_timeout(crate::base::ATTENTE_ECRITURE)?;
    match vue {
        Err(e) if e.sqlite_error_code() == Some(rusqlite::ErrorCode::DatabaseBusy) => {}
        r => drop(r?),
    }
    let pref: Option<(Option<i64>, Option<String>)> = base
        .cnx
        .query_row("SELECT source, qualite FROM preference WHERE chaine = ?1", [chaine], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    let (source, qualite) = pref.unwrap_or_default();
    let qualite = qualite.as_deref().and_then(lire_qualite);
    if qualite.is_none()
        && let Some(plafond) = base.reglage(QUALITE_PREFEREE)?.as_deref().and_then(lire_qualite)
        && let Some(v) = variantes(base, chaine)?
            .iter()
            .find(|v| source.is_none_or(|s| v.source == s) && v.qualite.is_some_and(|q| q <= plafond))
    {
        return Ok(Some(v.id));
    }
    Ok(menus(base, chaine, qualite, source)?.variante)
}

/// Variante à relire (page Édition) : jamais d'adresse ni de clé stable (elle peut en contenir une).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct VarianteARelire {
    pub variante: i64,
    pub source: i64,
    pub nom_source: String,
    pub nom_brut: String,
    pub groupe: Option<String>,
    /// `true` : à vérifier ; `false` : non associée.
    pub a_verifier: bool,
    pub proposition: Option<String>,
    pub nom_proposition: Option<String>,
}

/// Variantes « à vérifier » puis « non associées », présentes, d'une source ou de toutes.
pub fn a_relire(base: &Base, source: Option<i64>, a_verifier: bool, recherche: &str, limite: u32) -> Result<Vec<VarianteARelire>, Erreur> {
    // Limite : LIKE ignore la casse des lettres ASCII seulement ; suffit pour chercher « tf1 ».
    let mut req = base.cnx.prepare(
        "SELECT v.id, v.source, s.nom, v.nom_brut, v.groupe_brut, v.statut = 'a_verifier', v.chaine, c.nom
         FROM variante v JOIN source s ON s.id = v.source LEFT JOIN chaine c ON c.id = v.chaine
         WHERE v.statut = ?2 AND v.absences = 0 AND (?1 IS NULL OR v.source = ?1)
           AND v.nom_brut LIKE '%' || ?3 || '%' ESCAPE '\\'
         ORDER BY v.nom_brut COLLATE NOCASE, v.id LIMIT ?4",
    )?;
    let statut = if a_verifier { "a_verifier" } else { "non_associee" };
    let motif = recherche.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    let liste = req
        .query_map(rusqlite::params![source, statut, motif, limite], |r| {
            Ok(VarianteARelire {
                variante: r.get(0)?,
                source: r.get(1)?,
                nom_source: r.get(2)?,
                nom_brut: r.get(3)?,
                groupe: r.get(4)?,
                a_verifier: r.get(5)?,
                proposition: r.get(6)?,
                nom_proposition: r.get(7)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(liste)
}

/// Nombre de variantes à relire, par onglet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ComptesRelecture {
    pub a_verifier: u64,
    pub non_associees: u64,
}

pub fn compter_a_relire(base: &Base, source: Option<i64>) -> Result<ComptesRelecture, Erreur> {
    Ok(base.cnx.query_row(
        "SELECT COUNT(*) FILTER (WHERE statut = 'a_verifier'), COUNT(*) FILTER (WHERE statut = 'non_associee')
         FROM variante WHERE absences = 0 AND (?1 IS NULL OR source = ?1)",
        [source],
        |r| Ok(ComptesRelecture { a_verifier: r.get::<_, i64>(0)? as u64, non_associees: r.get::<_, i64>(1)? as u64 }),
    )?)
}

/// Masque (ou réaffiche) une chaîne et, par là, ses éditions.
pub fn marquer_favori(base: &Base, chaine: &str, favori: bool) -> Result<(), Erreur> {
    let req = if favori { "INSERT OR IGNORE INTO favori (chaine) VALUES (?1)" } else { "DELETE FROM favori WHERE chaine = ?1" };
    base.cnx.execute(req, [chaine])?;
    Ok(())
}

pub fn masquer_chaine(base: &Base, chaine: &str, masquee: bool) -> Result<(), Erreur> {
    base.cnx.execute("UPDATE chaine SET visible = ?2 WHERE id = ?1", rusqlite::params![chaine, !masquee])?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Base avec deux sources (A priorité 0, B priorité 1) et des variantes de TF1.
    pub(crate) fn base_essai() -> Base {
        let base = Base::en_memoire().unwrap();
        base.cnx
            .execute_batch(
                "INSERT INTO source (id, nom, type, adresse, priorite) VALUES (1, 'A', 'xtream', 'http://a', 0), (2, 'B', 'xtream', 'http://b', 1);
                 INSERT INTO variante (id, source, cle_stable, nom_brut, format, chaine, statut) VALUES
                   (10, 1, '10.ts', 'TF1 a', 'ts', 'TF1.fr', 'auto'),
                   (11, 2, '11.ts', 'TF1 b', 'ts', 'TF1.fr', 'manuel'),
                   (12, 2, '12.ts', 'TF1 c', 'ts', 'TF1.fr', 'auto'),
                   (13, 1, '13.ts', 'TF1 ?', 'ts', 'TF1.fr', 'a_verifier'),
                   (14, 1, '14.ts', 'TF1 x', 'ts', 'TF1.fr', 'ignoree');
                 INSERT INTO variante (id, source, cle_stable, nom_brut, format, chaine, statut, absences) VALUES
                   (15, 1, '15.ts', 'TF1 absente', 'ts', 'TF1.fr', 'auto', 1);",
            )
            .unwrap();
        base
    }

    pub(crate) fn mesurer(base: &Base, variante: i64, hauteur: u32, images_s: f64) {
        base.cnx
            .execute(
                "INSERT INTO mesure (variante, reussite, largeur, hauteur, images_s) VALUES (?1, 1, ?2, ?3, ?4)",
                rusqlite::params![variante, hauteur * 16 / 9, hauteur, images_s],
            )
            .unwrap();
    }

    fn ids(v: &[VarianteLecture]) -> Vec<i64> {
        v.iter().map(|v| v.id).collect()
    }

    #[test]
    fn libelles_de_qualite() {
        assert_eq!(qualite(719), Qualite::Sd);
        assert_eq!(qualite(720), Qualite::Hd);
        assert_eq!(qualite(1079), Qualite::Hd);
        assert_eq!(qualite(1080), Qualite::Fhd);
        assert_eq!(qualite(2159), Qualite::Fhd);
        assert_eq!(qualite(2160), Qualite::Uhd);
    }

    #[test]
    fn seules_les_variantes_lisibles_sont_proposees() {
        let base = base_essai();
        assert_eq!(ids(&variantes(&base, "TF1.fr").unwrap()), [10, 11, 12], "ni à vérifier, ni ignorée, ni absente");
    }

    #[test]
    fn classement_mesure_puis_hauteur_puis_images_puis_priorite() {
        let base = base_essai();
        mesurer(&base, 12, 1080, 25.0);
        mesurer(&base, 11, 1080, 50.0);
        let v = variantes(&base, "TF1.fr").unwrap();
        assert_eq!(ids(&v), [11, 12, 10], "50 i/s avant 25, mesurées avant non mesurée");
        assert_eq!(v[0].qualite, Some(Qualite::Fhd));
        assert_eq!(v[2].qualite, None);
        assert_eq!(v[0].nom_source, "B");
        assert_eq!((v[0].largeur, v[0].mesuree_le.is_some()), (Some(1920), true));
        assert_eq!((v[2].largeur, v[2].mesuree_le.as_deref()), (None, None));
    }

    #[test]
    fn un_echec_recent_fait_reculer() {
        let base = base_essai();
        mesurer(&base, 11, 1080, 25.0);
        mesurer(&base, 12, 1080, 25.0);
        base.cnx.execute("INSERT INTO mesure (variante, reussite, raison_echec) VALUES (11, 0, 'coupure')", []).unwrap();
        assert_eq!(ids(&variantes(&base, "TF1.fr").unwrap())[0], 12);
    }

    #[test]
    fn hors_ligne_signale() {
        let base = base_essai();
        mesurer(&base, 11, 1080, 25.0);
        base.cnx.execute("INSERT INTO mesure (variante, reussite) VALUES (12, 0)", []).unwrap();
        let v = variantes(&base, "TF1.fr").unwrap();
        assert_eq!(v.iter().map(|v| (v.id, v.hors_ligne)).collect::<Vec<_>>(), [(11, false), (10, false), (12, true)]);
    }

    #[test]
    fn son_51_avant_stereo_a_image_egale() {
        let base = base_essai();
        for v in [10, 11, 12] {
            mesurer(&base, v, 1080, 25.0);
        }
        base.cnx.execute("UPDATE mesure SET canaux_audio = CASE variante WHEN 12 THEN 6 ELSE 2 END", []).unwrap();
        let v = variantes(&base, "TF1.fr").unwrap();
        assert_eq!(v[0].id, 12);
        assert_eq!(v.iter().map(|v| v.son).collect::<Vec<_>>(), [Some(NiveauSon::TresBon), Some(NiveauSon::Correct), Some(NiveauSon::Correct)]);
        base.cnx.execute("UPDATE mesure SET pertes_audio = 3 WHERE variante = 11", []).unwrap();
        assert_eq!(variantes(&base, "TF1.fr").unwrap().iter().find(|v| v.id == 11).unwrap().son, Some(NiveauSon::Mauvais));
        mesurer(&base, 10, 2160, 25.0);
        assert_eq!(ids(&variantes(&base, "TF1.fr").unwrap())[0], 10, "l'image passe avant le 5.1");
    }

    #[test]
    fn bon_son_avant_grande_image() {
        let base = base_essai();
        mesurer(&base, 11, 1080, 25.0);
        mesurer(&base, 12, 720, 25.0);
        mesurer(&base, 10, 1080, 25.0);
        base.cnx
            .execute_batch(
                "UPDATE mesure SET pistes_audio = 1, canaux_audio = 2, frequence_audio = 48000, pertes_audio = 0;
                 UPDATE mesure SET canaux_audio = 1 WHERE variante = 11;
                 UPDATE mesure SET pertes_audio = 12 WHERE variante = 10;",
            )
            .unwrap();
        assert_eq!(ids(&variantes(&base, "TF1.fr").unwrap()), [12, 10, 11], "720p au son correct avant les 1080p (mono, son haché)");
        base.cnx.execute("UPDATE mesure SET pistes_audio = 0 WHERE variante = 12", []).unwrap();
        assert_eq!(ids(&variantes(&base, "TF1.fr").unwrap())[2], 12, "sans son : en dernier");
    }

    #[test]
    fn liste_des_chaines_avec_compteurs() {
        let base = base_essai();
        let c = chaines(&base).unwrap();
        let tf1 = c.iter().find(|c| c.id == "TF1.fr").unwrap();
        assert_eq!((tf1.nb_variantes, tf1.nb_sources), (3, 2));
        assert!(c.iter().all(|c| c.id != "France2.fr"), "chaîne sans flux : cachée jusqu'à ce qu'une source la propose");
        assert_eq!(tf1.meilleure, None, "rien de mesuré");
        assert!(c.iter().all(|c| c.nb_variantes > 0 || c.parent.is_none()), "une édition sans flux est cachée aussi");
    }

    /// La page Chaînes range par pays, puis par catégorie ou par bouquet, « Général » (rang 0) en premier.
    #[test]
    fn chaque_chaine_porte_son_pays_et_son_bouquet() {
        let base = base_essai();
        crate::edition_chaines::creer_chaine(&base, "Ma télé", None).unwrap();
        base.cnx
            .execute_batch(
                "UPDATE variante SET chaine = 'Eurosport1.fr' WHERE id = 11;
                 UPDATE variante SET chaine = 'LaUne.be' WHERE id = 12;
                 INSERT INTO variante (source, cle_stable, nom_brut, format, chaine, statut) VALUES (1, 'p.ts', 'Ma télé', 'ts', 'perso:matele', 'manuel');",
            )
            .unwrap();
        let l = chaines(&base).unwrap();
        let rangement = |id: &str| l.iter().find(|c| c.id == id).map(|c| (c.pays.as_str(), c.bouquet.as_deref(), c.rang_bouquet)).unwrap();
        assert_eq!(rangement("TF1.fr"), ("FR", Some("Général"), 0));
        assert_eq!(rangement("Eurosport1.fr"), ("FR", Some("Eurosport"), 3), "ordre des bouquets du dictionnaire");
        assert_eq!(rangement("LaUne.be").0, "BE");
        assert!(rangement("LaUne.be").1.is_some(), "bouquets de chaque pays, pas ceux de la France");
        assert_eq!(rangement("perso:matele"), ("FR", None, 0), "chaîne créée par l'utilisateur : sans bouquet");
    }

    #[test]
    fn meilleure_qualite_d_apres_la_derniere_mesure() {
        let base = base_essai();
        mesurer(&base, 11, 2160, 25.0);
        mesurer(&base, 11, 720, 25.0); // la dernière mesure compte, pas la plus belle
        mesurer(&base, 12, 1080, 25.0);
        mesurer(&base, 13, 2160, 25.0); // à vérifier : pas lisible
        let tf1 = |b: &Base| chaines(b).unwrap().into_iter().find(|c| c.id == "TF1.fr").unwrap().meilleure;
        assert_eq!(tf1(&base), Some(Qualite::Fhd));
    }

    fn deux_sources() -> Base {
        // A : FHD (10) ; B : HD (11) et non mesurée (12).
        let base = base_essai();
        mesurer(&base, 10, 1080, 25.0);
        mesurer(&base, 11, 720, 50.0);
        base
    }

    #[test]
    fn choix_initial_pendant_une_longue_ecriture() {
        let d = std::env::temp_dir().join(format!("teloche-choix-occupe-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let chemin = d.join("b.sqlite");
        let base = Base::ouvrir(&chemin).unwrap();
        base.cnx
            .execute_batch(
                "INSERT INTO source (id, nom, type, adresse) VALUES (1, 'A', 'xtream', 'http://a');
                 INSERT INTO variante (id, source, cle_stable, nom_brut, format, chaine, statut) VALUES (10, 1, '1.ts', 'TF1', 'ts', 'TF1.fr', 'auto');",
            )
            .unwrap();
        let actualisation = Base::ouvrir(&chemin).unwrap();
        actualisation.cnx.execute_batch("BEGIN IMMEDIATE; UPDATE source SET nom = 'B';").unwrap();
        let debut = std::time::Instant::now();
        assert_eq!(choix_initial(&base, "TF1.fr").unwrap(), Some(10));
        assert!(debut.elapsed() < std::time::Duration::from_secs(1), "{:?}", debut.elapsed());
        actualisation.cnx.execute_batch("COMMIT;").unwrap();
        choix_initial(&base, "TF1.fr").unwrap();
        let vue: bool = base.cnx.query_row("SELECT vue_le IS NOT NULL FROM chaine WHERE id = 'TF1.fr'", [], |r| r.get(0)).unwrap();
        assert!(vue, "date de visite notée dès que la base est libre");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn qualite_preferee_plafonne_le_choix_auto() {
        let base = deux_sources();
        base.definir_reglage(QUALITE_PREFEREE, "HD").unwrap();
        assert_eq!(choix_initial(&base, "TF1.fr").unwrap(), Some(11), "meilleure variante sans dépasser HD");
        base.definir_reglage(QUALITE_PREFEREE, "SD").unwrap();
        assert_eq!(choix_initial(&base, "TF1.fr").unwrap(), Some(10), "rien sous le plafond : la meilleure");
        base.definir_reglage(QUALITE_PREFEREE, "HD").unwrap();
        memoriser_choix(&base, "TF1.fr", Some(Qualite::Fhd), None).unwrap();
        assert_eq!(choix_initial(&base, "TF1.fr").unwrap(), Some(10), "le choix fait dans le menu Qualité l'emporte");
    }

    #[test]
    fn menus_sans_filtre() {
        let m = menus(&deux_sources(), "TF1.fr", None, None).unwrap();
        assert_eq!(m.variante, Some(10));
        let q: Vec<_> = m.qualites.iter().map(|c| (c.qualite, c.nom_source.as_str())).collect();
        assert_eq!(q, [(Some(Qualite::Fhd), "A"), (Some(Qualite::Hd), "B"), (None, "B")]);
        let f: Vec<_> = m.fournisseurs.iter().map(|c| (c.nom.as_str(), c.meilleure)).collect();
        assert_eq!(f, [("A", Some(Qualite::Fhd)), ("B", Some(Qualite::Hd))]);
    }

    #[test]
    fn choisir_un_fournisseur_filtre_les_qualites() {
        let m = menus(&deux_sources(), "TF1.fr", None, Some(2)).unwrap();
        let q: Vec<_> = m.qualites.iter().map(|c| c.qualite).collect();
        assert_eq!(q, [Some(Qualite::Hd), None]);
        assert_eq!(m.variante, Some(11));
        assert_eq!(m.fournisseurs.len(), 2, "on peut toujours changer de fournisseur");
    }

    #[test]
    fn choisir_une_qualite_filtre_les_fournisseurs() {
        let m = menus(&deux_sources(), "TF1.fr", Some(Qualite::Fhd), None).unwrap();
        let f: Vec<_> = m.fournisseurs.iter().map(|c| c.nom.as_str()).collect();
        assert_eq!(f, ["A"]);
        assert_eq!(m.variante, Some(10));
        assert_eq!(m.qualites.len(), 3, "on peut toujours changer de qualité");
    }

    #[test]
    fn choix_impossible_retombe_sur_la_meilleure() {
        let m = menus(&deux_sources(), "TF1.fr", Some(Qualite::Uhd), Some(2)).unwrap();
        assert_eq!(m.variante, Some(10));
    }

    #[test]
    fn preference_memorisee() {
        let base = deux_sources();
        assert_eq!(choix_initial(&base, "TF1.fr").unwrap(), Some(10));
        memoriser_choix(&base, "TF1.fr", None, Some(2)).unwrap();
        assert_eq!(choix_initial(&base, "TF1.fr").unwrap(), Some(11));
        memoriser_choix(&base, "TF1.fr", Some(Qualite::Hd), None).unwrap();
        assert_eq!(choix_initial(&base, "TF1.fr").unwrap(), Some(11));
        assert_eq!(choix_initial(&base, "France2.fr").unwrap(), None, "aucune variante");
    }

    #[test]
    fn preference_vers_une_source_supprimee() {
        let base = deux_sources();
        memoriser_choix(&base, "TF1.fr", None, Some(2)).unwrap();
        base.cnx.execute("DELETE FROM source WHERE id = 2", []).unwrap();
        assert_eq!(choix_initial(&base, "TF1.fr").unwrap(), Some(10));
    }

    #[test]
    fn a_relire_sans_adresse() {
        let mut base = base_essai();
        base.cnx
            .execute(
                "INSERT INTO variante (id, source, cle_stable, nom_brut, groupe_brut, chaine, statut, adresse)
                 VALUES (16, 1, 'http://h/{utilisateur}/1.ts TF1', 'TF1 inconnue', 'FR', NULL, 'non_associee', 'http://h/{utilisateur}/1.ts')",
                [],
            )
            .unwrap();
        let l = a_relire(&base, None, true, "", 100).unwrap();
        assert_eq!(l.iter().map(|v| v.variante).collect::<Vec<_>>(), [13]);
        assert_eq!(a_relire(&base, None, false, "", 100).unwrap().iter().map(|v| v.variante).collect::<Vec<_>>(), [16]);
        assert_eq!(l[0].proposition.as_deref(), Some("TF1.fr"));
        assert_eq!(l[0].nom_proposition.as_deref(), Some("TF1"));
        assert!(!format!("{l:?}").contains("://"), "aucune adresse");
        assert_eq!(a_relire(&base, Some(2), true, "", 100).unwrap().len(), 0);
        assert_eq!(compter_a_relire(&base, None).unwrap(), ComptesRelecture { a_verifier: 1, non_associees: 1 });

        crate::association::corriger_variante(&mut base, 16, crate::association::Correction::Associer { chaine: "TF1.fr".into() }).unwrap();
        assert!(a_relire(&base, None, false, "", 100).unwrap().is_empty(), "corrigée : sort de la relecture");
        let statut = |id: i64| base.cnx.query_row("SELECT statut FROM variante WHERE id = ?1", [id], |r| r.get::<_, String>(0)).unwrap();
        assert_eq!(statut(12), "auto", "une correction ne réassocie pas toute la source (lent sur 300 000 noms)");
        assert!(variantes(&base, "TF1.fr").unwrap().iter().any(|v| v.id == 16));
    }

    #[test]
    fn a_relire_par_morceaux() {
        let base = base_essai();
        for i in 0..50 {
            base.cnx
                .execute(
                    "INSERT INTO variante (source, cle_stable, nom_brut, statut) VALUES (1, ?1, ?2, 'non_associee')",
                    rusqlite::params![format!("n{i}"), format!("Chaine {i:02}")],
                )
                .unwrap();
        }
        assert_eq!(a_relire(&base, None, false, "", 20).unwrap().len(), 20, "jamais toute la liste d'un coup");
        let l = a_relire(&base, None, false, "chaine 4", 20).unwrap();
        assert_eq!(l.len(), 10, "recherche sans tenir compte des majuscules");
        assert_eq!(compter_a_relire(&base, Some(1)).unwrap().non_associees, 50);
    }

    #[test]
    fn ignorer_un_groupe_garde_les_corrections() {
        let mut base = base_essai();
        base.cnx
            .execute_batch(
                "INSERT INTO variante (id, source, cle_stable, nom_brut, groupe_brut, statut) VALUES
                   (20, 1, 'g1', 'BE: TF1', 'BE', 'non_associee'), (21, 1, 'g2', 'BE: La Une', 'BE', 'non_associee');",
            )
            .unwrap();
        use crate::association::{Correction, corriger_variante, ignorer_groupe};
        corriger_variante(&mut base, 21, Correction::Associer { chaine: "TF1.fr".into() }).unwrap();
        ignorer_groupe(&mut base, 1, "BE").unwrap();
        let statut = |id: i64| base.cnx.query_row("SELECT statut FROM variante WHERE id = ?1", [id], |r| r.get::<_, String>(0)).unwrap();
        assert_eq!((statut(20), statut(21), statut(10)), ("ignoree".into(), "manuel".into(), "auto".into()));
    }

    #[test]
    fn chaine_lancee_datee_pour_les_recentes() {
        let base = base_essai();
        let vue = |b: &Base| chaines(b).unwrap().iter().find(|c| c.id == "TF1.fr").unwrap().vue_le;
        assert_eq!(vue(&base), None);
        choix_initial(&base, "TF1.fr").unwrap();
        let maintenant = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        assert!((vue(&base).unwrap() - maintenant).abs() < 60);
    }

    #[test]
    fn favori_marque_retire_et_garde_au_rechargement_du_dictionnaire() {
        let mut base = base_essai();
        let favori = |b: &Base| chaines(b).unwrap().iter().find(|c| c.id == "TF1.fr").unwrap().favori;
        assert!(!favori(&base));
        marquer_favori(&base, "TF1.fr", true).unwrap();
        marquer_favori(&base, "TF1.fr", true).unwrap(); // deux fois : pas d'erreur
        assert!(favori(&base));
        base.cnx.execute("DELETE FROM reglage WHERE cle = 'dictionnaire_empreinte'", []).unwrap();
        crate::dictionnaire::installer_dictionnaire(&mut base).unwrap();
        assert!(favori(&base));
        marquer_favori(&base, "TF1.fr", false).unwrap();
        assert!(!favori(&base));
    }

    #[test]
    fn masquer_une_chaine_et_supprimer_une_source() {
        let base = base_essai();
        masquer_chaine(&base, "TF1.fr", true).unwrap();
        assert!(!chaines(&base).unwrap().iter().any(|c| c.id == "TF1.fr"));
        masquer_chaine(&base, "TF1.fr", false).unwrap();
        base.cnx.execute("DELETE FROM source WHERE id = 2", []).unwrap();
        assert_eq!(chaines(&base).unwrap().iter().find(|c| c.id == "TF1.fr").unwrap().nb_sources, 1);
    }
}
