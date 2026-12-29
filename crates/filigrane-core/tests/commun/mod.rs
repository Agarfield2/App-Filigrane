#![allow(dead_code)]
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use filigrane_core::Moteur;
use image::{Rgb, RgbImage};

pub fn moteur() -> &'static Moteur {
    static MOTEUR: OnceLock<Moteur> = OnceLock::new();
    MOTEUR.get_or_init(|| {
        let defaut = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/pdfium");
        let dossier = std::env::var_os("PDFIUM_DIR").map_or(defaut, PathBuf::from);
        Moteur::charger(&dossier).expect("lancer outils/pdfium.ps1 avant les tests")
    })
}

pub fn donnee(nom: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/donnees")
        .join(nom)
}

/// Nombre de pixels qui vérifient `test` dans un rectangle donné en parts de page.
pub fn compter(image: &RgbImage, zone: [f32; 4], test: impl Fn(&Rgb<u8>) -> bool) -> usize {
    let (l, h) = (image.width() as f32, image.height() as f32);
    let [x0, y0, x1, y1] = zone;
    let mut n = 0;
    for y in (y0 * h) as u32..(y1 * h) as u32 {
        for x in (x0 * l) as u32..(x1 * l) as u32 {
            n += usize::from(test(image.get_pixel(x, y)));
        }
    }
    n
}
