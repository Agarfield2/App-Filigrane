use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use filigrane_appli::*;
use filigrane_core::{Document, Moteur};

fn moteur() -> &'static Moteur {
    static MOTEUR: OnceLock<Moteur> = OnceLock::new();
    MOTEUR.get_or_init(|| {
        let defaut = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/pdfium");
        Moteur::charger(&std::env::var_os("PDFIUM_DIR").map_or(defaut, PathBuf::from)).unwrap()
    })
}

fn donnee(nom: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../filigrane-core/tests/donnees")
        .join(nom)
}

fn dossier(copies: &[(&str, &str)]) -> (tempfile::TempDir, Vec<PathBuf>) {
    let d = tempfile::tempdir().unwrap();
    let copier = |(modele, nom): &(&str, &str)| {
        let cible = d.path().join(nom);
        std::fs::copy(donnee(modele), &cible).unwrap();
        cible
    };
    let chemins = copies.iter().map(copier).collect();
    (d, chemins)
}

fn reglages() -> Reglages {
    Reglages {
        saisie: Saisie {
            motif: "Location".into(),
            destinataire: "Agence Dupont".into(),
            date: "29/12/2026".into(),
            libre: String::new(),
        },
        apparence: Apparence {
            finesse: 50,
            ..Apparence::default()
        },
    }
}

fn interne() -> Reglages {
    let mut r = reglages();
    r.apparence.usage = Usage::Interne;
    r
}

fn session(copies: &[(&str, &str)]) -> (tempfile::TempDir, Vec<PathBuf>, Session, Vec<u32>) {
    let (d, chemins) = dossier(copies);
    let s = Session::nouvelle(moteur());
    let ids = s.ajouter(&chemins).iter().map(|f| f.id).collect();
    (d, chemins, s, ids)
}

fn noms(liste: &[FichierVu]) -> Vec<&str> {
    liste.iter().map(|f| f.nom.as_str()).collect()
}

/// Résultats présents dans le dossier.
fn resultats(dossier: &Path) -> Vec<String> {
    let mut noms: Vec<_> = std::fs::read_dir(dossier)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains("_filigrane") || n.ends_with(".tmp"))
        .collect();
    noms.sort();
    noms
}

#[test]
fn deplace_dans_la_liste() {
    let copies = [
        ("a4.pdf", "a.pdf"),
        ("a4.pdf", "b.pdf"),
        ("a4.pdf", "c.pdf"),
    ];
    let (_d, _, s, ids) = session(&copies);
    let ordre = ["a.pdf", "c.pdf", "b.pdf"];
    assert_eq!(noms(&s.deplacer(ids[2], Sens::Haut).unwrap()), ordre);
    assert_eq!(noms(&s.deplacer(ids[0], Sens::Haut).unwrap()), ordre);
    assert_eq!(noms(&s.deplacer(ids[1], Sens::Bas).unwrap()), ordre);
    assert_eq!(s.deplacer(99, Sens::Bas).unwrap_err().code, "inconnu");
    assert_eq!(noms(&s.lister()), ordre);
}

#[test]
fn reunit_dans_l_ordre_affiche() {
    let (d, _, s, ids) = session(&[("exif.jpg", "a.jpg"), ("melange.pdf", "b.pdf")]);
    let ids: Vec<u32> = s
        .deplacer(ids[0], Sens::Bas)
        .unwrap()
        .iter()
        .map(|f| f.id)
        .collect();
    let bilan = s.proteger(&reglages(), Some(&ids), &mut |_| {}).unwrap();
    assert_eq!((bilan.reussis, bilan.echecs, bilan.annule), (2, 0, false));
    assert_eq!(bilan.reuni.as_deref(), Some("dossier_filigrane.pdf"));
    assert_eq!(resultats(d.path()), ["dossier_filigrane.pdf"]);
    let pdf = d.path().join("dossier_filigrane.pdf");
    assert_eq!(s.dernier_resultat(), Some(pdf.clone()));
    let doc = Document::ouvrir(moteur(), &pdf, None).unwrap();
    let largeurs: Vec<u32> = (0..doc.nombre_pages())
        .map(|i| doc.rendre_page(i, 72).unwrap().largeur_pt.round() as u32)
        .collect();
    assert_eq!(largeurs.len(), 4);
    assert_eq!(largeurs[..3], [595, 400, 300]);
}

#[test]
fn un_echec_ne_cree_aucun_pdf() {
    let (d, chemins, s, ids) = session(&[("a4.pdf", "a.pdf"), ("a4.pdf", "b.pdf")]);
    std::fs::remove_file(&chemins[1]).unwrap();
    let mut echecs = Vec::new();
    let bilan = s
        .proteger(&reglages(), Some(&ids), &mut |p| {
            if let Progression::Echec { id, message } = p {
                echecs.push((id, message.code));
            }
        })
        .unwrap();
    assert_eq!((bilan.reussis, bilan.echecs, bilan.reuni), (0, 1, None));
    assert_eq!(echecs, [(ids[1], "acces")]);
    assert!(resultats(d.path()).is_empty());
}

#[test]
fn un_seul_fichier_garde_son_nom() {
    let (d, _, s, ids) = session(&[("a4.pdf", "a.pdf")]);
    let bilan = s.proteger(&reglages(), Some(&ids), &mut |_| {}).unwrap();
    assert_eq!((bilan.reussis, bilan.reuni), (1, None));
    assert_eq!(resultats(d.path()), ["a_filigrane.pdf"]);
}

#[test]
fn autre_pdf_ignore_la_reunion() {
    let (d, _, s, ids) = session(&[("a4.pdf", "a.pdf"), ("a4.pdf", "b.pdf")]);
    let bilan = s.proteger(&interne(), Some(&ids), &mut |_| {}).unwrap();
    assert_eq!((bilan.reussis, bilan.reuni), (2, None));
    assert_eq!(resultats(d.path()), ["a_filigrane.pdf", "b_filigrane.pdf"]);
}

#[test]
fn annuler_une_reunion() {
    let (d, _, s, ids) = session(&[("a4.pdf", "a.pdf"), ("long.pdf", "b.pdf")]);
    let bilan = s
        .proteger(&reglages(), Some(&ids), &mut |p| {
            if let Progression::Page { .. } = p {
                s.annuler();
            }
        })
        .unwrap();
    assert!(bilan.annule);
    assert_eq!((bilan.reussis, bilan.reuni), (0, None));
    assert!(resultats(d.path()).is_empty());
}

/// Un dossier encore en cours d'ajout ne doit pas donner un PDF partiel.
#[test]
fn refuse_une_liste_differente_de_l_ecran() {
    let copies = [
        ("a4.pdf", "a.pdf"),
        ("a4.pdf", "b.pdf"),
        ("a4.pdf", "c.pdf"),
    ];
    let (d, _, s, ids) = session(&copies);
    let [a, b, c] = ids[..] else { panic!() };
    for affichee in [vec![a, b], vec![b, a, c], vec![a, b, c, 99], vec![]] {
        let refus = s.proteger(&reglages(), Some(&affichee), &mut |p| panic!("{p:?}"));
        assert_eq!(refus.unwrap_err().code, "liste", "{affichee:?}");
    }
    assert!(resultats(d.path()).is_empty());
    let bilan = s.proteger(&reglages(), Some(&ids), &mut |_| {}).unwrap();
    assert_eq!(bilan.reussis, 3);
}

#[test]
fn dossier_impossible_annonce_qu_aucun_pdf_n_est_cree() {
    let (d, _, s, ids) = session(&[("a4.pdf", "a.pdf"), ("a4.pdf", "b.pdf")]);
    // Un fichier à la place du dossier
    s.choisir(Choix::Sortie, Some(d.path().join("a.pdf")));
    let erreur = s
        .proteger(&reglages(), Some(&ids), &mut |_| {})
        .unwrap_err();
    assert!(erreur.texte.starts_with("Aucun PDF créé. "), "{erreur:?}");
    assert!(resultats(d.path()).is_empty());
}
