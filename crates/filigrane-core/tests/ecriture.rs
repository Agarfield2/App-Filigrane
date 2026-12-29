mod commun;

use commun::moteur;
use filigrane_core::*;
use image::codecs::jpeg::JpegEncoder;
use image::RgbImage;

fn page(largeur_pt: f32, hauteur_pt: f32, couleur: [u8; 3]) -> PageJpeg {
    let mut octets = Vec::new();
    let image = RgbImage::from_pixel(80, 60, image::Rgb(couleur));
    JpegEncoder::new_with_quality(&mut octets, 90)
        .encode_image(&image)
        .unwrap();
    PageJpeg {
        octets,
        largeur_pt,
        hauteur_pt,
    }
}

fn contient(donnees: &[u8], motif: &[u8]) -> bool {
    donnees.windows(motif.len()).any(|f| f == motif)
}

fn fichiers(dossier: &std::path::Path) -> Vec<String> {
    let mut noms: Vec<_> = std::fs::read_dir(dossier)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    noms.sort();
    noms
}

#[test]
fn assemble_les_pages_dans_l_ordre() {
    let jpeg = page(595.28, 841.89, [250, 0, 0]);
    let pages = [jpeg, page(400.0, 300.0, [0, 0, 250])];
    let pdf = assembler_pdf(moteur(), &pages).unwrap();
    assert!(contient(&pdf, &pages[0].octets), "JPEG recompressé");
    assert!(!contient(&pdf, b"/Font") && !contient(&pdf, b"/Author"));

    let dossier = tempfile::tempdir().unwrap();
    let chemin = enregistrer(&pdf, dossier.path(), "x").unwrap();
    let doc = Document::ouvrir(moteur(), &chemin, None).unwrap();
    assert_eq!(doc.nombre_pages(), 2);
    let (a, b) = (
        doc.rendre_page(0, 72).unwrap(),
        doc.rendre_page(1, 72).unwrap(),
    );
    assert!((a.largeur_pt - 595.28).abs() < 0.1 && (a.hauteur_pt - 841.89).abs() < 0.1);
    assert_eq!((b.image.width(), b.image.height()), (400, 300));
    // La couleur remplit la page jusqu'aux bords
    for (image, canal) in [(&a.image, 0), (&b.image, 2)] {
        for (x, y) in [(1, 1), (image.width() - 2, image.height() - 2)] {
            assert!(image.get_pixel(x, y).0[canal] > 230);
        }
    }
}

#[test]
fn n_ecrase_jamais_un_fichier() {
    let racine = tempfile::tempdir().unwrap();
    let dossier = racine.path().join("nouveau/dossier");
    for contenu in [b"un", b"de", b"tr"] {
        enregistrer(contenu, &dossier, "carte_filigrane").unwrap();
    }
    let noms = [
        "carte_filigrane (2).pdf",
        "carte_filigrane (3).pdf",
        "carte_filigrane.pdf",
    ];
    assert_eq!(fichiers(&dossier), noms);
    assert_eq!(
        std::fs::read(dossier.join("carte_filigrane.pdf")).unwrap(),
        b"un"
    );
    assert_eq!(
        std::fs::read(dossier.join("carte_filigrane (3).pdf")).unwrap(),
        b"tr"
    );
}

#[test]
fn un_echec_ne_laisse_rien() {
    let racine = tempfile::tempdir().unwrap();
    let faux_dossier = racine.path().join("fichier");
    std::fs::write(&faux_dossier, b"x").unwrap();
    assert!(matches!(
        enregistrer(b"y", &faux_dossier, "a"),
        Err(Erreur::Io(_))
    ));
    // Nom impossible : échec après l'écriture du fichier temporaire
    assert!(matches!(
        enregistrer(b"y", racine.path(), "a/b"),
        Err(Erreur::Io(_))
    ));
    assert_eq!(fichiers(racine.path()), ["fichier"]);
}
