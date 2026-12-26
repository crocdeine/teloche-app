// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Un seul chemin vers TMDB, qui ménage la clé de l'utilisateur : « trop de requêtes » (429) fait
//! attendre puis réessayer (délai `Retry-After`, sinon 1, 2, 4, 8 s) ; une clé refusée (401) arrête
//! tout aussitôt. La clé n'apparaît jamais dans une erreur. Toutes les requêtes (analyse, liste des
//! plateformes, fiches) passent par un même guichet qui les espace (25 par seconde au plus, TMDB
//! tolérant environ 40 à 50) : on reste sous la limite au lieu de la heurter.

use crate::Erreur;
use crate::api::Coeur;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const TMDB: &str = "https://api.themoviedb.org/3";
const ESSAIS: u32 = 8;
/// Nouveaux essais (1, 2, puis 4 s) quand la requête ne part pas.
const COUPURES: u32 = 3;
const INTERVALLE: Duration = Duration::from_millis(40);

/// Prochain créneau libre, commun à toute l'app.
static PROCHAIN: Mutex<Option<Instant>> = Mutex::new(None);

/// Réserve le prochain créneau (un tous les `intervalle`) et rend l'attente avant de l'utiliser.
fn reserver(prochain: &mut Option<Instant>, maintenant: Instant, intervalle: Duration) -> Duration {
    let creneau = prochain.map_or(maintenant, |p| p.max(maintenant));
    *prochain = Some(creneau + intervalle);
    creneau - maintenant
}

/// Attente avant le prochain essai après un 429 : `Retry-After` (secondes, 60 au plus), sinon 2^essai.
pub fn attente(retry_after: Option<&str>, essai: u32) -> Duration {
    retry_after
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map_or(Duration::from_secs(1 << essai.min(5)), |s| Duration::from_secs(s.min(60)))
}

impl Coeur {
    /// Réponse texte de TMDB à `chemin` (« search/movie?query=… »), clé ajoutée ici.
    pub(crate) async fn tmdb(&self, chemin: &str, cle: &str) -> Result<String, Erreur> {
        // Deux sortes de clés sur themoviedb.org : « clé d'API » (courte, dans l'adresse) et « jeton
        // d'accès en lecture » (long, commence par « eyJ », envoyé en en-tête). Les deux marchent.
        let cle = cle.trim();
        let jeton = cle.starts_with("eyJ");
        let adresse = if jeton {
            format!("{TMDB}/{chemin}")
        } else {
            let lien = if chemin.contains('?') { '&' } else { '?' };
            format!("{TMDB}/{chemin}{lien}api_key={}", crate::masque::encoder(cle))
        };
        for essai in 0..ESSAIS {
            let d = reserver(&mut PROCHAIN.lock().unwrap(), Instant::now(), INTERVALLE);
            if !d.is_zero() {
                tokio::time::sleep(d).await;
            }
            let mut requete = self.client.get(&adresse).timeout(Duration::from_secs(30));
            if jeton {
                requete = requete.bearer_auth(cle);
            }
            let r = match requete.send().await {
                Ok(r) => r,
                // Connexion coupée un instant : sur des milliers de requêtes, ça arrive. On réessaie.
                Err(_) if essai < COUPURES => {
                    tokio::time::sleep(attente(None, essai)).await;
                    continue;
                }
                Err(e) => return Err(Erreur::Reseau(crate::reseau::en_clair(&e))),
            };
            match r.status().as_u16() {
                401 => return Err(Erreur::IdentifiantsRefuses),
                429 => {
                    let d = attente(r.headers().get("retry-after").and_then(|v| v.to_str().ok()), essai);
                    tokio::time::sleep(d).await;
                }
                s if !(200..300).contains(&s) => return Err(Erreur::Reseau(format!("réponse HTTP {s}"))),
                _ => {
                    let t = r.text().await.map_err(|e| Erreur::Reseau(crate::reseau::en_clair(&e)))?;
                    return Ok(t);
                }
            }
        }
        Err(Erreur::LimiteAtteinte)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requetes_espacees() {
        let t = Instant::now();
        let mut p = None;
        let i = Duration::from_millis(40);
        assert_eq!(reserver(&mut p, t, i), Duration::ZERO, "première tout de suite");
        assert_eq!(reserver(&mut p, t, i), i, "deuxième au même instant : un créneau plus tard");
        assert_eq!(reserver(&mut p, t, i), 2 * i);
        assert_eq!(reserver(&mut p, t + Duration::from_secs(1), i), Duration::ZERO, "après une pause, plus d'attente");
    }

    #[test]
    fn attente_apres_trop_de_requetes() {
        assert_eq!(attente(Some("3"), 0), Duration::from_secs(3));
        assert_eq!(attente(Some("999"), 0), Duration::from_secs(60), "plafonnée");
        assert_eq!(attente(None, 0), Duration::from_secs(1));
        assert_eq!(attente(Some("demain"), 3), Duration::from_secs(8));
    }
}
