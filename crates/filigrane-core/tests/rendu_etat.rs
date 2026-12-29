mod commun;

use std::path::Path;

use commun::{donnee, moteur};
use filigrane_core::*;
use image::imageops::{fast_blur, resize, FilterType};
use image::{Rgb, RgbImage};

const TEXTE: &str = "Location - Agence Dupont - 29/12/2026";

fn ecart_moyen(a: &RgbImage, b: &RgbImage) -> f64 {
    assert_eq!(a.dimensions(), b.dimensions());
    let (a, b) = (fast_blur(a, 2.0), fast_blur(b, 2.0));
    let somme: u64 = a
        .iter()
        .zip(b.iter())
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    somme as f64 / a.len() as f64
}

/// Compare avec l'image du script Python, et avec la page sans filigrane :
/// l'écart au script doit être très inférieur à l'effet du filigrane lui-même.
fn comparer(nom: &str, taille: (u32, u32), changer: impl Fn(&mut OptionsEtat)) {
    let mut page = RgbImage::from_pixel(taille.0, taille.1, Rgb([255; 3]));
    for y in 100..500 {
        for x in 100..400 {
            page.put_pixel(x, y, Rgb([200, 220, 240]));
        }
    }
    let mut opt = OptionsEtat::nouveau(TEXTE);
    opt.taille = 19.0 * 595.28 / taille.0.min(taille.1) as f32;
    changer(&mut opt);
    let p = ParametresRendu {
        opacite: 0.56,
        divisions: 9.0,
        decalage: 0.5,
        teintes: (0..40).map(|i| i % 5).collect(),
    };
    let rust = filigraner(&page, &opt, &p, &Police::embarquee()).unwrap();
    let racine = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let python = image::open(racine.join(format!("reference/attendu/{nom}.png")))
        .unwrap()
        .into_rgb8();
    let sortie = racine.join("target/comparaison");
    std::fs::create_dir_all(&sortie).unwrap();
    rust.save(sortie.join(format!("{nom}.png"))).unwrap();
    let (ecart, effet) = (ecart_moyen(&rust, &python), ecart_moyen(&page, &python));
    println!("{nom} : écart {ecart:.2}, effet du filigrane {effet:.2}");
    assert!(
        ecart < 4.0 && ecart < effet / 5.0,
        "{nom} : écart {ecart:.2}, effet {effet:.2}"
    );
}

#[test]
fn portrait_comme_le_script() {
    comparer("portrait", (827, 1169), |_| {});
}

#[test]
fn paysage_comme_le_script() {
    comparer("paysage", (1169, 827), |_| {});
}

#[test]
fn gris_comme_le_script() {
    comparer("gris", (827, 1169), |o| {
        o.teinte = Teinte::Unie(Couleur::GRIS)
    });
}

#[test]
fn serre_comme_le_script() {
    comparer("serre", (827, 1169), |o| o.espacement = 0.5);
}

#[test]
fn l_apercu_ressemble_a_l_export() {
    let doc = Document::ouvrir(moteur(), &donnee("a4.pdf"), None).unwrap();
    let opt = OptionsEtat::nouveau(TEXTE);
    let rendre = |dpi, graine| {
        let page = doc.rendre_page(0, dpi).unwrap().image;
        filigraner(
            &page,
            &opt,
            &ParametresRendu::tirer(graine, 0),
            &Police::embarquee(),
        )
        .unwrap()
    };
    let export = rendre(200, 5);
    let ajuster = |i: RgbImage| resize(&i, 595, 842, FilterType::Triangle);
    let (apercu, export, autre) = (
        ajuster(rendre(72, 5)),
        ajuster(export),
        ajuster(rendre(72, 6)),
    );
    let ecart = ecart_moyen(&apercu, &export);
    assert!(
        ecart < 6.0 && ecart * 3.0 < ecart_moyen(&autre, &export),
        "écart {ecart:.2}"
    );
}

#[test]
fn verifie_les_caracteres() {
    let police = Police::embarquee();
    assert!(police.verifier("Αθήνα Łódź Київ éàç œ € – « »").is_ok());
    assert!(matches!(
        police.verifier("Prix 🏠"),
        Err(Erreur::CaractereManquant('🏠'))
    ));
    // Écrit de droite à gauche : serait dessiné à l'envers
    assert!(matches!(
        police.verifier("שלום"),
        Err(Erreur::CaractereManquant('ש'))
    ));
    assert!(police.verifier(&normaliser_texte("a\r\nb\tc")).is_ok());
    assert_eq!(normaliser_texte(" a\nb\tc "), "a b c");
}

#[test]
fn refuse_une_police_illisible() {
    assert!(matches!(
        Police::depuis_fichier(&donnee("a4.pdf")),
        Err(Erreur::PoliceIllisible)
    ));
    assert!(matches!(
        Police::depuis_fichier(&donnee("absente.ttf")),
        Err(Erreur::Io(_))
    ));
}

#[test]
fn supporte_les_cas_extremes() {
    let police = Police::embarquee();
    for (l, h) in [(1, 1), (56, 56), (10, 900)] {
        let page = RgbImage::from_pixel(l, h, Rgb([255; 3]));
        for (texte, taille) in [
            ("x".repeat(500), 13.5),
            ("a".into(), 5000.0),
            ("a".into(), 0.01),
        ] {
            let mut opt = OptionsEtat::nouveau(&texte);
            (opt.taille, opt.espacement) = (taille, 0.3);
            match filigraner(&page, &opt, &ParametresRendu::tirer(1, 0), &police) {
                Ok(r) => assert_eq!(r.dimensions(), (l, h)),
                Err(e) => assert!(matches!(e, Erreur::TexteTropLong), "{e}"),
            }
        }
    }
}

/// La fin du texte ne doit jamais manquer sans prévenir.
#[test]
fn un_texte_long_apparait_en_entier() {
    let police = Police::embarquee();
    for (l, h) in [(595, 842), (842, 595)] {
        let page = RgbImage::from_pixel(l, h, Rgb([255; 3]));
        for (longueur, taille) in [(400, 13.5), (150, 40.0)] {
            for graine in 0..5 {
                let rendre = |fin: &str| {
                    let mut opt = OptionsEtat::nouveau(&format!("a{}{fin}", ".".repeat(longueur)));
                    opt.taille = taille;
                    opt.teinte = Teinte::Unie(Couleur::NOIR);
                    filigraner(&page, &opt, &ParametresRendu::tirer(graine, 0), &police).unwrap()
                };
                let (avec, sans) = (rendre("MMMM"), rendre(""));
                let encre = |i: &RgbImage| i.pixels().filter(|p| p.0[0] < 170).count();
                assert!(
                    encre(&avec) > encre(&sans) + 100,
                    "{l}x{h}, taille {taille}, graine {graine} : fin absente"
                );
            }
        }
    }
}

#[test]
fn refuse_un_texte_qui_ne_tient_pas() {
    let page = RgbImage::from_pixel(595, 842, Rgb([255; 3]));
    let mut opt = OptionsEtat::nouveau(&"Agence Dupont ".repeat(20));
    opt.taille = 150.0;
    let r = filigraner(
        &page,
        &opt,
        &ParametresRendu::tirer(1, 0),
        &Police::embarquee(),
    );
    assert!(matches!(r, Err(Erreur::TexteTropLong)));
    // Si peu de lignes que rien ne serait visible
    let mut opt = OptionsEtat::nouveau(TEXTE);
    opt.espacement = 40.0;
    let r = filigraner(
        &page,
        &opt,
        &ParametresRendu::tirer(1, 0),
        &Police::embarquee(),
    );
    assert!(matches!(r, Err(Erreur::TexteTropLong)));
}

/// Sur du texte noir, éclaircir tout ce qui n'est pas noir efface les lignes
/// claires : seules les lignes renforcées restent.
#[test]
fn les_lignes_renforcees_resistent_a_la_luminosite() {
    let police = Police::embarquee();
    let page = RgbImage::from_pixel(827, 1169, Rgb([255; 3]));
    for teinte in [Teinte::Multicolore, Teinte::Unie(Couleur::GRIS)] {
        for graine in 0..5 {
            let noirs = |renforce| {
                let opt = OptionsEtat {
                    renforce,
                    teinte,
                    ..OptionsEtat::nouveau(TEXTE)
                };
                let p = ParametresRendu::tirer(graine, 0);
                let image = filigraner(&page, &opt, &p, &police).unwrap();
                image
                    .pixels()
                    .filter(|p| p.0.iter().all(|c| *c < 40))
                    .count()
            };
            assert_eq!(noirs(false), 0, "graine {graine}");
            assert!(noirs(true) > 1000, "graine {graine} : {}", noirs(true));
        }
    }
}
