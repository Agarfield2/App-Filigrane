mod commun;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use commun::{compter, donnee, moteur};
use filigrane_core::*;
use image::{Rgb, RgbImage};

const NOIR: Rgb<u8> = Rgb([0; 3]);
const BLANC: Rgb<u8> = Rgb([255; 3]);

fn zone(x0: f64, y0: f64, x1: f64, y1: f64) -> Zone {
    Zone::nouvelle(x0, y0, x1, y1).unwrap()
}

fn tache(source: &Path, zones: &[(u32, Zone)]) -> Tache {
    let mut toutes = Zones::new();
    for (page, zone) in zones {
        toutes.entry(*page).or_default().push(*zone);
    }
    Tache {
        source: source.into(),
        mot_de_passe: None,
        graine: 7,
        zones: toutes,
        empreinte: None,
        pages: None,
    }
}

fn style(dpi: u16, opacite: Option<f32>) -> Style {
    Style::Etat(OptionsEtat {
        dpi,
        opacite,
        ..OptionsEtat::nouveau("Location - Agence Dupont")
    })
}

fn lancer(
    taches: &[Tache],
    style: &Style,
    sortie: &Path,
) -> Result<(Bilan, Vec<Evenement>), Erreur> {
    let mut evenements = Vec::new();
    let bilan = traiter_lot(
        moteur(),
        taches,
        style,
        Some(sortie),
        &AtomicBool::new(false),
        &mut |e| evenements.push(e),
    )?;
    Ok((bilan, evenements))
}

/// Protège un seul fichier et renvoie le chemin du résultat.
fn proteger(tache: Tache, style: &Style, sortie: &Path) -> PathBuf {
    let (_, evenements) = lancer(&[tache], style, sortie).unwrap();
    match evenements.into_iter().last() {
        Some(Evenement::Fini { sortie, .. }) => sortie,
        autre => panic!("{autre:?}"),
    }
}

/// Le JPEG est inséré tel quel ; l'en-tête du PDF, lui, peut contenir une date.
fn jpeg_du_resultat(tache: Tache) -> Vec<u8> {
    let d = tempfile::tempdir().unwrap();
    let pdf = std::fs::read(proteger(tache, &style(200, None), d.path())).unwrap();
    let debut = pdf.windows(3).position(|o| o == [0xff, 0xd8, 0xff]);
    let fin = pdf.windows(2).rposition(|o| o == [0xff, 0xd9]);
    pdf[debut.unwrap()..fin.unwrap() + 2].to_vec()
}

#[test]
fn une_zone_est_remise_en_ordre_et_bornee() {
    let attendue = Zone {
        x0: 0.2,
        y0: 0.0,
        x1: 0.8,
        y1: 1.0,
    };
    assert_eq!(zone(0.8, 1.4, 0.2, -0.1), attendue);
    for (x0, y0, x1, y1) in [
        (f64::NAN, 0.1, 0.5, 0.9),
        (0.1, 0.1, f64::INFINITY, 0.9),
        (0.5, 0.1, 0.5, 0.9),
        (1.2, 0.1, 1.5, 0.9),
    ] {
        assert!(matches!(
            Zone::nouvelle(x0, y0, x1, y1),
            Err(Erreur::OptionInvalide { champ: "zone" })
        ));
    }
}

#[test]
fn les_bords_sont_arrondis_vers_l_exterieur() {
    let mut image = RgbImage::from_pixel(10, 10, BLANC);
    masquer(&mut image, &[zone(0.25, 0.25, 0.55, 0.55)]);
    for (x, y, pixel) in image.enumerate_pixels() {
        let dedans = (2..6).contains(&x) && (2..6).contains(&y);
        assert_eq!(*pixel, if dedans { NOIR } else { BLANC }, "{x}, {y}");
    }
}

#[test]
fn une_zone_au_ras_de_la_page_est_peinte() {
    for cote in [1, 10] {
        let mut image = RgbImage::from_pixel(cote, cote, BLANC);
        masquer(&mut image, &[zone(0.0, 0.0, 1.0, 1.0)]);
        assert!(image.pixels().all(|p| *p == NOIR));
    }
}

#[test]
fn ce_qui_est_masque_ne_passe_pas_dans_le_resultat() {
    let d = tempfile::tempdir().unwrap();
    let creer = |nom: &str, secret: Rgb<u8>| {
        let image = RgbImage::from_fn(595, 842, |x, y| {
            let (fx, fy) = (x as f32 / 595.0, y as f32 / 842.0);
            if (0.40..0.50).contains(&fx) && (0.40..0.45).contains(&fy) {
                secret
            } else {
                BLANC
            }
        });
        let chemin = d.path().join(nom);
        image.save(&chemin).unwrap();
        chemin
    };
    let (avec, sans) = (creer("a.png", NOIR), creer("b.png", BLANC));
    let zones = [(0, zone(0.35, 0.35, 0.55, 0.50))];
    let masque = |source| jpeg_du_resultat(tache(source, &zones));
    assert!(masque(&avec) == masque(&sans), "la zone laisse une trace");
    // Garde-fou : sans zone, la comparaison voit bien la différence
    let nu = |source| jpeg_du_resultat(tache(source, &[]));
    assert!(nu(&avec) != nu(&sans));
}

#[test]
fn la_zone_tombe_au_meme_endroit_partout() {
    let d = tempfile::tempdir().unwrap();
    for nom in ["pivote.pdf", "rogne.pdf", "exif.jpg"] {
        for dpi in [72, 200] {
            let style = style(dpi, Some(0.01));
            let creer = || tache(&donnee(nom), &[(0, zone(0.3, 0.3, 0.6, 0.6))]);
            let vu = apercu(moteur(), &creer(), 0, &style, dpi).unwrap();
            let resultat = proteger(creer(), &style, d.path());
            let relu = Document::ouvrir(moteur(), &resultat, None)
                .unwrap()
                .rendre_page(0, dpi)
                .unwrap()
                .image;
            for (image, ou) in [(vu, "aperçu"), (relu, "résultat")] {
                let clair = |p: &Rgb<u8>| p.0.iter().any(|c| *c >= 40);
                let n = compter(&image, [0.31, 0.31, 0.59, 0.59], clair);
                assert_eq!(n, 0, "{nom} à {dpi} dpi, {ou}");
            }
        }
    }
}

#[test]
fn seule_la_page_visee_est_masquee() {
    let source = donnee("melange.pdf");
    let voir = |page, zones: &[(u32, Zone)]| {
        apercu(moteur(), &tache(&source, zones), page, &style(72, None), 72).unwrap()
    };
    let zones = [(1, zone(0.1, 0.1, 0.9, 0.9))];
    assert!(voir(0, &zones) == voir(0, &[]));
    assert!(voir(1, &zones) != voir(1, &[]));
}

#[test]
fn modifier_les_zones_ne_relit_pas_la_page() {
    let source = donnee("a4.pdf");
    let mut gardee = None;
    let mut voir = |zones: &[(u32, Zone)]| {
        let t = tache(&source, zones);
        let image = apercu_garde(moteur(), &t, 0, &style(72, None), 72, &mut gardee).unwrap();
        (image, gardee.clone().unwrap())
    };
    let (masquee, premiere) = voir(&[(0, zone(0.1, 0.1, 0.9, 0.9))]);
    let (nue, seconde) = voir(&[]);
    assert!(Arc::ptr_eq(&premiere, &seconde), "page relue");
    assert!(masquee != nue);
    let neuve = apercu(moteur(), &tache(&source, &[]), 0, &style(72, None), 72).unwrap();
    assert!(nue == neuve, "le rectangle est resté dans la page gardée");
}

#[test]
fn le_style_simple_refuse_les_zones() {
    let d = tempfile::tempdir().unwrap();
    let style = Style::Simple(OptionsSimple::nouveau(Motif::Texte("COPIE".into())));
    let source = donnee("a4.pdf");
    let taches = [
        tache(&source, &[]),
        tache(&source, &[(0, zone(0.1, 0.1, 0.2, 0.2))]),
    ];
    assert!(matches!(
        lancer(&taches, &style, d.path()),
        Err(Erreur::MasquageImpossible)
    ));
    assert!(matches!(
        apercu(moteur(), &taches[1], 0, &style, 72),
        Err(Erreur::MasquageImpossible)
    ));
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
}

#[test]
fn un_fichier_modifie_est_refuse_s_il_a_des_zones() {
    let d = tempfile::tempdir().unwrap();
    let sortie = d.path().join("sortie");
    let source = d.path().join("a.pdf");
    std::fs::copy(donnee("a4.pdf"), &source).unwrap();
    let sans_zone = Tache::nouvelle(source.clone());
    let mut avec_zone = Tache::nouvelle(source.clone());
    avec_zone.zones.insert(0, vec![zone(0.1, 0.1, 0.2, 0.2)]);
    std::fs::copy(donnee("pivote.pdf"), &source).unwrap();

    let (bilan, evenements) = lancer(&[avec_zone, sans_zone], &style(72, None), &sortie).unwrap();
    assert_eq!((bilan.reussis, bilan.echecs), (1, 1));
    assert!(evenements.iter().any(|e| matches!(
        e,
        Evenement::Echec {
            index: 0,
            erreur: Erreur::FichierModifie
        }
    )));
}
