//! Moteur de filigrane : aucune fonction ici n'affiche quoi que ce soit.

mod document;
mod erreurs;
mod options;
mod parametres;
mod police;
mod rendu_etat;

pub use document::{Document, Moteur, PageImage};
pub use erreurs::Erreur;
pub use options::{composer_texte, Couleur, Motif, OptionsEtat, OptionsSimple, Style, Teinte};
pub use parametres::ParametresRendu;
pub use police::{normaliser_texte, Police};
pub use rendu_etat::filigraner;
