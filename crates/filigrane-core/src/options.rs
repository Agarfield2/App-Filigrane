use std::path::PathBuf;
use std::str::FromStr;

use crate::Erreur;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Couleur {
    pub r: u8,
    pub v: u8,
    pub b: u8,
}

impl Couleur {
    pub const NOIR: Self = Self { r: 0, v: 0, b: 0 };
    /// Gris foncé du style « etat » sans couleurs.
    pub const GRIS: Self = Self {
        r: 0x20,
        v: 0x20,
        b: 0x20,
    };
}

impl FromStr for Couleur {
    type Err = Erreur;

    /// Accepte uniquement la forme `#cc0000`.
    fn from_str(s: &str) -> Result<Self, Erreur> {
        let invalide = Erreur::OptionInvalide { champ: "couleur" };
        match s.strip_prefix('#') {
            Some(hexa) if hexa.len() == 6 && hexa.bytes().all(|c| c.is_ascii_hexdigit()) => {
                let n = u32::from_str_radix(hexa, 16).map_err(|_| invalide)?;
                let [_, r, v, b] = n.to_be_bytes();
                Ok(Self { r, v, b })
            }
            _ => Err(invalide),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Teinte {
    Multicolore,
    Unie(Couleur),
}

/// Style « Pièce d'identité » : pages aplaties en image.
#[derive(Debug, Clone)]
pub struct OptionsEtat {
    pub texte: String,
    pub teinte: Teinte,
    /// `None` : tirée au hasard entre 0,52 et 0,60.
    pub opacite: Option<f32>,
    /// En points, ramenée à une page A4.
    pub taille: f32,
    pub espacement: f32,
    pub angle: f32,
    /// Deux lignes sur cinq en noir plein : sur du texte noir, régler la
    /// luminosité ne suffit plus à effacer le filigrane.
    pub renforce: bool,
    pub dpi: u16,
    pub police: Option<PathBuf>,
}

impl OptionsEtat {
    pub fn nouveau(texte: &str) -> Self {
        Self {
            texte: texte.to_owned(),
            teinte: Teinte::Multicolore,
            opacite: None,
            taille: 13.5,
            espacement: 1.0,
            angle: 25.0,
            renforce: false,
            dpi: 200,
            police: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Motif {
    Texte(String),
    Logo(PathBuf),
}

/// Style « Autre PDF » : le PDF reste un PDF normal.
#[derive(Debug, Clone)]
pub struct OptionsSimple {
    pub motif: Motif,
    pub couleur: Couleur,
    /// `None` : 0,2 pour un logo ou un motif unique, sinon 1.
    pub opacite: Option<f32>,
    /// Taille du texte ou largeur du logo, en points. `None` : automatique.
    pub taille: Option<f32>,
    pub espacement: f32,
    pub angle: f32,
    pub unique: bool,
    pub dessous: bool,
    pub police: Option<PathBuf>,
}

impl OptionsSimple {
    pub fn nouveau(motif: Motif) -> Self {
        Self {
            motif,
            couleur: Couleur::NOIR,
            opacite: None,
            taille: None,
            espacement: 1.0,
            angle: 45.0,
            unique: false,
            dessous: false,
            police: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Style {
    Etat(OptionsEtat),
    Simple(OptionsSimple),
}

impl Style {
    pub fn valider(&self) -> Result<(), Erreur> {
        let (texte, opacite, taille, espacement, angle) = match self {
            Self::Etat(o) => {
                exiger((50..=400).contains(&o.dpi), "finesse")?;
                (
                    Some(&o.texte),
                    o.opacite,
                    Some(o.taille),
                    o.espacement,
                    o.angle,
                )
            }
            Self::Simple(o) => {
                let texte = match &o.motif {
                    Motif::Texte(t) => Some(t),
                    Motif::Logo(_) => None,
                };
                (texte, o.opacite, o.taille, o.espacement, o.angle)
            }
        };
        if texte.is_some_and(|t| t.trim().is_empty()) {
            return Err(Erreur::TexteVide);
        }
        exiger(opacite.is_none_or(|o| o > 0.0 && o <= 1.0), "opacité")?;
        exiger(taille.is_none_or(|t| t > 0.0 && t.is_finite()), "taille")?;
        exiger(espacement >= 0.3 && espacement.is_finite(), "espacement")?;
        exiger(angle.is_finite(), "angle")
    }
}

fn exiger(valide: bool, champ: &'static str) -> Result<(), Erreur> {
    if valide {
        Ok(())
    } else {
        Err(Erreur::OptionInvalide { champ })
    }
}

/// « Motif - Destinataire - date », sans les champs vides. `None` si motif et
/// destinataire sont vides.
pub fn composer_texte(motif: &str, destinataire: &str, date: &str) -> Option<String> {
    let mut parties: Vec<&str> = [motif.trim(), destinataire.trim()]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect();
    if parties.is_empty() {
        return None;
    }
    parties.extend(Some(date.trim()).filter(|d| !d.is_empty()));
    Some(parties.join(" - "))
}
