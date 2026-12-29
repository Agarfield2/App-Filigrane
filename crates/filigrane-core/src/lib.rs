//! Moteur de filigrane : aucune fonction ici n'affiche quoi que ce soit.

mod erreurs;
mod options;
mod parametres;

pub use erreurs::Erreur;
pub use options::{composer_texte, Couleur, Motif, OptionsEtat, OptionsSimple, Style, Teinte};
pub use parametres::ParametresRendu;
