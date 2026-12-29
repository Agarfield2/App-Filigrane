use std::path::Path;

use ab_glyph::{Font, FontVec, PxScale, PxScaleFont, ScaleFont};

use crate::Erreur;

pub(crate) const EMBARQUEE: &[u8] = include_bytes!("../assets/LiberationSans-Regular.ttf");

pub struct Police {
    police: FontVec,
    octets: Vec<u8>,
}

impl Police {
    /// Liberation Sans : latin, grec et cyrillique.
    pub fn embarquee() -> Self {
        Self::depuis_octets(EMBARQUEE.to_vec()).expect("police embarquée valide")
    }

    pub fn depuis_fichier(chemin: &Path) -> Result<Self, Erreur> {
        Self::depuis_octets(std::fs::read(chemin)?)
    }

    pub(crate) fn choisir(chemin: Option<&Path>) -> Result<Self, Erreur> {
        chemin.map_or_else(|| Ok(Self::embarquee()), Self::depuis_fichier)
    }

    fn depuis_octets(octets: Vec<u8>) -> Result<Self, Erreur> {
        let police = FontVec::try_from_vec(octets.clone()).map_err(|_| Erreur::PoliceIllisible)?;
        if police.units_per_em().is_none_or(|u| u <= 0.0) {
            return Err(Erreur::PoliceIllisible);
        }
        Ok(Self { police, octets })
    }

    /// Refuse un texte qui ne pourrait pas être dessiné correctement.
    pub fn verifier(&self, texte: &str) -> Result<(), Erreur> {
        match texte
            .chars()
            .find(|c| de_droite_a_gauche(*c) || self.police.glyph_id(*c).0 == 0)
        {
            Some(c) => Err(Erreur::CaractereManquant(c)),
            None => Ok(()),
        }
    }

    pub(crate) fn octets(&self) -> &[u8] {
        &self.octets
    }

    /// `pixels` : taille du cadratin, comme dans un traitement de texte.
    pub(crate) fn a_la_taille(&self, pixels: f32) -> PxScaleFont<&FontVec> {
        let unites = self.police.units_per_em().unwrap_or(1000.0);
        let echelle = pixels * self.police.height_unscaled() / unites;
        self.police.as_scaled(PxScale::from(echelle))
    }

    /// Largeur du texte pour une taille de 1.
    pub(crate) fn largeur(&self, texte: &str) -> f32 {
        // Mesure à grande taille pour garder de la précision
        let police = self.a_la_taille(1000.0);
        texte
            .chars()
            .map(|c| police.h_advance(police.glyph_id(c)))
            .sum::<f32>()
            / 1000.0
    }
}

fn de_droite_a_gauche(c: char) -> bool {
    matches!(c, '\u{0590}'..='\u{08FF}' | '\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}

/// Met le texte sur une seule ligne.
pub fn normaliser_texte(texte: &str) -> String {
    texte
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|mot| !mot.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
