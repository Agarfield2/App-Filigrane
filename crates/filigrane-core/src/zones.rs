use std::collections::BTreeMap;

use image::{Rgb, RgbImage};
use serde::{Deserialize, Serialize};

use crate::Erreur;

/// Rectangle à masquer, en parts de la page affichée : (0, 0) en haut à gauche,
/// (1, 1) en bas à droite.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// Zones de chaque page, numérotée dès 0.
pub type Zones = BTreeMap<u32, Vec<Zone>>;

impl Zone {
    /// Remet les coins dans l'ordre et borne le rectangle à la page.
    pub fn nouvelle(x0: f64, y0: f64, x1: f64, y1: f64) -> Result<Self, Erreur> {
        let invalide = Err(Erreur::OptionInvalide { champ: "zone" });
        if ![x0, y0, x1, y1].iter().all(|c| c.is_finite()) {
            return invalide;
        }
        let borner = |c: f64| c.clamp(0.0, 1.0);
        let zone = Self {
            x0: borner(x0.min(x1)),
            y0: borner(y0.min(y1)),
            x1: borner(x0.max(x1)),
            y1: borner(y0.max(y1)),
        };
        if zone.x0 < zone.x1 && zone.y0 < zone.y1 {
            Ok(zone)
        } else {
            invalide
        }
    }
}

/// Remplace les zones par du noir opaque. Un pixel touché en partie est couvert.
pub fn masquer(image: &mut RgbImage, zones: &[Zone]) {
    let (largeur, hauteur) = image.dimensions();
    let bornes = |debut: f64, fin: f64, cote: u32| {
        let cote_f = f64::from(cote);
        let fin = ((fin * cote_f).ceil() as u32).min(cote);
        (debut * cote_f).floor() as u32..fin
    };
    for zone in zones {
        for y in bornes(zone.y0, zone.y1, hauteur) {
            for x in bornes(zone.x0, zone.x1, largeur) {
                image.put_pixel(x, y, Rgb([0; 3]));
            }
        }
    }
}
