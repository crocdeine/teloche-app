// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Avancement d'une actualisation de source (une actualisation a duré
//! 7 minutes sans rien montrer). L'application le relit deux fois par seconde.

use crate::api::Coeur;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Avancement {
    /// « Téléchargement des chaînes », « Association aux chaînes connues »…
    pub etape: String,
    /// Étape en cours, à partir de 1, sur `total`.
    pub numero: u32,
    pub total: u32,
    /// Octets reçus pendant une étape de téléchargement, sinon 0.
    pub octets: u64,
}

/// Mise à jour des guides TV : ils passent un par un, `avancement` les compte tous ensemble.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AvancementGuide {
    /// Guide en cours ; `None` pendant le rattachement final aux chaînes.
    pub guide: Option<i64>,
    pub avancement: Avancement,
}

/// Rang du rattachement final dans le suivi des guides : aucun guide n'a ce numéro.
pub(crate) const RATTACHEMENT: i64 = 0;

pub(crate) type Avancements = Arc<Mutex<HashMap<i64, Avancement>>>;

/// Note les étapes d'une source ; l'entrée disparaît quand le suivi est lâché (fin ou erreur).
#[derive(Clone)]
pub(crate) struct Suivi {
    tous: Avancements,
    source: i64,
    total: u32,
}

impl Suivi {
    pub(crate) fn nouveau(tous: &Avancements, source: i64, total: u32) -> Suivi {
        Suivi { tous: tous.clone(), source, total }
    }

    pub(crate) fn etape(&self, numero: u32, etape: &str) {
        let a = Avancement { etape: etape.into(), numero, total: self.total, octets: 0 };
        self.tous.lock().unwrap().insert(self.source, a);
    }

    pub(crate) fn octets(&self, octets: u64) {
        if let Some(a) = self.tous.lock().unwrap().get_mut(&self.source) {
            a.octets = octets;
        }
    }

    pub(crate) fn fin(&self) {
        self.tous.lock().unwrap().remove(&self.source);
    }
}

#[uniffi::export]
impl Coeur {
    /// Où en est l'actualisation de la source ; `None` si aucune n'est en cours.
    pub fn avancement_source(&self, source: i64) -> Option<Avancement> {
        self.avancements.lock().unwrap().get(&source).cloned()
    }

    /// Où en est la mise à jour des guides TV ; `None` si aucune n'est en cours.
    pub fn avancement_guides(&self) -> Option<AvancementGuide> {
        let tous = self.avancements_guides.lock().unwrap();
        tous.iter().next().map(|(&g, a)| AvancementGuide { guide: (g != RATTACHEMENT).then_some(g), avancement: a.clone() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etapes_puis_octets_puis_fin() {
        let tous = Avancements::default();
        let s = Suivi::nouveau(&tous, 3, 7);
        s.etape(3, "Téléchargement des chaînes");
        s.octets(9_000_000);
        assert_eq!(tous.lock().unwrap()[&3], Avancement { etape: "Téléchargement des chaînes".into(), numero: 3, total: 7, octets: 9_000_000 });
        s.etape(4, "Lecture des chaînes");
        assert_eq!(tous.lock().unwrap()[&3].octets, 0, "une nouvelle étape repart de zéro");
        s.fin();
        assert!(tous.lock().unwrap().is_empty());
    }
}
