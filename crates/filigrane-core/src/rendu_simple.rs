//! Style « simple » : le PDF garde son contenu, le motif s'y ajoute.
//!
//! Le motif est rangé une seule fois dans le document, puis rappelé partout où
//! il apparaît. `pdfium-render` n'offre ce partage que par ses liaisons de bas
//! niveau : tout le code `unsafe` lié à PDFium est dans ce fichier.

use std::collections::HashMap;
use std::ffi::{c_int, c_ulong, c_void};
use std::path::Path;

use image::DynamicImage;
use pdfium_render::prelude::*;

use crate::document::{lire_photo, ouvrir_tranche};
use crate::police::normaliser_texte;
use crate::{extraire_pages, Erreur, Moteur, Motif, OptionsSimple, Pages, Police};

/// Au-delà, le motif est espacé pour garder un fichier raisonnable.
const REPETITIONS_MAX: f32 = 20_000.0;
/// Retire le mot de passe à l'enregistrement (`FPDF_REMOVE_SECURITY`).
const SANS_PROTECTION: c_ulong = 3;

/// Déplacement et rotation d'un objet : `[a, b, c, d, e, f]` au sens du PDF.
type Matrice = [f64; 6];

/// Motif prêt à poser : un PDF d'une page, dont le centre est le point d'ancrage.
struct Tuile {
    pdf: Vec<u8>,
    largeur: f32,
    hauteur: f32,
}

/// Filigrane d'un format de page : une rangée de tuiles, répétée.
///
/// Deux niveaux, car PDFium ralentit beaucoup au-delà de quelques centaines
/// d'objets dans une même page.
struct Calque {
    tuile: Tuile,
    /// Abscisse de chaque tuile dans la rangée.
    tuiles: Vec<f32>,
    largeur_rangee: f32,
    /// Emplacement de chaque rangée dans la page.
    rangees: Vec<Matrice>,
    /// Taille de la page, telle qu'affichée.
    format: (f32, f32),
}

/// Emplacement du filigrane sur une page du document.
struct Page {
    /// Taille affichée, rotation comprise.
    largeur: f32,
    hauteur: f32,
    /// Du repère affiché vers celui de la page, qui peut être pivotée ou rognée.
    placement: Matrice,
}

/// Filigrane le PDF contenu dans `octets` et renvoie le résultat.
///
/// `garder` retire les autres pages avant tout le reste ; `None` : toutes.
/// `seulement` limite le travail à une page, pour l'aperçu. `avant_page` est
/// appelée avant chaque page ; son erreur arrête tout.
#[allow(clippy::too_many_arguments)]
pub fn filigraner_pdf(
    moteur: &Moteur,
    mut octets: Vec<u8>,
    mot_de_passe: Option<&str>,
    garder: Option<&Pages>,
    opt: &OptionsSimple,
    police: &Police,
    seulement: Option<u32>,
    avant_page: &mut dyn FnMut(u32, u32) -> Result<(), Erreur>,
) -> Result<Vec<u8>, Erreur> {
    let mut mot_de_passe = mot_de_passe;
    if let Some(garder) = garder {
        // La copie n'a plus de mot de passe
        octets = extraire_pages(moteur, octets, mot_de_passe, garder)?;
        mot_de_passe = None;
    }
    let pages = mesurer(&ouvrir_tranche(moteur, &octets, mot_de_passe)?)?;
    let logo = match &opt.motif {
        Motif::Logo(chemin) => Some(charger_logo(chemin, opt)?),
        Motif::Texte(_) => None,
    };

    // Un seul calque par format de page
    let mut calques: Vec<Calque> = Vec::new();
    let mut formats = HashMap::new();
    let mut poses = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        if seulement.is_some_and(|s| s as usize != index) {
            continue;
        }
        let cle = (
            (page.largeur * 10.0).round() as i64,
            (page.hauteur * 10.0).round() as i64,
        );
        let calque = match formats.get(&cle) {
            Some(calque) => *calque,
            None => {
                let format = (page.largeur, page.hauteur);
                calques.push(composer(moteur, format, opt, police, logo.as_ref())?);
                formats.insert(cle, calques.len() - 1);
                calques.len() - 1
            }
        };
        poses.push((index as c_int, calque, page.placement));
    }
    let mut ajouter = |octets: &[u8], mdp: Option<&str>| {
        poser(
            moteur,
            octets,
            mdp,
            &calques,
            &poses,
            opt.dessous,
            avant_page,
        )
    };
    let resultat = ajouter(&octets, mot_de_passe)?;
    if opt.dessous || !filigrane_coupe(moteur, &resultat, &poses)? {
        return Ok(resultat);
    }
    // Le contenu d'origine laisse une découpe active : on l'isole, puis on recommence
    let isole = isoler_contenu(&sans_protection(moteur, &octets, mot_de_passe)?)?;
    let resultat = ajouter(&isole, None)?;
    if filigrane_coupe(moteur, &resultat, &poses)? {
        return Err(Erreur::Pdfium("filigrane coupé".to_owned()));
    }
    Ok(resultat)
}

/// Entoure le contenu de chaque page de `q … Q`, pour qu'il ne modifie plus ce
/// qui est ajouté après lui.
fn isoler_contenu(octets: &[u8]) -> Result<Vec<u8>, Erreur> {
    let echec = |_| Erreur::PdfIllisible;
    let mut doc = lopdf::Document::load_mem(octets).map_err(echec)?;
    let pages: Vec<_> = doc.get_pages().into_values().collect();
    for page in pages {
        let contenu = doc.get_and_decode_page_content(page).map_err(echec)?;
        let ouverts = contenu
            .operations
            .iter()
            .fold(0usize, |n, o| match o.operator.as_str() {
                "q" => n + 1,
                "Q" => n.saturating_sub(1),
                _ => n,
            });
        let mut flux = |texte: String| {
            let flux = lopdf::Stream::new(lopdf::Dictionary::new(), texte.into_bytes());
            lopdf::Object::Reference(doc.add_object(flux))
        };
        let avant = flux("q\n".to_owned());
        let apres = flux("\nQ".repeat(ouverts + 1));

        let dictionnaire = doc.get_dictionary(page).map_err(echec)?;
        let mut contenus = match dictionnaire.get(b"Contents") {
            Ok(c) => match doc.dereference(c).map_err(echec)?.1 {
                lopdf::Object::Array(liste) => liste.clone(),
                _ => vec![c.clone()],
            },
            Err(_) => continue,
        };
        contenus.insert(0, avant);
        contenus.push(apres);
        doc.get_dictionary_mut(page)
            .map_err(echec)?
            .set("Contents", contenus);
    }
    let mut resultat = Vec::new();
    doc.save_to(&mut resultat)?;
    Ok(resultat)
}

fn mesurer(doc: &PdfDocument) -> Result<Vec<Page>, Erreur> {
    let mesurer_page = |page: PdfPage| {
        let zone = page.boundaries().bounding()?.bounds;
        let (l, h) = (
            f64::from(zone.width().value),
            f64::from(zone.height().value),
        );
        let (angle, dx, dy) = match page.rotation()? {
            PdfPageRenderRotation::None => (0.0, 0.0, 0.0),
            PdfPageRenderRotation::Degrees90 => (90.0, l, 0.0),
            PdfPageRenderRotation::Degrees180 => (180.0, l, h),
            PdfPageRenderRotation::Degrees270 => (270.0, 0.0, h),
        };
        let (x, y) = (f64::from(zone.left().value), f64::from(zone.bottom().value));
        Ok(Page {
            largeur: page.width().value,
            hauteur: page.height().value,
            placement: tourner(angle, dx + x, dy + y),
        })
    };
    // Pas `iter()` : il s'arrête sans erreur à la première page illisible, et les
    // suivantes resteraient sans filigrane
    let pages = doc.pages();
    (0..pages.len())
        .map(|i| mesurer_page(pages.get(i).map_err(|_| Erreur::PdfIllisible)?))
        .collect()
}

/// Rotation dans le sens inverse des aiguilles d'une montre, puis déplacement.
fn tourner(degres: f64, x: f64, y: f64) -> Matrice {
    let (sin, cos) = degres.to_radians().sin_cos();
    [cos, sin, -sin, cos, x, y]
}

fn opacite(opt: &OptionsSimple) -> f32 {
    let logo = matches!(opt.motif, Motif::Logo(_));
    opt.opacite
        .unwrap_or(if logo || opt.unique { 0.2 } else { 1.0 })
}

fn charger_logo(chemin: &Path, opt: &OptionsSimple) -> Result<DynamicImage, Erreur> {
    let mut logo = lire_photo(chemin)?;
    if logo.width() > 2000 || logo.height() > 2000 {
        logo = DynamicImage::from(logo).thumbnail(2000, 2000).into_rgba8();
    }
    let opacite = opacite(opt);
    for pixel in logo.pixels_mut() {
        pixel[3] = (f32::from(pixel[3]) * opacite).round() as u8;
    }
    Ok(logo.into())
}

/// Calcule la taille du motif et ses emplacements pour un format de page.
fn composer(
    moteur: &Moteur,
    format: (f32, f32),
    opt: &OptionsSimple,
    police: &Police,
    logo: Option<&DynamicImage>,
) -> Result<Calque, Erreur> {
    let (largeur, hauteur) = format;
    let texte = match &opt.motif {
        Motif::Texte(t) => normaliser_texte(t),
        Motif::Logo(_) => String::new(),
    };
    // Hauteur du motif rapportée à sa largeur
    let ratio = match logo {
        Some(l) => l.height() as f32 / l.width() as f32,
        None => 1.0 / police.largeur(&texte).max(0.01),
    };
    let angle = opt.angle.to_radians();
    let (sin, cos) = (angle.sin().abs(), angle.cos().abs());
    let w = match (opt.taille.map(|t| t.max(1.0)), logo) {
        (Some(taille), Some(_)) => taille,
        (Some(taille), None) => taille / ratio,
        // Plus grande largeur qui tient dans la page, avec une marge
        (None, _) if opt.unique => {
            0.8 * (largeur / (cos + ratio * sin)).min(hauteur / (sin + ratio * cos))
        }
        (None, Some(_)) => 60.0,
        (None, None) => 8.0 / ratio,
    };
    let h = w * ratio;
    // Un motif est toujours centré sur la page : s'il dépasse, les autres aussi, et
    // aucun ne serait lisible en entier
    if w * cos + h * sin > largeur || w * sin + h * cos > hauteur {
        return Err(match logo {
            Some(_) => Erreur::LogoTropGrand,
            None => Erreur::TexteTropLong,
        });
    }
    let tuile = match logo {
        Some(logo) => tuile_logo(moteur, logo, w, h)?,
        None => tuile_texte(moteur, &texte, w, h, opt, police)?,
    };

    let mut pas_x = w + h.max(12.0) * 1.5 * opt.espacement;
    let mut pas_y = h * if logo.is_some() { 1.3 } else { 2.8 } * opt.espacement;
    let repetitions = largeur * hauteur / (pas_x * pas_y);
    if repetitions > REPETITIONS_MAX {
        let facteur = (repetitions / REPETITIONS_MAX).sqrt();
        pas_x *= facteur;
        pas_y *= facteur;
    }
    // De quoi couvrir la page quelle que soit l'inclinaison
    let rayon = (largeur.hypot(hauteur) + tuile.largeur.hypot(tuile.hauteur)) / 2.0;
    let (nx, ny) = if opt.unique {
        (0, 0)
    } else {
        (
            (rayon / pas_x).ceil() as i32 + 1,
            (rayon / pas_y).ceil() as i32 + 1,
        )
    };

    let tuiles: Vec<f32> = (0..=2 * nx).map(|i| i as f32 * pas_x).collect();
    let largeur_rangee = 2.0 * nx as f32 * pas_x + tuile.largeur;
    let rangees = (-ny..=ny)
        .map(|j| {
            // Décalées une sur deux
            let u = j.rem_euclid(2) as f32 / 2.0 * pas_x;
            let v = j as f32 * pas_y;
            // Le coin de la rangée, pour que son centre tombe au bon endroit
            let (dx, dy) = (u - largeur_rangee / 2.0, v - tuile.hauteur / 2.0);
            let (sin, cos) = angle.sin_cos();
            let x = largeur / 2.0 + dx * cos - dy * sin;
            let y = hauteur / 2.0 + dx * sin + dy * cos;
            tourner(f64::from(opt.angle), f64::from(x), f64::from(y))
        })
        .collect();
    Ok(Calque {
        tuile,
        tuiles,
        largeur_rangee,
        rangees,
        format,
    })
}

fn tuile_texte(
    moteur: &Moteur,
    texte: &str,
    w: f32,
    h: f32,
    opt: &OptionsSimple,
    police: &Police,
) -> Result<Tuile, Erreur> {
    // De la marge autour : accents et jambages dépassent
    let (largeur, hauteur) = (w + 2.0 * h, 3.0 * h);
    let mut doc = moteur.pdfium.create_new_pdf()?;
    let jeton = doc
        .fonts_mut()
        .load_true_type_from_bytes(police.octets(), true)?;
    let mut objet = PdfPageTextObject::new(&doc, texte, jeton, PdfPoints::new(h))?;
    let alpha = (opacite(opt) * 255.0).round() as u8;
    objet.set_fill_color(PdfColor::new(
        opt.couleur.r,
        opt.couleur.v,
        opt.couleur.b,
        alpha,
    ))?;
    objet.translate(PdfPoints::new(h), PdfPoints::new(hauteur / 2.0 - 0.35 * h))?;
    creer_page(&mut doc, largeur, hauteur)?
        .objects_mut()
        .add_text_object(objet)?;
    Ok(Tuile {
        pdf: doc.save_to_bytes()?,
        largeur,
        hauteur,
    })
}

fn tuile_logo(moteur: &Moteur, logo: &DynamicImage, w: f32, h: f32) -> Result<Tuile, Erreur> {
    let mut doc = moteur.pdfium.create_new_pdf()?;
    let mut objet = PdfPageImageObject::new(&doc, logo)?;
    objet.scale(w, h)?;
    creer_page(&mut doc, w, h)?
        .objects_mut()
        .add_image_object(objet)?;
    Ok(Tuile {
        pdf: doc.save_to_bytes()?,
        largeur: w,
        hauteur: h,
    })
}

fn creer_page<'a>(doc: &mut PdfDocument<'a>, l: f32, h: f32) -> Result<PdfPage<'a>, Erreur> {
    let format = PdfPagePaperSize::Custom(PdfPoints::new(l), PdfPoints::new(h));
    Ok(doc.pages_mut().create_page_at_end(format)?)
}

/// Exécute une action de fermeture en fin de portée.
struct Garde<F: FnMut()>(F);

impl<F: FnMut()> Drop for Garde<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// Équivalent de `FPDF_FILEWRITE`, suivi du tampon à remplir.
#[repr(C)]
struct Tampon {
    version: c_int,
    ecrire: unsafe extern "C" fn(*mut Tampon, *const c_void, c_ulong) -> c_int,
    octets: Vec<u8>,
}

/// # Safety
/// Appelée par PDFium avec le `Tampon` fourni et un bloc valide de `taille` octets.
unsafe extern "C" fn ecrire(tampon: *mut Tampon, bloc: *const c_void, taille: c_ulong) -> c_int {
    // SAFETY : garanti par l'appelant, voir ci-dessus.
    unsafe {
        let bloc = std::slice::from_raw_parts(bloc.cast::<u8>(), taille as usize);
        (*tampon).octets.extend_from_slice(bloc);
    }
    1
}

fn verifier(valide: bool, etape: &str) -> Result<(), Erreur> {
    if valide {
        Ok(())
    } else {
        Err(Erreur::Pdfium(etape.to_owned()))
    }
}

/// Ajoute les calques aux pages. `poses` : page, numéro de calque, placement.
fn poser(
    moteur: &Moteur,
    octets: &[u8],
    mot_de_passe: Option<&str>,
    calques: &[Calque],
    poses: &[(c_int, usize, Matrice)],
    dessous: bool,
    avant_page: &mut dyn FnMut(u32, u32) -> Result<(), Erreur>,
) -> Result<Vec<u8>, Erreur> {
    let b = moteur.pdfium.bindings();

    // Pages vides à remplir : pour chaque calque, sa rangée puis la page entière
    let vierge = |formats: Vec<(f32, f32)>| -> Result<Vec<u8>, Erreur> {
        let mut doc = moteur.pdfium.create_new_pdf()?;
        for (l, h) in formats {
            creer_page(&mut doc, l, h)?;
        }
        Ok(doc.save_to_bytes()?)
    };
    let octets_rangees = vierge(
        calques
            .iter()
            .map(|c| (c.largeur_rangee, c.tuile.hauteur))
            .collect(),
    )?;
    let octets_motifs = vierge(calques.iter().map(|c| c.format).collect())?;

    // SAFETY : chaque pointeur rendu par PDFium est testé avant usage. Les gardes
    // ferment tout dans l'ordre inverse de l'ouverture, y compris en cas d'erreur.
    // Les tampons lus par PDFium (`octets*`, tuiles) vivent plus
    // longtemps que les documents ouverts dessus. Un objet inséré dans une page
    // appartient à cette page.
    unsafe {
        let doc = b.FPDF_LoadMemDocument64(octets, mot_de_passe);
        verifier(!doc.is_null(), "ouverture")?;
        let _doc = Garde(|| b.FPDF_CloseDocument(doc));
        let rangees = b.FPDF_LoadMemDocument64(&octets_rangees, None);
        verifier(!rangees.is_null(), "rangées")?;
        let _rangees = Garde(|| b.FPDF_CloseDocument(rangees));
        let motifs = b.FPDF_LoadMemDocument64(&octets_motifs, None);
        verifier(!motifs.is_null(), "calques")?;
        let _motifs = Garde(|| b.FPDF_CloseDocument(motifs));

        // Répète la page `origine` de `source` sur la page `index` de `cible`
        let repeter = |cible, index: c_int, source, origine: c_int, places: &[Matrice]| {
            let forme = b.FPDF_NewXObjectFromPage(cible, source, origine);
            verifier(!forme.is_null(), "copie du motif")?;
            let _forme = Garde(|| b.FPDF_CloseXObject(forme));
            let page = b.FPDF_LoadPage(cible, index);
            verifier(!page.is_null(), "page de motifs")?;
            let _page = Garde(|| b.FPDF_ClosePage(page));
            for m in places {
                let objet = b.FPDF_NewFormObjectFromXObject(forme);
                verifier(!objet.is_null(), "répétition du motif")?;
                b.FPDFPageObj_Transform(objet, m[0], m[1], m[2], m[3], m[4], m[5]);
                b.FPDFPage_InsertObject(page, objet);
            }
            verifier(
                b.is_true(b.FPDFPage_GenerateContent(page)),
                "contenu des motifs",
            )
        };

        let mut partages = Vec::new();
        for (i, c) in calques.iter().enumerate() {
            let i = i as c_int;
            let tuile = b.FPDF_LoadMemDocument64(&c.tuile.pdf, None);
            verifier(!tuile.is_null(), "motif")?;
            let _tuile = Garde(|| b.FPDF_CloseDocument(tuile));
            let places: Vec<_> = c
                .tuiles
                .iter()
                .map(|x| tourner(0.0, f64::from(*x), 0.0))
                .collect();
            repeter(rangees, i, tuile, 0, &places)?;
            repeter(motifs, i, rangees, i, &c.rangees)?;

            let calque = b.FPDF_NewXObjectFromPage(doc, motifs, i);
            verifier(!calque.is_null(), "copie des motifs")?;
            partages.push((calque, Garde(move || b.FPDF_CloseXObject(calque))));
        }

        let total = poses.len() as u32;
        for (faites, (index, calque, m)) in poses.iter().enumerate() {
            avant_page(faites as u32, total)?;
            let page = b.FPDF_LoadPage(doc, *index);
            verifier(!page.is_null(), "page")?;
            let _page = Garde(|| b.FPDF_ClosePage(page));
            let objet = b.FPDF_NewFormObjectFromXObject(partages[*calque].0);
            verifier(!objet.is_null(), "filigrane")?;
            b.FPDFPageObj_Transform(objet, m[0], m[1], m[2], m[3], m[4], m[5]);
            if dessous {
                verifier(
                    b.is_true(b.FPDFPage_InsertObjectAtIndex(page, objet, 0)),
                    "insertion",
                )?;
            } else {
                b.FPDFPage_InsertObject(page, objet);
            }
            verifier(b.is_true(b.FPDFPage_GenerateContent(page)), "contenu")?;
        }

        copier(moteur, doc)
    }
}

/// Écrit le document en mémoire, sans mot de passe.
///
/// # Safety
/// `doc` doit être un document ouvert.
unsafe fn copier(moteur: &Moteur, doc: FPDF_DOCUMENT) -> Result<Vec<u8>, Erreur> {
    let b = moteur.pdfium.bindings();
    let mut tampon = Tampon {
        version: 1,
        ecrire,
        octets: Vec::new(),
    };
    // SAFETY : `doc` est ouvert et `tampon` vit pendant tout l'appel.
    let ecrit = unsafe { b.FPDF_SaveAsCopy(doc, (&raw mut tampon).cast(), SANS_PROTECTION) };
    verifier(b.is_true(ecrit), "enregistrement")?;
    Ok(tampon.octets)
}

pub(crate) fn sans_protection(
    moteur: &Moteur,
    octets: &[u8],
    mot_de_passe: Option<&str>,
) -> Result<Vec<u8>, Erreur> {
    let b = moteur.pdfium.bindings();
    // SAFETY : le document est testé avant usage, et `octets` vit plus longtemps.
    unsafe {
        let doc = b.FPDF_LoadMemDocument64(octets, mot_de_passe);
        verifier(!doc.is_null(), "ouverture")?;
        let _doc = Garde(|| b.FPDF_CloseDocument(doc));
        copier(moteur, doc)
    }
}

/// Le filigrane, dernier objet de sa page, subit-il une découpe venue du contenu ?
fn filigrane_coupe(
    moteur: &Moteur,
    octets: &[u8],
    poses: &[(c_int, usize, Matrice)],
) -> Result<bool, Erreur> {
    let b = moteur.pdfium.bindings();
    // SAFETY : mêmes règles que dans `poser` ; l'objet lu appartient à sa page.
    unsafe {
        let doc = b.FPDF_LoadMemDocument64(octets, None);
        verifier(!doc.is_null(), "relecture")?;
        let _doc = Garde(|| b.FPDF_CloseDocument(doc));
        for (index, _, _) in poses {
            let page = b.FPDF_LoadPage(doc, *index);
            verifier(!page.is_null(), "relecture")?;
            let _page = Garde(|| b.FPDF_ClosePage(page));
            let objet = b.FPDFPage_GetObject(page, b.FPDFPage_CountObjects(page) - 1);
            verifier(!objet.is_null(), "filigrane absent")?;
            if b.FPDFClipPath_CountPaths(b.FPDFPageObj_GetClipPath(objet)) > 0 {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
