//! Moteur de filigrane : aucune fonction ici n'affiche quoi que ce soit.

mod document;
mod erreurs;
mod options;
mod parametres;

pub use document::{Document, Moteur, PageImage};
pub use erreurs::Erreur;
pub use options::{composer_texte, Couleur, Motif, OptionsEtat, OptionsSimple, Style, Teinte};
pub use parametres::ParametresRendu;
