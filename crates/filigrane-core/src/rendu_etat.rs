//! Style « etat » : lignes ondulées, halo flou, page aplatie.
//!
//! Méthode et coefficients issus de MTES-MCT/DossierFacile-Backend (licence MIT).

use std::ops::Add;

use ab_glyph::ScaleFont;
use image::RgbImage;
use rayon::prelude::*;

use crate::document::A4;
use crate::police::{normaliser_texte, Police};
use crate::{Couleur, Erreur, OptionsEtat, ParametresRendu, Teinte};

/// Gris, noir, noir léger, bleu nuit, rouge, avec leur opacité propre.
const TEINTES: [([u8; 3], u8); 5] = [
    ([64, 64, 64], 255),
    ([32, 32, 32], 220),
    ([0, 0, 0], 110),
    ([0, 0, 91], 170),
    ([255, 0, 0], 170),
];
/// Teintes remplacées par du noir plein quand le filigrane est renforcé.
const RENFORCEES: [u8; 2] = [1, 2];
/// Diagonale d'une page A4 à 150 dpi, à laquelle se rapportent les coefficients.
const DIAGONALE_REF: f32 = 2148.0;
/// Hauteur de l'ondulation, à la diagonale de référence.
const AMPLITUDE: f32 = 28.0;
/// Plus petite taille de texte, en points sur une page A4.
const TAILLE_MIN: f32 = 2.2;

/// Lignes qui doivent montrer tout le texte ; sinon il se poursuit de ligne en ligne.
const LIGNES_ENTIERES: usize = 3;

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

    /// Pour chaque rangée, y a-t-il de la couleur à moins de `portee` rangées ?
    fn rangees_occupees(&self, portee: usize) -> Vec<bool> {
        let mut proches = vec![false; self.cote];
        for (y, rangee) in self.px.chunks_exact(self.cote).enumerate() {
            if rangee.iter().any(|p| *p != [0; 4]) {
                let fin = (y + portee + 1).min(self.cote);
                proches[y.saturating_sub(portee)..fin].fill(true);
            }
        }
        proches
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
///
/// Échoue si le texte ne peut pas apparaître en entier sur la page.
pub fn filigraner(
    page: &RgbImage,
    opt: &OptionsEtat,
    p: &ParametresRendu,
    police: &Police,
) -> Result<RgbImage, Erreur> {
    let (largeur, hauteur) = page.dimensions();
    let cote = (largeur as f32).hypot(hauteur as f32).ceil().max(1.0) as usize;
    let diag = cote as f32;
    let lignes = dessiner_lignes(cote, (largeur, hauteur), opt, p, police)?;

    // Halo : le même texte, très flou, qui ternit légèrement le fond.
    // Calculé en petit : un flou aussi large n'a pas de détail à perdre.
    let sigma = 18.0 * diag / DIAGONALE_REF;
    let facteur = (sigma / 3.0).max(1.0) as usize;
    let halo = lignes.reduire(facteur).flouter(sigma / facteur as f32);

    let amplitude = AMPLITUDE * diag / DIAGONALE_REF;
    let (sin, cos) = opt.angle.to_radians().sin_cos();
    let marge_x = ((cote - largeur as usize) / 2) as f32;
    let marge_y = ((cote - hauteur as usize) / 2) as f32;
    let centre = diag / 2.0;

    // Rien à dessiner loin d'une ligne : la page y reste telle quelle
    let portee = amplitude.ceil() as usize + 2;
    let texte_proche = lignes.rangees_occupees(portee);
    let halo_proche = halo.rangees_occupees(1);
    let rangee = |y: f32, cote: usize| (y.max(0.0) as usize).min(cote - 1);
    let f = facteur as f32;

    let mut resultat = page.clone();
    let octets_ligne = largeur as usize * 3;
    let lignes_page = resultat.par_chunks_mut(octets_ligne).enumerate();
    lignes_page.for_each(|(py, ligne)| {
        for (px, pixel) in ligne.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            // Position avant rotation, en centres de pixels
            let dx = px as f32 + marge_x + 0.5 - centre;
            let dy = py as f32 + marge_y + 0.5 - centre;
            let y = sin * dx + cos * dy + centre - 0.5;
            let y_halo = (y + 0.5) / f - 0.5;
            let avec_texte = texte_proche[rangee(y, lignes.cote)];
            let avec_halo = halo_proche[rangee(y_halo, halo.cote)];
            if !avec_texte && !avec_halo {
                continue;
            }
            let x = cos * dx - sin * dy + centre - 0.5;

            // L'ondulation gêne l'effacement automatique
            let texte = if avec_texte {
                let vague = (x * 12.0 / diag).sin().powi(2);
                lignes.lire(x, y + amplitude * (y * 8.0 / diag).sin() * vague)
            } else {
                [0.0; 4]
            };
            let flou = if avec_halo {
                halo.lire((x + 0.5) / f - 0.5, y_halo)
            } else {
                [0.0; 4]
            };

            let reste_halo = 1.0 - flou[3] / 255.0;
            let reste_page = (1.0 - texte[3] / 255.0) * reste_halo;
            for c in 0..3 {
                let valeur = flou[c] + texte[c] * reste_halo + f32::from(pixel[c]) * reste_page;
                pixel[c] = valeur.round().clamp(0.0, 255.0) as u8;
            }
        }
    });
    Ok(resultat)
}

/// Partie d'une ligne qui reste dans la page après rotation, ou `None`.
///
/// `milieu` et `marge` : position de la ligne et demi-hauteur qu'elle occupe.
fn partie_visible(
    cote: usize,
    (largeur, hauteur): (u32, u32),
    angle: f32,
    milieu: f32,
    marge: f32,
) -> Option<(f32, f32)> {
    let (sin, cos) = angle.to_radians().sin_cos();
    let centre = cote as f32 / 2.0;
    let (mut debut, mut fin) = (0.0, cote as f32);
    for y in [milieu - marge - centre, milieu + marge - centre] {
        // Un point (x, y) de la ligne est dans la page si, une fois tourné, il
        // respecte |a·x + b| <= demi pour la largeur et pour la hauteur
        for (a, b, demi) in [
            (cos, sin * y, largeur as f32 / 2.0),
            (-sin, cos * y, hauteur as f32 / 2.0),
        ] {
            if a.abs() < 1e-6 {
                if b.abs() > demi {
                    return None;
                }
                continue;
            }
            let (u, v) = ((-demi - b) / a, (demi - b) / a);
            debut = u.min(v).add(centre).max(debut);
            fin = u.max(v).add(centre).min(fin);
        }
    }
    (debut < fin).then_some((debut, fin))
}

/// Début du texte sur chaque ligne, pour qu'il soit lisible en entier.
///
/// Un texte court part du même point partout, comme dans le script d'origine.
/// Un texte trop long pour une ligne se poursuit sur la suivante.
fn departs(
    visibles: &[Option<(f32, f32)>],
    texte: f32,
    periode: f32,
    reprise: f32,
) -> Result<Vec<f32>, Erreur> {
    let entier = |(debut, fin): &(f32, f32)| (debut / periode).ceil() * periode + texte <= *fin;
    if visibles.iter().flatten().filter(|v| entier(v)).count() >= LIGNES_ENTIERES {
        return Ok(vec![0.0; visibles.len()]);
    }
    let (mut lu, mut complet) = (0.0, false);
    let departs = visibles
        .iter()
        .map(|visible| {
            let Some((debut, fin)) = visible else {
                return 0.0;
            };
            let depart = (debut - lu).rem_euclid(periode) - periode;
            complet |= lu + fin - debut >= texte;
            // Reprend un peu avant la coupure, pour ne perdre aucune lettre
            lu += (fin - debut - reprise).max(0.0);
            depart
        })
        .collect();
    if complet {
        Ok(departs)
    } else {
        Err(Erreur::TexteTropLong)
    }
}

/// Répète le texte sur des lignes horizontales.
fn dessiner_lignes(
    cote: usize,
    page: (u32, u32),
    opt: &OptionsEtat,
    p: &ParametresRendu,
    police: &Police,
) -> Result<Calque, Erreur> {
    let mut calque = Calque::vide(cote);
    let diag = cote as f32;
    // Pixels par point
    let pt = page.0.min(page.1) as f32 / A4.0;
    let police = police.a_la_taille((opt.taille.max(TAILLE_MIN) * pt).clamp(1.0, diag.max(1.0)));
    let opacite = opt.opacite.unwrap_or(p.opacite);
    let motif: Vec<_> = (normaliser_texte(&opt.texte) + "   ")
        .chars()
        .map(|c| police.glyph_id(c))
        .collect();
    // Longueur d'une répétition, puis du texte sans l'espace qui le suit
    let avances = |glyphes: &[ab_glyph::GlyphId]| -> f32 {
        let paires = glyphes.windows(2).map(|g| police.kern(g[0], g[1]));
        glyphes.iter().map(|g| police.h_advance(*g)).sum::<f32>() + paires.sum::<f32>()
    };
    let retour = police.kern(motif[motif.len() - 1], motif[0]);
    let periode = avances(&motif) + retour;
    let texte = avances(&motif[..motif.len() - 3]);
    if texte <= 0.0 || periode <= 0.0 {
        return Err(Erreur::TexteVide);
    }

    let pas = diag / p.divisions * opt.espacement;
    let demi_hauteur = (police.ascent() + police.descent()) / 2.0;
    let milieux: Vec<f32> = (0..p.teintes.len())
        .map(|i| pas * (p.decalage + i as f32))
        .take_while(|milieu| *milieu < diag)
        .collect();
    let marge = AMPLITUDE * diag / DIAGONALE_REF + demi_hauteur;
    let visibles: Vec<_> = milieux
        .iter()
        .map(|m| partie_visible(cote, page, opt.angle, *m, marge))
        .collect();
    let departs = departs(&visibles, texte, periode, 2.0 * police.height())?;

    for ((milieu, depart), teinte) in milieux.iter().zip(departs).zip(&p.teintes) {
        let (couleur, alpha) = match opt.teinte {
            Teinte::Multicolore => TEINTES[usize::from(*teinte) % TEINTES.len()],
            Teinte::Unie(Couleur { r, v, b }) => ([r, v, b], 255),
        };
        let (couleur, force) = if opt.renforce && RENFORCEES.contains(teinte) {
            ([0; 3], 1.0)
        } else {
            (couleur, f32::from(alpha) / 255.0 * opacite)
        };

        let mut x = depart;
        let mut precedent = None;
        for glyphe in motif.iter().cycle() {
            if let Some(avant) = precedent {
                x += police.kern(avant, *glyphe);
            }
            if x >= diag {
                break;
            }
            let place = glyphe.with_scale_and_position(
                police.scale(),
                ab_glyph::point(x, *milieu + demi_hauteur),
            );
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
    Ok(calque)
}
