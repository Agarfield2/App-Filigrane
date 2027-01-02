//! Seul dans son fichier : les tests d'un même fichier se partagent PDFium, ce
//! qui fausserait la mesure.

mod commun;

use commun::{donnee, moteur};
use filigrane_core::*;

#[test]
fn reste_raisonnable_avec_un_motif_minuscule() {
    let mut opt = OptionsSimple::nouveau(Motif::Texte("a".into()));
    (opt.taille, opt.espacement) = (Some(0.01), 0.3);
    let (moteur, police) = (moteur(), Police::embarquee());
    let depart = std::time::Instant::now();
    let pdf = filigraner_pdf(
        moteur,
        std::fs::read(donnee("geant.pdf")).unwrap(),
        None,
        None,
        &opt,
        &police,
        None,
        &mut |_, _| Ok(()),
    )
    .unwrap();
    assert!(pdf.len() < 5_000_000, "{} octets", pdf.len());
    assert!(depart.elapsed().as_secs() < 5, "{:?}", depart.elapsed());
}
