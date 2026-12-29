use std::io::{Cursor, ErrorKind, Write};
use std::path::{Path, PathBuf};

use pdfium_render::prelude::*;

use crate::{Erreur, Moteur};

/// Page finie : image JPEG et taille en points.
pub struct PageJpeg {
    pub octets: Vec<u8>,
    pub largeur_pt: f32,
    pub hauteur_pt: f32,
}

/// Crée un PDF neuf : rien de l'original n'y passe, sauf l'image des pages.
pub fn assembler_pdf(moteur: &Moteur, pages: &[PageJpeg]) -> Result<Vec<u8>, Erreur> {
    let mut doc = moteur.pdfium.create_new_pdf()?;
    for p in pages {
        let (l, h) = (PdfPoints::new(p.largeur_pt), PdfPoints::new(p.hauteur_pt));
        // Insérés tels quels : pas de seconde compression
        let mut image =
            PdfPageImageObject::new_from_jpeg_reader(&doc, Cursor::new(p.octets.clone()))?;
        image.scale(l.value, h.value)?;
        let mut page = doc
            .pages_mut()
            .create_page_at_end(PdfPagePaperSize::Custom(l, h))?;
        page.objects_mut().add_image_object(image)?;
    }
    Ok(doc.save_to_bytes()?)
}

/// Enregistre sous `nom.pdf`, ou `nom (2).pdf` si ce nom est pris, etc.
///
/// Le fichier n'apparaît sous son nom qu'une fois complet.
pub fn enregistrer(donnees: &[u8], dossier: &Path, nom: &str) -> Result<PathBuf, Erreur> {
    std::fs::create_dir_all(dossier)?;
    let mut temporaire = tempfile::Builder::new()
        .suffix(".tmp")
        .tempfile_in(dossier)?;
    temporaire.write_all(donnees)?;
    temporaire.as_file().sync_all()?;

    let mut numero = 1u32;
    loop {
        let fichier = match numero {
            1 => format!("{nom}.pdf"),
            n => format!("{nom} ({n}).pdf"),
        };
        let destination = dossier.join(fichier);
        match temporaire.persist_noclobber(&destination) {
            Ok(_) => return Ok(destination),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
                temporaire = e.file;
                numero += 1;
            }
            Err(e) => return Err(e.error.into()),
        }
    }
}
