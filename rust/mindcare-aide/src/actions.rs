//! Les 4 réparations de l'Aide de Mindcare, une fois la demande vérifiée (`mindcare_aide_regles::demandes`), faites
//! avec les appels de Windows du trait [`Systeme`] (le vrai Windows dans l'exe livré, un faux PC dans les tests).
//! Rien ici ne vient de la demande : aucune action ne prend de paramètre. Chaque étape va au journal de l'Aide, que
//! Mindcare recopie dans le sien. Un échec rend une phrase simple, montrée telle quelle à la personne.

use crate::systeme::{CarteWifi, Entree, Systeme};
use mindcare_aide_regles::demandes::{Demande, VERSION};
use mindcare_aide_regles::{cartes, maj};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// Ce que l'Aide sait d'elle-même, pour « aide.bonjour »
pub struct EtatAide {
    pub admin: bool,
    pub compte: String,
    pub pid: u32,
}

/// `ip.renouveler` : le temps maximum pour toutes les cartes
pub const LIMITE_IP: Duration = Duration::from_secs(90);
/// `maj.vider` : l'attente entre deux essais
pub const ENTRE_DEUX_ESSAIS: Duration = Duration::from_secs(2);

/// Les phrases d'échec (pour des gens pas à l'aise avec un PC)
pub mod phrases {
    pub const SANS_WIFI: &str = "Ce PC n'a pas de Wi-Fi : il n'y a rien à oublier.";
    pub const WIFI_ILLISIBLE: &str = "Mindcare n'a pas pu lire les Wi-Fi enregistrés sur ce PC.";
    pub const WIFI_RESTES: &str =
        "Windows n'a pas voulu oublier ce Wi-Fi (souvent un Wi-Fi réglé par une entreprise ou une école).";
    pub const WIFI_INCONNU: &str =
        "Mindcare n'a pas trouvé le Wi-Fi de ce PC. Connecte-toi à ton Wi-Fi, puis réessaie.";
    pub const SANS_CARTE: &str =
        "Mindcare n'a trouvé aucune connexion réglée en automatique sur ce PC : il n'y a pas d'adresse à redemander.";
    pub const CARTES_ILLISIBLES: &str = "Mindcare n'a pas pu lire les connexions de ce PC.";
    pub const BOX: &str =
        "La box n'a pas donné de nouvelle adresse. Éteins ta box, attends une minute, rallume-la, puis réessaie.";
    pub const ENERGIE: &str = "Windows n'a pas pu remettre les réglages d'alimentation d'origine.";
    pub const INTERNE: &str = "L'Aide de Mindcare a eu un problème. Redémarre le PC, puis réessaie.";
}

/// Fait la demande. `noter` : une ligne pour le journal de l'Aide.
pub fn faire(d: Demande, s: &dyn Systeme, etat: &EtatAide, noter: &dyn Fn(&str)) -> Result<Value, String> {
    match d {
        Demande::Bonjour => {
            Ok(json!({ "Version": VERSION, "Admin": etat.admin, "Pid": etat.pid, "Compte": etat.compte }))
        }
        // (le journal est rendu par le serveur, qui le tient)
        Demande::Journal => Ok(json!([])),
        Demande::WifiOublier => wifi_oublier(s, noter),
        Demande::IpRenouveler => ip_renouveler(s, noter),
        Demande::EnergieParDefaut => energie_par_defaut(s, noter),
        Demande::MajVider => maj_vider(s, noter),
    }
}

/// Le Wi-Fi en cause, à oublier : celui auquel une carte Wi-Fi est connectée ; sinon le dernier auquel le PC s'est
/// connecté (d'après la liste des réseaux de Windows), s'il est encore enregistré sur une carte. Aucun : rien à oublier.
/// Le nom rendu est toujours exactement celui d'un Wi-Fi enregistré (jamais un texte venu d'ailleurs).
pub fn wifi_en_cause(cartes: &[CarteWifi], derniers: &[(String, String)]) -> Option<String> {
    let enregistre = |nom: &str| cartes.iter().any(|c| c.profils.iter().any(|p| p == nom));
    if let Some(n) = cartes.iter().filter_map(|c| c.connecte.as_deref()).find(|n| enregistre(n)) {
        return Some(n.to_string());
    }
    let mut connus: Vec<&(String, String)> = derniers.iter().filter(|(n, _)| enregistre(n)).collect();
    connus.sort_by(|a, b| b.1.cmp(&a.1));
    connus.first().map(|(n, _)| n.clone())
}

/// `wifi.oublier` : SEULEMENT le Wi-Fi en cause ([`wifi_en_cause`]) est oublié par Windows, sur chaque carte qui
/// l'a enregistré ; les autres Wi-Fi restent. Aucune copie gardée : la personne retape le mot de passe de son Wi-Fi
/// (Mindcare lui demande avant si elle l'a sous la main).
fn wifi_oublier(s: &dyn Systeme, noter: &dyn Fn(&str)) -> Result<Value, String> {
    let cartes = match s.wifi() {
        Ok(Some(c)) if !c.is_empty() => c,
        Ok(_) => {
            noter("wifi.oublier : pas de Wi-Fi sur ce PC (ni service ni carte Wi-Fi)");
            return Err(phrases::SANS_WIFI.into());
        }
        Err(e) => {
            noter(&format!("wifi.oublier : Wi-Fi illisible ({e})"));
            return Err(phrases::WIFI_ILLISIBLE.into());
        }
    };
    let derniers = if cartes.iter().any(|c| c.connecte.is_some()) { Vec::new() } else { s.wifi_derniers() };
    let Some(nom) = wifi_en_cause(&cartes, &derniers) else {
        noter(&format!(
            "wifi.oublier : aucun Wi-Fi connecté ni connu de Windows parmi les {} enregistré(s), rien d'oublié",
            cartes.iter().map(|c| c.profils.len()).sum::<usize>()
        ));
        return Err(phrases::WIFI_INCONNU.into());
    };
    let mut oublie = false;
    let mut garde = false;
    for c in cartes.iter().filter(|c| c.profils.contains(&nom)) {
        match s.wifi_oublier(&c.id, &nom) {
            Ok(()) => {
                oublie = true;
                noter(&format!("wifi.oublier : « {nom} » oublié (carte {})", c.id));
            }
            Err(e) => {
                garde = true;
                noter(&format!("wifi.oublier : « {nom} » gardé par Windows (carte {}, {e})", c.id));
            }
        }
    }
    if garde || !oublie {
        return Err(phrases::WIFI_RESTES.into());
    }
    Ok(json!({ "oublie": nom, "wifi": true }))
}

/// `ip.renouveler` : pour chaque carte réglée en automatique avec une box (`cartes::a_renouveler`), l'adresse rendue
/// puis redemandée (toujours redemandée, même si la rendre a raté), 90 s au plus en tout.
fn ip_renouveler(s: &dyn Systeme, noter: &dyn Fn(&str)) -> Result<Value, String> {
    let debut = Instant::now();
    let avant = s.cartes().map_err(|e| {
        noter(&format!("ip.renouveler : cartes illisibles ({e})"));
        phrases::CARTES_ILLISIBLES.to_string()
    })?;
    let choisies: Vec<&cartes::Carte> = avant.iter().filter(|c| cartes::a_renouveler(c)).collect();
    for c in avant.iter().filter(|c| !cartes::a_renouveler(c)) {
        noter(&format!("ip.renouveler : « {} » laissée telle quelle ({})", c.nom, c.description));
    }
    if choisies.is_empty() {
        noter("ip.renouveler : aucune carte réglée en automatique avec une box");
        return Err(phrases::SANS_CARTE.into());
    }
    let mut faits = Vec::new();
    for c in &choisies {
        match s.ip_rendre(c.index) {
            Ok(()) => noter(&format!("ip.renouveler : « {} » a rendu son adresse", c.nom)),
            Err(e) => {
                noter(&format!("ip.renouveler : « {} » n'a pas rendu son adresse ({e}), redemandée quand même", c.nom))
            }
        }
        let reste = LIMITE_IP.saturating_sub(debut.elapsed());
        let r = if reste.is_zero() {
            Err(format!("plus de {} s", LIMITE_IP.as_secs()))
        } else {
            s.ip_redemander(c.index, reste)
        };
        match &r {
            Ok(()) => noter(&format!("ip.renouveler : « {} » a redemandé une adresse", c.nom)),
            Err(e) => noter(&format!("ip.renouveler : « {} » n'a pas eu de nouvelle adresse ({e})", c.nom)),
        }
        faits.push((*c, r.is_ok()));
    }
    let apres = s.cartes().unwrap_or_default();
    let mut tout = true;
    let mut rendu = Vec::new();
    for (c, redemandee) in faits {
        let nouvelles = apres.iter().find(|a| a.index == c.index).map(|a| a.adresses.clone()).unwrap_or_default();
        let ok = redemandee && cartes::adresse_recue(&nouvelles);
        tout &= ok;
        noter(&format!(
            "ip.renouveler : « {} » : {} avant, {} après",
            c.nom,
            c.adresses.join(" "),
            if nouvelles.is_empty() { "aucune".to_string() } else { nouvelles.join(" ") }
        ));
        rendu.push(json!({ "nom": c.nom, "avant": c.adresses, "apres": nouvelles, "ok": ok }));
    }
    if !tout {
        return Err(phrases::BOX.into());
    }
    Ok(json!({ "cartes": rendu }))
}

/// « Utilisation normale », le mode d'origine de Windows
pub const EQUILIBRE: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";

/// `energie.par-defaut` : SEULEMENT le mode d'alimentation actif est remis à ses réglages d'origine, puis réappliqué.
/// Les autres modes (celui de Nevermind, celui du fabricant du PC...) ne sont jamais effacés. Un mode actif sans
/// réglages d'origine (ajouté par une appli) : « Utilisation normale » est remis à ses réglages d'origine et devient
/// le mode actif, le mode ajouté reste dans la liste. Jamais `powercfg -restoredefaultschemes` (il efface tous les
/// modes ajoutés).
fn energie_par_defaut(s: &dyn Systeme, noter: &dyn Fn(&str)) -> Result<Value, String> {
    let Some(avant) = s.plan_actif() else {
        noter("energie.par-defaut : mode actif illisible");
        return Err(phrases::ENERGIE.into());
    };
    let remis = match s.plan_remettre(&avant) {
        Ok(()) => {
            noter(&format!("energie.par-defaut : mode actif {avant} remis à ses réglages d'origine"));
            avant.clone()
        }
        Err(e) if !avant.eq_ignore_ascii_case(EQUILIBRE) => {
            noter(&format!(
                "energie.par-defaut : mode actif {avant} sans réglages d'origine ({e}), gardé ; « Utilisation normale » à la place"
            ));
            if let Err(e) = s.plan_remettre(EQUILIBRE) {
                noter(&format!("energie.par-defaut : « Utilisation normale » pas remis ({e})"));
                return Err(phrases::ENERGIE.into());
            }
            EQUILIBRE.to_string()
        }
        Err(e) => {
            noter(&format!("energie.par-defaut : mode actif {avant} pas remis ({e})"));
            return Err(phrases::ENERGIE.into());
        }
    };
    if let Err(e) = s.plan_activer(&remis) {
        noter(&format!("energie.par-defaut : mode {remis} pas rendu actif ({e})"));
        return Err(phrases::ENERGIE.into());
    }
    let apres = s.plan_actif().unwrap_or_default();
    noter(&format!("energie.par-defaut : mode actif {avant} avant, {apres} après"));
    Ok(json!({ "actif_avant": avant, "actif_apres": apres, "remis": remis }))
}

/// `maj.vider` : voir `mindcare_aide_regles::maj`. Les services sont arrêtés, le dossier renommé (3 essais), puis les
/// services remis comme ils étaient avant (ceux qui tournaient sont relancés), TOUJOURS, même après un échec.
fn maj_vider(s: &dyn Systeme, noter: &dyn Fn(&str)) -> Result<Value, String> {
    let windows = s.dossier_windows();
    let dossier = maj::dossier(&windows);
    let etapes = std::cell::RefCell::new(Vec::<String>::new());
    let etape = |t: String| {
        noter(&format!("maj.vider : {t}"));
        etapes.borrow_mut().push(t);
    };
    match s.entree(&dossier) {
        Entree::Dossier => {}
        Entree::Absente => {
            etape(format!("{dossier} absent, rien à mettre de côté"));
            return Ok(json!({ "etapes": etapes.take(), "renomme_en": Value::Null, "services": services(s) }));
        }
        Entree::Lien | Entree::Fichier => {
            etape(format!("{dossier} n'est pas un dossier normal, laissé tel quel"));
            return Err(maj::LIEN.into());
        }
    }
    // Le .old d'une fois d'avant : supprimé (un reste jetable), sinon un nom daté
    let mut cible = maj::mis_de_cote(&windows);
    if s.entree(&cible) != Entree::Absente {
        match s.supprimer_dossier(&cible) {
            Ok(()) => etape(format!("{cible} d'avant supprimé")),
            Err(e) => {
                etape(format!("{cible} d'avant gardé ({e})"));
                cible = match maj::mis_de_cote_date(&windows, &s.heure_locale()) {
                    Some(c) if s.entree(&c) == Entree::Absente => c,
                    _ => return Err(maj::RENOMMAGE_REFUSE.into()),
                };
            }
        }
    }
    // Ce qui tournait avant (remis ainsi à la fin)
    let avant: Vec<(&str, bool)> = maj::SERVICES
        .iter()
        .map(|n| {
            let t = s.service_tourne(n).unwrap_or_else(|e| {
                etape(format!("service {n} illisible ({e})"));
                false
            });
            (*n, t)
        })
        .collect();
    etape(format!(
        "avant : {}",
        avant
            .iter()
            .map(|(n, t)| format!("{n} {}", if *t { "en marche" } else { "arrêté" }))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    let mut resultat: Result<(), &str> = Err(maj::RENOMMAGE_REFUSE);
    'essais: for essai in 1..=maj::ESSAIS {
        for n in maj::SERVICES {
            match s.service_arreter(n) {
                Ok(()) => etape(format!("essai {essai} : service {n} arrêté")),
                Err(e) => {
                    etape(format!("essai {essai} : service {n} ne s'arrête pas ({e}), abandon"));
                    resultat = Err(maj::SERVICE_BLOQUE);
                    break 'essais;
                }
            }
        }
        match s.renommer(&dossier, &cible) {
            Ok(()) => {
                etape(format!("essai {essai} : {dossier} renommé en {cible}"));
                resultat = Ok(());
                break;
            }
            Err(e) => {
                etape(format!("essai {essai} : renommage refusé ({e})"));
                if essai < maj::ESSAIS {
                    s.pause(ENTRE_DEUX_ESSAIS);
                }
            }
        }
    }
    // TOUJOURS : les services qui tournaient avant sont relancés (dans l'ordre inverse)
    let mut relances = true;
    for (n, tournait) in avant.iter().rev() {
        if !*tournait {
            continue;
        }
        match s.service_demarrer(n) {
            Ok(()) => etape(format!("service {n} relancé")),
            Err(e) => {
                etape(format!("service {n} pas relancé ({e})"));
                relances = false;
            }
        }
    }
    resultat?;
    if !relances {
        return Err(maj::RELANCE_RATEE.into());
    }
    Ok(json!({ "etapes": etapes.take(), "renomme_en": cible, "services": services(s) }))
}

/// L'état des services des mises à jour, pour le compte rendu
fn services(s: &dyn Systeme) -> Value {
    let mut m = serde_json::Map::new();
    for n in maj::SERVICES {
        let v = match s.service_tourne(n) {
            Ok(true) => "en marche",
            Ok(false) => "arrêté",
            Err(_) => "inconnu",
        };
        m.insert(n.to_string(), json!(v));
    }
    Value::Object(m)
}

#[cfg(test)]
mod tests;
