// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Genre officiel et plateforme d'un film, lus dans ce que donne le fournisseur (nom de catégorie,
//! champ `genre`) : règle générale par mots, jamais de liste de films.
//! La plateforme (Netflix, Disney+…) est une tuile à part, jamais un genre.

use crate::nettoyage::simplifier;

/// Genres officiels, dans l'ordre d'affichage, et les mots (simplifiés, sans « S » final) qui les désignent.
const GENRES: &[(&str, &[&str])] = &[
    ("Action", &["ACTION"]),
    ("Aventure", &["AVENTURE", "ADVENTURE"]),
    ("Animation", &["ANIMATION", "ANIME", "DESSIN ANIME", "CARTOON", "ANIMATIE"]),
    ("Comédie", &["COMEDIE", "COMEDY", "HUMOUR", "KOMODIE", "KOMEDIE"]),
    ("Policier", &["POLICIER", "CRIME", "CRIMINEL", "POLAR", "KRIMI", "MISDAAD"]),
    ("Documentaire", &["DOCUMENTAIRE", "DOCUMENTARY", "DOCU", "DOKUMENTARFILM"]),
    ("Drame", &["DRAME", "DRAMA"]),
    ("Famille", &["FAMILLE", "FAMILY", "ENFANT", "KID", "JEUNESSE", "FAMILIAL", "FAMILIE"]),
    ("Fantastique", &["FANTASTIQUE", "FANTASY"]),
    ("Guerre", &["GUERRE", "WAR"]),
    ("Histoire", &["HISTOIRE", "HISTORIQUE", "HISTORY"]),
    ("Horreur", &["HORREUR", "HORROR", "EPOUVANTE"]),
    ("Musique", &["MUSIQUE", "MUSICAL", "CONCERT"]),
    ("Mystère", &["MYSTERE", "MYSTERY", "MYSTERIE"]),
    ("Romance", &["ROMANCE", "ROMANTIQUE"]),
    ("Science-fiction", &["SCIENCE FICTION", "SCI FI", "SCIFI"]),
    ("Téléréalité", &["TELEREALITE", "TELE REALITE", "REALITY"]),
    ("Thriller", &["THRILLER", "SUSPENSE"]),
    ("Western", &["WESTERN"]),
];

/// Plateformes de vidéo à la demande, et les mots qui les désignent.
const PLATEFORMES: &[(&str, &[&str])] = &[
    ("Netflix", &["NETFLIX"]),
    ("Disney+", &["DISNEY"]),
    ("Prime Video", &["PRIME VIDEO", "AMAZON"]),
    ("Apple TV", &["APPLE TV", "APPLETV"]), // ex-Apple TV+
    ("HBO Max", &["HBO"]), // ex-Max
    ("Paramount+", &["PARAMOUNT"]),
    ("Canal+", &["CANAL"]),
    ("CINÉ+ OCS", &["CINE OCS", "OCS"]), // ex-OCS
    ("Hulu", &["HULU"]),
    ("Peacock", &["PEACOCK"]),
    ("Starz", &["STARZ"]),
    ("Videoland", &["VIDEOLAND"]),
    ("Showmax", &["SHOWMAX"]),
    ("Viaplay", &["VIAPLAY"]),
    ("SkyShowtime", &["SKYSHOWTIME"]),
    ("Crunchyroll", &["CRUNCHYROLL"]),
    ("MUBI", &["MUBI"]),
];

/// Mots du texte : majuscules sans accents, « S » final retiré (« COMEDIES » → « COMEDIE »).
fn mots(texte: &str) -> Vec<String> {
    simplifier(texte)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|m| !m.is_empty())
        .map(|m| if m.len() > 3 { m.strip_suffix('S').unwrap_or(m) } else { m }.to_string())
        .collect()
}

/// Première entrée de `table` nommée dans le texte (la plus à gauche).
fn premier(texte: &str, table: &[(&'static str, &[&str])]) -> Option<&'static str> {
    let m = mots(texte);
    (0..m.len()).find_map(|i| {
        table.iter().find_map(|(nom, cles)| {
            cles.iter().any(|cle| {
                let c: Vec<&str> = cle.split(' ').collect();
                m.len() >= i + c.len() && m[i..i + c.len()].iter().zip(&c).all(|(a, b)| a == b)
            })
            .then_some(*nom)
        })
    })
}

pub fn genre(texte: &str) -> Option<&'static str> {
    premier(texte, GENRES)
}

pub fn plateforme(texte: &str) -> Option<&'static str> {
    premier(texte, PLATEFORMES)
}

/// Genre de l'app d'un numéro de genre TMDB (listes officielles `/genre/movie/list` et `/genre/tv/list`).
pub fn genre_tmdb(id: i64) -> Option<&'static str> {
    Some(match id {
        28 => "Action",
        12 => "Aventure",
        16 => "Animation",
        35 => "Comédie",
        80 => "Policier",
        99 => "Documentaire",
        18 => "Drame",
        10751 => "Famille",
        14 => "Fantastique",
        10752 => "Guerre",
        36 => "Histoire",
        27 => "Horreur",
        10402 => "Musique",
        9648 => "Mystère",
        10749 => "Romance",
        878 => "Science-fiction",
        53 => "Thriller",
        37 => "Western",
        // Séries : TMDB réunit deux genres en un, le premier nommé l'emporte.
        10759 => "Action",
        10762 => "Famille",
        10764 => "Téléréalité",
        10765 => "Science-fiction",
        10768 => "Guerre",
        _ => return None, // 10770 Téléfilm, 10763 Infos, 10766 Feuilleton, 10767 Débats : pas des genres de l'app
    })
}

/// Ordre d'affichage d'un genre (inconnu : à la fin).
pub fn rang_genre(nom: &str) -> usize {
    GENRES.iter().position(|(g, _)| *g == nom).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genres_par_mots() {
        assert_eq!(genre("FR| Action"), Some("Action"));
        assert_eq!(genre("FR | COMÉDIES"), Some("Comédie"));
        assert_eq!(genre("VOD - Science-Fiction 4K"), Some("Science-fiction"));
        assert_eq!(genre("Drame, Thriller"), Some("Drame"), "le premier nommé");
        assert_eq!(genre("FR| Films d'épouvante"), Some("Horreur"));
        assert_eq!(genre("FR| TRANSACTION"), None, "mot entier seulement");
        assert_eq!(genre("FR| NETFLIX"), None);
        assert_eq!(genre("Reality, Komödie"), Some("Téléréalité"));
        assert_eq!(genre("Komödie | Krimi"), Some("Comédie"));
    }

    #[test]
    fn plateformes_a_part() {
        assert_eq!(plateforme("FR| NETFLIX"), Some("Netflix"));
        assert_eq!(plateforme("Disney+ Films"), Some("Disney+"));
        assert_eq!(plateforme("FR | Amazon Prime"), Some("Prime Video"));
        assert_eq!(plateforme("APPLE TV+ 4K"), Some("Apple TV"));
        assert_eq!(plateforme("FR| HBO MAX"), Some("HBO Max"));
        assert_eq!(plateforme("CINÉ+ OCS Films"), Some("CINÉ+ OCS"));
        assert_eq!(plateforme("OCS Max"), Some("CINÉ+ OCS"), "ancien nom gardé");
        assert_eq!(plateforme("FR| Action"), None);
        assert_eq!(plateforme("FR| Canalisation"), None, "mot entier seulement");
    }
}
