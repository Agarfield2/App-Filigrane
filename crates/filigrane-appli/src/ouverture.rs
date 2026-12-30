use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Fichiers et dossiers existants parmi les arguments d'un lancement, dont le premier
/// est le nom du programme. Les chemins relatifs partent de `dossier`.
pub fn chemins_recus(
    arguments: impl IntoIterator<Item = OsString>,
    dossier: &Path,
) -> Vec<PathBuf> {
    arguments
        .into_iter()
        .skip(1)
        .map(|a| dossier.join(a))
        .filter(|c| c.exists())
        .collect()
}
