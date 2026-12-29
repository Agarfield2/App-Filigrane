mod commun;

use commun::{compter, donnee, moteur};
use filigrane_core::{Document, Erreur, PageImage};

fn page(nom: &str, dpi: u16) -> PageImage {
    let doc = Document::ouvrir(moteur(), &donnee(nom), None).unwrap();
    doc.rendre_page(0, dpi).unwrap()
}

fn echec(nom: &str, mot_de_passe: Option<&str>) -> Erreur {
    match Document::ouvrir(moteur(), &donnee(nom), mot_de_passe) {
        Ok(_) => panic!("{nom} aurait dû être refusé"),
        Err(e) => e,
    }
}

fn sombre(p: &image::Rgb<u8>) -> bool {
    p.0.iter().all(|c| *c < 100)
}

#[test]
fn rend_une_page_a4_a_la_finesse_demandee() {
    let p = page("a4.pdf", 200);
    assert!(p.image.width().abs_diff(1654) <= 1 && p.image.height().abs_diff(2339) <= 1);
    assert!((p.largeur_pt - 595.28).abs() < 0.1 && (p.hauteur_pt - 841.89).abs() < 0.1);
    assert!(compter(&p.image, [0.0, 0.45, 0.3, 0.55], sombre) > 100);
}

#[test]
fn respecte_rotation_rognage_et_formats_melanges() {
    let p = page("pivote.pdf", 72);
    assert!(p.image.width() > p.image.height() && p.largeur_pt > p.hauteur_pt);
    let p = page("rogne.pdf", 72);
    assert_eq!((p.image.width(), p.image.height()), (300, 400));
    let doc = Document::ouvrir(moteur(), &donnee("melange.pdf"), None).unwrap();
    assert_eq!(doc.nombre_pages(), 3);
    let p = doc.rendre_page(1, 72).unwrap();
    assert_eq!((p.image.width(), p.image.height()), (400, 300));
}

#[test]
fn affiche_les_champs_de_formulaire_remplis() {
    // Champ : x 100 à 300, y 600 à 630 depuis le bas
    let p = page("formulaire.pdf", 100);
    assert!(compter(&p.image, [0.17, 0.25, 0.5, 0.29], sombre) > 100);
}

#[test]
fn demande_le_bon_mot_de_passe() {
    assert!(matches!(
        echec("chiffre.pdf", None),
        Erreur::MotDePasseRequis
    ));
    assert!(matches!(
        echec("chiffre.pdf", Some("faux")),
        Erreur::MotDePasseIncorrect
    ));
    let doc = Document::ouvrir(moteur(), &donnee("chiffre.pdf"), Some("secret")).unwrap();
    assert_eq!(doc.nombre_pages(), 1);
}

#[test]
fn signale_les_fichiers_inutilisables() {
    assert!(matches!(echec("tronque.pdf", None), Erreur::PdfIllisible));
    assert!(matches!(
        echec("rapport.docx", None),
        Erreur::FormatNonPrisEnCharge
    ));
    assert!(matches!(echec("absent.pdf", None), Erreur::Io(_)));
    let dossier = tempfile::tempdir().unwrap();
    let fausse = dossier.path().join("fausse.jpg");
    std::fs::write(&fausse, b"pas une photo").unwrap();
    assert!(matches!(
        Document::ouvrir(moteur(), &fausse, None),
        Err(Erreur::PhotoIllisible)
    ));
}

#[test]
fn redresse_la_photo_sur_une_page_a4() {
    let p = page("exif.jpg", 72);
    assert_eq!((p.image.width(), p.image.height()), (595, 842));
    let rouge = |c: &image::Rgb<u8>| c.0[0] > 200 && c.0[1] < 80;
    let haut = compter(&p.image, [0.0, 0.0, 1.0, 0.3], rouge);
    let bas = compter(&p.image, [0.0, 0.3, 1.0, 1.0], rouge);
    assert!(haut > 10_000 && bas == 0, "haut {haut}, bas {bas}");
}

#[test]
fn le_transparent_devient_blanc() {
    let p = page("transparent.png", 72);
    assert!(p.image.width() > p.image.height());
    assert_eq!(p.image.get_pixel(2, p.image.height() / 2).0, [255; 3]);
}

#[test]
fn limite_les_pages_geantes() {
    let p = page("geant.pdf", 400);
    let (l, h) = (p.image.width() as f64, p.image.height() as f64);
    assert!(l * h <= 16_100_000.0 && l.hypot(h) <= 5002.0, "{l} x {h}");
    assert!((p.largeur_pt - 5000.0).abs() < 0.5);
}

#[test]
fn page_absente() {
    let doc = Document::ouvrir(moteur(), &donnee("a4.pdf"), None).unwrap();
    assert!(doc.rendre_page(1, 72).is_err());
}

/// Quelques octets peuvent annoncer une image de plusieurs gigaoctets.
#[test]
fn refuse_une_photo_demesuree_sans_reserver_la_memoire() {
    let mut jpeg = std::fs::read(donnee("exif.jpg")).unwrap();
    let entete = jpeg
        .windows(2)
        .rposition(|o| o == [0xff, 0xc0] || o == [0xff, 0xc2])
        .unwrap();
    jpeg[entete + 5..entete + 9].copy_from_slice(&[0xfd, 0xe8, 0xfd, 0xe8]);
    let d = tempfile::tempdir().unwrap();
    let photo = d.path().join("bombe.jpg");
    std::fs::write(&photo, jpeg).unwrap();
    assert!(matches!(
        Document::ouvrir(moteur(), &photo, None),
        Err(Erreur::PhotoTropGrande)
    ));
}
