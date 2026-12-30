use std::path::Path;

/// Efface les rapports de plantage (`.dmp`) d'un dossier : ils peuvent contenir des
/// morceaux de mémoire, donc de document.
///
/// Un rapport encore ouvert par Windows reste : il partira au lancement suivant.
pub fn effacer_rapports(dossier: &Path) {
    let Ok(entrees) = std::fs::read_dir(dossier) else {
        return;
    };
    for chemin in entrees.flatten().map(|e| e.path()) {
        if chemin
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dmp"))
        {
            let _ = std::fs::remove_file(chemin);
        }
    }
}
