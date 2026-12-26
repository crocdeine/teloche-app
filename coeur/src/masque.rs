// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Masquage des identifiants : une adresse Xtream les contient en clair.

/// Remplace l'utilisateur et le mot de passe, sous toutes leurs `formes`,
/// par `{utilisateur}` et `{mot_de_passe}`.
pub fn masquer(texte: &str, utilisateur: &str, mot_de_passe: &str) -> String {
    let mut remplacements: Vec<(String, &str)> = formes(utilisateur)
        .into_iter()
        .map(|f| (f, "{utilisateur}"))
        .chain(formes(mot_de_passe).into_iter().map(|f| (f, "{mot_de_passe}")))
        .collect();
    // Le plus long d'abord : l'un peut contenir l'autre.
    remplacements.sort_by_key(|(f, _)| std::cmp::Reverse(f.len()));
    remplacements.into_iter().fold(texte.to_string(), |t, (f, r)| t.replace(&f, r))
}

/// Les écritures d'un secret qu'on peut rencontrer : en clair, encodé `%XX`
/// (majuscules ou minuscules, `+` pour espace) et échappé en JSON (y compris à la
/// façon de PHP : `\/` et `\uXXXX`). Vide si le secret est vide.
pub fn formes(secret: &str) -> Vec<String> {
    if secret.is_empty() {
        return Vec::new();
    }
    let encode = encoder(secret);
    let mut f = vec![
        secret.to_string(),
        encode.replace("%20", "+"),
        minuscules_hex(&encode),
        minuscules_hex(&encode.replace("%20", "+")),
        json(secret, false),
        json(secret, true),
        encode,
    ];
    f.sort();
    f.dedup();
    f
}

fn minuscules_hex(encode: &str) -> String {
    let mut sortie = String::with_capacity(encode.len());
    let mut reste = encode;
    while let Some(i) = reste.find('%') {
        sortie.push_str(&reste[..i]);
        let fin = (i + 3).min(reste.len());
        sortie.push_str(&reste[i..fin].to_ascii_lowercase());
        reste = &reste[fin..];
    }
    sortie.push_str(reste);
    sortie
}

/// Échappement JSON sans guillemets ; `php` : aussi `/` et tout caractère non ASCII.
fn json(texte: &str, php: bool) -> String {
    let mut s = String::new();
    for c in texte.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '/' if php => s.push_str("\\/"),
            c if (c as u32) < 0x20 || (php && !c.is_ascii()) => {
                let mut unites = [0u16; 2];
                for u in c.encode_utf16(&mut unites) {
                    s.push_str(&format!("\\u{u:04x}"));
                }
            }
            c => s.push(c),
        }
    }
    s
}

/// Encodage `%XX` des caractères hors `A-Z a-z 0-9 - _ . ~` (forme des adresses).
pub fn encoder(texte: &str) -> String {
    texte
        .bytes()
        .map(|o| match o {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (o as char).to_string(),
            _ => format!("%{o:02X}"),
        })
        .collect()
}

/// Inverse de `masquer`, au moment d'ouvrir une adresse (identifiants encodés `%XX`).
pub fn demasquer(texte: &str, utilisateur: &str, mot_de_passe: &str) -> String {
    texte.replace("{utilisateur}", &encoder(utilisateur)).replace("{mot_de_passe}", &encoder(mot_de_passe))
}

/// Décodage `%XX` (et `+` pour espace) d'une valeur de paramètre d'adresse.
fn decoder(texte: &str) -> String {
    let o = texte.as_bytes();
    let mut sortie = Vec::with_capacity(o.len());
    let mut i = 0;
    while i < o.len() {
        match o[i] {
            b'%' if i + 2 < o.len() => {
                let hex = std::str::from_utf8(&o[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(v) => {
                        sortie.push(v);
                        i += 3;
                        continue;
                    }
                    None => sortie.push(b'%'),
                }
            }
            b'+' => sortie.push(b' '),
            c => sortie.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&sortie).into_owned()
}

/// Sépare les identifiants d'une adresse de playlist de la forme
/// `…?username=U&password=P…` : renvoie l'adresse masquée et `(U, P)`.
pub fn separer_identifiants(adresse: &str) -> (String, Option<(String, String)>) {
    let requete = adresse.split_once('?').map(|(_, r)| r.split('#').next().unwrap_or("")).unwrap_or("");
    let valeur = |cle: &str| {
        requete.split('&').find_map(|p| p.split_once('=').filter(|(c, _)| *c == cle).map(|(_, v)| decoder(v)))
    };
    match (valeur("username"), valeur("password")) {
        (Some(u), Some(p)) if !u.is_empty() && !p.is_empty() => (masquer(adresse, &u, &p), Some((u, p))),
        _ => (adresse.to_string(), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demasquer_inverse_masquer() {
        let a = "http://h/live/jean/a%2Fb/1.ts";
        let m = masquer(a, "jean", "a/b");
        assert_eq!(m, "http://h/live/{utilisateur}/{mot_de_passe}/1.ts");
        assert_eq!(demasquer(&m, "jean", "a/b"), a);
    }

    #[test]
    fn separer_les_identifiants_d_une_playlist() {
        let (a, id) = separer_identifiants("http://h/get.php?username=jean&password=a%2Fb%25&type=m3u_plus");
        assert_eq!(a, "http://h/get.php?username={utilisateur}&password={mot_de_passe}&type=m3u_plus");
        assert_eq!(id, Some(("jean".into(), "a/b%".into())));
        assert_eq!(separer_identifiants("/Users/x/liste.m3u"), ("/Users/x/liste.m3u".into(), None));
        assert_eq!(decoder("100%"), "100%");
    }

    #[test]
    fn masque_le_chemin_d_un_flux() {
        assert_eq!(
            masquer("http://h:80/live/jean/s3cret/123.ts", "jean", "s3cret"),
            "http://h:80/live/{utilisateur}/{mot_de_passe}/123.ts"
        );
    }

    #[test]
    fn masque_les_parametres() {
        assert_eq!(
            masquer("player_api.php?username=jean&password=s3cret", "jean", "s3cret"),
            "player_api.php?username={utilisateur}&password={mot_de_passe}"
        );
    }

    #[test]
    fn valeurs_vides_ne_changent_rien() {
        assert_eq!(masquer("rien à cacher", "", ""), "rien à cacher");
    }

    #[test]
    fn mot_de_passe_encode() {
        assert_eq!(
            masquer("password=a%2Fb%26c%20d et a/b&c d", "u", "a/b&c d"),
            "password={mot_de_passe} et {mot_de_passe}"
        );
    }

    #[test]
    fn formes_json_et_minuscules() {
        let p = "ab/cé\"d e";
        let texte = r#"{"password":"ab\/c\u00e9\"d e"} {"password":"ab/cé\"d e"} p=ab%2fc%c3%a9%22d+e"#;
        assert_eq!(
            masquer(texte, "jean", p),
            r#"{"password":"{mot_de_passe}"} {"password":"{mot_de_passe}"} p={mot_de_passe}"#
        );
        assert!(formes("").is_empty());
    }

    #[test]
    fn utilisateur_contenu_dans_le_mot_de_passe() {
        assert_eq!(masquer("/jean/jean2024/", "jean", "jean2024"), "/{utilisateur}/{mot_de_passe}/");
    }
}
