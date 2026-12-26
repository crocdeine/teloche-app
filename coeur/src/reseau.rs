// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Réseau : délais d'attente partout, erreurs masquées,
//! et limite de connexions par source.

use crate::Erreur;
use crate::masque::masquer;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Compteur de connexions ouvertes vers une source. Se clone (même compteur partagé).
#[derive(Clone)]
pub struct Connexions(Arc<Mutex<Places>>);

#[derive(Clone, Copy)]
pub(crate) enum UsageConnexion {
    Flux,
    Liste,
    Guide,
}

#[derive(Default)]
struct Places {
    limite: u32,
    flux: u32,
    listes: u32,
    guides: u32,
    guide_parallele: bool,
}

impl Places {
    fn pleine(&self) -> bool {
        let guides_comptes = if self.guide_parallele { 0 } else { self.guides };
        self.flux + self.listes + guides_comptes >= self.limite
    }

    fn compteur(&mut self, usage: UsageConnexion) -> &mut u32 {
        match usage {
            UsageConnexion::Flux => &mut self.flux,
            UsageConnexion::Liste => &mut self.listes,
            UsageConnexion::Guide => &mut self.guides,
        }
    }
}

/// Place occupée ; rendue automatiquement quand le jeton disparaît.
pub struct Jeton {
    places: Arc<Mutex<Places>>,
    usage: UsageConnexion,
}

impl Drop for Jeton {
    fn drop(&mut self) {
        *self.places.lock().unwrap().compteur(self.usage) -= 1;
    }
}

impl Connexions {
    pub fn nouvelle(limite: u32) -> Connexions {
        Connexions(Arc::new(Mutex::new(Places { limite: limite.max(1), ..Places::default() })))
    }

    /// Nouvelle limite ; les places déjà prises (lecture en cours) restent comptées.
    pub fn changer_limite(&self, limite: u32) {
        self.0.lock().unwrap().limite = limite.max(1);
    }

    pub(crate) fn changer_mode_guide(&self, parallele: bool) {
        self.0.lock().unwrap().guide_parallele = parallele;
    }

    pub(crate) fn telecharge_liste(&self) -> bool {
        self.0.lock().unwrap().listes > 0
    }

    pub fn pleine(&self) -> bool {
        self.0.lock().unwrap().pleine()
    }

    pub fn prendre(&self) -> Result<Jeton, Erreur> {
        self.prendre_pour(UsageConnexion::Flux)
    }

    pub(crate) fn prendre_pour(&self, usage: UsageConnexion) -> Result<Jeton, Erreur> {
        let mut places = self.0.lock().unwrap();
        let guide = matches!(usage, UsageConnexion::Guide);
        if guide && places.guides > 0 {
            return Err(Erreur::ConnexionPriseParGuide);
        }
        if !(guide && places.guide_parallele) && places.pleine() {
            return Err(if places.listes > 0 {
                Erreur::ConnexionPriseParListe
            } else if places.guides > 0 && !places.guide_parallele {
                Erreur::ConnexionPriseParGuide
            } else {
                Erreur::LimiteAtteinte
            });
        }
        *places.compteur(usage) += 1;
        Ok(Jeton { places: self.0.clone(), usage })
    }
}

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(60))
        .user_agent(concat!("Teloche/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("réglages du client HTTP valides")
}

/// Requête GET, avec l'identifiant de lecteur propre à la source s'il y en a un.
fn requete(client: &reqwest::Client, adresse: &str, agent: Option<&str>) -> reqwest::RequestBuilder {
    let r = client.get(adresse);
    match agent {
        Some(a) => r.header(reqwest::header::USER_AGENT, a),
        None => r,
    }
}

/// Télécharge tout le corps de la réponse. Toute erreur est masquée.
// Limite : corps gardé en mémoire (~20 Mo pour 100 000 lignes) ; passer en flux si trop gros.
pub async fn telecharger(
    client: &reqwest::Client,
    adresse: &str,
    agent: Option<&str>,
    utilisateur: &str,
    mot_de_passe: &str,
) -> Result<Vec<u8>, Erreur> {
    telecharger_suivi(client, adresse, agent, utilisateur, mot_de_passe, |_| {}).await
}

/// Durée maximale d'un téléchargement de liste (un fournisseur lent a mis 7 minutes
/// pour 9 Mo) : au-delà, l'actualisation s'arrête avec un message plutôt que de tourner sans fin.
pub const DUREE_MAX: Duration = Duration::from_secs(30 * 60);

/// Panne réseau en français simple : le texte de la bibliothèque est en anglais et technique.
pub(crate) fn en_clair(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "le serveur met trop de temps à répondre"
    } else if e.is_connect() {
        "serveur injoignable (vérifiez la connexion à Internet)"
    } else {
        "la connexion a été interrompue"
    }
    .into()
}

/// Comme `telecharger`, en annonçant les octets reçus au fil de l'eau.
pub async fn telecharger_suivi(
    client: &reqwest::Client,
    adresse: &str,
    agent: Option<&str>,
    utilisateur: &str,
    mot_de_passe: &str,
    recus: impl Fn(u64),
) -> Result<Vec<u8>, Erreur> {
    let masque = |e: reqwest::Error| {
        if e.is_timeout() && !e.is_connect() {
            Erreur::Reseau(format!("le fournisseur répond trop lentement (rien de complet en {} minutes)", DUREE_MAX.as_secs() / 60))
        } else {
            Erreur::Reseau(masquer(&en_clair(&e), utilisateur, mot_de_passe))
        }
    };
    let mut reponse = requete(client, adresse, agent).timeout(DUREE_MAX).send().await.map_err(masque)?;
    let statut = reponse.status();
    if !statut.is_success() {
        return Err(Erreur::Reseau(format!("réponse HTTP {statut}")));
    }
    let mut corps = Vec::new();
    while let Some(morceau) = reponse.chunk().await.map_err(masque)? {
        corps.extend_from_slice(&morceau);
        recus(corps.len() as u64);
    }
    Ok(corps)
}

/// Télécharge en flux vers `chemin`, morceau par morceau (gros guides TV) : rien n'est gardé en mémoire.
/// `recus` annonce les octets reçus au fil de l'eau.
/// Disque plein ou erreur : le fichier partiel est supprimé, l'erreur est masquée.
pub async fn telecharger_vers(
    client: &reqwest::Client,
    adresse: &str,
    agent: Option<&str>,
    utilisateur: &str,
    mot_de_passe: &str,
    chemin: &std::path::Path,
    recus: impl Fn(u64),
) -> Result<(), Erreur> {
    use std::io::Write;
    let masque = |e: reqwest::Error| Erreur::Reseau(masquer(&en_clair(&e), utilisateur, mot_de_passe));
    let resultat = async {
        let mut reponse = requete(client, adresse, agent).send().await.map_err(masque)?;
        let statut = reponse.status();
        if !statut.is_success() {
            return Err(Erreur::Reseau(format!("réponse HTTP {statut}")));
        }
        let disque = |e: std::io::Error| Erreur::Reseau(format!("écriture du fichier temporaire impossible (disque plein ?) : {}", e.kind()));
        let mut fichier = std::io::BufWriter::new(std::fs::File::create(chemin).map_err(disque)?);
        let mut total = 0;
        while let Some(morceau) = reponse.chunk().await.map_err(masque)? {
            fichier.write_all(&morceau).map_err(disque)?;
            total += morceau.len() as u64;
            recus(total);
        }
        fichier.flush().map_err(disque)
    }
    .await;
    if resultat.is_err() {
        let _ = std::fs::remove_file(chemin);
    }
    resultat
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_reservations_decrivent_ce_qui_bloque_la_lecture() {
        let c = Connexions::nouvelle(1);
        let liste = c.prendre_pour(UsageConnexion::Liste).unwrap();
        assert!(c.telecharge_liste());
        assert!(matches!(c.prendre(), Err(Erreur::ConnexionPriseParListe)));
        drop(liste);
        assert!(!c.telecharge_liste());
        let guide = c.prendre_pour(UsageConnexion::Guide).unwrap();
        assert!(matches!(c.prendre(), Err(Erreur::ConnexionPriseParGuide)));
        c.changer_mode_guide(true);
        let direct = c.prendre().unwrap();
        assert!(matches!(c.prendre(), Err(Erreur::LimiteAtteinte)));
        c.changer_mode_guide(false);
        drop(direct);
        assert!(matches!(c.prendre(), Err(Erreur::ConnexionPriseParGuide)));
        drop(guide);
        assert!(c.prendre().is_ok());
    }

    #[test]
    fn un_guide_parallele_peut_demarrer_pendant_le_direct() {
        let c = Connexions::nouvelle(1);
        let _direct = c.prendre().unwrap();
        assert!(matches!(c.prendre_pour(UsageConnexion::Guide), Err(Erreur::LimiteAtteinte)));
        c.changer_mode_guide(true);
        let _guide = c.prendre_pour(UsageConnexion::Guide).unwrap();
        assert!(matches!(c.prendre_pour(UsageConnexion::Liste), Err(Erreur::LimiteAtteinte)));
        assert!(matches!(c.prendre_pour(UsageConnexion::Guide), Err(Erreur::ConnexionPriseParGuide)));
    }

    #[test]
    fn limite_respectee_puis_liberee() {
        let c = Connexions::nouvelle(1);
        let jeton = c.prendre().unwrap();
        assert!(matches!(c.clone().prendre(), Err(Erreur::LimiteAtteinte)));
        drop(jeton);
        assert!(c.prendre().is_ok());
    }

    #[test]
    fn changer_la_limite_garde_les_places_prises() {
        let c = Connexions::nouvelle(2);
        let _lecture = c.prendre().unwrap();
        c.changer_limite(1);
        assert!(c.prendre().is_err(), "la lecture en cours compte toujours");
    }

    #[test]
    fn limite_zero_vaut_un() {
        let c = Connexions::nouvelle(0);
        let _j = c.prendre().unwrap();
        assert!(c.prendre().is_err());
    }

    #[tokio::test]
    async fn erreur_reseau_sans_identifiants() {
        // Port 9 local : connexion refusée immédiatement.
        let adresse = "http://127.0.0.1:9/live/jeanmichel/s3cretXYZ/1.ts";
        let e = telecharger(&client(), adresse, None, "jeanmichel", "s3cretXYZ").await.unwrap_err();
        let message = e.to_string();
        assert!(message.starts_with("réseau"), "{message}");
        assert!(!message.contains("jeanmichel") && !message.contains("s3cretXYZ"), "{message}");
    }
}
