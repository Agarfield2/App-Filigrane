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
                image: empreinte(image.content.as_slice()),
                symboles: *symboles_lus
                    .entry(id)
                    .or_insert_with(|| empreinte(clair(symboles).as_slice())),
            });
        }
    }
    Ok(images)
}

/// Des outils découpent une planche en ne changeant que le cadre de chaque page,
/// ou en décalant le contenu commun. Ce contenu montre alors aussi les pages
/// retirées. Il n'est accepté que placé exactement pareil, comme un en-tête.
fn refuser_planches(doc: &Document, garder: &Pages, total: u32) -> Result<(), Erreur> {
    let mut lus = HashMap::new();
    let mut gardes = Vec::new();
    let mut retires = Placements::new();
    let mut pages = 0;
    for id in doc.page_iter() {
        let placements = placements(doc, id, &mut lus)?;
        if garder.contains(&pages) {
            gardes.push(placements);
        } else {
            for (contenu, places) in placements {
                retires.entry(contenu).or_default().extend(places);
            }
        }
        pages += 1;
    }
    let planche = gardes.iter().flatten().any(|(contenu, places)| {
        retires
            .get(contenu)
            .is_some_and(|ailleurs| !ailleurs.is_subset(places))
    });
    if pages != total || planche {
        return Err(Erreur::PagesImpossibles);
    }
    Ok(())
}

/// Pour chaque contenu, par son empreinte, les empreintes de ses emplacements.
type Placements = HashMap<u64, HashSet<u64>>;

/// Contenus d'une page, sauf les flux qui ne dessinent rien. L'emplacement réunit
/// le cadre de la page et tous les flux qui précèdent, même ceux-là.
fn placements(
    doc: &Document,
    id: ObjectId,
    lus: &mut HashMap<ObjectId, (u64, bool)>,
) -> Result<Placements, Erreur> {
    let mut page = doc.get_dictionary(id).map_err(refus)?.clone();
    heriter(doc, &mut page)?;
    let media = cotes(doc, &page, b"MediaBox")?;
    let rogne = cotes(doc, &page, b"CropBox")?.or(media);

    let mut resultat = Placements::new();
    let mut place = empreinte(&(media, rogne));
    for (id, flux) in morceaux(doc, &page)? {
        let (contenu, dessine) = *lus.entry(id).or_insert_with(|| {
            let octets = clair(flux);
            let utile = octets.trim_ascii();
            (empreinte(utile), !neutre(utile))
        });
        if dessine {
            resultat.entry(contenu).or_default().insert(place);
        }
        place = empreinte(&(place, contenu));
    }
    Ok(resultat)
}

/// Cadre comparable : deux coins opposés, quel que soit leur ordre d'origine.
fn cotes(doc: &Document, page: &Dictionary, cle: &[u8]) -> Result<Option<[u32; 4]>, Erreur> {
    let Ok(cadre) = page.get_deref(cle, doc).and_then(Object::as_array) else {
        return Ok(None);
    };
    let mut valeurs = Vec::new();
    for cote in cadre {
        let (_, cote) = doc.dereference(cote).map_err(refus)?;
        valeurs.push(cote.as_float().map_err(refus)?);
    }
    let [x0, y0, x1, y1] = valeurs[..] else {
        return Err(Erreur::PagesImpossibles);
    };
    let coins = [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)];
    // `+ 0.0` : -0 et 0 sont le même bord
    Ok(Some(coins.map(|c| (c + 0.0).to_bits())))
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

fn empreinte(valeur: &(impl Hash + ?Sized)) -> u64 {
    let mut calcul = DefaultHasher::new();
    valeur.hash(&mut calcul);
    calcul.finish()
}
