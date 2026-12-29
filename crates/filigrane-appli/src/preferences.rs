use std::io;
use std::path::Path;

use crate::{Apparence, Reglages, Saisie};

/// Un fichier absent, abîmé ou hors limites redonne les réglages de départ.
pub fn lire_preferences(fichier: &Path) -> Apparence {
    let lire = || {
        let apparence: Apparence = serde_json::from_slice(&std::fs::read(fichier).ok()?).ok()?;
        let saisie = Saisie {
            libre: "x".into(),
            ..Saisie::default()
        };
        let essai = Reglages { saisie, apparence };
        // La finesse n'est vérifiée que par le style « identité »
        let finesse_valide = (50..=400).contains(&essai.apparence.finesse);
        (finesse_valide && essai.style(None, None).is_ok()).then_some(essai.apparence)
    };
    lire().unwrap_or_default()
}

pub fn enregistrer_preferences(fichier: &Path, apparence: &Apparence) -> io::Result<()> {
    if let Some(dossier) = fichier.parent() {
        std::fs::create_dir_all(dossier)?;
    }
    std::fs::write(fichier, serde_json::to_vec_pretty(apparence)?)
}
