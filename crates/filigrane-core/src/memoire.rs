//! Un PDF piégé peut réclamer toute la mémoire du PC. Avec un plafond, Windows
//! arrête le programme au lieu de laisser l'ordinateur se bloquer.

use std::ffi::c_void;
use std::mem::size_of_val;

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
    JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const PLAFOND: usize = 4 << 30;

/// Sans effet si Windows refuse : le programme marche alors comme avant.
pub fn plafonner_memoire() {
    // SAFETY : la structure est valide pendant l'appel et sa taille est exacte.
    // Le groupe reste ouvert exprès : il doit durer autant que le programme.
    unsafe {
        let groupe = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if groupe.is_null() {
            return;
        }
        let mut limites = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        // Le composant d'affichage, lancé à part, garde ses propres limites
        limites.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
        limites.ProcessMemoryLimit = PLAFOND;
        let posees = SetInformationJobObject(
            groupe,
            JobObjectExtendedLimitInformation,
            (&raw const limites).cast::<c_void>(),
            size_of_val(&limites) as u32,
        );
        if posees != 0 {
            AssignProcessToJobObject(groupe, GetCurrentProcess());
        }
    }
}
