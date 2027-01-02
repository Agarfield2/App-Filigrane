mod commun;

use std::path::Path;
use std::sync::atomic::AtomicBool;

use commun::{compter, donnee, moteur};
use filigrane_core::*;
use image::{Rgb, RgbImage};
use pdfium_render::prelude::*;

fn texte(t: &str) -> OptionsSimple {
    OptionsSimple::nouveau(Motif::Texte(t.into()))
}

fn logo() -> OptionsSimple {
    OptionsSimple::nouveau(Motif::Logo(donnee("transparent.png")))
}

/// Filigrane un document de test et l'enregistre dans un dossier temporaire.
fn traiter(nom: &str, mdp: Option<&str>, opt: OptionsSimple) -> (tempfile::TempDir, Vec<u8>) {
    traiter_fichier(&donnee(nom), mdp, opt)
}

fn traiter_fichier(
    source: &Path,
    mdp: Option<&str>,
    opt: OptionsSimple,
) -> (tempfile::TempDir, Vec<u8>) {
    let nom = source.file_name().unwrap().to_str().unwrap();
    let d = tempfile::tempdir().unwrap();
    let t = Tache {
        source: source.into(),
        mot_de_passe: mdp.map(Into::into),
        graine: 0,
        zones: Zones::new(),
        empreinte: None,
        pages: None,
    };
    let non = AtomicBool::new(false);
    traiter_lot(
        moteur(),
        &[t],
        &Style::Simple(opt),
        Some(d.path()),
        &non,
        &mut |e| {
            if let Evenement::Echec { erreur, .. } = e {
                panic!("{nom} : {erreur}");
            }
        },
    )
    .unwrap();
    let stem = Path::new(nom).file_stem().unwrap().to_str().unwrap();
    let octets = std::fs::read(d.path().join(format!("{stem}_filigrane.pdf"))).unwrap();
    (d, octets)
}

fn lire<T>(octets: &[u8], action: impl FnOnce(&PdfDocument) -> T) -> T {
    moteur();
    let pdfium = Pdfium::default();
    let doc = pdfium.load_pdf_from_byte_slice(octets, None).unwrap();
    action(&doc)
}

fn texte_page(octets: &[u8], page: i32) -> String {
    lire(octets, |d| {
        d.pages().get(page as _).unwrap().text().unwrap().all()
    })
}

fn rendre(octets: &[u8]) -> RgbImage {
    lire(octets, |d| {
        let config = PdfRenderConfig::new().scale_page_by_factor(1.0);
        d.pages()
            .get(0)
            .unwrap()
            .render_with_config(&config)
            .unwrap()
            .as_image()
            .unwrap()
            .into_rgb8()
    })
}

fn rouge(p: &Rgb<u8>) -> bool {
    p.0[0] > 150 && p.0[1] < 120 && p.0[2] < 120
}

fn en_rouge(opt: OptionsSimple) -> OptionsSimple {
    OptionsSimple {
        couleur: "#ff0000".parse().unwrap(),
        opacite: Some(1.0),
        ..opt
    }
}

#[test]
fn conserve_le_document() {
    let (_d, pdf) = traiter("complet.pdf", None, texte("Αθήνα Łódź"));
    lire(&pdf, |doc| {
        assert_eq!(
            doc.bookmarks().root().unwrap().title().unwrap(),
            "Signet fictif"
        );
        let auteur = doc
            .metadata()
            .get(PdfDocumentMetadataTagType::Author)
            .unwrap();
        assert_eq!(auteur.value(), "Auteur Fictif");
        assert_eq!(doc.attachments().len(), 1);
        assert_eq!(doc.pages().get(0).unwrap().links().len(), 1);
    });
    for page in 0..2 {
        let t = texte_page(&pdf, page);
        assert!(t.contains(&format!("Page fictive {}", page + 1)), "{t}");
        assert!(t.matches("Αθήνα Łódź").count() > 20, "{t}");
    }
}

#[test]
fn couvre_toute_la_page_dans_le_bon_sens() {
    for nom in ["a4.pdf", "pivote.pdf", "rogne.pdf"] {
        let opt = OptionsSimple {
            angle: 0.0,
            taille: Some(12.0),
            ..en_rouge(texte("LLLL"))
        };
        let image = rendre(&traiter(nom, None, opt).1);
        for i in 0..9 {
            let (x, y) = ((i % 3) as f32 / 3.0, (i / 3) as f32 / 3.0);
            let n = compter(&image, [x, y, x + 0.33, y + 0.33], rouge);
            assert!(n > 30, "{nom} zone {i} : {n}");
        }
    }
    // Un seul « L » au centre : barre verticale à gauche, pied en bas à l'écran
    for nom in ["a4.pdf", "pivote.pdf"] {
        let opt = OptionsSimple {
            angle: 0.0,
            unique: true,
            taille: Some(200.0),
            ..en_rouge(texte("L"))
        };
        let image = rendre(&traiter(nom, None, opt).1);
        let (l, h) = image.dimensions();
        let points: Vec<_> = image
            .enumerate_pixels()
            .filter(|(_, _, p)| rouge(p))
            .collect();
        let (x0, x1) = (
            points.iter().map(|p| p.0).min().unwrap(),
            points.iter().map(|p| p.0).max().unwrap(),
        );
        let (y0, y1) = (
            points.iter().map(|p| p.1).min().unwrap(),
            points.iter().map(|p| p.1).max().unwrap(),
        );
        assert!(y1 - y0 > x1 - x0, "{nom} : couché");
        assert!(
            rouge(image.get_pixel(x0 + 5, y0 + 5)) && rouge(image.get_pixel(x1 - 5, y1 - 5)),
            "{nom}"
        );
        assert!(
            (x0 + x1).abs_diff(l) < 40 && (y0 + y1).abs_diff(h) < 40,
            "{nom} : décentré"
        );
    }
}

#[test]
fn le_motif_unique_tient_dans_la_page() {
    for (t, angle) in [
        ("L".repeat(200), 45.0),
        ("COPIE".into(), 45.0),
        ("COPIE".into(), 0.0),
    ] {
        let opt = OptionsSimple {
            unique: true,
            angle,
            ..en_rouge(texte(&t))
        };
        let image = rendre(&traiter("a4.pdf", None, opt).1);
        assert!(
            compter(&image, [0.0, 0.0, 1.0, 1.0], |p| p.0[1] < 250
                && p.0[0] > 200)
                > 50
        );
        for bord in [
            [0.0, 0.0, 1.0, 0.02],
            [0.0, 0.98, 1.0, 1.0],
            [0.0, 0.0, 0.02, 1.0],
            [0.98, 0.0, 1.0, 1.0],
        ] {
            assert_eq!(compter(&image, bord, |p| p.0[1] < 250), 0);
        }
    }
}

#[test]
fn passe_dessous_ou_dessus() {
    // Rectangle jaune opaque : x 150 à 450, y 100 à 300 depuis le bas
    let zone = [0.3, 0.68, 0.7, 0.84];
    let dessus = rendre(&traiter("complet.pdf", None, en_rouge(texte("COPIE"))).1);
    let opt = OptionsSimple {
        dessous: true,
        ..en_rouge(texte("COPIE"))
    };
    let dessous = rendre(&traiter("complet.pdf", None, opt).1);
    assert!(compter(&dessus, zone, rouge) > 50);
    assert_eq!(compter(&dessous, zone, rouge), 0);
    assert!(compter(&dessous, [0.0, 0.0, 1.0, 0.4], rouge) > 50);
}

#[test]
fn repete_un_logo_transparent_sans_alourdir() {
    let bleu = |p: &Rgb<u8>| p.0[2] > 200 && p.0[0] < 230;
    let (_d, pdf) = traiter("complet.pdf", None, logo());
    let image = rendre(&pdf);
    assert!(compter(&image, [0.0, 0.0, 1.0, 0.5], bleu) > 1000);
    assert!(compter(&image, [0.0, 0.0, 1.0, 0.5], |p| p.0 == [255; 3]) > 1000);
    // Opacité 0,2 par défaut
    assert_eq!(
        compter(&image, [0.0, 0.0, 1.0, 1.0], |p| p.0[0] < 60
            && p.0[2] > 150),
        0
    );
    assert!(pdf.len() < 200_000, "{} octets", pdf.len());
}

#[test]
fn partage_le_motif_entre_les_pages() {
    let (_d, pdf) = traiter("long.pdf", None, texte("COPIE"));
    assert!(pdf.len() < 1_000_000, "{} octets", pdf.len());
    assert!(texte_page(&pdf, 299).contains("COPIE"));
}

#[test]
fn ouvre_un_pdf_protege_et_rend_un_pdf_libre() {
    let (_d, pdf) = traiter("chiffre.pdf", Some("secret"), texte("COPIE"));
    let t = texte_page(&pdf, 0);
    assert!(t.contains("COPIE") && t.contains("Page fictive 1"));
}

#[test]
fn refuse_photos_et_logos_illisibles() {
    let t = |nom: &str| Tache {
        source: donnee(nom),
        mot_de_passe: None,
        graine: 0,
        zones: Zones::new(),
        empreinte: None,
        pages: None,
    };
    let echec =
        |tache: Tache, opt| apercu(moteur(), &tache, 0, &Style::Simple(opt), 72).unwrap_err();
    assert!(matches!(
        echec(t("exif.jpg"), texte("a")),
        Erreur::FormatNonPrisEnCharge
    ));
    assert!(matches!(
        echec(t("chiffre.pdf"), texte("a")),
        Erreur::MotDePasseRequis
    ));
    let mauvais = OptionsSimple::nouveau(Motif::Logo(donnee("a4.pdf")));
    assert!(matches!(
        echec(t("a4.pdf"), mauvais),
        Erreur::PhotoIllisible
    ));
}

#[test]
fn l_apercu_est_identique_au_resultat() {
    let t = Tache {
        source: donnee("complet.pdf"),
        mot_de_passe: None,
        graine: 0,
        zones: Zones::new(),
        empreinte: None,
        pages: None,
    };
    let vu = apercu(moteur(), &t, 0, &Style::Simple(texte("COPIE")), 72).unwrap();
    let resultat = rendre(&traiter("complet.pdf", None, texte("COPIE")).1);
    assert_eq!(vu.dimensions(), resultat.dimensions());
    assert!(vu == resultat);
}

/// PDF dont chaque page a le contenu donné ; toutes partagent la même police.
fn pdf_brut(contenus: &[&str]) -> Vec<u8> {
    let n = contenus.len();
    let enfants: String = (0..n).map(|i| format!("{} 0 R ", 4 + 2 * i)).collect();
    let mut objets = vec![
        "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
        format!("<</Type/Pages/Count {n}/Kids[{enfants}]>>"),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_owned(),
    ];
    for (i, c) in contenus.iter().enumerate() {
        objets.push(format!(
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 600 800]/Contents {} 0 R\
             /Resources<</Font<</F 3 0 R>>>>>>",
            5 + 2 * i
        ));
        objets.push(format!("<</Length {}>>stream\n{c}\nendstream", c.len()));
    }
    let mut pdf = "%PDF-1.4\n".to_owned();
    let mut table = String::new();
    for (i, o) in objets.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", pdf.len());
        pdf += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let (debut, total) = (pdf.len(), objets.len() + 1);
    pdf += &format!(
        "xref\n0 {total}\n0000000000 65535 f \n{table}\
         trailer<</Size {total}/Root 1 0 R>>\nstartxref\n{debut}\n%%EOF"
    );
    pdf.into_bytes()
}

/// Certains PDF laissent une découpe active en fin de page : le filigrane ne
/// doit pas y rester enfermé.
#[test]
fn couvre_la_page_malgre_une_decoupe_ouverte() {
    let texte_noir = "BT /F 20 Tf 40 40 Td (Page fictive) Tj ET";
    for debut in [
        "0 0 200 200 re W n",
        "q 0 0 200 200 re W n",
        "q q 0.5 0 0 0.5 10 10 cm 0 0 400 400 re W n",
        "0 0 0 0 re W n",
    ] {
        let d = tempfile::tempdir().unwrap();
        let source = d.path().join("decoupe.pdf");
        let contenu = format!("{texte_noir} {debut}");
        std::fs::write(&source, pdf_brut(&[&contenu, texte_noir])).unwrap();
        let opt = OptionsSimple {
            angle: 0.0,
            taille: Some(12.0),
            ..en_rouge(texte("LLLL"))
        };
        let (_d, pdf) = traiter_fichier(&source, None, opt);
        let image = rendre(&pdf);
        for i in 0..9 {
            let (x, y) = ((i % 3) as f32 / 3.0, (i / 3) as f32 / 3.0);
            let n = compter(&image, [x, y, x + 0.33, y + 0.33], rouge);
            assert!(n > 30, "« {debut} » zone {i} : {n}");
        }
        for page in 0..2 {
            assert!(texte_page(&pdf, page).contains("Page fictive"), "{debut}");
        }
    }
}

/// Une page illisible ne doit pas laisser les suivantes sans filigrane.
#[test]
fn refuse_un_pdf_dont_une_page_est_illisible() {
    let brut = String::from_utf8(pdf_brut(&["", "", ""])).unwrap();
    for page in ["4 0 R ", "6 0 R ", "8 0 R "] {
        let d = tempfile::tempdir().unwrap();
        let source = d.path().join("abime.pdf");
        // Même longueur : la table des objets reste juste
        let abime = brut.replacen(page, "null  ", 1);
        assert_ne!(abime, brut);
        std::fs::write(&source, abime).unwrap();

        let mut echecs = Vec::new();
        let bilan = traiter_lot(
            moteur(),
            &[Tache::nouvelle(source)],
            &Style::Simple(texte("COPIE")),
            None,
            &AtomicBool::new(false),
            &mut |e| {
                if let Evenement::Echec { erreur, .. } = e {
                    echecs.push(erreur);
                }
            },
        )
        .unwrap();
        assert_eq!((bilan.reussis, bilan.echecs), (0, 1), "page {page}");
        assert!(matches!(echecs[..], [Erreur::PdfIllisible]), "{echecs:?}");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    }
}

#[test]
fn refuse_un_motif_qui_depasse_de_la_page() {
    let d = tempfile::tempdir().unwrap();
    let essayer = |opt: OptionsSimple| {
        let tache = Tache::nouvelle(donnee("a4.pdf"));
        let mut refus = None;
        traiter_lot(
            moteur(),
            &[tache],
            &Style::Simple(opt),
            Some(d.path()),
            &AtomicBool::new(false),
            &mut |e| {
                if let Evenement::Echec { erreur, .. } = e {
                    refus = Some(erreur);
                }
            },
        )
        .unwrap();
        refus
    };
    let taille = |opt: OptionsSimple, taille| OptionsSimple {
        taille: Some(taille),
        ..opt
    };
    let habituel = || texte("Location appartement - Agence Dupont - 29/12/2026");
    for (nom, opt) in [
        ("taille 120", taille(habituel(), 120.0)),
        ("taille 40", taille(habituel(), 40.0)),
        ("texte long", texte(&"Texte long ".repeat(27))),
        (
            "unique",
            OptionsSimple {
                unique: true,
                ..taille(habituel(), 60.0)
            },
        ),
    ] {
        let refus = essayer(opt);
        assert!(
            matches!(refus, Some(Erreur::TexteTropLong)),
            "{nom} : {refus:?}"
        );
    }
    let refus = essayer(taille(logo(), 900.0));
    assert!(matches!(refus, Some(Erreur::LogoTropGrand)), "{refus:?}");
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);

    // Ce qui tient est accepté, même de justesse en taille automatique
    let unique = OptionsSimple {
        unique: true,
        ..habituel()
    };
    for opt in [habituel(), taille(habituel(), 20.0), unique, logo()] {
        assert!(essayer(opt).is_none());
    }
}
