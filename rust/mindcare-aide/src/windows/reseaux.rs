//! `wifi.oublier` : les Wi-Fi auxquels le PC s'est déjà connecté, et quand, lus (seulement lus) dans la liste des
//! réseaux de Windows (`HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\NetworkList\Profiles`) : le nom du réseau
//! (`ProfileName`), son genre (`NameType` 71 : un Wi-Fi) et la date de la dernière connexion (`DateLastConnected`).
//! Pour savoir quel Wi-Fi oublier quand le PC n'est connecté à aucun.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows::core::{HSTRING, PWSTR};

const PROFILS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\NetworkList\Profiles";
/// `NameType` d'un réseau Wi-Fi
const WIFI: u32 = 71;

/// Une clé ouverte, refermée toute seule
struct Cle(HKEY);

impl Drop for Cle {
    fn drop(&mut self) {
        // SAFETY : notre clé, refermée une seule fois
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

/// (nom du Wi-Fi, date de la dernière connexion « 2026-11-14T10:05:09 ») ; rien si la liste est illisible
pub fn derniers() -> Vec<(String, String)> {
    let mut h = HKEY::default();
    // SAFETY : lecture seule ; la clé est refermée par Cle
    let r =
        unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(PROFILS), None, KEY_READ | KEY_WOW64_64KEY, &mut h) };
    if r != ERROR_SUCCESS {
        return Vec::new();
    }
    let cle = Cle(h);
    let mut liste = Vec::new();
    for i in 0..1000u32 {
        let mut nom = [0u16; 256];
        let mut n = nom.len() as u32;
        // SAFETY : tampon et taille cohérents
        let r = unsafe { RegEnumKeyExW(cle.0, i, Some(PWSTR(nom.as_mut_ptr())), &mut n, None, None, None, None) };
        if r != ERROR_SUCCESS {
            break;
        }
        let sous = HSTRING::from_wide(&nom[..(n as usize).min(nom.len())]);
        if dword(&cle, &sous, "NameType") != Some(WIFI) {
            continue;
        }
        let (Some(reseau), Some(date)) = (chaine(&cle, &sous, "ProfileName"), date(&cle, &sous)) else { continue };
        if !reseau.is_empty() {
            liste.push((reseau, date));
        }
    }
    liste
}

fn dword(cle: &Cle, sous: &HSTRING, valeur: &str) -> Option<u32> {
    let mut v = 0u32;
    let mut taille = 4u32;
    // SAFETY : un DWORD lu dans une variable de 4 octets
    let r = unsafe {
        RegGetValueW(
            cle.0,
            sous,
            &HSTRING::from(valeur),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut v as *mut u32).cast()),
            Some(&mut taille),
        )
    };
    (r == ERROR_SUCCESS).then_some(v)
}

fn chaine(cle: &Cle, sous: &HSTRING, valeur: &str) -> Option<String> {
    let mut b = [0u16; 512];
    let mut taille = (b.len() * 2) as u32;
    // SAFETY : tampon et taille (en octets) cohérents ; Windows termine la chaîne par un zéro
    let r = unsafe {
        RegGetValueW(
            cle.0,
            sous,
            &HSTRING::from(valeur),
            RRF_RT_REG_SZ,
            None,
            Some(b.as_mut_ptr().cast()),
            Some(&mut taille),
        )
    };
    (r == ERROR_SUCCESS).then(|| super::outils::texte(&b))
}

/// `DateLastConnected` : une date de Windows (SYSTEMTIME, 16 octets), en texte triable
fn date(cle: &Cle, sous: &HSTRING) -> Option<String> {
    let mut b = [0u16; 8];
    let mut taille = 16u32;
    // SAFETY : 16 octets lus dans un tampon de 16 octets
    let r = unsafe {
        RegGetValueW(
            cle.0,
            sous,
            &HSTRING::from("DateLastConnected"),
            RRF_RT_REG_BINARY,
            None,
            Some(b.as_mut_ptr().cast()),
            Some(&mut taille),
        )
    };
    (r == ERROR_SUCCESS && taille == 16)
        .then(|| format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", b[0], b[1], b[3], b[4], b[5], b[6]))
}
