//! `energie.par-defaut` : un mode d'alimentation remis à ses réglages d'origine
//! (`PowerRestoreIndividualDefaultPowerScheme`, seulement ce mode-là), rendu actif (`PowerSetActiveScheme`), et le
//! mode actif (`PowerGetActiveScheme`). Aucun programme lancé (plus de powercfg).

use super::outils::{MemoireLocale, guid_texte};
use super::wifi::guid;
use windows::Win32::System::Power::{
    PowerGetActiveScheme, PowerRestoreIndividualDefaultPowerScheme, PowerSetActiveScheme,
};
use windows::core::GUID;

/// Remet ce mode à ses réglages d'origine (les autres modes ne sont pas touchés)
pub fn remettre(mode: &str) -> Result<(), String> {
    let g = guid(mode).ok_or("mode inconnu")?;
    // SAFETY : un GUID valable pendant l'appel
    let r = unsafe { PowerRestoreIndividualDefaultPowerScheme(&g) };
    if r.0 == 0 { Ok(()) } else { Err(format!("PowerRestoreIndividualDefaultPowerScheme : erreur {}", r.0)) }
}

/// Rend ce mode actif
pub fn activer(mode: &str) -> Result<(), String> {
    let g = guid(mode).ok_or("mode inconnu")?;
    // SAFETY : un GUID valable pendant l'appel
    let r = unsafe { PowerSetActiveScheme(None, Some(&g)) };
    if r.0 == 0 { Ok(()) } else { Err(format!("PowerSetActiveScheme : erreur {}", r.0)) }
}

/// Le mode d'alimentation actif (son GUID)
pub fn actif() -> Option<String> {
    let mut g: *mut GUID = std::ptr::null_mut();
    // SAFETY : Windows rend un GUID alloué par LocalAlloc, lu puis libéré par MemoireLocale
    unsafe {
        if PowerGetActiveScheme(None, &mut g).0 != 0 || g.is_null() {
            return None;
        }
        let _m = MemoireLocale(g.cast());
        Some(guid_texte(&*g))
    }
}
