/// Causes d'échec. Les messages restent neutres : ni nom de fichier, ni texte saisi.
#[derive(Debug, thiserror::Error)]
pub enum Erreur {
    #[error("texte du filigrane vide")]
    TexteVide,
    #[error("réglage invalide : {champ}")]
    OptionInvalide { champ: &'static str },
    #[error("caractère absent de la police : {0}")]
    CaractereManquant(char),
    #[error("le texte ne tient pas en entier sur la page")]
    TexteTropLong,
    #[error("le logo ne tient pas en entier sur la page")]
    LogoTropGrand,
    #[error("format non pris en charge")]
    FormatNonPrisEnCharge,
    #[error("PDF protégé par un mot de passe")]
    MotDePasseRequis,
    #[error("mot de passe incorrect")]
    MotDePasseIncorrect,
    #[error("PDF illisible")]
    PdfIllisible,
    #[error("PDF sans page")]
    PdfVide,
    #[error("photo illisible")]
    PhotoIllisible,
    #[error("photo trop grande")]
    PhotoTropGrande,
    #[error("police illisible")]
    PoliceIllisible,
    #[error("zones masquées impossibles avec ce style")]
    MasquageImpossible,
    #[error("choix de pages invalide")]
    PagesInvalides,
    #[error("pages impossibles à séparer")]
    PagesImpossibles,
    #[error("fichier modifié depuis son ajout")]
    FichierModifie,
    #[error("traitement annulé")]
    Annule,
    #[error("accès au fichier impossible : {0}")]
    Io(#[from] std::io::Error),
    #[error("moteur PDF : {0}")]
    Pdfium(String),
}
