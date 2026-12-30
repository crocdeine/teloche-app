// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Cœur de Téloche : toute la logique, sans interface.

uniffi::setup_scaffolding!();

pub mod api;
pub mod avancement;
pub mod ajustements;
pub mod api_guide;
pub mod association;
pub mod base;
pub mod bilan_sources;
pub mod catalogue;
pub mod compte;
pub mod dictionnaire;
pub mod edition_chaines;
pub mod episodes;
pub mod evenements;
pub mod films;
pub mod fin_episode;
pub mod genres_films;
pub mod versions_films;
pub mod noms_series;
pub mod notes_films;
pub mod reconnaissance_films;
pub mod reconnaissance_series;
pub mod medias_films;
pub mod plateformes_films;
pub mod page_plateforme;
pub mod page_plateforme_series;
pub mod tmdb;
pub mod guide;
pub mod import;
pub mod lecture;
pub mod m3u;
mod m3u_local;
pub mod nettoyage;
mod logos;
pub mod pack_logos;
pub mod passages;
pub mod pays;
pub mod rattrapage;
pub mod reglages_lecture;
pub mod recherche_guide;
pub mod masque;
pub mod mesures;
pub mod reseau;
pub mod rubrique;
pub mod sauvegarde;
mod sauvegarde_series;
pub mod saisons_tmdb;
pub mod secours;
pub mod series;
pub mod stabilite;
pub mod sous_titres;
pub mod suivi_series;
pub mod xmltv;
pub mod xtream;

/// Erreurs renvoyées par le cœur. Les messages sont toujours masqués.
#[derive(Debug, PartialEq, uniffi::Error)]
pub enum Erreur {
    IdentifiantsRefuses,
    ReponseInvalide(String),
    Base(String),
    Reseau(String),
    LimiteAtteinte,
    Dictionnaire(String),
    /// Une adresse à identifiants vise un autre serveur que la source : jamais ouverte.
    HoteDifferent,
    /// Identifiants absents du Trousseau.
    IdentifiantsManquants,
    ConnexionPriseParListe,
    ConnexionPriseParGuide,
}

impl std::fmt::Display for Erreur {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Erreur::IdentifiantsRefuses => write!(f, "identifiants refusés par la source"),
            Erreur::ReponseInvalide(m) => write!(f, "réponse illisible : {m}"),
            Erreur::Base(m) => write!(f, "base de données : {m}"),
            Erreur::Reseau(m) => write!(f, "réseau : {m}"),
            Erreur::LimiteAtteinte => write!(f, "limite de connexions atteinte"),
            Erreur::Dictionnaire(m) => write!(f, "dictionnaire : {m}"),
            Erreur::HoteDifferent => write!(f, "flux refusé : il pointe vers un autre serveur que celui de la source"),
            Erreur::IdentifiantsManquants => write!(f, "identifiants à ressaisir pour cette source"),
            Erreur::ConnexionPriseParListe => write!(f, "connexion utilisée par le téléchargement de la liste des chaînes"),
            Erreur::ConnexionPriseParGuide => write!(f, "connexion utilisée par le téléchargement du guide TV"),
        }
    }
}

impl std::error::Error for Erreur {}

impl From<rusqlite::Error> for Erreur {
    fn from(e: rusqlite::Error) -> Self {
        if e.sqlite_error_code() == Some(rusqlite::ErrorCode::DatabaseBusy) {
            return Erreur::Base("occupée par une actualisation, réessayez dans un instant".into());
        }
        Erreur::Base(e.to_string())
    }
}

/// Texte de présentation du cœur, pour vérifier le pont avec les applications.
#[uniffi::export]
pub fn version_coeur() -> String {
    format!("Cœur Téloche {}", env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_coeur_renvoie_le_texte_accentue() {
        assert_eq!(version_coeur(), concat!("Cœur Téloche ", env!("CARGO_PKG_VERSION")));
    }
}
