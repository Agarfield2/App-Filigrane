use std::path::Path;

use filigrane_core::{
    composer_texte, Couleur, Erreur, Motif, OptionsEtat, OptionsSimple, Style, Teinte,
};
use serde::{Deserialize, Serialize};

/// Ce que la personne écrit. Jamais enregistré sur le disque.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Saisie {
    pub motif: String,
    pub destinataire: String,
    pub date: String,
    /// Remplace les champs précédents s'il est rempli.
    pub libre: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Usage {
    Identite,
    Interne,
}

/// Réglages d'aspect, les seuls gardés d'une fois sur l'autre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Apparence {
    pub usage: Usage,
    /// `auto`, `gris` ou une couleur `#cc0000`.
    pub teinte: String,
    pub opacite: Option<f32>,
    pub taille: Option<f32>,
    pub espacement: f32,
    pub angle: Option<f32>,
    pub finesse: u16,
    pub renforce: bool,
    pub unique: bool,
    pub dessous: bool,
}

impl Default for Apparence {
    fn default() -> Self {
        Self {
            usage: Usage::Identite,
            teinte: "auto".into(),
            opacite: None,
            taille: None,
            espacement: 1.0,
            angle: None,
            finesse: 200,
            renforce: false,
            unique: false,
            dessous: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Reglages {
    pub saisie: Saisie,
    pub apparence: Apparence,
}

/// Plus bas, le filigrane est presque invisible.
const OPACITE_MIN: f32 = 0.1;

impl Reglages {
    /// `logo` ne sert qu'aux documents internes.
    pub fn style(&self, logo: Option<&Path>, police: Option<&Path>) -> Result<Style, Erreur> {
        let a = &self.apparence;
        if a.opacite.is_some_and(|o| o < OPACITE_MIN) {
            return Err(Erreur::OptionInvalide {
                champ: "opacité, 10 % au moins",
            });
        }
        let couleur = match a.teinte.as_str() {
            "auto" => None,
            "gris" => Some(Couleur::GRIS),
            hexa => Some(hexa.parse()?),
        };
        let police = police.map(Path::to_owned);
        let style = match (a.usage, logo) {
            (Usage::Identite, _) => {
                let base = OptionsEtat::nouveau(&self.texte()?);
                Style::Etat(OptionsEtat {
                    teinte: couleur.map_or(Teinte::Multicolore, Teinte::Unie),
                    opacite: a.opacite,
                    taille: a.taille.unwrap_or(base.taille),
                    espacement: a.espacement,
                    angle: a.angle.unwrap_or(base.angle),
                    renforce: a.renforce,
                    dpi: a.finesse,
                    police,
                    ..base
                })
            }
            (Usage::Interne, logo) => {
                let motif = match logo {
                    Some(logo) => Motif::Logo(logo.to_owned()),
                    None => Motif::Texte(self.texte()?),
                };
                let base = OptionsSimple::nouveau(motif);
                Style::Simple(OptionsSimple {
                    couleur: couleur.unwrap_or(base.couleur),
                    opacite: a.opacite,
                    taille: a.taille,
                    espacement: a.espacement,
                    angle: a.angle.unwrap_or(base.angle),
                    unique: a.unique,
                    dessous: a.dessous,
                    police,
                    ..base
                })
            }
        };
        style.valider()?;
        Ok(style)
    }

    fn texte(&self) -> Result<String, Erreur> {
        let s = &self.saisie;
        match s.libre.trim() {
            "" => composer_texte(&s.motif, &s.destinataire, &s.date).ok_or(Erreur::TexteVide),
            libre => Ok(libre.to_owned()),
        }
    }
}
