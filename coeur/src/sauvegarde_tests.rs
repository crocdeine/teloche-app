// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Défauts trouvés par l'audit du 25 déc. 2026 : sauvegardes refusées, comptes et lignes « Autre » perdus.

use super::*;
use crate::association::{Correction, associer_source, corriger_variante, ignorer_groupe};
use crate::import::{VarianteBrute, importer, variantes_m3u};

const XTREAM: &str = "INSERT INTO source (id, nom, type, adresse, reference_trousseau) VALUES (1, 'X', 'xtream', 'http://s.test', 'r')";

fn base(sql: &str) -> Base {
    let b = Base::en_memoire().unwrap();
    b.cnx.execute_batch(sql).unwrap();
    b
}

fn copier(depuis: &Base, vers: &mut Base) -> ResumeSauvegarde {
    restaurer(vers, &lire(&exporter(depuis).unwrap()).unwrap()).unwrap()
}

fn nombre(b: &Base, sql: &str) -> i64 {
    b.cnx.query_row(sql, [], |r| r.get(0)).unwrap()
}

/// Deux flux inconnus des dictionnaires (lignes « Autre ») et TF1.
fn peupler(b: &mut Base, source: i64, noms: &[(&str, &str)]) {
    let v = |(cle, nom): &(&str, &str)| VarianteBrute {
        cle_stable: (*cle).into(), nom_brut: (*nom).into(), groupe_brut: Some("FR| DIVERS".into()),
        logo: None, tvg_id: None, format: Some("ts".into()), adresse: None,
    };
    importer(b, source, noms.iter().map(v).collect()).unwrap();
    associer_source(b, source).unwrap();
}
const TROIS: &[(&str, &str)] = &[("1.ts", "FR| ZZQ INCONNUE"), ("2.ts", "FR| ZZQ SECONDE"), ("3.ts", "FR| TF1 HD")];

#[test]
fn correction_d_une_liste_web_restauree_et_appliquee() {
    let source = "INSERT INTO source (id, nom, type, adresse, reference_trousseau) VALUES (1, 'L', 'm3u', 'http://l.test/get.php?username={utilisateur}&password={mot_de_passe}', 'r')";
    // Nom avec une tabulation, adresse très longue : les deux se rencontrent dans de vraies listes.
    let entree = || {
        let m = format!("#EXTM3U\n#EXTINF:-1,Chaine\tX\nhttp://h.test/live/jean/s3cret/1.ts?j={}\n", "a".repeat(3000));
        variantes_m3u(crate::m3u::lire_m3u(std::io::Cursor::new(m.into_bytes())), "jean", "s3cret")
    };
    let mut b = base(source);
    importer(&mut b, 1, entree()).unwrap();
    let v = nombre(&b, "SELECT id FROM variante");
    corriger_variante(&mut b, v, Correction::Associer { chaine: "TF1.fr".into() }).unwrap();

    let mut neuve = Base::en_memoire().unwrap();
    assert_eq!(copier(&b, &mut neuve).corrections, 1);
    importer(&mut neuve, 1, entree()).unwrap();
    associer_source(&mut neuve, 1).unwrap();
    assert_eq!(nombre(&neuve, "SELECT count(*) FROM variante WHERE chaine = 'TF1.fr' AND statut = 'manuel'"), 1);
}

#[test]
fn groupe_ignore_au_nom_inhabituel_restaure() {
    for groupe in ["", "FR\tSPORT", "FR | SPORT"] {
        let mut b = base(XTREAM);
        ignorer_groupe(&mut b, 1, groupe).unwrap();
        let mut neuve = Base::en_memoire().unwrap();
        assert_eq!(copier(&b, &mut neuve).corrections, 1, "{groupe:?}");
        assert_eq!(neuve.cnx.query_row("SELECT groupe FROM correction", [], |r| r.get::<_, String>(0)).unwrap(), groupe);
    }
}

#[test]
fn favori_au_nom_tres_long_ne_bloque_pas_la_sauvegarde() {
    let b = base(XTREAM);
    b.cnx.execute("INSERT INTO favori (chaine) VALUES (?1)", [format!("~Autre~{}", "É".repeat(200))]).unwrap();
    assert_eq!(copier(&b, &mut Base::en_memoire().unwrap()).favoris, 1);
}

/// Une sauvegarde qu'on ne saurait pas relire ne doit jamais prendre la place d'une bonne.
#[test]
fn sauvegarde_illisible_refusee_des_l_ecriture() {
    let d = std::env::temp_dir().join(format!("teloche-relecture-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let c = Coeur::new(d.join("b.sqlite").to_string_lossy().into()).unwrap();
    assert!(c.exporter_sauvegarde().is_ok());
    c.base.lock().unwrap().cnx.execute_batch(&format!("{XTREAM}; UPDATE source SET agent = 'é'")).unwrap();
    assert!(c.exporter_sauvegarde().is_err());
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn deux_comptes_du_meme_serveur_restaures() {
    let deux = "INSERT INTO source (id, nom, type, adresse, reference_trousseau, priorite) VALUES
        (1, 'A', 'xtream', 'http://s.test', 'ra', 0), (2, 'B', 'xtream', 'http://s.test', 'rb', 1);
        INSERT INTO correction (source, groupe, type) VALUES (1, 'GA', 'ignorer_groupe'), (2, 'GB', 'ignorer_groupe');";
    let b = base(deux);
    let mut neuve = Base::en_memoire().unwrap();
    assert_eq!(copier(&b, &mut neuve).sources, 2);
    assert_eq!(copier(&b, &mut neuve), ResumeSauvegarde::default(), "deuxième restauration : rien de neuf");
    // L'appareil n'a plus que B : A est ajoutée, B garde ses propres corrections.
    let mut seul_b = base("INSERT INTO source (id, nom, type, adresse, reference_trousseau) VALUES (5, 'B', 'xtream', 'http://s.test', 'rb')");
    assert_eq!(copier(&b, &mut seul_b).sources, 1);
    assert_eq!(nombre(&seul_b, "SELECT source FROM correction WHERE groupe = 'GB'"), 5);
    // Compte ressaisi à la main (autre référence du Trousseau) : reconnu par son nom, pas doublé.
    let mut ressaisi = base("INSERT INTO source (id, nom, type, adresse, reference_trousseau) VALUES (7, 'B', 'xtream', 'http://s.test', 'neuf')");
    assert_eq!(copier(&b, &mut ressaisi).sources, 1);
    assert_eq!(nombre(&ressaisi, "SELECT source FROM correction WHERE groupe = 'GB'"), 7);
}

/// Masquer la première ligne « Autre », renommer la seconde et choisir sa qualité.
fn choisir(b: &Base) -> (String, String) {
    let id = |cle: &str| b.cnx.query_row("SELECT rubrique FROM variante WHERE cle_stable = ?1", [cle], |r| r.get::<_, String>(0)).unwrap();
    let (masquee, renommee) = (id("1.ts"), id("2.ts"));
    crate::catalogue::masquer_chaine(b, &masquee, true).unwrap();
    crate::edition_chaines::renommer_chaine(b, &renommee, Some("Ma chaine".into())).unwrap();
    b.cnx.execute("INSERT INTO preference (chaine, qualite) VALUES (?1, 'HD')", [&renommee]).unwrap();
    (masquee, renommee)
}

fn verifier(b: &Base, (masquee, renommee): &(String, String)) {
    let liste = crate::catalogue::chaines(b).unwrap();
    assert!(!liste.iter().any(|c| c.id == *masquee), "reste masquée");
    let c = liste.iter().find(|c| c.id == *renommee).expect("reste dans la liste");
    assert_eq!(c.nom, "Ma chaine");
    assert_eq!(nombre(b, "SELECT count(*) FROM preference"), 1);
}

#[test]
fn lignes_autre_masquees_et_renommees_restaurees() {
    let mut b = base(XTREAM);
    peupler(&mut b, 1, TROIS);
    let choix = choisir(&b);
    let mut neuve = Base::en_memoire().unwrap();
    let r = copier(&b, &mut neuve);
    assert_eq!((r.chaines, r.masquees, r.preferences), (1, 1, 1));
    // Rien à montrer tant que la source n'est pas téléchargée ; ensuite, tout est en place.
    assert!(crate::catalogue::chaines(&neuve).unwrap().is_empty());
    peupler(&mut neuve, 1, TROIS);
    verifier(&neuve, &choix);
    let lignes = |b: &Base| -> Vec<(String, String, String, i64)> {
        b.cnx.prepare("SELECT id, nom, categorie, ordre FROM chaine WHERE origine = 'rubrique' ORDER BY id").unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap().collect::<Result<_, _>>().unwrap()
    };
    assert_eq!(lignes(&neuve), lignes(&b), "nom, catégorie et ordre d'origine retrouvés");
}

#[test]
fn ligne_autre_partie_puis_revenue_garde_ses_choix() {
    let mut b = base(XTREAM);
    peupler(&mut b, 1, TROIS);
    let choix = choisir(&b);
    for _ in 0..3 { peupler(&mut b, 1, &TROIS[2..]); }
    assert_eq!(nombre(&b, "SELECT count(*) FROM variante"), 1);
    peupler(&mut b, 1, TROIS);
    verifier(&b, &choix);
}
