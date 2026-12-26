// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Listes américaines : dernier recours quand le nom complet n'est la clé d'aucune fiche.
//! On retire les étiquettes de plateforme, de rayon et de langue, puis on exige un nom exact.
use std::collections::HashMap;

use super::{Associateur, Decision, Pays, Statut, groupe_americain, sport_us, stations};
use crate::nettoyage::{Cle, cle};

/// Étiquettes de tête, retirées tant qu'il y en a. Celles d'un autre pays sont dans `ETRANGERS`.
const TETES: &[&str] = &[
    "US-P|", "US|", "US:", "US-", "US ▎", "US ★", "US ", "USA┃", "USA |", "USA|", "USA -", "USA:", "|USA|", "|US|", "(US)", "AT&T:", "RK:", "TUBI:",
    "LATINO -", "LAT -", "LAT ★", "LAT:", "(UHD TEST)", "(RK)", "(PX)", "(TB)", "(TUBI)", "(SP2)", "(TO)", "(LC)",
    "(LATIN)", "LATIN ", "ASIAN ", "OHL :", "-", ":",
];

/// Codes de pays ou de langue : le nom ne peut plus désigner une chaîne américaine homonyme.
const ETRANGERS: &[&str] = &[
    "AR", "IN", "ES", "FR", "IT", "PT", "DE", "PL", "RU", "GR", "UA", "CN", "PH", "HT", "DO", "CA", "CH", "BR", "TR",
    "URDU", "HINDI", "TAMIL", "TELUGU", "PUNJABI", "CARIB", "COL",
];

/// Mentions de fin entre parenthèses ou crochets, sans rapport avec la chaîne.
const FINS: &[&str] = &[
    "PRIME", "TUBI", "ROKU", "PLEAX", "USA", "US", "TEAM", "NFL", "FAST", "POLISH", "RAKUTEN", "ARG", "ESP", "BR", "MX",
    "PC", "EAST", "WEST",
];

/// Mentions techniques de fin, hors parenthèses.
const QUALITES: &[&str] = &["ᴿᴬᵂ", "ᴴᴰ", "ᵁᴴᴰ", "ᵛᶦᵖ", "ⓧ", "◉", " RAW", " HD", " FHD"];

/// Le nom sans ses étiquettes, et s'il porte celle d'un autre pays.
fn depouiller(nom: &str) -> (&str, bool) {
    let tete = |s: &str, p: &str| s.get(..p.len()).is_some_and(|d| d.eq_ignore_ascii_case(p));
    let mut s = nom.trim();
    let mut etranger = false;
    loop {
        if let Some(p) = TETES.iter().find(|p| tete(s, p)) {
            s = s[p.len()..].trim_start();
            continue;
        }
        // « (Urdu) », « AR (TO) », « HT - », « Carib ».
        let nu = s.strip_prefix('(').unwrap_or(s);
        let code = ETRANGERS.iter().find(|c| tete(nu, c)
            && if nu.len() < s.len() { nu[c.len()..].starts_with(')') }
               else { nu[c.len()..].starts_with(" (TO)") || nu[c.len()..].starts_with(" - ")
                   || matches!(**c, "CARIB" | "COL") && nu[c.len()..].starts_with(' ') });
        let Some(c) = code else { break };
        s = nu[c.len()..].trim_start_matches([')', ' ', '-']);
        etranger = true;
    }
    loop {
        if let Some(b) = QUALITES.iter().find_map(|q| s.strip_suffix(q)) {
            s = b.trim_end();
            continue;
        }
        let base = s.strip_suffix([')', ']']).and_then(|t| t.rfind(['(', '[']).map(|i| (&t[..i], &t[i + 1..])));
        match base {
            Some((debut, tag)) if !debut.trim().is_empty() && (FINS.iter().any(|f| tag.eq_ignore_ascii_case(f))
                || tag.len() == 1 && tag.bytes().all(|c| c.is_ascii_uppercase() && !matches!(c, b'E' | b'W'))
                || nom.contains("OHL :")) => s = debut.trim_end(),
            _ => return (s, etranger),
        }
    }
}

/// Services à canaux numérotés d'un autre pays, dans un groupe américain qui les nomme.
fn numerote(nom: &str, groupe: &str, a: &Associateur) -> Option<Decision> {
    let canal = nom.split([':', '|']).map(str::trim).find(|s| !matches!(*s, "" | "US" | "USA"))?;
    let Cle::Nom(k) = cle(canal, &a.sans_refus) else { return None };
    let service = k.trim_end_matches(|c: char| c.is_ascii_digit());
    let numero = k[service.len()..].parse::<u32>().ok()?;
    let g = groupe.to_ascii_uppercase();
    let (pays, prefixe) = match service {
        "CBC" if g.contains("CBC SPORTS") => ("CA", "CBCSports"),
        "CLUBBER" if g.contains("CLUBBER") => ("IE", "Clubber"),
        "AFLTV" if g.contains("AFL") => ("AU", "AFLTV"),
        "SUPERLEAGUEPLUS" if g.contains("SUPER LEAGUE") => ("UK", "SuperLeaguePlus"),
        _ => return None,
    };
    let id = a.autres.get(pays)?.ids.get(&format!("{prefixe}{numero}.{pays}").to_lowercase())?;
    Some(Decision { chaine: Some(id.clone()), statut: Statut::Auto, score: 1.0 })
}

/// Clé → chaîne étrangère confirmée. Une clé partagée par deux d'entre elles ne vaut rien (Euronews).
pub(super) fn index(autres: &HashMap<String, Pays>, france: &HashMap<String, (String, Statut)>) -> HashMap<String, String> {
    let mut trouvees: HashMap<String, Option<String>> = HashMap::new();
    let toutes = autres.values().flat_map(|p| p.noms.iter()).chain(france.iter());
    for (k, (id, statut)) in toutes {
        if *statut == Statut::Auto && CONFIRMEES.contains(&id.as_str()) {
            trouvees.entry(k.clone()).and_modify(|v| if v.as_ref() != Some(id) { *v = None }).or_insert_with(|| Some(id.clone()));
        }
    }
    trouvees.into_iter().filter_map(|(k, id)| Some((k, id?))).collect()
}

/// À n'appeler que si rien d'autre n'a reconnu la ligne.
pub(super) fn repli(nom: &str, groupe: Option<&str>, a: &Associateur) -> Option<Decision> {
    let groupe = groupe.filter(|g| groupe_americain(g))?;
    let us = a.autres.get("US")?;
    if let Some(d) = numerote(nom, groupe, a) {
        return Some(d);
    }
    // « Disney+ USA 10 » dans un groupe de séries : refus voulu de `sport_us`, à respecter.
    if sport_us(nom, Some(groupe), &a.sans_refus, us).is_some_and(|d| d.chaine.is_none()) {
        return None;
    }
    // « AUSTIN| UNIMÁS 31 KTFO-CD [TX] » : la ville en tête, l'indicatif et le réseau concordent.
    if let Some(id) = stations::par_etat(&format!("US {nom}"), us) {
        return Some(Decision { chaine: Some(id), statut: Statut::Auto, score: 1.0 });
    }
    if let Some(id) = stations::par_reseau(nom, us) {
        return Some(Decision { chaine: Some(id), statut: Statut::Auto, score: 1.0 });
    }
    let (reste, etranger) = depouiller(nom);
    let Cle::Nom(k) = cle(reste, &a.sans_refus) else { return None };
    // « HI (D) » est l'État d'Hawaï, pas H&I : deux lettres ne prouvent rien.
    if k.len() < 3 {
        return None;
    }
    if !etranger && let Some((id, statut)) = us.noms.get(&k) {
        // Une station locale passe toujours par le contrôle du réseau.
        return Some(stations::verifier(nom, us, id, *statut)).filter(|d| d.chaine.is_some());
    }
    a.confirmees_us.get(&k).map(|id| Decision { chaine: Some(id.clone()), statut: Statut::Auto, score: 1.0 })
}

/// Chaînes d'autres pays vues dans des listes américaines, identité vérifiée une à une (lot 3).
const CONFIRMEES: &[&str] = &[
    // Chaînes américaines rangées sous une étiquette d'un autre pays (Haïti, Canada, Asie).
    "AfroVibesTV.us", "KajouTV.us", "TeleLouange.us", "TheAfricaChannel.us", "PowderTV.us", "RealCrimeUncovered.us",
    "TVAsia.us", "PhoenixNorthAmericaChineseChannel.us",
    // Chaînes étrangères.
    "FreshMovies.ca", "TWNElements.ca", "CBCNewsExplore.ca",
    "24h.es", "ADN40.mx", "AHLTVCalgaryWranglers.ca", "AHLTVChicagoWolves.ca", "AHLTVClevelandMonsters.ca",
    "AHLTVColoradoEagles.ca", "AHLTVGrandRapidsGriffins.ca", "AHLTVHartfordWolfPack.ca",
    "AHLTVHendersonSilverKnights.ca", "AHLTVHersheyBears.ca", "AHLTVIowaWild.ca", "AHLTVLavalRocket.ca",
    "AHLTVLehighValleyPhantoms.ca", "AHLTVManitobaMoose.ca", "AHLTVOntarioReign.ca", "AHLTVProvidenceBruins.ca",
    "AHLTVRochesterAmericans.ca", "AHLTVRockfordIceHogs.ca", "AHLTVSanDiegoGulls.ca", "AHLTVSanJoseBarracuda.ca",
    "AHLTVSyracuseCrunch.ca", "AHLTVTexasStars.ca", "AHLTVTorontoMarlies.ca", "AHLTVTucsonRoadrunners.ca",
    "AHLTVUticaComets.ca", "AHLTVWilkesBarreScrantonPenguins.ca", "ARYDigital.pk", "ARYNews.pk", "ARYQtv.pk",
    "Aastha.in", "AasthaBhajan.in", "AdultSwimCanada.ca", "AghaniAghani.ar", "AlArabiya.ar", "AlArabiyaBusiness.ar",
    "AlAraby.ar", "AlAraby2.ar", "AlEkhbariya.ar", "AlHadath.ar", "AlJadeed.ar", "AlJazeera.ar", "AlMajdQuran.ar",
    "AlMamlaka.ar", "AlMashhad.ar", "AsharqNews.ar", "Asianet.in", "Atreseries.es", "B4UMusic.in", "BBCArabic.ar",
    "BBCNews.uk", "BFMTV.fr", "BabyTV.lat", "Bandamax.mx", "BenficaTV.pt", "CBCNewsNetwork.ca",
    "CHLTVBarrieColts.ca", "CHLTVBramptonSteelheads.ca", "CHLTVBrantfordBulldogs.ca", "CHLTVCapeBretonEagles.ca",
    "CHLTVCharlottetownIslanders.ca", "CHLTVChicoutimiSagueneens.ca", "CHLTVDrummondvilleVoltigeurs.ca",
    "CHLTVErieOtters.ca", "CHLTVFlintFirebirds.ca", "CHLTVGatineauOlympiques.ca", "CHLTVGuelphStorm.ca",
    "CHLTVHalifaxMooseheads.ca", "CHLTVKingstonFrontenacs.ca", "CHLTVKitchenerRangers.ca", "CHLTVLondonKnights.ca",
    "CHLTVMonctonWildcats.ca", "CHLTVNiagaraIceDogs.ca", "CHLTVNorthBayBattalion.ca", "CHLTVOshawaGenerals.ca",
    "CHLTVOttawa67s.ca", "CHLTVOwenSoundAttack.ca", "CHLTVPeterboroughPetes.ca", "CHLTVQuebecRemparts.ca",
    "CHLTVRimouskiOceanic.ca", "CHLTVRouynNorandaHuskies.ca", "CHLTVSaginawSpirit.ca", "CHLTVSaintJohnSeaDogs.ca",
    "CHLTVSarniaSting.ca", "CHLTVShawiniganCataractes.ca", "CHLTVSherbrookePhoenix.ca", "CHLTVSooGreyhounds.ca",
    "CHLTVSudburyWolves.ca", "CHLTVValdOrForeurs.ca", "CHLTVVictoriavilleTigres.ca", "CHLTVWindsorSpitfires.ca",
    "CNC3.car", "CTSport.cz", "CTVNewsChannel.ca", "CablenetSports1.cy", "CablenetSports2.cy", "CanalOnce.mx",
    "CanalSur.es", "CanalUno.co", "Caracol.co", "Caracol2.co", "CaracolInternacional.co", "CinemaDinamita.lat",
    "Clan.es", "ClaroSports.lat", "ClaroSports2.lat", "Combate.br", "CytavisionSports2.cy", "CytavisionSports3.cy",
    "CytavisionSports4.cy", "CytavisionSports5.cy", "CytavisionSports6.cy", "CytavisionSports7.cy", "DAZNF1.es",
    "DAZNLaLiga.es", "DAZNRise.de", "DMC.ar", "DMCDrama.ar", "Dangal.in", "DePelicula.mx", "DePeliculaPlus.mx",
    "DeporTV.arg", "DirecTVSports.lat", "DirecTVSports2.lat", "DiscoPoloMusic.pl", "DiscoverPakistan.pk",
    "DisneyChannel.dk", "DubaiTV.ar", "DunyaNews.pk", "ESPN4.br", "ESPNExtra.mx", "ESPNPremium.arg", "ElGourmet.lat",
    "Esport3.es", "EspresoTV.ua", "Euronews.de", "Euronews.fr", "Euronews.pt", "Euronews.uk", "EuronewsGreek.gr",
    "EuronewsItaliano.it", "ExpressNews.pk", "FashionTV.fr", "FlowSports.car", "FoodFood.in", "ForoTV.mx",
    "FoxSportsRacing.ca", "France24.fr", "France24English.uk", "GMANewsTV.ph", "GMAPinoyTV.ph", "GameTV.ca",
    "GeoKahani.pk", "GeoNews.pk", "GeoTV.pk", "Globo.br", "GolPlay.es", "Gulli.ru", "Gusto.ca", "HolaTV.lat",
    "HollywoodSuite00s.ca", "HorseandCountry.uk", "HumMasala.pk", "HumNews.pk", "HumSitaray.pk", "HumTV.pk",
    "IndiaTV.in", "IshtarTV.ar", "JordanTV.ar", "LBC.ar", "La1.es", "La2.es", "La7.it", "Ligue1Plus1.fr",
    "M6International.fr", "MBC1.ar", "MBC2.ar", "MBC3.ar", "MBC4.ar", "MBC5.ar", "MBCAction.ar", "MBCBollywood.ar",
    "MBCDrama.ar", "MBCDramaPlus.ar", "MBCMasr.ar", "MBCMasr2.ar", "MBCMax.ar", "MBCPersia.ar", "MPlusDeportes.es",
    "MPlusGolf.es", "MPlusVamos.es", "MTVLebanon.lb", "MasChic.lat", "MilenioTV.mx", "MirrorNow.in",
    "MotorvisionTV.de", "Multimedios.cr", "Multimedios.mx", "NBN.lb", "NDTV24x7.in", "NDTVIndia.in", "NTN24.co",
    "Neox.es", "Noursat.ar", "Nova.es", "NutaTV.pl", "PTCPunjabi.in", "PXSports.mx", "PadrePioTV.it",
    "PalestineNews.ar", "PalestineTV.ar", "PanoramaDrama.ar", "Pasiones.lat", "PinkFamily.exyu", "PolsatNews.pl",
    "PowerTV.pl", "Premiere2.br", "Premiere3.br", "Premiere4.br", "Premiere5.br", "Premiere6.br", "Premiere7.br",
    "PrimeAsiaTV.ca", "RCNNovelas.co", "RT.ru", "RTDoc.ru", "RTL.de", "RTPInternacional.pt", "RTVI.ru",
    "RaiItalia.it", "RaiNews24.it", "RajDigitalPlus.in", "RajMusix.in", "RajTV.in", "RealMadridTV.es",
    "RecordNews.br", "RepublicTV.in", "Resala.ar", "RotanaCinema.ar", "RotanaClip.ar", "RotanaComedy.ar",
    "RotanaDrama.ar", "RotanaKhalijia.ar", "RotanaMusic.ar", "Roya.ar", "RushSports.car", "SICInternacional.pt",
    "SamaDubai.ae", "SaudiQuran.ar", "SharjahTV.ar", "SkyNews.uk", "SkyNewsArabia.ar", "SkySportsNFL.uk",
    "SonyEntertainmentTelevision.in", "SonyMax2.in", "SonyYay.in", "SporTV.br", "SporTV2.br", "SporTV3.br",
    "Sportitalia.it", "SportsnetOne.ca", "StarBharat.in", "StarGold.in", "StarJalsha.in", "StarPlus.in",
    "StarPravah.in", "StarVijay.in", "StarsTV.pl", "StingrayDJAZZ.ca", "StingrayHits.ca", "StingrayLoud.ca",
    "SuboroTV.ar", "SuperSportFootball.za", "SuperSportPremierLeague.za", "SuperTennis.it", "SuroyoTV.ar",
    "SuryoyoSat.ar", "SyriaTV.ar", "TN.arg", "TNTSports.lat", "TNTSports2.cl", "TRTArabi.ar", "TSC.ca", "TSN1.ca",
    "TSN2.ca", "TSN3.ca", "TSN4.ca", "TSN5.ca", "TTT.car", "TV5Monde.fr", "TV5MondeInfo.fr", "TV5MondeStyle.fr",
    "TVEInternacional.es", "TVI.pt", "TVIFiccao.pt", "TVJ.car", "TVN24.pl", "TVPInfo.pl", "TVPPolonia.pl",
    "TVPWorld.pl", "TVRepublika.pl", "Teledeporte.es", "Telefe.arg", "Teleformula.mx", "Telehit.mx", "Teletica.cr",
    "TheWeatherNetwork.ca", "TiVi5Monde.fr", "TopKids.pl", "Toronto360TV.ca", "TorosTV.es", "TraceAfrica.af",
    "TraceCaribbean.fr", "TraceGospel.fr", "TraceLatina.fr", "TraceMziki.fr", "TraceSportStars.fr", "TraceToca.pt",
    "TraceTropical.fr", "TraceUrban.fr", "VTVPlus.uy", "WinSports.co", "WinSportsPlus.co", "ZeeAnmol.in",
    "ZeeBangla.in", "ZeeCinema.in", "ZeeMarathi.in", "ZeeTV.in", "ZeeTalkies.in", "ZeeTamil.in", "Zing.in",
    "andTV.in", "beINSports1.ar", "beINSports2.ar", "beINSports3.ar", "beINSports4.ar", "beINSports5.ar",
    "beINSports6.ar", "beINSports7.ar", "beINSports8.ar", "beINSports9.ar", "blueSport1.ch", "blueSport2.ch",
    "blueSport3.ch", "blueSport4.ch", "iTVN.pl", "iTVNExtra.pl", "laSexta.es",
];
