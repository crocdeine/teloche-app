// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Interface exposée aux applications (UniFFI). Le cœur ne garde jamais les
//! identifiants : l'application les lit dans le Trousseau et les passe à
//! `actualiser_source` ; la base ne contient que des adresses masquées.

use crate::Erreur;
use crate::association::{self, Correction, Rapport, associer_source};
use crate::base::Base;
use crate::catalogue::{self, ChaineListe, Menus, Qualite, VarianteARelire, VarianteLecture};
use crate::lecture::{self, Lecture, ObservationLecture};
use crate::import::{Bilan, VarianteBrute, importer, variantes_m3u, variantes_xtream};
use crate::m3u::lire_m3u;
use crate::masque::{demasquer, masquer};
use crate::avancement::{Avancements, Suivi};
use crate::reseau::{Connexions, client, telecharger, telecharger_suivi};
use crate::xtream::{adresse_api, lire_categories, lire_compte, lire_flux};
use rusqlite::params;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Nom de source sur une ligne, sans blancs autour, 200 caractères au plus ; `None` s'il n'en reste rien.
/// La sauvegarde refuse un nom vide ou avec des caractères de contrôle : rien de tel n'entre en base.
pub(crate) fn nom_de_source(nom: &str) -> Option<String> {
    let nom: String = nom.replace(char::is_control, " ").trim().chars().take(200).collect();
    (!nom.is_empty()).then_some(nom)
}

fn nom_exige(nom: &str) -> Result<String, Erreur> {
    nom_de_source(nom).ok_or_else(|| Erreur::Base("une source a besoin d'un nom".into()))
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum TypeSource {
    M3u,
    Xtream,
}

impl TypeSource {
    fn texte(self) -> &'static str {
        match self {
            TypeSource::M3u => "m3u",
            TypeSource::Xtream => "xtream",
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Identifiants {
    pub utilisateur: String,
    pub mot_de_passe: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Source {
    pub id: i64,
    pub nom: String,
    pub type_source: TypeSource,
    /// Adresse masquée, ou chemin de fichier pour une M3U locale.
    pub adresse: String,
    pub reference_trousseau: Option<String>,
    /// Limite effective : forcée par l'utilisateur, sinon lue (Xtream), sinon 1.
    pub limite_connexions: u32,
    pub epg_annonce: Option<String>,
    pub derniere_actualisation: Option<String>,
    /// Abonnement (Xtream) : fin en secondes Unix (`None` : sans date ou inconnue), connexions
    /// ouvertes chez le fournisseur et statut, relevés à la dernière actualisation ou vérification.
    pub expiration: Option<i64>,
    pub connexions_actives: Option<u32>,
    pub statut_compte: Option<String>,
    pub essai: bool,
    /// Identifiant de lecteur (user-agent) imposé par le fournisseur ; `None` : celui par défaut.
    pub agent: Option<String>,
    pub guide_parallele: bool,
    /// Interrupteur de la source : coupée, ses flux restent en base mais ne sont ni lus, ni mesurés, ni actualisés.
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AdresseSeparee {
    pub adresse: String,
    pub identifiants: Option<Identifiants>,
}

/// À appeler avant `ajouter_source` pour une adresse M3U qui contient
/// `username=…&password=…` : les identifiants vont au Trousseau, l'adresse masquée au cœur.
#[uniffi::export]
pub fn separer_identifiants(adresse: String) -> AdresseSeparee {
    let (adresse, id) = crate::masque::separer_identifiants(&adresse);
    AdresseSeparee {
        adresse,
        identifiants: id.map(|(utilisateur, mot_de_passe)| Identifiants { utilisateur, mot_de_passe }),
    }
}

#[derive(uniffi::Object)]
pub struct Coeur {
    pub(crate) base: Mutex<Base>,
    /// Fichier de la base, pour ouvrir une connexion à part (`en_arriere_plan`).
    pub(crate) chemin: PathBuf,
    connexions: Mutex<HashMap<i64, Connexions>>,
    pub(crate) client: reqwest::Client,
    pub(crate) avancements: Avancements,
    /// Guide TV en cours de mise à jour : une seule entrée à la fois.
    pub(crate) avancements_guides: Avancements,
}

#[uniffi::export(async_runtime = "tokio")]
impl Coeur {
    #[uniffi::constructor]
    pub fn new(chemin_base: String) -> Result<Arc<Self>, Erreur> {
        let base = Base::ouvrir(Path::new(&chemin_base))?;
        crate::mesures::demarrage(&base)?;
        Ok(Arc::new(Coeur {
            base: Mutex::new(base),
            chemin: PathBuf::from(&chemin_base),
            connexions: Mutex::new(HashMap::new()),
            client: client(),
            avancements: Default::default(),
            avancements_guides: Default::default(),
        }))
    }

    /// `adresse` : serveur Xtream, ou adresse/chemin M3U, déjà masqué (voir `separer_identifiants`).
    pub fn ajouter_source(
        &self,
        nom: String,
        type_source: TypeSource,
        adresse: String,
        reference_trousseau: Option<String>,
    ) -> Result<i64, Erreur> {
        let nom = nom_exige(&nom)?;
        let base = self.base.lock().unwrap();
        base.cnx.execute(
            "INSERT INTO source (nom, type, adresse, reference_trousseau, guide_parallele) VALUES (?1, ?2, ?3, ?4, 1)",
            params![nom, type_source.texte(), adresse, reference_trousseau],
        )?;
        Ok(base.cnx.last_insert_rowid())
    }

    pub fn sources(&self) -> Result<Vec<Source>, Erreur> {
        let base = self.base.lock().unwrap();
        let mut req = base.cnx.prepare(
            // Au-delà de 10, la limite annoncée est fantaisiste (999999 vu le 2026-12-10) : une seule
            // connexion, sinon la lecture et les mesures se disputent le compte et le fournisseur coupe.
            "SELECT id, nom, type, adresse, reference_trousseau,
                    COALESCE(limite_forcee, CASE WHEN limite_connexions > 10 THEN 1 ELSE limite_connexions END, 1),
                    epg_annonce, derniere_actualisation, expiration, connexions_actives, statut_compte,
                    COALESCE(essai, 0), agent, guide_parallele, active FROM source ORDER BY priorite, id",
        )?;
        let sources = req
            .query_map([], |r| {
                Ok(Source {
                    id: r.get(0)?,
                    nom: r.get(1)?,
                    type_source: if r.get::<_, String>(2)? == "xtream" { TypeSource::Xtream } else { TypeSource::M3u },
                    adresse: r.get(3)?,
                    reference_trousseau: r.get(4)?,
                    limite_connexions: r.get(5)?,
                    epg_annonce: r.get(6)?,
                    derniere_actualisation: r.get(7)?,
                    expiration: r.get(8)?,
                    connexions_actives: r.get(9)?,
                    statut_compte: r.get(10)?,
                    essai: r.get(11)?,
                    agent: r.get(12)?,
                    guide_parallele: r.get(13)?,
                    active: r.get(14)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(sources)
    }

    /// Limite choisie par l'utilisateur ; `None` revient à la limite lue (ou 1).
    pub fn forcer_limite(&self, source: i64, limite: Option<u32>) -> Result<(), Erreur> {
        let base = self.base.lock().unwrap();
        base.cnx.execute("UPDATE source SET limite_forcee = ?2 WHERE id = ?1", params![source, limite])?;
        Ok(())
    }

    pub fn activer_source(&self, source: i64, active: bool) -> Result<(), Erreur> {
        let base = self.base.lock().unwrap();
        base.cnx.execute("UPDATE source SET active = ?2 WHERE id = ?1", params![source, active])?;
        Ok(())
    }

    pub fn definir_guide_parallele(&self, source: i64, parallele: bool) -> Result<(), Erreur> {
        let base = self.base.lock().unwrap();
        base.cnx.execute("UPDATE source SET guide_parallele = ?2 WHERE id = ?1", params![source, parallele])?;
        if let Some(connexions) = self.connexions.lock().unwrap().get(&source) {
            connexions.changer_mode_guide(parallele);
        }
        Ok(())
    }

    pub fn telecharge_liste(&self, source: i64) -> bool {
        self.connexions.lock().unwrap().get(&source).is_some_and(Connexions::telecharge_liste)
    }

    /// Correction de l'utilisateur sur une variante, réappliquée à chaque actualisation.
    pub fn corriger(&self, source: i64, cle_stable: String, correction: Correction) -> Result<(), Erreur> {
        association::corriger(&mut self.base.lock().unwrap(), source, &cle_stable, correction)
    }

    /// Ignore toutes les variantes d'un groupe d'une source (ex. « BE | … »).
    pub fn ignorer_groupe(&self, source: i64, groupe: String) -> Result<(), Erreur> {
        association::ignorer_groupe(&mut self.base.lock().unwrap(), source, &groupe)
    }

    pub fn rapport(&self, source: i64) -> Result<Rapport, Erreur> {
        association::rapport(&self.base.lock().unwrap(), source)
    }

    /// Ajoute ou remplace une préconfiguration (JSON au format des dictionnaires), puis réassocie tout.
    pub fn importer_preconfiguration(&self, nom: String, json: String) -> Result<(), Erreur> {
        let d = crate::dictionnaire::lire(&json)?;
        let origine = format!("preconfig:{nom}");
        let mut base = self.base.lock().unwrap();
        crate::dictionnaire::verifier_avec_base(&base, &d, &origine)?;
        crate::dictionnaire::charger(&mut base, &d, &origine)?;
        let ids: Vec<i64> = base.cnx.prepare("SELECT id FROM source")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for id in ids {
            associer_source(&mut base, id)?;
        }
        Ok(())
    }

    /// Corrections au format préconfiguration, à enregistrer dans un fichier.
    pub fn exporter_corrections(&self) -> Result<String, Erreur> {
        association::exporter_corrections(&self.base.lock().unwrap())
    }

    /// Chaînes à afficher dans la liste (éditions repliées sous leur parente par l'application).
    pub fn chaines(&self) -> Result<Vec<ChaineListe>, Erreur> {
        catalogue::chaines(&self.base.lock().unwrap())
    }

    /// Variantes lisibles d'une chaîne, de la meilleure à la moins bonne.
    pub fn variantes(&self, chaine: String) -> Result<Vec<VarianteLecture>, Erreur> {
        catalogue::variantes(&self.base.lock().unwrap(), &chaine)
    }

    /// Menus Qualité et Fournisseur pour un choix (`None` = Auto) et la variante à lire.
    pub fn menus(&self, chaine: String, qualite: Option<Qualite>, source: Option<i64>) -> Result<Menus, Erreur> {
        catalogue::menus(&self.base.lock().unwrap(), &chaine, qualite, source)
    }

    /// Mémorise le dernier choix manuel pour la chaîne.
    pub fn memoriser_choix(&self, chaine: String, qualite: Option<Qualite>, source: Option<i64>) -> Result<(), Erreur> {
        catalogue::memoriser_choix(&self.base.lock().unwrap(), &chaine, qualite, source)
    }

    /// Variante à lancer au clic : préférence, sinon la meilleure ; `None` si aucune.
    pub fn choix_initial(&self, chaine: String) -> Result<Option<i64>, Erreur> {
        catalogue::choix_initial(&self.base.lock().unwrap(), &chaine)
    }

    /// Ouvre une variante : prend une place de connexion de sa source et prépare l'adresse.
    /// L'application ferme l'ancienne `Lecture` avant d'en ouvrir une autre.
    pub fn ouvrir_lecture(&self, variante: i64, identifiants: Option<Identifiants>) -> Result<Arc<Lecture>, Erreur> {
        let (source, adresse) = lecture::adresse_variante(&self.base.lock().unwrap(), variante, identifiants.as_ref())?;
        let limite = self.sources()?.into_iter().find(|s| s.id == source).map_or(1, |s| s.limite_connexions);
        let jeton = self.connexions_de(source, limite).prendre()?;
        Ok(Arc::new(Lecture { variante, adresse, jeton: Mutex::new(Some(jeton)) }))
    }

    /// File de mesures, meilleure candidate d'abord. Les sources dont toutes
    /// les connexions sont prises sont écartées. Mesurer : `ouvrir_lecture`, puis `observer`, puis `fermer`.
    pub fn file_mesures(&self, chaine_en_cours: Option<String>, tout: bool) -> Result<Vec<crate::mesures::AMesurer>, Erreur> {
        let pleines: Vec<i64> = self.connexions.lock().unwrap().iter().filter(|(_, c)| c.pleine()).map(|(s, _)| *s).collect();
        // Connexion à part : ce calcul a pris 4 secondes dans l'app ouverte (1er janv. 2027).
        crate::mesures::file(&Base::ouvrir(&self.chemin)?, chaine_en_cours.as_deref(), tout, &pleines)
    }

    /// Variante de secours quand `en_echec` tombe ; `None` : plus rien à essayer.
    /// `qualite` : choix du menu Qualité (`None` = Auto, qualité mesurée de la variante en échec).
    pub fn secours(&self, chaine: String, en_echec: i64, deja_essayees: Vec<i64>, qualite: Option<Qualite>) -> Result<Option<i64>, Erreur> {
        // Les sources pleines sont écartées (une source occupée cède la place à une autre).
        let pleines: Vec<i64> = self.connexions.lock().unwrap().iter().filter(|(_, c)| c.pleine()).map(|(s, _)| *s).collect();
        crate::secours::secours_hors(&self.base.lock().unwrap(), &chaine, en_echec, &deja_essayees, qualite, &pleines)
    }

    /// « Analyser maintenant » pour une chaîne, ou toute la liste (`None`).
    pub fn analyser(&self, chaine: Option<String>) -> Result<(), Erreur> {
        crate::mesures::analyser(&self.base.lock().unwrap(), chaine.as_deref())
    }

    pub fn arreter_analyse(&self) -> Result<(), Erreur> {
        crate::mesures::arreter_analyse(&self.base.lock().unwrap())
    }

    /// Ce que le lecteur a relevé pendant la lecture : devient une mesure datée.
    pub fn observer(&self, variante: i64, observation: ObservationLecture) -> Result<(), Erreur> {
        lecture::observer(&self.base.lock().unwrap(), variante, &observation)
    }

    /// Variantes « à vérifier » et « non associées » (page Édition), sans adresse.
    pub fn a_relire(&self, source: Option<i64>, a_verifier: bool, recherche: String, limite: u32) -> Result<Vec<VarianteARelire>, Erreur> {
        catalogue::a_relire(&self.base.lock().unwrap(), source, a_verifier, &recherche, limite)
    }

    pub fn compter_a_relire(&self, source: Option<i64>) -> Result<catalogue::ComptesRelecture, Erreur> {
        catalogue::compter_a_relire(&self.base.lock().unwrap(), source)
    }

    /// Correction visée par l'identifiant de la variante, réappliquée à chaque actualisation.
    pub fn corriger_variante(&self, variante: i64, correction: Correction) -> Result<(), Erreur> {
        association::corriger_variante(&mut self.base.lock().unwrap(), variante, correction)
    }

    pub fn marquer_favori(&self, chaine: String, favori: bool) -> Result<(), Erreur> {
        catalogue::marquer_favori(&self.base.lock().unwrap(), &chaine, favori)
    }

    pub fn masquer_chaine(&self, chaine: String, masquee: bool) -> Result<(), Erreur> {
        catalogue::masquer_chaine(&self.base.lock().unwrap(), &chaine, masquee)
    }

    /// Nom choisi ; `None` ou vide : nom d'origine.
    pub fn renommer_chaine(&self, chaine: String, nom: Option<String>) -> Result<(), Erreur> {
        crate::edition_chaines::renommer_chaine(&self.base.lock().unwrap(), &chaine, nom)
    }

    /// Catégorie choisie ; `None` ou vide : catégorie d'origine.
    pub fn changer_categorie(&self, chaine: String, categorie: Option<String>) -> Result<(), Erreur> {
        crate::edition_chaines::changer_categorie(&self.base.lock().unwrap(), &chaine, categorie)
    }

    /// Nouvel ordre des chaînes parentes d'une catégorie.
    pub fn ordonner_chaines(&self, chaines: Vec<String>) -> Result<(), Erreur> {
        crate::edition_chaines::ordonner_chaines(&mut self.base.lock().unwrap(), &chaines)
    }

    /// Crée une chaîne de l'utilisateur ; renvoie son identifiant, à associer ensuite à un flux.
    pub fn creer_chaine(&self, nom: String, categorie: Option<String>) -> Result<String, Erreur> {
        crate::edition_chaines::creer_chaine(&self.base.lock().unwrap(), &nom, categorie)
    }

    pub fn renommer_source(&self, source: i64, nom: String) -> Result<(), Erreur> {
        let nom = nom_exige(&nom)?;
        let base = self.base.lock().unwrap();
        base.cnx.execute("UPDATE source SET nom = ?2 WHERE id = ?1", params![source, nom])?;
        Ok(())
    }

    /// Supprime la source, ses variantes, mesures et corrections. Le Trousseau est vidé par l'application.
    pub fn supprimer_source(&self, source: i64) -> Result<(), Erreur> {
        let mut base = self.base.lock().unwrap();
        let tx = base.cnx.transaction()?;
        tx.execute("DELETE FROM source WHERE id = ?1", [source])?;
        tx.execute("DELETE FROM reglage WHERE cle IN (?1, ?2, ?3)",
            [format!("empreinte-m3u-v1:{source}"), crate::series::cle_echec(source, false), crate::series::cle_echec(source, true)])?;
        tx.commit()?;
        base.cles_locales.remove(&source);
        base.adresses_web.remove(&source);
        Ok(())
    }

    /// Après une mise à jour des dictionnaires, range de nouveau les listes déjà téléchargées (sans réseau).
    /// Renvoie leur nombre : 0 si rien n'a changé.
    pub async fn reclasser_listes(&self) -> Result<u32, Erreur> {
        en_arriere_plan(self.chemin.clone(), association::reclasser).await
    }

    /// Télécharge et importe une source, une connexion à la fois, dans sa limite.
    pub async fn actualiser_source(&self, source: i64, identifiants: Option<Identifiants>) -> Result<Bilan, Erreur> {
        let s = self
            .sources()?
            .into_iter()
            .find(|s| s.id == source)
            .ok_or_else(|| Erreur::Base(format!("source {source} inconnue")))?;
        let (u, p) = identifiants.map(|i| (i.utilisateur, i.mot_de_passe)).unwrap_or_default();
        let jeton = self.connexions_de(source, s.limite_connexions).prendre_pour(crate::reseau::UsageConnexion::Liste)?;
        let xtream = s.type_source == TypeSource::Xtream;
        // Étapes : (compte, catégories,) téléchargement (chaînes, films, séries), lecture, rangement, association, guide.
        let suivi = Suivi::nouveau(&self.avancements, source, if xtream { 9 } else { 5 });
        let resultat = self.actualiser_suivi(s, u, p, jeton, suivi.clone()).await;
        suivi.fin();
        resultat
    }
}

impl Coeur {
    async fn actualiser_suivi(&self, s: Source, u: String, p: String, jeton: crate::reseau::Jeton, suivi: Suivi) -> Result<Bilan, Erreur> {
        let source = s.id;
        let recus = |n| suivi.octets(n);

        // Téléchargement ici ; analyse, import et association (plusieurs secondes sur un gros catalogue)
        // hors du fil appelant, sur leur propre connexion : l'écran et les lectures de la base continuent.
        let travail: Box<dyn FnOnce(&mut Base) -> Result<Bilan, Erreur> + Send> = match s.type_source {
            TypeSource::M3u => {
                let protegee = |prefixe| s.reference_trousseau.as_deref().is_some_and(|r| r.starts_with(prefixe));
                let web = protegee(crate::m3u_local::PREFIXE_WEB);
                let cle = if web || protegee(crate::m3u_local::PREFIXE) {
                    Some(self.base.lock().unwrap().cles_locales.get(&source).cloned().ok_or(Erreur::IdentifiantsManquants)?)
                } else { None };
                let adresse = if web {
                    self.base.lock().unwrap().adresses_web.get(&source).cloned().ok_or(Erreur::IdentifiantsManquants)?
                } else { demasquer(&s.adresse, &u, &p) };
                suivi.etape(1, "Téléchargement de la liste");
                let octets = if adresse.starts_with("http://") || adresse.starts_with("https://") {
                    telecharger_suivi(&self.client, &adresse, s.agent.as_deref(), &u, &p, recus).await?
                } else {
                    std::fs::read(&adresse).map_err(|e| Erreur::Reseau(masquer(&e.to_string(), &u, &p)))?
                };
                let suivi = suivi.clone();
                Box::new(move |base| {
                    suivi.etape(2, "Lecture de la liste");
                    let octets = match &cle { Some(c) if !web => c.liste(octets)?, _ => octets };
                    // Toujours authentifier la copie avant de réutiliser les champs déjà protégés.
                    let empreinte = cle.as_ref().map(|c| c.empreinte(&octets));
                    let index = format!("empreinte-m3u-v1:{source}");
                    if let Some(signature) = &empreinte {
                        let nb: i64 = base.cnx.query_row(
                            "SELECT count(*) FROM variante WHERE source=?1 AND absences=0", [source], |r| r.get(0))?;
                        if nb > 0 && base.reglage(&index)? == Some(format!("{signature}:{nb}")) {
                            let bilan = Bilan { conservees: nb as u64, ..Default::default() };
                            return terminer_import(base, source, bilan, s.epg_annonce, None, &suivi, 3);
                        }
                        base.cnx.execute("DELETE FROM reglage WHERE cle=?1", [&index])?;
                    }
                    let mut lecteur = lire_m3u(octets.as_slice());
                    let mut epg = lecteur.epg.take().map(|e| masquer(&e, &u, &p));
                    let mut variantes = variantes_m3u(lecteur, &u, &p);
                    if let Some(c) = cle { c.proteger(&mut variantes, &mut epg)?; }
                    let bilan = enregistrer(base, source, variantes, epg, None, &suivi, 3)?;
                    if let Some(signature) = empreinte.filter(|_| bilan.absentes == 0) {
                        base.definir_reglage(&index, &format!("{signature}:{}", bilan.ajoutees + bilan.conservees))?;
                    }
                    Ok(bilan)
                })
            }
            TypeSource::Xtream => {
                let appel = async |action| {
                    let octets = telecharger(&self.client, &adresse_api(&s.adresse, &u, &p, action), s.agent.as_deref(), &u, &p).await?;
                    Ok::<_, Erreur>(String::from_utf8_lossy(&octets).into_owned())
                };
                suivi.etape(1, "Connexion au compte");
                let compte = lire_compte(&appel(None).await?)?;
                suivi.etape(2, "Catégories");
                let categories = lire_categories(&appel(Some("get_live_categories")).await?)?;
                // Grosses listes : les octets reçus s'affichent.
                let liste = async |action| {
                    let octets = telecharger_suivi(&self.client, &adresse_api(&s.adresse, &u, &p, Some(action)), s.agent.as_deref(), &u, &p, recus).await?;
                    Ok::<_, Erreur>(String::from_utf8_lossy(&octets).into_owned())
                };
                suivi.etape(3, "Téléchargement des chaînes");
                let flux = liste("get_live_streams").await?;
                suivi.etape(4, "Téléchargement des films");
                // Films : un échec ne gêne pas les chaînes, la liste précédente reste.
                let films = async {
                    let categories = lire_categories(&appel(Some("get_vod_categories")).await?)?;
                    crate::films::lire_films(&liste("get_vod_streams").await?, source, &categories)
                };
                let (mut films, echec_films) = crate::series::ou_raison(films.await);
                for f in &mut films {
                    f.affiche = f.affiche.as_ref().map(|a| masquer(a, &u, &p));
                }
                suivi.etape(5, "Téléchargement des séries");
                // Séries : la liste seulement, même règle.
                let series = async {
                    let categories = lire_categories(&appel(Some("get_series_categories")).await?)?;
                    crate::series::lire_series(&liste("get_series").await?, source, &categories)
                };
                let (mut series, echec) = crate::series::ou_raison(series.await);
                for (s, _) in &mut series {
                    s.affiche = s.affiche.as_ref().map(|a| masquer(a, &u, &p));
                }
                let suivi = suivi.clone();
                let epg = format!("{}/xmltv.php?username={{utilisateur}}&password={{mot_de_passe}}", s.adresse.trim_end_matches('/'));
                Box::new(move |base| {
                    crate::compte::enregistrer_compte(base, source, &compte)?;
                    suivi.etape(6, "Lecture des chaînes");
                    let mut flux = lire_flux(&flux)?;
                    for f in &mut flux {
                        f.logo = f.logo.as_ref().map(|l| masquer(l, &u, &p));
                    }
                    let variantes = variantes_xtream(&flux, &categories, &compte.formats);
                    let bilan = enregistrer(base, source, variantes, Some(epg), compte.max_connexions, &suivi, 7)?;
                    crate::rattrapage::enregistrer_archives(base, source, &flux)?;
                    crate::series::noter_echec(base, source, false, echec_films.as_deref())?;
                    crate::films::enregistrer_films(base, source, &films)?;
                    crate::series::noter_echec(base, source, true, echec.as_deref())?;
                    crate::series::enregistrer_series(base, source, &series)?;
                    Ok(bilan)
                })
            }
        };
        // Téléchargement fini : la connexion est rendue avant le travail local (une chaîne peut se lancer).
        drop(jeton);
        en_arriere_plan(self.chemin.clone(), travail).await
    }
}

/// `premiere` : numéro de l'étape « Rangement » ; suivent l'association et le guide.
fn enregistrer(
    base: &mut Base,
    source: i64,
    variantes: Vec<VarianteBrute>,
    epg: Option<String>,
    limite_lue: Option<u32>,
    suivi: &Suivi,
    premiere: u32,
) -> Result<Bilan, Erreur> {
    // Une page d’erreur M3U ou un tableau Xtream vide ne prouve pas que tous les flux ont disparu.
    if variantes.is_empty() {
        return Err(Erreur::ReponseInvalide(
            "aucun flux TV reconnu. La liste des chaînes reste inchangée. Réessayez plus tard.".into(),
        ));
    }
    suivi.etape(premiere, "Rangement des chaînes");
    let bilan = importer(base, source, variantes)?;
    terminer_import(base, source, bilan, epg, limite_lue, suivi, premiere)
}

fn terminer_import(
    base: &mut Base,
    source: i64,
    bilan: Bilan,
    epg: Option<String>,
    limite_lue: Option<u32>,
    suivi: &Suivi,
    premiere: u32,
) -> Result<Bilan, Erreur> {
    suivi.etape(premiere + 1, "Association aux chaînes connues");
    associer_source(base, source)?;
    suivi.etape(premiere + 2, "Guide TV");
    base.cnx.execute(
        "UPDATE source SET epg_annonce = ?2, limite_connexions = COALESCE(?3, limite_connexions),
                derniere_actualisation = datetime('now') WHERE id = ?1",
        params![source, epg, limite_lue],
    )?;
    crate::api_guide::synchroniser_guide_de_source(base, source)?;
    Ok(bilan)
}

/// Travail long sur la base, hors du fil appelant (l'application appelle depuis l'écran principal)
/// et sur une connexion à part : en WAL, les autres lectures n'attendent pas la fin de l'écriture.
pub(crate) async fn en_arriere_plan<T: Send + 'static>(
    chemin: PathBuf,
    travail: impl FnOnce(&mut Base) -> Result<T, Erreur> + Send + 'static,
) -> Result<T, Erreur> {
    tokio::task::spawn_blocking(move || {
        let mut base = Base::ouvrir(&chemin)?;
        // Attend volontiers qu'une courte écriture de l'application (favori, mesure) se termine.
        base.cnx.busy_timeout(std::time::Duration::from_secs(60))?;
        travail(&mut base)
    })
    .await
    .map_err(|e| Erreur::Base(format!("travail interrompu : {e}")))?
}

impl Coeur {
    /// Compteur partagé de la source ; une nouvelle limite garde les places déjà prises.
    pub(crate) fn connexions_de(&self, source: i64, limite: u32) -> Connexions {
        let mut toutes = self.connexions.lock().unwrap();
        let c = toutes.entry(source).or_insert_with(|| Connexions::nouvelle(limite));
        c.changer_limite(limite);
        c.clone()
    }

    pub(crate) fn reserver_guide(&self, source: &Source) -> Result<crate::reseau::Jeton, Erreur> {
        // Lire le réglage sous le même verrou que sa modification : la liste des guides peut dater
        // d'avant le changement, particulièrement lorsque plusieurs guides se téléchargent en série.
        let base = self.base.lock().unwrap();
        let parallele = base.cnx.query_row("SELECT guide_parallele FROM source WHERE id = ?1", [source.id], |r| r.get(0))?;
        let connexions = self.connexions_de(source.id, source.limite_connexions);
        connexions.changer_mode_guide(parallele);
        connexions.prendre_pour(crate::reseau::UsageConnexion::Guide)
    }

    #[cfg(test)]
    pub(crate) fn variantes_brutes(&self) -> Vec<(String, Option<String>)> {
        let base = self.base.lock().unwrap();
        let mut req = base.cnx.prepare("SELECT nom_brut, adresse FROM variante ORDER BY id").unwrap();
        req.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|v| v.unwrap()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dossier(nom: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("teloche-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[tokio::test]
    async fn actualiser_une_m3u_locale() {
        let d = dossier("api");
        let liste = d.join("liste.m3u");
        std::fs::write(&liste, "#EXTM3U url-tvg=\"http://g/epg.xml\"\n#EXTINF:-1,TF1\nhttp://h/live/jean/s3cret/1.ts\n")
            .unwrap();
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let id = coeur.ajouter_source("Essai".into(), TypeSource::M3u, liste.to_string_lossy().into(), None).unwrap();
        let identifiants = Some(Identifiants { utilisateur: "jean".into(), mot_de_passe: "s3cret".into() });

        let b = coeur.actualiser_source(id, identifiants.clone()).await.unwrap();
        assert_eq!(b.ajoutees, 1);
        assert_eq!(
            coeur.variantes_brutes(),
            [("TF1".to_string(), Some("http://h/live/{utilisateur}/{mot_de_passe}/1.ts".to_string()))]
        );
        let s = &coeur.sources().unwrap()[0];
        assert_eq!((s.limite_connexions, s.epg_annonce.as_deref()), (1, Some("http://g/epg.xml")));
        assert!(s.derniere_actualisation.is_some());

        assert_eq!(coeur.rapport(id).unwrap().auto, 1, "TF1 associée dès l'import");
        assert_eq!(coeur.avancement_source(id), None, "l'avancement disparaît à la fin");

        assert_eq!(coeur.actualiser_source(id, identifiants).await.unwrap().conservees, 1);
        let refus = coeur.importer_preconfiguration("x".into(), r#"{"format":"dictionnaire-chaines","version":1,"chaines":[{"id":"TF1.fr","alias":["http://h/1"]}]}"#.into());
        assert!(matches!(refus, Err(Erreur::Dictionnaire(_))));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[tokio::test]
    async fn catalogue_invalide_garde_les_chaines_et_le_guide() {
        let d = dossier("catalogue-invalide");
        let liste = d.join("liste.m3u");
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let id = coeur.ajouter_source("Essai".into(), TypeSource::M3u, liste.to_string_lossy().into(), None).unwrap();
        let valide = "#EXTM3U url-tvg=\"http://g/guide.xml\"\n#EXTINF:-1,TF1\nhttp://h/1.ts\n#EXTINF:-1,TF1\nhttp://h/2.ts\n";
        std::fs::write(&liste, valide).unwrap();
        assert_eq!(coeur.actualiser_source(id, None).await.unwrap().ajoutees, 2);
        let avant = coeur.sources().unwrap().remove(0);
        let variantes = || coeur.variantes("TF1.fr".into()).unwrap().into_iter().map(|v| v.id).collect::<Vec<_>>();
        let ids = variantes();
        assert_eq!(ids.len(), 2);
        for corps in ["<html>Erreur</html>", "", "#EXTM3U\n#EXTINF:-1,TF1\n"] {
            std::fs::write(&liste, corps).unwrap();
            assert!(matches!(coeur.actualiser_source(id, None).await, Err(Erreur::ReponseInvalide(_))));
            assert_eq!(variantes(), ids);
            let source = coeur.sources().unwrap().remove(0);
            assert_eq!(source.epg_annonce, avant.epg_annonce);
            assert_eq!(source.derniere_actualisation, avant.derniere_actualisation);
            assert!(!coeur.telecharge_liste(id));
        }
        std::fs::write(&liste, valide).unwrap();
        assert_eq!(coeur.actualiser_source(id, None).await.unwrap().conservees, 2);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[tokio::test]
    async fn catalogue_invalide_xtream_ne_compte_pas_comme_absence() {
        let d = dossier("catalogue-xtream");
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let id = coeur.ajouter_source("Essai".into(), TypeSource::Xtream, "http://localhost".into(), None).unwrap();
        let suivi = Suivi::nouveau(&coeur.avancements, id, 9);
        let importer_flux = |texte| {
            let flux = lire_flux(texte)?;
            let variantes = variantes_xtream(&flux, &[], &["ts".into()]);
            enregistrer(&mut coeur.base.lock().unwrap(), id, variantes, None, None, &suivi, 7)
        };
        let valide = r#"[{"name":"TF1","stream_id":1}]"#;
        assert_eq!(importer_flux(valide).unwrap().ajoutees, 1);
        for corps in ["[]", r#"[{"error":"indisponible"}]"#, "[]"] {
            assert!(matches!(importer_flux(corps), Err(Erreur::ReponseInvalide(_))));
            assert_eq!(coeur.variantes("TF1.fr".into()).unwrap().len(), 1);
        }
        assert_eq!(importer_flux(valide).unwrap().conservees, 1);
        std::fs::remove_dir_all(d).unwrap();
    }

    /// « Téléchargement des chaînes » restait affiché pendant les films et les séries.
    #[tokio::test]
    async fn les_films_et_les_series_ont_leur_etape() {
        use std::io::{Read, Write};
        let d = dossier("etapes-xtream");
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let serveur = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let adresse = format!("http://{}", serveur.local_addr().unwrap());
        let id = coeur.ajouter_source("Essai".into(), TypeSource::Xtream, adresse, None).unwrap();
        // Le serveur note l'étape annoncée au moment où chaque liste lui est demandée.
        let c = coeur.clone();
        let vues = std::thread::spawn(move || {
            let mut vues = vec![];
            for _ in 0..7 {
                let (mut flux, _) = serveur.accept().unwrap();
                let mut demande = [0; 4096];
                let n = flux.read(&mut demande).unwrap();
                let demande = String::from_utf8_lossy(&demande[..n]).into_owned();
                let corps = match ["get_live_streams", "get_vod_streams", "get_series ", "_categories"].iter().position(|a| demande.contains(a)) {
                    Some(0) => r#"[{"name":"TF1","stream_id":1}]"#,
                    Some(_) => "[]",
                    None => r#"{"user_info":{"auth":1,"status":"Active","max_connections":"1"}}"#,
                };
                let a = c.avancement_source(id).unwrap();
                if demande.contains("streams") || demande.contains("get_series ") {
                    vues.push((a.numero, a.total, a.etape));
                }
                write!(flux, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corps}", corps.len()).unwrap();
            }
            vues
        });
        let identifiants = Some(Identifiants { utilisateur: "u".into(), mot_de_passe: "p".into() });
        assert_eq!(coeur.actualiser_source(id, identifiants).await.unwrap().ajoutees, 1);
        let attendues = [(3, "Téléchargement des chaînes"), (4, "Téléchargement des films"), (5, "Téléchargement des séries")];
        assert_eq!(vues.join().unwrap(), attendues.map(|(n, e)| (n, 9, e.to_string())));
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Bogue du 2026-12-10 : l'actualisation figeait l'application (travail sur le fil appelant, base verrouillée).
    #[tokio::test]
    async fn le_travail_long_laisse_le_fil_appelant_et_la_base_libres() {
        let d = dossier("arriere-plan");
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let appelant = std::thread::current().id();
        let c = coeur.clone();
        en_arriere_plan(coeur.chemin.clone(), move |base| {
            assert_ne!(std::thread::current().id(), appelant);
            let tx = base.cnx.transaction()?;
            tx.execute("INSERT INTO source (nom, type, adresse) VALUES ('Nouvelle', 'm3u', 'x')", [])?;
            // Écriture en cours : l'application lit toujours (état d'avant), sans attendre.
            let debut = std::time::Instant::now();
            assert!(c.sources().unwrap().is_empty());
            assert!(debut.elapsed() < std::time::Duration::from_millis(500));
            tx.commit()?;
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(coeur.sources().unwrap().len(), 1);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[tokio::test]
    async fn limite_forcee_et_source_inconnue() {
        let d = dossier("limite");
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let id = coeur.ajouter_source("X".into(), TypeSource::Xtream, "http://h".into(), None).unwrap();
        coeur.forcer_limite(id, Some(2)).unwrap();
        assert_eq!(coeur.sources().unwrap()[0].limite_connexions, 2);
        // Une limite annoncée invraisemblable (999999) ne vaut pas « sans limite » : une seule connexion.
        coeur.forcer_limite(id, None).unwrap();
        coeur.base.lock().unwrap().cnx.execute("UPDATE source SET limite_connexions = 999999", []).unwrap();
        assert_eq!(coeur.sources().unwrap()[0].limite_connexions, 1);
        assert!(coeur.actualiser_source(99, None).await.is_err());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn une_seule_connexion_changer_de_variante() {
        let d = dossier("lecture");
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let id = coeur.ajouter_source("X".into(), TypeSource::Xtream, "http://h".into(), None).unwrap();
        coeur
            .base
            .lock()
            .unwrap()
            .cnx
            .execute_batch(&format!(
                "INSERT INTO variante (id, source, cle_stable, nom_brut, format) VALUES (1, {id}, '1.ts', 'a', 'ts'), (2, {id}, '2.ts', 'b', 'ts')"
            ))
            .unwrap();
        let jean = || Some(Identifiants { utilisateur: "u".into(), mot_de_passe: "p".into() });
        let premiere = coeur.ouvrir_lecture(1, jean()).unwrap();
        assert!(matches!(coeur.ouvrir_lecture(2, jean()), Err(Erreur::LimiteAtteinte)));
        premiere.fermer();
        let seconde = coeur.ouvrir_lecture(2, jean()).unwrap();
        assert_eq!(seconde.adresse(), "http://h/live/u/p/2.ts");
        drop(seconde);
        assert!(coeur.ouvrir_lecture(1, jean()).is_ok(), "place rendue quand l'objet disparaît");
        coeur.renommer_source(id, "Y".into()).unwrap();
        assert_eq!(coeur.sources().unwrap()[0].nom, "Y");
        coeur.supprimer_source(id).unwrap();
        assert!(coeur.sources().unwrap().is_empty());
        assert!(coeur.ouvrir_lecture(1, jean()).is_err(), "variantes supprimées avec la source");
        std::fs::remove_dir_all(d).unwrap();
    }

    /// SQLite redonne le numéro d'une source supprimée : rien d'elle ne doit rester.
    #[test]
    fn source_supprimee_ne_laisse_rien_a_la_suivante() {
        let d = dossier("source-supprimee");
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let id = coeur.ajouter_source("X".into(), TypeSource::Xtream, "http://h".into(), None).unwrap();
        {
            let base = coeur.base.lock().unwrap();
            base.cnx
                .execute_batch(&format!(
                    "INSERT INTO film_tmdb VALUES ({id}, 7, 99);
                     INSERT INTO film_qualite VALUES ({id}, 7, 2160);
                     INSERT INTO film_audio (source, vod_id, langues) VALUES ({id}, 7, 'DE');
                     INSERT INTO serie_suivi (serie, favori_le, source, series_id) VALUES ('tmdb:5', 1, {id}, 3);"
                ))
                .unwrap();
        }
        coeur.supprimer_source(id).unwrap();
        {
            let base = coeur.base.lock().unwrap();
            // Toutes les tables qui ont une colonne `source`, y compris celles à venir.
            let tables: Vec<String> = base
                .cnx
                .prepare("SELECT m.name FROM sqlite_master m, pragma_table_info(m.name) c WHERE m.type = 'table' AND c.name = 'source'")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            assert!(tables.len() > 8, "{tables:?}");
            for t in tables {
                let n: i64 = base.cnx.query_row(&format!("SELECT count(*) FROM {t} WHERE source = ?1"), [id], |r| r.get(0)).unwrap();
                assert_eq!(n, 0, "{t}");
            }
            let favorites: i64 = base.cnx.query_row("SELECT count(*) FROM serie_suivi WHERE favori_le = 1", [], |r| r.get(0)).unwrap();
            assert_eq!(favorites, 1, "le favori survit à la source");
        }
        assert_eq!(coeur.ajouter_source("Y".into(), TypeSource::Xtream, "http://i".into(), None).unwrap(), id, "numéro repris");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn nom_de_source_vide_refuse_et_sauvegarde_lisible() {
        let d = dossier("nom-source");
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        assert!(coeur.ajouter_source("  ".into(), TypeSource::Xtream, "http://h".into(), None).is_err());
        let id = coeur.ajouter_source(" X\n1 ".into(), TypeSource::Xtream, "http://h".into(), None).unwrap();
        assert_eq!(coeur.sources().unwrap()[0].nom, "X 1");
        assert!(coeur.renommer_source(id, " \t".into()).is_err());
        assert_eq!(coeur.sources().unwrap()[0].nom, "X 1", "l'ancien nom reste");
        // Nom vide enregistré par une ancienne version : la sauvegarde reste lisible.
        coeur.base.lock().unwrap().cnx.execute("UPDATE source SET nom = ''", []).unwrap();
        let texte = coeur.exporter_sauvegarde().unwrap();
        assert!(texte.contains("\"Source\""), "{texte}");
        coeur.lire_sauvegarde(texte.clone()).unwrap();
        // Sauvegarde déjà faite avec un nom vide.
        coeur.lire_sauvegarde(texte.replace("\"Source\"", "\"\"")).unwrap();
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn pas_de_mesure_pendant_la_lecture_avec_une_connexion() {
        let d = dossier("file");
        let coeur = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
        let id = coeur.ajouter_source("X".into(), TypeSource::Xtream, "http://h".into(), None).unwrap();
        coeur
            .base
            .lock()
            .unwrap()
            .cnx
            .execute_batch(&format!(
                "INSERT INTO variante (id, source, cle_stable, nom_brut, format, chaine, statut) VALUES
                   (1, {id}, '1.ts', 'a', 'ts', 'TF1.fr', 'auto'), (2, {id}, '2.ts', 'b', 'ts', 'TF1.fr', 'auto')"
            ))
            .unwrap();
        assert_eq!(coeur.file_mesures(Some("TF1.fr".into()), false).unwrap().iter().map(|a| (a.variante, a.source)).collect::<Vec<_>>(), [(1, id), (2, id)]);
        let lecture = coeur.ouvrir_lecture(1, Some(Identifiants { utilisateur: "u".into(), mot_de_passe: "p".into() })).unwrap();
        assert!(coeur.file_mesures(Some("TF1.fr".into()), false).unwrap().is_empty(), "la lecture garde la seule place");
        lecture.fermer();
        assert_eq!(coeur.file_mesures(Some("TF1.fr".into()), false).unwrap().len(), 2);
        std::fs::remove_dir_all(d).unwrap();
    }
}
