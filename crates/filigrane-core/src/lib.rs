//! Moteur de filigrane : aucune fonction ici n'affiche quoi que ce soit.

mod document;
mod ecriture;
mod erreurs;
mod fichiers;
#[cfg(windows)]
mod memoire;
mod options;
mod pages;
mod parametres;
mod police;
mod rendu_etat;
mod rendu_simple;
mod service;
mod zones;

pub use document::{Document, Moteur, PageImage};
pub use ecriture::{assembler_pdf, enregistrer, PageJpeg};
pub use erreurs::Erreur;
pub use fichiers::{est_accepte, est_photo, fichiers_du_dossier};
#[cfg(windows)]
pub use memoire::plafonner_memoire;
pub use options::{composer_texte, Couleur, Motif, OptionsEtat, OptionsSimple, Style, Teinte};
pub use pages::{extraire_pages, Pages};
pub use parametres::ParametresRendu;
pub use police::{normaliser_texte, Police};
pub use rendu_etat::filigraner;
pub use rendu_simple::filigraner_pdf;
pub use service::{
    apercu, apercu_garde, reunir, traiter_lot, Bilan, Evenement, PageGardee, Reunion, Tache,
};
pub use zones::{masquer, Zone, Zones};
