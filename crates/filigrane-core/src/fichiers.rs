use std::path::{Path, PathBuf};

/// Le style simple n'accepte que les PDF : `photos` vaut alors `false`.
pub fn est_accepte(fichier: &Path, photos: bool) -> bool {
    let extension = fichier
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    extension == "pdf" || photos && est_photo(fichier)
}

pub fn est_photo(fichier: &Path) -> bool {
    let extension = fichier
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    ["jpg", "jpeg", "png"].contains(&extension.as_str())
}

/// Fichiers à traiter d'un dossier, triés, sans les sous-dossiers ni les
/// résultats d'un traitement précédent.
pub fn fichiers_du_dossier(dossier: &Path, photos: bool) -> std::io::Result<Vec<PathBuf>> {
    let mut fichiers: Vec<_> = std::fs::read_dir(dossier)?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|f| f.is_file() && est_accepte(f, photos) && !est_un_resultat(f))
        .collect();
    fichiers.sort();
    Ok(fichiers)
}

/// Reconnaît `x_filigrane` et `x_filigrane (2)`.
fn est_un_resultat(fichier: &Path) -> bool {
    let nom = fichier.file_stem().unwrap_or_default().to_string_lossy();
    let base = match nom.strip_suffix(')').and_then(|n| n.rsplit_once(" (")) {
        Some((base, n)) if !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) => base,
        _ => &nom,
    };
    base.ends_with("_filigrane")
}
