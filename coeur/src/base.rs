// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Base SQLite locale. Une migration par numéro de `user_version`.

use rusqlite::{Connection, OptionalExtension, Result, params};
use std::path::Path;

/// Schéma v1 : tables utiles à l'étape 1. Les suivantes arrivent par migration.
const SCHEMA_V1: &str = "
CREATE TABLE source (
    id INTEGER PRIMARY KEY,
    nom TEXT NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('m3u', 'xtream')),
    adresse TEXT NOT NULL,
    reference_trousseau TEXT,
    limite_connexions INTEGER,
    limite_forcee INTEGER,
    epg_annonce TEXT,
    priorite INTEGER NOT NULL DEFAULT 0,
    derniere_actualisation TEXT,
    etat TEXT
);
CREATE TABLE chaine (
    id TEXT PRIMARY KEY,
    nom TEXT NOT NULL,
    numero INTEGER,
    categorie TEXT,
    parent TEXT REFERENCES chaine(id),
    visible INTEGER NOT NULL DEFAULT 1,
    ordre INTEGER,
    logo TEXT,
    origine TEXT NOT NULL
);
CREATE TABLE alias (
    chaine TEXT NOT NULL REFERENCES chaine(id) ON DELETE CASCADE,
    texte TEXT NOT NULL,
    cle TEXT NOT NULL,
    origine TEXT NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('alias', 'ancien_nom'))
);
CREATE INDEX alias_cle ON alias(cle);
CREATE TABLE variante (
    id INTEGER PRIMARY KEY,
    source INTEGER NOT NULL REFERENCES source(id) ON DELETE CASCADE,
    cle_stable TEXT NOT NULL,
    nom_brut TEXT NOT NULL,
    groupe_brut TEXT,
    tvg_id TEXT,
    format TEXT,
    adresse TEXT,
    chaine TEXT REFERENCES chaine(id),
    statut TEXT NOT NULL DEFAULT 'non_associee',
    score REAL,
    absences INTEGER NOT NULL DEFAULT 0,
    UNIQUE (source, cle_stable)
);
CREATE TABLE reglage (
    cle TEXT PRIMARY KEY,
    valeur TEXT NOT NULL
);
";

/// Schéma v2 : corrections de l'utilisateur, visées par la clé stable ou le groupe.
const SCHEMA_V2: &str = "
CREATE TABLE correction (
    id INTEGER PRIMARY KEY,
    source INTEGER NOT NULL REFERENCES source(id) ON DELETE CASCADE,
    cle_stable TEXT,
    groupe TEXT,
    type TEXT NOT NULL,
    valeur TEXT,
    date TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK ((cle_stable IS NULL) <> (groupe IS NULL))
);
";

/// Schéma v3 : mesures (observées pendant la lecture dès l'étape 3) et préférence par chaîne.
const SCHEMA_V3: &str = "
CREATE TABLE mesure (
    id INTEGER PRIMARY KEY,
    variante INTEGER NOT NULL REFERENCES variante(id) ON DELETE CASCADE,
    date TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    reussite INTEGER NOT NULL,
    largeur INTEGER,
    hauteur INTEGER,
    images_s REAL,
    codec_video TEXT,
    codec_audio TEXT,
    pistes_audio INTEGER,
    raison_echec TEXT
);
CREATE INDEX mesure_variante ON mesure(variante, date);
CREATE TABLE preference (
    chaine TEXT PRIMARY KEY REFERENCES chaine(id) ON DELETE CASCADE,
    source INTEGER REFERENCES source(id) ON DELETE SET NULL,
    qualite TEXT
);
";

/// Schéma v4 : débit et temps de démarrage relevés par la file de mesures.
const SCHEMA_V4: &str = "
ALTER TABLE mesure ADD COLUMN debit_kbps INTEGER;
ALTER TABLE mesure ADD COLUMN demarrage_ms INTEGER;
ALTER TABLE chaine ADD COLUMN vue_le TEXT;
";

/// Schéma v5 : son relevé par la mesure (classement : un son correct passe avant la taille de l'image).
const SCHEMA_V5: &str = "
ALTER TABLE mesure ADD COLUMN canaux_audio INTEGER;
ALTER TABLE mesure ADD COLUMN frequence_audio INTEGER;
ALTER TABLE mesure ADD COLUMN pertes_audio INTEGER;
";

/// Schéma v6 : guide TV. Heures en secondes UTC depuis 1970.
/// `epg_canal` : chaînes annoncées par chaque guide (pour le rattachement par nom).
/// `epg_lien` : un seul guide retenu par chaîne (secours chaîne par chaîne).
const SCHEMA_V6: &str = "
CREATE TABLE epg_source (
    id INTEGER PRIMARY KEY,
    type TEXT NOT NULL CHECK (type IN ('m3u', 'xtream', 'externe')),
    source INTEGER REFERENCES source(id) ON DELETE CASCADE,
    reference_trousseau TEXT,
    adresse_masquee TEXT,
    priorite INTEGER NOT NULL DEFAULT 0,
    derniere_maj TEXT,
    etat TEXT
);
CREATE TABLE epg_canal (
    epg_source INTEGER NOT NULL REFERENCES epg_source(id) ON DELETE CASCADE,
    identifiant TEXT NOT NULL,
    nom TEXT,
    PRIMARY KEY (epg_source, identifiant)
);
CREATE TABLE epg_lien (
    chaine TEXT PRIMARY KEY REFERENCES chaine(id) ON DELETE CASCADE,
    epg_source INTEGER NOT NULL REFERENCES epg_source(id) ON DELETE CASCADE,
    identifiant TEXT NOT NULL,
    origine TEXT NOT NULL CHECK (origine IN ('auto', 'manuel'))
);
CREATE TABLE programme (
    epg_source INTEGER NOT NULL REFERENCES epg_source(id) ON DELETE CASCADE,
    identifiant TEXT NOT NULL,
    debut INTEGER NOT NULL,
    fin INTEGER NOT NULL,
    titre TEXT NOT NULL,
    sous_titre TEXT,
    description TEXT,
    categorie TEXT,
    UNIQUE (epg_source, identifiant, debut)
);
CREATE INDEX programme_fin ON programme(epg_source, identifiant, fin);
";

/// Schéma v7 : ligne d'un flux non reconnu (« Autre FR », « Flux en continu »…), voir `rubrique.rs`.
const SCHEMA_V7: &str = "
ALTER TABLE variante ADD COLUMN rubrique TEXT;
CREATE INDEX variante_rubrique ON variante(rubrique);
CREATE INDEX variante_chaine ON variante(chaine);
";

/// Schéma v8 : bouquet de la chaîne (dictionnaire France).
const SCHEMA_V8: &str = "
ALTER TABLE chaine ADD COLUMN bouquet TEXT;
";

/// Schéma v9 : chaînes favorites. Table à part, sans clé étrangère : un favori survit
/// au rechargement du dictionnaire et à la disparition momentanée d'une chaîne.
const SCHEMA_V9: &str = "
CREATE TABLE favori (chaine TEXT PRIMARY KEY);
";

/// Schéma v10 : état de l'abonnement Xtream, relevé à chaque actualisation.
const SCHEMA_V10: &str = "
ALTER TABLE source ADD COLUMN expiration INTEGER;
ALTER TABLE source ADD COLUMN connexions_actives INTEGER;
ALTER TABLE source ADD COLUMN statut_compte TEXT;
ALTER TABLE source ADD COLUMN essai INTEGER;
ALTER TABLE source ADD COLUMN compte_verifie_le TEXT;
";

/// Schéma v11 : rattrapage (jours d'archives d'un flux Xtream, fuseau du serveur).
const SCHEMA_V11: &str = "
ALTER TABLE variante ADD COLUMN archive_jours INTEGER;
ALTER TABLE source ADD COLUMN fuseau TEXT;
";

/// Schéma v12 : bilan de chaque lecture en direct (flux instables).
const SCHEMA_V12: &str = "
CREATE TABLE lecture_bilan (
    id INTEGER PRIMARY KEY,
    variante INTEGER NOT NULL REFERENCES variante(id) ON DELETE CASCADE,
    date TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    duree_s INTEGER NOT NULL,
    pauses INTEGER NOT NULL,
    images_perdues INTEGER NOT NULL,
    images_affichees INTEGER NOT NULL
);
CREATE INDEX lecture_bilan_variante ON lecture_bilan(variante, date);
";

/// Schéma v13 : identifiant de lecteur par source, décalage horaire par guide.
const SCHEMA_V13: &str = "
ALTER TABLE source ADD COLUMN agent TEXT;
ALTER TABLE epg_source ADD COLUMN decalage_minutes INTEGER NOT NULL DEFAULT 0;
";

/// Schéma v14 : petits incidents d'une lecture (secondes d'écran noir ou figé, secondes sans données).
const SCHEMA_V14: &str = "
ALTER TABLE lecture_bilan ADD COLUMN noir_s INTEGER NOT NULL DEFAULT 0;
ALTER TABLE lecture_bilan ADD COLUMN sans_donnees_s INTEGER NOT NULL DEFAULT 0;
";

/// Schéma v15 : réglages du lecteur choisis pour une chaîne (format d'image, décalage du son,
/// volume égalisé). Rien n'est appliqué tant que l'utilisateur ne l'a pas choisi.
const SCHEMA_V15: &str = "
ALTER TABLE preference ADD COLUMN format TEXT;
ALTER TABLE preference ADD COLUMN decalage_son_ms INTEGER NOT NULL DEFAULT 0;
ALTER TABLE preference ADD COLUMN volume_egalise INTEGER NOT NULL DEFAULT 0;
";

/// Schéma v16 : index des éditions par chaîne parente (la liste des chaînes passait de 1,8 s à 3 ms).
const SCHEMA_V16: &str = "
CREATE INDEX chaine_parent ON chaine(parent);
";

/// Schéma v17 : choix de l'utilisateur sur une chaîne, à part des valeurs du dictionnaire qui les écraserait.
const SCHEMA_V17: &str = "
ALTER TABLE chaine ADD COLUMN nom_perso TEXT;
ALTER TABLE chaine ADD COLUMN categorie_perso TEXT;
ALTER TABLE chaine ADD COLUMN rang INTEGER;
";

/// Schéma v18 : exception au quota de la source explicitement activée par l'utilisateur.
const SCHEMA_V18: &str = "
ALTER TABLE source ADD COLUMN guide_parallele INTEGER NOT NULL DEFAULT 0 CHECK (guide_parallele IN (0, 1));
";

/// Réglages connus et leur valeur par défaut.
const REGLAGES_PAR_DEFAUT: &[(&str, &str)] = &[("absences_avant_retrait", "3"), ("validite_mesure_jours", "7"), ("epg_fenetre_jours", "7"), ("epg_actualisation_heures", "24"), ("liste_actualisation_heures", "24")];

/// Attente d'une écriture quand une actualisation occupe la base.
pub(crate) const ATTENTE_ECRITURE: std::time::Duration = std::time::Duration::from_secs(2);

pub struct Base {
    pub(crate) cles_locales: std::collections::HashMap<i64, std::sync::Arc<crate::m3u_local::Cle>>,
    /// Adresses des playlists web, reçues du Trousseau : en mémoire seulement.
    pub(crate) adresses_web: std::collections::HashMap<i64, String>,
    pub(crate) cnx: Connection,
}

impl Base {
    pub fn ouvrir(chemin: &Path) -> Result<Base> {
        Self::preparer(Connection::open(chemin)?)
    }

    pub fn en_memoire() -> Result<Base> {
        Self::preparer(Connection::open_in_memory()?)
    }

    fn preparer(mut cnx: Connection) -> Result<Base> {
        // Toute transaction prend son tour d'écriture dès le début. Sinon, une transaction qui lit puis
        // écrit échoue aussitôt (« base occupée », sans attendre) si une autre connexion a écrit entre-temps.
        cnx.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);
        cnx.pragma_update(None, "foreign_keys", true)?;
        // WAL : une actualisation écrit sur sa propre connexion pendant que l'application lit la base.
        cnx.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
        // Une écriture de l'application pendant une actualisation attend un peu, puis abandonne
        // (message « base occupée ») plutôt que de figer l'écran.
        cnx.busy_timeout(ATTENTE_ECRITURE)?;
        let version: i64 = cnx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version < 1 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V1} PRAGMA user_version = 1; COMMIT;"))?;
        }
        if version < 2 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V2} PRAGMA user_version = 2; COMMIT;"))?;
        }
        if version < 3 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V3} PRAGMA user_version = 3; COMMIT;"))?;
        }
        if version < 4 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V4} PRAGMA user_version = 4; COMMIT;"))?;
        }
        if version < 5 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V5} PRAGMA user_version = 5; COMMIT;"))?;
        }
        if version < 6 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V6} PRAGMA user_version = 6; COMMIT;"))?;
        }
        if version < 7 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V7} PRAGMA user_version = 7; COMMIT;"))?;
        }
        if version < 8 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V8} PRAGMA user_version = 8; COMMIT;"))?;
            // Le dictionnaire est rechargé pour remplir les bouquets.
            cnx.execute("DELETE FROM reglage WHERE cle = 'dictionnaire_empreinte'", [])?;
        }
        if version < 9 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V9} PRAGMA user_version = 9; COMMIT;"))?;
        }
        if version < 10 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V10} PRAGMA user_version = 10; COMMIT;"))?;
        }
        if version < 11 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V11} PRAGMA user_version = 11; COMMIT;"))?;
        }
        if version < 12 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V12} PRAGMA user_version = 12; COMMIT;"))?;
        }
        if version < 13 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V13} PRAGMA user_version = 13; COMMIT;"))?;
        }
        if version < 14 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V14} PRAGMA user_version = 14; COMMIT;"))?;
        }
        if version < 15 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V15} PRAGMA user_version = 15; COMMIT;"))?;
        }
        if version < 16 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V16} PRAGMA user_version = 16; COMMIT;"))?;
        }
        if version < 17 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V17} PRAGMA user_version = 17; COMMIT;"))?;
        }
        if version < 18 {
            cnx.execute_batch(&format!("BEGIN; {SCHEMA_V18} PRAGMA user_version = 18; COMMIT;"))?;
        }
        if version < 19 {
            cnx.execute_batch("BEGIN; ALTER TABLE variante ADD COLUMN logo TEXT; PRAGMA user_version = 19; COMMIT;")?;
        }
        if version < 20 {
            // Son haché ou désynchronisé pendant une lecture.
            cnx.execute_batch("BEGIN; ALTER TABLE lecture_bilan ADD COLUMN incidents_son INTEGER NOT NULL DEFAULT 0; PRAGMA user_version = 20; COMMIT;")?;
        }
        if version < 21 {
            // Temps passé à attendre la vidéo (buffering), 2026-12-17.
            cnx.execute_batch("BEGIN; ALTER TABLE lecture_bilan ADD COLUMN attente_s INTEGER NOT NULL DEFAULT 0; PRAGMA user_version = 21; COMMIT;")?;
        }
        if version < 22 {
            // Interrupteur par source : une source coupée garde ses flux mais n'est plus lue.
            cnx.execute_batch("BEGIN; ALTER TABLE source ADD COLUMN active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)); PRAGMA user_version = 22; COMMIT;")?;
        }
        if version < 23 {
            // Films du fournisseur (VOD Xtream), remplacés à chaque actualisation.
            cnx.execute_batch(
                "BEGIN; CREATE TABLE film (
                    source INTEGER NOT NULL REFERENCES source(id) ON DELETE CASCADE,
                    vod_id INTEGER NOT NULL,
                    titre TEXT NOT NULL,
                    categorie TEXT,
                    affiche TEXT,
                    note REAL,
                    annee INTEGER,
                    ajoute_le INTEGER,
                    extension TEXT,
                    PRIMARY KEY (source, vod_id)
                 );
                 CREATE INDEX film_categorie ON film(categorie);
                 PRAGMA user_version = 23; COMMIT;",
            )?;
        }
        if version < 24 {
            // Reprise, « vu » et favoris des films : clé (source, vod_id), gardés aux actualisations.
            cnx.execute_batch(
                "BEGIN; CREATE TABLE film_suivi (
                    source INTEGER NOT NULL REFERENCES source(id) ON DELETE CASCADE,
                    vod_id INTEGER NOT NULL,
                    position_s INTEGER NOT NULL DEFAULT 0,
                    duree_s INTEGER NOT NULL DEFAULT 0,
                    vu INTEGER NOT NULL DEFAULT 0 CHECK (vu IN (0, 1)),
                    maj_le INTEGER NOT NULL,
                    PRIMARY KEY (source, vod_id)
                 );
                 CREATE TABLE film_favori (
                    source INTEGER NOT NULL REFERENCES source(id) ON DELETE CASCADE,
                    vod_id INTEGER NOT NULL,
                    ajoute_le INTEGER NOT NULL,
                    PRIMARY KEY (source, vod_id)
                 );
                 PRAGMA user_version = 24; COMMIT;",
            )?;
        }
        if version < 25 {
            // Titre plié pour la recherche des films.
            cnx.execute_batch("BEGIN; ALTER TABLE film ADD COLUMN cle TEXT NOT NULL DEFAULT ''; PRAGMA user_version = 25; COMMIT;")?;
        }
        if version < 26 {
            // Genre officiel et plateforme des films (tuiles), lus chez le fournisseur.
            cnx.execute_batch("BEGIN; ALTER TABLE film ADD COLUMN genre TEXT; ALTER TABLE film ADD COLUMN plateforme TEXT; PRAGMA user_version = 26; COMMIT;")?;
        }
        if version < 27 {
            // Versions d'un même film réunies (`versions_films.rs`) ; TMDB lu dans la fiche et
            // qualité mesurée à la lecture, gardés aux actualisations.
            cnx.execute_batch(
                "BEGIN; ALTER TABLE film ADD COLUMN groupe TEXT NOT NULL DEFAULT '';
                 ALTER TABLE film ADD COLUMN langue TEXT; ALTER TABLE film ADD COLUMN qualite TEXT;
                 ALTER TABLE film ADD COLUMN tmdb INTEGER;
                 ALTER TABLE film ADD COLUMN principal INTEGER NOT NULL DEFAULT 1;
                 ALTER TABLE film ADD COLUMN versions INTEGER NOT NULL DEFAULT 1;
                 CREATE INDEX film_groupe ON film(groupe); CREATE INDEX film_tmdb_i ON film(tmdb);
                 CREATE TABLE film_tmdb (source INTEGER NOT NULL, vod_id INTEGER NOT NULL, tmdb INTEGER NOT NULL, PRIMARY KEY (source, vod_id));
                 CREATE INDEX film_tmdb_t ON film_tmdb(tmdb);
                 CREATE TABLE film_qualite (source INTEGER NOT NULL, vod_id INTEGER NOT NULL, hauteur INTEGER NOT NULL, PRIMARY KEY (source, vod_id));
                 PRAGMA user_version = 27; COMMIT;",
            )?;
        }
        if version < 28 {
            // Notes IMDb (fichier public, usage non commercial), recopiées chaque semaine.
            cnx.execute_batch("BEGIN; CREATE TABLE imdb_note (id INTEGER PRIMARY KEY, note REAL NOT NULL, votes INTEGER NOT NULL); PRAGMA user_version = 28; COMMIT;")?;
        }
        if version < 29 {
            // Films reconnus sur TMDB, par groupe (`reconnaissance_films.rs`) ; `tmdb` vide : cherché, pas trouvé.
            // Données recalculables : hors sauvegarde.
            cnx.execute_batch(
                "BEGIN; CREATE TABLE film_reconnu (groupe TEXT PRIMARY KEY, tmdb INTEGER, titre TEXT, cle TEXT, essai INTEGER NOT NULL);
                 CREATE INDEX film_reconnu_t ON film_reconnu(tmdb); PRAGMA user_version = 29; COMMIT;",
            )?;
        }
        if version < 30 {
            // Réponses TMDB gardées une semaine (`notes_films.rs`) : recalculables, hors sauvegarde.
            cnx.execute_batch("BEGIN; CREATE TABLE tmdb_reserve (cle TEXT PRIMARY KEY, json TEXT NOT NULL, maj INTEGER NOT NULL); PRAGMA user_version = 30; COMMIT;")?;
        }
        if version < 31 {
            // Films de chaque plateforme selon TMDB/JustWatch (`plateformes_films.rs`), recopiés chaque semaine.
            cnx.execute_batch(
                "BEGIN; CREATE TABLE tmdb_plateforme (tmdb INTEGER NOT NULL, plateforme TEXT NOT NULL, PRIMARY KEY (tmdb, plateforme));
                 PRAGMA user_version = 31; COMMIT;",
            )?;
        }
        if version < 32 {
            // Rangement selon TMDB : genre TMDB des films reconnus,
            // et films de la liste hebdomadaire des plateformes, pour les reconnaître sans requête.
            cnx.execute_batch(
                "BEGIN; ALTER TABLE film_reconnu ADD COLUMN genre TEXT;
                 CREATE TABLE tmdb_catalogue (groupe TEXT NOT NULL, tmdb INTEGER NOT NULL, titre TEXT NOT NULL, genre TEXT,
                    PRIMARY KEY (groupe, tmdb));
                 PRAGMA user_version = 32; COMMIT;",
            )?;
        }
        if version < 33 {
            // Rayon à plusieurs langues (« IN », « SC ») gardé pour que TMDB tranche à l'ouverture de la fiche.
            cnx.execute_batch("BEGIN; ALTER TABLE film ADD COLUMN region TEXT; PRAGMA user_version = 33; COMMIT;")?;
        }
        if version < 34 {
            // Langues des pistes audio lues pendant la lecture (« FR+EN ») : langue vérifiée de la version.
            cnx.execute_batch(
                "BEGIN; CREATE TABLE film_audio (source INTEGER NOT NULL, vod_id INTEGER NOT NULL, langues TEXT NOT NULL,
                    PRIMARY KEY (source, vod_id)); PRAGMA user_version = 34; COMMIT;",
            )?;
        }
        if version < 35 {
            // Langues et titres des films relus autrement : seuls les noms d'origine,
            // non gardés, permettent de les recalculer. Les sources seront donc actualisées au lancement.
            cnx.execute_batch("BEGIN; UPDATE source SET derniere_actualisation = NULL; PRAGMA user_version = 35; COMMIT;")?;
        }
        if version < 36 {
            // Adresse de l'affiche TMDB (texte seul, l'image n'est jamais gardée) : remplace celle du
            // fournisseur, souvent absente ou étrangère.
            cnx.execute_batch(
                "BEGIN; ALTER TABLE film_reconnu ADD COLUMN affiche TEXT; ALTER TABLE tmdb_catalogue ADD COLUMN affiche TEXT;
                 PRAGMA user_version = 36; COMMIT;",
            )?;
        }
        if version < 37 {
            // Page d'une plateforme : rang de popularité TMDB dans la plateforme, note et nombre de
            // votes. Liste des plateformes refaite au prochain lancement (réglage des logos effacé).
            cnx.execute_batch(
                "BEGIN; ALTER TABLE tmdb_plateforme ADD COLUMN rang INTEGER; ALTER TABLE tmdb_plateforme ADD COLUMN note REAL;
                 ALTER TABLE tmdb_plateforme ADD COLUMN votes INTEGER; DELETE FROM reglage WHERE cle = 'plateformes_logos';
                 PRAGMA user_version = 37; COMMIT;",
            )?;
        }
        if version < 38 {
            // Séries : liste du fournisseur, reconnaissance TMDB et épisodes des fiches
            // ouvertes (recalculables) ; suivi par identité de série (« tmdb:1396 », sinon « TITRE|ANNÉE »),
            // indépendant des numéros du fournisseur, et seul à entrer dans la sauvegarde.
            cnx.execute_batch(
                "BEGIN; CREATE TABLE serie (
                    source INTEGER NOT NULL REFERENCES source(id) ON DELETE CASCADE,
                    series_id INTEGER NOT NULL,
                    titre TEXT NOT NULL, cle TEXT NOT NULL, groupe TEXT NOT NULL,
                    categorie TEXT, genre TEXT, affiche TEXT, note REAL, annee INTEGER, modifiee_le INTEGER,
                    langue TEXT, qualite TEXT, acteurs TEXT,
                    tmdb INTEGER, resume TEXT, fiche_le INTEGER,
                    principal INTEGER NOT NULL DEFAULT 1, versions INTEGER NOT NULL DEFAULT 1,
                    PRIMARY KEY (source, series_id)
                 );
                 CREATE INDEX serie_groupe ON serie(groupe); CREATE INDEX serie_tmdb ON serie(tmdb);
                 CREATE TABLE serie_reconnue (groupe TEXT PRIMARY KEY, tmdb INTEGER, titre TEXT, cle TEXT, genre TEXT, affiche TEXT, essai INTEGER NOT NULL);
                 CREATE INDEX serie_reconnue_t ON serie_reconnue(tmdb);
                 CREATE TABLE serie_episode (
                    source INTEGER NOT NULL, series_id INTEGER NOT NULL, saison INTEGER NOT NULL, numero INTEGER NOT NULL,
                    episode_id INTEGER NOT NULL, titre TEXT, resume TEXT, image TEXT, extension TEXT, duree_s INTEGER,
                    hauteur INTEGER, langue TEXT, diffuse_le TEXT, ajoute_le INTEGER,
                    PRIMARY KEY (source, series_id, saison, numero),
                    FOREIGN KEY (source, series_id) REFERENCES serie(source, series_id) ON DELETE CASCADE
                 );
                 CREATE TABLE episode_suivi (
                    serie TEXT NOT NULL, saison INTEGER NOT NULL, numero INTEGER NOT NULL,
                    position_s INTEGER NOT NULL DEFAULT 0, duree_s INTEGER NOT NULL DEFAULT 0,
                    vu INTEGER NOT NULL DEFAULT 0 CHECK (vu IN (0, 1)), maj_le INTEGER NOT NULL,
                    PRIMARY KEY (serie, saison, numero)
                 );
                 CREATE TABLE serie_suivi (serie TEXT PRIMARY KEY, favori_le INTEGER, retiree_le INTEGER, source INTEGER, series_id INTEGER);
                 CREATE TABLE tmdb_plateforme_serie (tmdb INTEGER NOT NULL, plateforme TEXT NOT NULL, rang INTEGER, note REAL, votes INTEGER, PRIMARY KEY (tmdb, plateforme));
                 CREATE TABLE tmdb_catalogue_serie (groupe TEXT NOT NULL, tmdb INTEGER NOT NULL, titre TEXT NOT NULL, genre TEXT, affiche TEXT, PRIMARY KEY (groupe, tmdb));
                 PRAGMA user_version = 38; COMMIT;",
            )?;
        }
        if version < 39 {
            // Épisode arrivé après la première lecture de la fiche ; absent : déjà là.
            cnx.execute_batch("BEGIN; ALTER TABLE serie_episode ADD COLUMN apparu_le INTEGER; PRAGMA user_version = 39; COMMIT;")?;
        }
        if version < 40 {
            // SQLite redonne le numéro d'une source supprimée : sans ce ménage, la suivante héritait des
            // qualités, langues et numéros TMDB de films qui ne sont pas les siens.
            // Les autres tables ont une clé étrangère. Le favori d'une série survit à la source.
            cnx.execute_batch(
                "BEGIN;
                 DELETE FROM film_tmdb WHERE source NOT IN (SELECT id FROM source);
                 DELETE FROM film_qualite WHERE source NOT IN (SELECT id FROM source);
                 DELETE FROM film_audio WHERE source NOT IN (SELECT id FROM source);
                 UPDATE serie_suivi SET source = NULL, series_id = NULL WHERE source NOT IN (SELECT id FROM source);
                 CREATE TRIGGER source_supprimee AFTER DELETE ON source BEGIN
                    DELETE FROM film_tmdb WHERE source = OLD.id;
                    DELETE FROM film_qualite WHERE source = OLD.id;
                    DELETE FROM film_audio WHERE source = OLD.id;
                    UPDATE serie_suivi SET source = NULL, series_id = NULL WHERE source = OLD.id;
                 END;
                 PRAGMA user_version = 40; COMMIT;",
            )?;
        }
        if version < 41 {
            // Noms de séries mieux nettoyés et recherche TMDB élargie : listes relues et séries
            // recherchées de nouveau, sauf celles dont le numéro vient d'une fiche ou porte un suivi.
            cnx.execute_batch(
                "BEGIN; UPDATE source SET derniere_actualisation = NULL WHERE type = 'xtream';
                 DELETE FROM serie_reconnue WHERE tmdb IS NULL
                    OR (NOT EXISTS (SELECT 1 FROM serie e WHERE e.tmdb = serie_reconnue.tmdb)
                        AND 'tmdb:' || tmdb NOT IN (SELECT serie FROM episode_suivi UNION SELECT serie FROM serie_suivi));
                 PRAGMA user_version = 41; COMMIT;",
            )?;
        }
        if version < 42 {
            // Le guide ne prend plus la place d'une lecture : l'ancien « non » était le défaut.
            cnx.execute_batch("BEGIN; UPDATE source SET guide_parallele = 1; PRAGMA user_version = 42; COMMIT;")?;
        }
        if version < 43 {
            // Pays de la liste quand ce n'est pas celui de la chaîne (« BE| FRANCE 2 ») : elle s'affiche dans les deux (`pays.rs`).
            let deja: bool = cnx.query_row("SELECT EXISTS (SELECT 1 FROM pragma_table_info('variante') WHERE name = 'pays')", [], |r| r.get(0))?;
            let ajout = if deja { "" } else { "ALTER TABLE variante ADD COLUMN pays TEXT;" };
            cnx.execute_batch(&format!("BEGIN; {ajout} PRAGMA user_version = 43; COMMIT;"))?;
        }
        if version < 44 {
            // Noms et ordre des bouquets, pour la page Chaînes ; le dictionnaire est rechargé pour les remplir.
            cnx.execute_batch(
                "BEGIN;
                 CREATE TABLE IF NOT EXISTS bouquet (origine TEXT NOT NULL, id TEXT NOT NULL, nom TEXT NOT NULL, rang INTEGER NOT NULL, PRIMARY KEY (origine, id));
                 DELETE FROM reglage WHERE cle = 'dictionnaire_empreinte';
                 PRAGMA user_version = 44; COMMIT;",
            )?;
        }
        let mut base = Base { cnx, cles_locales: Default::default(), adresses_web: Default::default() };
        crate::dictionnaire::installer_dictionnaire(&mut base).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        Ok(base)
    }

    pub fn reglage(&self, cle: &str) -> Result<Option<String>> {
        let lu = self
            .cnx
            .query_row("SELECT valeur FROM reglage WHERE cle = ?1", [cle], |r| r.get(0))
            .optional()?;
        Ok(lu.or_else(|| {
            REGLAGES_PAR_DEFAUT.iter().find(|(c, _)| *c == cle).map(|(_, v)| v.to_string())
        }))
    }

    pub fn definir_reglage(&self, cle: &str, valeur: &str) -> Result<()> {
        self.cnx.execute(
            "INSERT INTO reglage (cle, valeur) VALUES (?1, ?2)
             ON CONFLICT (cle) DO UPDATE SET valeur = excluded.valeur",
            params![cle, valeur],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables(base: &Base) -> Vec<String> {
        let mut req = base
            .cnx
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap();
        req.query_map([], |r| r.get(0)).unwrap().map(|t| t.unwrap()).collect()
    }

    #[test]
    fn les_tables_existent() {
        let base = Base::en_memoire().unwrap();
        assert_eq!(
            tables(&base),
            ["alias", "bouquet", "chaine", "correction", "epg_canal", "epg_lien", "epg_source", "episode_suivi", "favori", "film", "film_audio", "film_favori", "film_qualite", "film_reconnu", "film_suivi", "film_tmdb", "imdb_note", "lecture_bilan", "mesure", "preference", "programme", "reglage", "serie", "serie_episode", "serie_reconnue", "serie_suivi", "source", "tmdb_catalogue", "tmdb_catalogue_serie", "tmdb_plateforme", "tmdb_plateforme_serie", "tmdb_reserve", "variante"]
        );
    }

    #[test]
    fn migration_v6_cree_les_tables_du_guide() {
        let base = Base::en_memoire().unwrap();
        base.cnx.execute("INSERT INTO epg_source (type, adresse_masquee) VALUES ('externe', 'http://g/{utilisateur}')", []).unwrap();
        base.cnx
            .execute("INSERT INTO programme (epg_source, identifiant, debut, fin, titre) VALUES (1, 'TF1.fr', 10, 20, 'JT')", [])
            .unwrap();
        // Même programme deux fois : refusé (clé unique), pour ne jamais créer de doublon.
        assert!(base
            .cnx
            .execute("INSERT INTO programme (epg_source, identifiant, debut, fin, titre) VALUES (1, 'TF1.fr', 10, 20, 'JT')", [])
            .is_err());
        assert_eq!(base.reglage("epg_fenetre_jours").unwrap().as_deref(), Some("7"));
        assert_eq!(base.reglage("epg_actualisation_heures").unwrap().as_deref(), Some("24"));
    }

    /// Liste des chaînes : chercher les éditions d'une chaîne passe par un index, sinon chaque
    /// ligne relit les 9 000 chaînes du dictionnaire (1,8 s pour une base vide, constaté le 2026-12-12).
    #[test]
    fn editions_trouvees_par_index() {
        let base = Base::en_memoire().unwrap();
        let plan: Vec<String> = base
            .cnx
            .prepare("EXPLAIN QUERY PLAN SELECT 1 FROM chaine e WHERE e.parent = 'France3.fr'")
            .unwrap()
            .query_map([], |r| r.get(3))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(plan.iter().any(|l| l.contains("chaine_parent")), "{plan:?}");
    }

    #[test]
    fn rouvrir_une_base_ne_change_rien() {
        let dossier = std::env::temp_dir().join(format!("teloche-base-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let chemin = dossier.join("essai.sqlite");
        let _ = std::fs::remove_file(&chemin);
        Base::ouvrir(&chemin).unwrap().definir_reglage("x", "1").unwrap();
        let base = Base::ouvrir(&chemin).unwrap();
        let version: i64 = base.cnx.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(version, 44);
        assert_eq!(base.reglage("x").unwrap().as_deref(), Some("1"));
        std::fs::remove_dir_all(dossier).unwrap();
    }

    #[test]
    fn reglage_par_defaut_puis_modifie() {
        let base = Base::en_memoire().unwrap();
        assert_eq!(base.reglage("absences_avant_retrait").unwrap().as_deref(), Some("3"));
        base.definir_reglage("absences_avant_retrait", "5").unwrap();
        assert_eq!(base.reglage("absences_avant_retrait").unwrap().as_deref(), Some("5"));
        assert_eq!(base.reglage("inconnu").unwrap(), None);
    }
}
