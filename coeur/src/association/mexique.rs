// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Listes mexicaines : la même chaîne nationale est répétée ville par ville, selon le câble.
use super::{Decision, Pays, Regles, Statut};
use crate::nettoyage::{Cle, cle};

/// « (MX) (IZ) CANAL 5 (Tampico) », « VIP: CANAL 6 DELAY -1HR (MATAMOROS) » → la fiche nationale.
/// La ville n'est retirée que si le reste est le nom exact d'une fiche mexicaine.
pub(super) fn par_ville(nom: &str, groupe: Option<&str>, regles: &Regles, mx: &Pays, us: Option<&Pays>) -> Option<Decision> {
    let nom = nom.trim();
    let mexicain = nom.starts_with("(MX)") || nom.starts_with("MXC|") || groupe.is_some_and(|g| {
        g.split(|c: char| !c.is_alphanumeric()).any(|m| ["MX", "MEX", "MEXICO", "MEXICAN"].iter().any(|x| m.eq_ignore_ascii_case(x)))
    });
    if !mexicain {
        return None;
    }
    let mut s = nom;
    for prefixe in ["(MX)", "MXC|", "MX:", "MX|", "MX┃", "VIP:", "(IZ)", "(DSH)"] {
        s = s.strip_prefix(prefixe).unwrap_or(s).trim_start();
    }
    let mut ville = "";
    if let Some((debut, v)) = s.strip_suffix(')').and_then(|t| t.rsplit_once('(')) {
        s = debut.trim_end();
        ville = v;
    }
    for coupe in [" DELAY", " OPC ", " OPC."] {
        s = s.find(coupe).map_or(s, |i| &s[..i]);
    }
    // Rayon ajouté après le nom (« ANIMAL PLANET CULTURAL »).
    let court = [" CULTURAL", " INFANTIL"].iter().find_map(|r| s.strip_suffix(" HD").unwrap_or(s).strip_suffix(r));
    s = court.unwrap_or(s);
    // La station de la ville d'abord (« CANAL 6 (TAMPICO) » est Multimedios Tampico), puis la fiche nationale.
    if !ville.is_empty() && let Cle::Nom(k) = cle(&format!("{s} {ville}"), regles)
        && let Some((id, statut)) = mx.noms.get(&k)
    {
        return Some(Decision { chaine: Some(id.clone()), statut: *statut, score: 1.0 });
    }
    if s == nom {
        return None;
    }
    let Cle::Nom(k) = cle(s, regles) else { return None };
    // Le câble mexicain reprend les stations américaines de la frontière (« CBS 8 de San Diego (Tijuana) »).
    let frontiere = || us.filter(|_| !ville.is_empty() && k.len() >= 4)?.noms.get(&k).filter(|(_, statut)| *statut == Statut::Auto);
    let (id, statut) = mx.noms.get(&k).or_else(frontiere)?;
    Some(Decision { chaine: Some(id.clone()), statut: *statut, score: 1.0 })
}
