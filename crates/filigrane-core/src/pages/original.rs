//! Ce qui se lit seulement dans le PDF d'origine, car la copie le perd.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use super::{decoder, heriter, morceaux, refus, Pages, CONTENU_MAX};
use crate::Erreur;

pub(super) struct Original {
    /// Les apparences des champs sont à recalculer par le lecteur.
    pub perimees: bool,
    images_jbig2: Vec<ImageJbig2>,
}

/// Empreintes d'une image JBIG2 et du dictionnaire de symboles qu'elle utilise.
struct ImageJbig2 {
    image: u64,
    symboles: u64,
}

/// Examine le PDF d'origine, et refuse ce que la copie ne permettrait plus de voir.
pub(super) fn examiner(octets: &[u8], garder: &Pages, total: u32) -> Result<Original, Erreur> {
    let doc = Document::load_mem(octets).map_err(refus)?;
    let catalogue = doc.catalog().map_err(refus)?;
    // Sans l'état des calques, un contenu masqué deviendrait visible
    if catalogue.has(b"OCProperties") {
        return Err(Erreur::PagesImpossibles);
    }
    refuser_planches(&doc, garder, total)?;
    Ok(Original {
        perimees: apparences_perimees(&doc, catalogue),
        images_jbig2: images_jbig2(&doc)?,
    })
}

fn apparences_perimees(doc: &Document, catalogue: &Dictionary) -> bool {
    catalogue
        .get_deref(b"AcroForm", doc)
        .and_then(Object::as_dict)
        .and_then(|f| f.get_deref(b"NeedAppearances", doc))
        .and_then(Object::as_bool)
        .unwrap_or(false)
}

impl Original {
    /// Un dictionnaire JBIG2 contient des morceaux d'image, une signature par
    /// exemple : il ne doit pas servir aussi à une image retirée.
    pub(super) fn refuser_symboles_partages(&self, copie: &Document) -> Result<(), Erreur> {
        let gardees = images_jbig2(copie)?;
        let images: HashSet<_> = gardees.iter().map(|i| i.image).collect();
        let symboles: HashSet<_> = gardees.iter().map(|i| i.symboles).collect();
        let partage = self
            .images_jbig2
            .iter()
            .any(|i| symboles.contains(&i.symboles) && !images.contains(&i.image));
        if partage {
            return Err(Erreur::PagesImpossibles);
        }
        Ok(())
    }
}

fn images_jbig2(doc: &Document) -> Result<Vec<ImageJbig2>, Erreur> {
    let mut images = Vec::new();
    let mut symboles_lus = HashMap::new();
    for objet in doc.objects.values() {
        let Object::Stream(image) = objet else {
            continue;
        };
        let Ok(reglages) = image.dict.get_deref(b"DecodeParms", doc) else {
            continue;
        };
        let reglages = match reglages {
            Object::Array(liste) => liste.as_slice(),
            seul => std::slice::from_ref(seul),
        };
        for reglage in reglages {
            let (_, reglage) = doc.dereference(reglage).map_err(refus)?;
            let Some(symboles) = reglage
                .as_dict()
                .ok()
                .and_then(|r| r.get(b"JBIG2Globals").ok())
            else {
                continue;
            };
            let (id, symboles) = doc.dereference(symboles).map_err(refus)?;
            let symboles = symboles.as_stream().map_err(refus)?;
            images.push(ImageJbig2 {
                image: empreinte(&image.content),
                symboles: *symboles_lus
                    .entry(id)
                    .or_insert_with(|| empreinte(&clair(symboles))),
            });
        }
    }
    Ok(images)
}

/// Partie visible d'une page, héritage compris.
#[derive(Clone, PartialEq)]
struct Cadre {
    media: Option<Vec<f32>>,
    rogne: Option<Vec<f32>>,
}

/// Des outils découpent une planche en ne changeant que le cadre de chaque page.
/// Le contenu commun montre alors aussi les pages retirées.
fn refuser_planches(doc: &Document, garder: &Pages, total: u32) -> Result<(), Erreur> {
    let mut pages = Vec::new();
    for id in doc.page_iter() {
        let mut page = doc.get_dictionary(id).map_err(refus)?.clone();
        heriter(doc, &mut page)?;
        let media = cotes(doc, &page, b"MediaBox")?;
        let rogne = cotes(doc, &page, b"CropBox")?.or_else(|| media.clone());
        pages.push((page, Cadre { media, rogne }));
    }
    if pages.len() != total as usize {
        return Err(Erreur::PagesImpossibles);
    }
    if pages.windows(2).all(|p| p[0].1 == p[1].1) {
        return Ok(());
    }

    let mut lus = HashMap::new();
    // Pour chaque contenu, les cadres des pages retirées qui l'affichent
    let mut retires: HashMap<u64, Vec<&Cadre>> = HashMap::new();
    let mut gardes = Vec::new();
    for (numero, (page, cadre)) in (0u32..).zip(&pages) {
        for contenu in empreintes(doc, page, &mut lus)? {
            if garder.contains(&numero) {
                gardes.push((contenu, cadre));
            } else {
                let cadres = retires.entry(contenu).or_default();
                if !cadres.contains(&cadre) {
                    cadres.push(cadre);
                }
            }
        }
    }
    let planche = gardes.iter().any(|(contenu, cadre)| {
        retires
            .get(contenu)
            .is_some_and(|c| c.iter().any(|c| c != cadre))
    });
    if planche {
        return Err(Erreur::PagesImpossibles);
    }
    Ok(())
}

fn cotes(doc: &Document, page: &Dictionary, cle: &[u8]) -> Result<Option<Vec<f32>>, Erreur> {
    let Ok(cadre) = page.get_deref(cle, doc) else {
        return Ok(None);
    };
    let Ok(cotes) = cadre.as_array() else {
        return Ok(None);
    };
    let mut valeurs = Vec::new();
    for cote in cotes {
        let (_, cote) = doc.dereference(cote).map_err(refus)?;
        valeurs.push(cote.as_float().map_err(refus)?);
    }
    // Deux coins opposés, dans n'importe quel ordre
    if let [x0, y0, x1, y1] = valeurs[..] {
        valeurs = vec![x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)];
    }
    Ok(Some(valeurs))
}

/// Empreintes des contenus de la page, sans les flux qui ne dessinent rien.
fn empreintes(
    doc: &Document,
    page: &Dictionary,
    lus: &mut HashMap<ObjectId, Option<u64>>,
) -> Result<HashSet<u64>, Erreur> {
    let mut resultat = HashSet::new();
    for (id, flux) in morceaux(doc, page)? {
        let contenu = *lus.entry(id).or_insert_with(|| {
            let octets = clair(flux);
            let utile = octets.trim_ascii();
            (!neutre(utile)).then(|| empreinte(utile))
        });
        resultat.extend(contenu);
    }
    Ok(resultat)
}

/// Un simple emballage, comme `q` ou `Q`, est commun à beaucoup de pages.
fn neutre(contenu: &[u8]) -> bool {
    contenu
        .split(u8::is_ascii_whitespace)
        .filter(|mot| !mot.is_empty())
        .all(|mot| {
            matches!(mot, b"q" | b"Q" | b"cm")
                || mot.iter().all(|c| c.is_ascii_digit() || b"+-.".contains(c))
        })
}

/// Contenu décodé, ou tel quel si `lopdf` ne sait pas le décoder.
fn clair(flux: &Stream) -> Vec<u8> {
    decoder(flux, CONTENU_MAX).unwrap_or_else(|_| flux.content.clone())
}

fn empreinte(octets: &[u8]) -> u64 {
    let mut calcul = DefaultHasher::new();
    octets.hash(&mut calcul);
    calcul.finish()
}
