//! Logique de l'application, sans interface : elle se teste sans ouvrir de fenêtre.

mod messages;
mod ouverture;
mod preferences;
mod rapports;
mod reglages;
mod session;

pub use messages::Message;
pub use ouverture::chemins_recus;
pub use preferences::{enregistrer_preferences, lire_preferences};
pub use rapports::effacer_rapports;
pub use reglages::{Apparence, Reglages, Saisie, Usage};
pub use session::{
    BilanVu, Choix, EtatFichier, FichierVu, Portee, Progression, Repetition, Sens, Session,
};
