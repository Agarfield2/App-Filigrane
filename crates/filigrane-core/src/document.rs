use std::io::Cursor;
use std::path::{absolute, Path};

use image::imageops::{overlay, resize, FilterType};
use image::{DynamicImage, ImageDecoder, ImageReader, Rgb, RgbImage, RgbaImage};
use pdfium_render::prelude::*;

use crate::Erreur;

/// Page A4 portrait, en points.
pub(crate) const A4: (f32, f32) = (595.28, 841.89);
const PIXELS_MAX: f64 = 16_000_000.0;
/// Au-dessus des plus grands capteurs de téléphone (200 millions de pixels).
const PIXELS_PHOTO_MAX: u64 = 210_000_000;
const DIAGONALE_MAX: f64 = 5000.0;

/// Accès à PDFium. Un seul par programme.
pub struct Moteur {
    pub(crate) pdfium: Pdfium,
}

impl Moteur {
    /// Charge la `pdfium.dll` livrée à côté du programme.
    ///
    /// En développement seulement, `PDFIUM_DIR` peut désigner un autre dossier.
    pub fn installe() -> Result<Self, Erreur> {
        #[cfg(debug_assertions)]
        if let Some(dossier) = std::env::var_os("PDFIUM_DIR") {
            return Self::charger(Path::new(&dossier));
        }
        let programme = std::env::current_exe()?;
        Self::charger(programme.parent().unwrap_or(Path::new(".")))
    }

    /// Charge `pdfium.dll` depuis ce dossier précis, jamais depuis le PATH.
    pub fn charger(dossier_dll: &Path) -> Result<Self, Erreur> {
        let dll = absolute(dossier_dll)?.join(Pdfium::pdfium_platform_library_name());
        let liaisons = Pdfium::bind_to_library(dll)?;
        Ok(Self {
            pdfium: Pdfium::new(liaisons),
        })
    }
}

impl From<PdfiumError> for Erreur {
    fn from(e: PdfiumError) -> Self {
        Self::Pdfium(e.to_string())
    }
}

/// Page convertie en image, avec sa taille d'origine en points.
pub struct PageImage {
    pub image: RgbImage,
    pub largeur_pt: f32,
    pub hauteur_pt: f32,
}

pub struct Document<'m> {
    contenu: Contenu<'m>,
}

enum Contenu<'m> {
    Pdf(PdfDocument<'m>),
    Photo(RgbaImage),
}

pub(crate) fn est_pdf(source: &Path) -> bool {
    extension(source) == "pdf"
}

fn extension(source: &Path) -> String {
    source
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}

/// Lit le document en mémoire : l'original n'est ni verrouillé ni modifié.
pub(crate) fn ouvrir_octets<'m>(
    moteur: &'m Moteur,
    octets: Vec<u8>,
    mot_de_passe: Option<&str>,
) -> Result<PdfDocument<'m>, Erreur> {
    let doc = moteur.pdfium.load_pdf_from_byte_vec(octets, mot_de_passe);
    controler_ouverture(doc, mot_de_passe)
}

/// Comme [`ouvrir_octets`], sans reprendre les octets à l'appelant.
pub(crate) fn ouvrir_tranche<'m>(
    moteur: &'m Moteur,
    octets: &'m [u8],
    mot_de_passe: Option<&str>,
) -> Result<PdfDocument<'m>, Erreur> {
    let doc = moteur.pdfium.load_pdf_from_byte_slice(octets, mot_de_passe);
    controler_ouverture(doc, mot_de_passe)
}

fn controler_ouverture<'m>(
    doc: Result<PdfDocument<'m>, PdfiumError>,
    mot_de_passe: Option<&str>,
) -> Result<PdfDocument<'m>, Erreur> {
    let doc = doc.map_err(|e| match e {
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
            match mot_de_passe {
                None => Erreur::MotDePasseRequis,
                Some(_) => Erreur::MotDePasseIncorrect,
            }
        }
        _ => Erreur::PdfIllisible,
    })?;
    if doc.pages().is_empty() {
        return Err(Erreur::PdfVide);
    }
    Ok(doc)
}

pub(crate) fn lire_photo(source: &Path) -> Result<RgbaImage, Erreur> {
    decoder_photo(std::fs::read(source)?)
}

fn decoder_photo(octets: Vec<u8>) -> Result<RgbaImage, Erreur> {
    let illisible = |_| Erreur::PhotoIllisible;
    let mut decodeur = ImageReader::new(Cursor::new(octets))
        .with_guessed_format()?
        .into_decoder()
        .map_err(illisible)?;
    // Les dimensions annoncées sont lues avant de réserver la mémoire
    let (l, h) = decodeur.dimensions();
    if u64::from(l) * u64::from(h) > PIXELS_PHOTO_MAX {
        return Err(Erreur::PhotoTropGrande);
    }
    let orientation = decodeur.orientation().map_err(illisible)?;
    let mut photo = DynamicImage::from_decoder(decodeur).map_err(illisible)?;
    photo.apply_orientation(orientation);
    Ok(photo.into_rgba8())
}

impl<'m> Document<'m> {
    pub fn ouvrir(
        moteur: &'m Moteur,
        source: &Path,
        mot_de_passe: Option<&str>,
    ) -> Result<Self, Erreur> {
        let lire = || Ok(std::fs::read(source)?);
        Self::ouvrir_avec(moteur, source, mot_de_passe, lire)
    }

    /// Ouvre le contenu rendu par `lire` comme un fichier du type de `source`.
    /// `lire` n'est pas appelée pour un format non pris en charge.
    pub(crate) fn ouvrir_avec(
        moteur: &'m Moteur,
        source: &Path,
        mot_de_passe: Option<&str>,
        lire: impl FnOnce() -> Result<Vec<u8>, Erreur>,
    ) -> Result<Self, Erreur> {
        let contenu = match extension(source).as_str() {
            "pdf" => Contenu::Pdf(ouvrir_octets(moteur, lire()?, mot_de_passe)?),
            "jpg" | "jpeg" | "png" => Contenu::Photo(decoder_photo(lire()?)?),
            _ => return Err(Erreur::FormatNonPrisEnCharge),
        };
        Ok(Self { contenu })
    }

    pub(crate) fn depuis_pdf(moteur: &'m Moteur, octets: Vec<u8>) -> Result<Self, Erreur> {
        Ok(Self {
            contenu: Contenu::Pdf(ouvrir_octets(moteur, octets, None)?),
        })
    }

    pub fn nombre_pages(&self) -> u32 {
        match &self.contenu {
            Contenu::Pdf(doc) => doc.pages().len() as u32,
            Contenu::Photo(_) => 1,
        }
    }

    pub fn rendre_page(&self, index: u32, dpi: u16) -> Result<PageImage, Erreur> {
        if index >= self.nombre_pages() {
            return Err(Erreur::PdfIllisible);
        }
        match &self.contenu {
            Contenu::Pdf(doc) => rendre_pdf(doc, index, dpi),
            Contenu::Photo(photo) => Ok(poser_sur_a4(photo, dpi)),
        }
    }
}

fn rendre_pdf(doc: &PdfDocument, index: u32, dpi: u16) -> Result<PageImage, Erreur> {
    let page = doc.pages().get(index as _)?;
    let (largeur_pt, hauteur_pt) = (page.width().value, page.height().value);
    let (l, h) = dimensions(largeur_pt, hauteur_pt, dpi);
    let config = PdfRenderConfig::new().set_target_size(l as Pixels, h as Pixels);
    let image = page.render_with_config(&config)?.as_image()?.into_rgb8();
    Ok(PageImage {
        image,
        largeur_pt,
        hauteur_pt,
    })
}

/// Taille en pixels, réduite si la page dépasse les limites de mémoire.
fn dimensions(largeur_pt: f32, hauteur_pt: f32, dpi: u16) -> (u32, u32) {
    let (l, h) = (f64::from(largeur_pt), f64::from(hauteur_pt));
    let zoom = (f64::from(dpi) / 72.0)
        .min(DIAGONALE_MAX / l.hypot(h))
        .min((PIXELS_MAX / (l * h)).sqrt());
    let pixels = |cote: f64| ((cote * zoom).round() as u32).max(1);
    (pixels(l), pixels(h))
}

fn poser_sur_a4(photo: &RgbaImage, dpi: u16) -> PageImage {
    let (largeur_pt, hauteur_pt) = if photo.height() >= photo.width() {
        A4
    } else {
        (A4.1, A4.0)
    };
    let (l, h) = dimensions(largeur_pt, hauteur_pt, dpi);
    let echelle =
        (f64::from(l) / f64::from(photo.width())).min(f64::from(h) / f64::from(photo.height()));
    let cote = |c: u32, max: u32| ((f64::from(c) * echelle).round() as u32).clamp(1, max);
    let reduite = resize(
        photo,
        cote(photo.width(), l),
        cote(photo.height(), h),
        FilterType::CatmullRom,
    );
    let mut fond = DynamicImage::ImageRgb8(RgbImage::from_pixel(l, h, Rgb([255; 3]))).into_rgba8();
    let (x, y) = ((l - reduite.width()) / 2, (h - reduite.height()) / 2);
    overlay(&mut fond, &reduite, i64::from(x), i64::from(y));
    let image = DynamicImage::ImageRgba8(fond).into_rgb8();
    PageImage {
        image,
        largeur_pt,
        hauteur_pt,
    }
}
