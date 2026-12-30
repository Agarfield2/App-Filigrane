use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use filigrane_appli::*;
use filigrane_core::Moteur;

fn moteur() -> &'static Moteur {
    static MOTEUR: OnceLock<Moteur> = OnceLock::new();
    MOTEUR.get_or_init(|| {
        let defaut = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/pdfium");
        Moteur::charger(&std::env::var_os("PDFIUM_DIR").map_or(defaut, PathBuf::from)).unwrap()
    })
}

fn copier(dossier: &Path, nom: &str) -> PathBuf {
    let modele = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../filigrane-core/tests/donnees")
        .join("a4.pdf");
    let cible = dossier.join(nom);
    std::fs::copy(modele, &cible).unwrap();
    cible
}

#[test]
fn garde_les_chemins_existants() {
    let d = tempfile::tempdir().unwrap();
    let fichier = copier(d.path(), "a.pdf");
    let arguments: [OsString; 4] = [
        "filigrane.exe".into(),
        fichier.clone().into(),
        "absent.pdf".into(),
        "--option".into(),
    ];
    assert_eq!(chemins_recus(arguments, d.path()), [fichier]);
}

#[test]
fn retrouve_un_chemin_relatif() {
    let d = tempfile::tempdir().unwrap();
    let nom = "Pièce d'identité n° 1.pdf";
    let fichier = copier(d.path(), nom);
    let arguments: [OsString; 2] = ["filigrane.exe".into(), nom.into()];
    assert_eq!(chemins_recus(arguments, d.path()), [fichier]);
}

#[test]
fn des_ajouts_simultanes_ne_perdent_rien() {
    let d = tempfile::tempdir().unwrap();
    let mut chemins: Vec<_> = (0..5)
        .map(|i| copier(d.path(), &format!("{i}.pdf")))
        .collect();
    chemins.push(chemins[0].clone());
    let session = Session::nouvelle(moteur());
    std::thread::scope(|fils| {
        for chemin in &chemins {
            fils.spawn(|| session.ajouter(std::slice::from_ref(chemin)));
        }
    });
    let liste = session.lister();
    let ids: HashSet<u32> = liste.iter().map(|f| f.id).collect();
    let noms: HashSet<String> = liste.into_iter().map(|f| f.nom).collect();
    assert_eq!((ids.len(), noms.len()), (5, 5));
}
