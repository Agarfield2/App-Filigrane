//! Style « etat » : lignes ondulées, halo flou, page aplatie.
//!
//! Méthode et coefficients issus de MTES-MCT/DossierFacile-Backend (licence MIT).

use ab_glyph::ScaleFont;
use image::RgbImage;

use crate::document::A4;
use crate::police::{normaliser_texte, Police};
use crate::{Couleur, OptionsEtat, ParametresRendu, Teinte};

/// Gris, noir, noir léger, bleu nuit, rouge, avec leur opacité propre.
const TEINTES: [([u8; 3], u8); 5] = [
    ([64, 64, 64], 255),
    ([32, 32, 32], 220),
    ([0, 0, 0], 110),
    ([0, 0, 91], 170),
    ([255, 0, 0], 170),
];
/// Diagonale d'une page A4 à 150 dpi, à laquelle se rapportent les coefficients.
const DIAGONALE_REF: f32 = 2148.0;
/// Plus petite taille de texte, en points sur une page A4.
const TAILLE_MIN: f32 = 2.2;

/// Calque carré, couleurs prémultipliées par leur opacité.
struct Calque {
    cote: usize,
    px: Vec<[u8; 4]>,
}

impl Calque {
    fn vide(cote: usize) -> Self {
        Self {
            cote,
            px: vec![[0; 4]; cote * cote],
        }
    }

    /// Pose une couleur par-dessus un pixel.
    fn poser(&mut self, x: usize, y: usize, couleur: [u8; 3], opacite: f32) {
        let p = &mut self.px[y * self.cote + x];
        let source = [couleur[0], couleur[1], couleur[2], 255];
        for (canal, s) in p.iter_mut().zip(source) {
            let valeur = f32::from(s) * opacite + f32::from(*canal) * (1.0 - opacite);
            *canal = valeur.round() as u8;
        }
    }

    /// Lecture interpolée ; les coordonnées désignent des centres de pixels.
    fn lire(&self, x: f32, y: f32) -> [f32; 4] {
        let max = (self.cote - 1) as f32;
        let (x, y) = (x.clamp(0.0, max), y.clamp(0.0, max));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.cote - 1), (y0 + 1).min(self.cote - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let (haut, bas) = (y0 * self.cote, y1 * self.cote);
        let coins = [
            self.px[haut + x0],
            self.px[haut + x1],
            self.px[bas + x0],
            self.px[bas + x1],
        ];
        if coins == [[0; 4]; 4] {
            return [0.0; 4];
        }
        let poids = [
            (1.0 - fx) * (1.0 - fy),
            fx * (1.0 - fy),
            (1.0 - fx) * fy,
            fx * fy,
        ];
        std::array::from_fn(|c| (0..4).map(|i| f32::from(coins[i][c]) * poids[i]).sum())
    }

    /// Même calque, `facteur` fois plus petit, par moyenne.
    fn reduire(&self, facteur: usize) -> Self {
        let cote = self.cote.div_ceil(facteur);
        let mut reduit = Self::vide(cote);
        for y in 0..cote {
            for x in 0..cote {
                let mut somme = [0u32; 4];
                for sy in y * facteur..((y + 1) * facteur).min(self.cote) {
                    let ligne = sy * self.cote;
                    let fin = ((x + 1) * facteur).min(self.cote);
                    for p in &self.px[ligne + x * facteur..ligne + fin] {
                        for (s, c) in somme.iter_mut().zip(p) {
                            *s += u32::from(*c);
                        }
                    }
                }
                let n = (facteur * facteur) as u32;
                reduit.px[y * cote + x] = somme.map(|s| ((s + n / 2) / n) as u8);
            }
        }
        reduit
    }

    fn flouter(&self, sigma: f32) -> Self {
        let rayon = (sigma * 3.0).ceil() as isize;
        let noyau: Vec<f32> = (-rayon..=rayon)
            .map(|i| (-((i * i) as f32) / (2.0 * sigma * sigma)).exp())
            .collect();
        let total: f32 = noyau.iter().sum();
        let max = self.cote as isize - 1;
        // Chaque passe floute les lignes puis transpose : deux passes suffisent
        let passe = |source: &[[f32; 4]]| -> Vec<[f32; 4]> {
            let mut res = vec![[0.0; 4]; source.len()];
            for y in 0..self.cote {
                for x in 0..self.cote {
                    let mut somme = [0.0; 4];
                    for (k, poids) in noyau.iter().enumerate() {
                        let sx = (x as isize + k as isize - rayon).clamp(0, max) as usize;
                        for (s, c) in somme.iter_mut().zip(source[y * self.cote + sx]) {
                            *s += c * poids;
                        }
                    }
                    res[x * self.cote + y] = somme.map(|s| s / total);
                }
            }
            res
        };
        let depart: Vec<[f32; 4]> = self.px.iter().map(|p| p.map(f32::from)).collect();
        let px = passe(&passe(&depart))
            .iter()
            .map(|p| p.map(|c| c.round() as u8))
            .collect();
        Self {
            cote: self.cote,
            px,
        }
    }
}

/// Applique le filigrane sur une page déjà convertie en image.
pub fn filigraner(
    page: &RgbImage,
    opt: &OptionsEtat,
    p: &ParametresRendu,
    police: &Police,
) -> RgbImage {
    let (largeur, hauteur) = page.dimensions();
    let cote = (largeur as f32).hypot(hauteur as f32).ceil().max(1.0) as usize;
    let diag = cote as f32;
    let lignes = dessiner_lignes(cote, largeur.min(hauteur) as f32 / A4.0, opt, p, police);

    // Halo : le même texte, très flou, qui ternit légèrement le fond.
    // Calculé en petit : un flou aussi large n'a pas de détail à perdre.
    let sigma = 18.0 * diag / DIAGONALE_REF;
    let facteur = (sigma / 3.0).max(1.0) as usize;
    let halo = lignes.reduire(facteur).flouter(sigma / facteur as f32);

    let amplitude = 28.0 * diag / DIAGONALE_REF;
    let (sin, cos) = opt.angle.to_radians().sin_cos();
    let marge_x = ((cote - largeur as usize) / 2) as f32;
    let marge_y = ((cote - hauteur as usize) / 2) as f32;
    let centre = diag / 2.0;

    let mut resultat = page.clone();
    for (px, py, pixel) in resultat.enumerate_pixels_mut() {
        // Position avant rotation, en centres de pixels
        let dx = px as f32 + marge_x + 0.5 - centre;
        let dy = py as f32 + marge_y + 0.5 - centre;
        let x = cos * dx - sin * dy + centre - 0.5;
        let y = sin * dx + cos * dy + centre - 0.5;

        // L'ondulation gêne l'effacement automatique
        let vague = (x * 12.0 / diag).sin().powi(2);
        let texte = lignes.lire(x, y + amplitude * (y * 8.0 / diag).sin() * vague);
        let f = facteur as f32;
        let flou = halo.lire((x + 0.5) / f - 0.5, (y + 0.5) / f - 0.5);

        let reste_halo = 1.0 - flou[3] / 255.0;
        let reste_page = (1.0 - texte[3] / 255.0) * reste_halo;
        for c in 0..3 {
            let valeur = flou[c] + texte[c] * reste_halo + f32::from(pixel[c]) * reste_page;
            pixel[c] = valeur.round().clamp(0.0, 255.0) as u8;
        }
    }
    resultat
}

/// Répète le texte sur des lignes horizontales. `pt` : pixels par point.
fn dessiner_lignes(
    cote: usize,
    pt: f32,
    opt: &OptionsEtat,
    p: &ParametresRendu,
    police: &Police,
) -> Calque {
    let mut calque = Calque::vide(cote);
    let diag = cote as f32;
    let police = police.a_la_taille((opt.taille.max(TAILLE_MIN) * pt).clamp(1.0, diag.max(1.0)));
    let opacite = opt.opacite.unwrap_or(p.opacite);
    let motif: Vec<_> = (normaliser_texte(&opt.texte) + "   ")
        .chars()
        .map(|c| police.glyph_id(c))
        .collect();
    if motif.iter().map(|g| police.h_advance(*g)).sum::<f32>() <= 0.0 {
        return calque;
    }

    let pas = diag / p.divisions * opt.espacement;
    let demi_hauteur = (police.ascent() + police.descent()) / 2.0;
    for (i, teinte) in p.teintes.iter().enumerate() {
        let milieu = pas * (p.decalage + i as f32);
        if milieu >= diag {
            break;
        }
        let (couleur, alpha) = match opt.teinte {
            Teinte::Multicolore => TEINTES[usize::from(*teinte) % TEINTES.len()],
            Teinte::Unie(Couleur { r, v, b }) => ([r, v, b], 255),
        };
        let force = f32::from(alpha) / 255.0 * opacite;

        let mut x = 0.0;
        let mut precedent = None;
        for glyphe in motif.iter().cycle() {
            if let Some(avant) = precedent {
                x += police.kern(avant, *glyphe);
            }
            if x >= diag {
                break;
            }
            let place = glyphe
                .with_scale_and_position(police.scale(), ab_glyph::point(x, milieu + demi_hauteur));
            if let Some(contour) = police.outline_glyph(place) {
                let coin = contour.px_bounds().min;
                contour.draw(|gx, gy, couverture| {
                    let (cx, cy) = (coin.x + gx as f32, coin.y + gy as f32);
                    if cx >= 0.0 && cy >= 0.0 && cx < diag && cy < diag {
                        let couverture = couverture.clamp(0.0, 1.0);
                        calque.poser(cx as usize, cy as usize, couleur, couverture * force);
                    }
                });
            }
            x += police.h_advance(*glyphe);
            precedent = Some(*glyphe);
        }
    }
    calque
}
