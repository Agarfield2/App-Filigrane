use std::io::ErrorKind;

use filigrane_core::Erreur;
use serde::Serialize;

/// Ce que l'interface affiche. Jamais de chemin ni de détail technique.
#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub code: &'static str,
    pub texte: String,
}

impl Message {
    pub fn nouveau(code: &'static str, texte: impl Into<String>) -> Self {
        Self {
            code,
            texte: texte.into(),
        }
    }
}

impl From<&Erreur> for Message {
    fn from(erreur: &Erreur) -> Self {
        let (code, texte) = match erreur {
            Erreur::TexteVide => ("texte", "Indique un destinataire ou un motif."),
            Erreur::OptionInvalide { champ } => {
                return Self::nouveau(
                    "reglage",
                    format!("Ce réglage n'est pas valable : {champ}."),
                );
            }
            Erreur::CaractereManquant(c) => {
                let texte = format!("Le caractère « {c} » ne peut pas être dessiné. Retire-le.");
                return Self::nouveau("texte", texte);
            }
            Erreur::TexteTropLong => (
                "texte",
                "Ce texte ne tient pas en entier sur la page. Raccourcis-le, ou réduis la taille ou l'espacement.",
            ),
            Erreur::LogoTropGrand => (
                "reglage",
                "Ce logo ne tient pas en entier sur la page. Réduis sa taille.",
            ),
            Erreur::FormatNonPrisEnCharge => (
                "format",
                "Ce format n'est pas pris en charge. Utilise un PDF, JPG ou PNG.",
            ),
            Erreur::MotDePasseRequis => ("mot_de_passe", "Ce PDF demande un mot de passe."),
            Erreur::MotDePasseIncorrect => ("mot_de_passe_incorrect", "Mot de passe incorrect."),
            Erreur::PdfIllisible => ("illisible", "Ce PDF est abîmé ou illisible."),
            Erreur::PdfVide => ("illisible", "Ce PDF ne contient aucune page."),
            Erreur::PhotoIllisible => ("illisible", "Cette image est abîmée ou illisible."),
            Erreur::PhotoTropGrande => (
                "illisible",
                "Cette image est trop grande. Réduis-la avant de l'ajouter.",
            ),
            Erreur::PoliceIllisible => (
                "reglage",
                "Cette police est illisible. Choisis-en une autre.",
            ),
            Erreur::MasquageImpossible => (
                "masquage",
                "Les zones masquées demandent le choix « Pièce d'identité, justificatif ».",
            ),
            Erreur::PagesInvalides => ("pages", "Ce choix de pages n'est pas valable."),
            Erreur::PagesImpossibles => (
                "pages",
                "Les pages de ce PDF ne peuvent pas être séparées sans risque. Garde-les toutes, ou choisis « Pièce d'identité, justificatif ».",
            ),
            Erreur::FichierModifie => (
                "masquage",
                "Ce fichier a changé depuis son ajout. Retire-le, ajoute-le de nouveau, puis refais tes choix de pages et de zones.",
            ),
            Erreur::Annule => ("annule", "Traitement annulé."),
            // Partage ou verrou refusé par Windows : Rust n'a pas de nom pour ces erreurs
            Erreur::Io(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) => (
                "acces",
                "Ce fichier est ouvert dans un autre programme. Ferme-le, puis recommence.",
            ),
            Erreur::Io(e) => match e.kind() {
                ErrorKind::NotFound => (
                    "acces",
                    "Fichier introuvable : il a été déplacé ou supprimé.",
                ),
                ErrorKind::PermissionDenied => (
                    "acces",
                    "Accès refusé. Choisis un autre dossier d'enregistrement.",
                ),
                ErrorKind::StorageFull => ("acces", "Il n'y a plus de place sur le disque."),
                _ => ("acces", "Impossible de lire ou d'enregistrer le fichier."),
            },
            Erreur::Pdfium(_) => ("illisible", "Ce PDF n'a pas pu être traité."),
        };
        Self::nouveau(code, texte)
    }
}

impl From<Erreur> for Message {
    fn from(erreur: Erreur) -> Self {
        Self::from(&erreur)
    }
}
