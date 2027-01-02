//! Ce qui se lit seulement dans le PDF d'origine, car la copie le perd.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use super::emplacement::refuser_debords;
use super::lecture::parcourir;
use super::{
    decoder, morceaux, place, porteur, refus, Lecture, Pages, CATEGORIES, CONTENU_MAX, HERITABLES,
    HERITAGE_MAX,
};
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
    refuser_heritages(&doc, garder)?;
    refuser_debords(&doc, garder, Lecture::nouvelle(octets.len()))?;
    Ok(Original {
        perimees: apparences_perimees(&doc, catalogue),
        images_jbig2: images_jbig2(&doc)?,
    })
}

/// PDFium recopie dans chaque page gardée ce qu'elle hérite : un petit fichier peut
/// ainsi épuiser la mémoire.
fn refuser_heritages(doc: &Document, garder: &Pages) -> Result<(), Erreur> {
    let mut total = 0;
    for (_, id) in (0u32..)
        .zip(doc.page_iter())
        .filter(|(n, _)| garder.contains(n))
    {
        let page = doc.get_dictionary(id).map_err(refus)?;
        for cle in HERITABLES {
            let Ok(valeur) = porteur(doc, page, cle.as_bytes())?.get_deref(cle.as_bytes(), doc)
            else {
                continue;
            };
            total += place(valeur);
            if let Ok(ressources) = valeur.as_dict() {
                let citees = CATEGORIES
                    .iter()
                    .filter_map(|c| ressources.get(c.as_bytes()).ok());
                let citees = citees.filter(|c| c.as_reference().is_ok());
                total += citees
                    .filter_map(|c| Some(place(doc.dereference(c).ok()?.1)))
                    .sum::<usize>();
            }
            if total > HERITAGE_MAX {
                return Err(Erreur::PagesImpossibles);
            }
        }
    }
    Ok(())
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

const REGLAGES_MAX: usize = 100;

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
        // Un réglage par filtre : personne n'en enchaîne autant
        if reglages.len() > REGLAGES_MAX {
            return Err(Erreur::PagesImpossibles);
        }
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
    let mut pages = Vec::new();
    let mut taille = 0;
    for id in doc.page_iter() {
        let usages = usages(doc, id, &mut lus)?;
        taille += usages.iter().map(|u| 1 + u.objets.len()).sum::<usize>();
        if taille > USAGES_MAX {
            return Err(Erreur::PagesImpossibles);
        }
        pages.push(usages);
    }
    // Un emballage dont un objet manque, même sur une seule page, compte comme un
    // dessin sur toutes
    let douteux: HashSet<u64> = pages
        .iter()
        .flatten()
        .filter(|u| u.objets.contains(&None))
        .map(|u| u.contenu)
        .collect();

    let mut gardes = Vec::new();
    let mut retires = Placements::new();
    for (numero, usages) in (0u32..).zip(&pages) {
        let mut placements = Placements::new();
        for usage in usages {
            let doute = douteux.contains(&usage.contenu).then_some(None);
            for objet in usage.objets.iter().copied().chain(doute) {
                let cle = (usage.contenu, objet);
                placements.entry(cle).or_default().insert(usage.place);
            }
        }
        if garder.contains(&numero) {
            gardes.push(placements);
        } else {
            for (cle, places) in placements {
                retires.entry(cle).or_default().extend(places);
            }
        }
    }
    let planche = gardes.iter().flatten().any(|(cle, places)| {
        retires
            .get(cle)
            .is_some_and(|ailleurs| !ailleurs.is_subset(places))
    });
    if pages.len() != total as usize || planche {
        return Err(Erreur::PagesImpossibles);
    }
    Ok(())
}

/// Flux de contenu examinés dans tout le document, un même flux comptant à chaque
/// page.
const USAGES_MAX: usize = 1_000_000;
/// Taille maximale d'un simple emballage, en octets : au-delà, c'est un dessin.
const EMBALLAGE_MAX: usize = 4096;

/// Emplacements de chaque contenu, ou de chaque objet affiché par un emballage.
type Placements = HashMap<(u64, Option<ObjectId>), HashSet<u64>>;

/// Un flux de contenu, là où une page l'utilise.
struct Usage {
    /// Empreinte du contenu décodé.
    contenu: u64,
    /// Empreinte du cadre de la page et de tous les flux qui précèdent.
    place: u64,
    /// Ce qui doit différer d'une page à l'autre : les objets affichés par un
    /// simple emballage. `None` pour un dessin, ou un objet introuvable.
    objets: Vec<Option<ObjectId>>,
}

/// Empreinte d'un flux, et noms des objets affichés si c'est un simple emballage.
type Lu = (u64, Option<Vec<Vec<u8>>>);

fn usages(
    doc: &Document,
    id: ObjectId,
    lus: &mut HashMap<ObjectId, Lu>,
) -> Result<Vec<Usage>, Erreur> {
    let page = doc.get_dictionary(id).map_err(refus)?;
    let media = cotes(doc, page, b"MediaBox")?;
    let rogne = cotes(doc, page, b"CropBox")?.or(media);
    let xobjets = porteur(doc, page, b"Resources")?
        .get_deref(b"Resources", doc)
        .and_then(Object::as_dict)
        .and_then(|r| r.get_deref(b"XObject", doc))
        .and_then(Object::as_dict)
        .ok();
    let trouver = |nom: &Vec<u8>| {
        let (id, objet) = doc.dereference(xobjets?.get(nom).ok()?).ok()?;
        objet.as_stream().ok().and(id)
    };

    let mut resultat = Vec::new();
    let mut place = empreinte(&(media, rogne));
    for (id, flux) in morceaux(doc, page)? {
        let (contenu, appels) = lus.entry(id).or_insert_with(|| {
            let octets = clair(flux);
            let utile = octets.trim_ascii();
            (empreinte(utile), emballage(utile))
        });
        let objets = match appels {
            Some(noms) => noms.iter().map(trouver).collect(),
            None => vec![None],
        };
        resultat.push(Usage {
            contenu: *contenu,
            place,
            objets,
        });
        place = empreinte(&(place, *contenu));
    }
    Ok(resultat)
}

/// Cadre comparable, parfois hérité : deux coins opposés, quel que soit leur ordre d'origine.
pub(super) fn cotes(
    doc: &Document,
    page: &Dictionary,
    cle: &[u8],
) -> Result<Option<[u32; 4]>, Erreur> {
    let cadre = porteur(doc, page, cle)?.get_deref(cle, doc);
    let Ok(cadre) = cadre.and_then(Object::as_array) else {
        return Ok(None);
    };
    // Avant de le lire : il peut être démesuré
    if cadre.len() != 4 {
        return Err(Erreur::PagesImpossibles);
    }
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

/// Noms des objets affichés par un simple emballage, comme `q /Fm0 Do Q`, commun à
/// beaucoup de pages. `None` si le flux contient autre chose.
pub(super) fn emballage(contenu: &[u8]) -> Option<Vec<Vec<u8>>> {
    // Un commentaire peut contenir n'importe quel texte
    if contenu.len() > EMBALLAGE_MAX || contenu.contains(&b'%') {
        return None;
    }
    let mut noms = Vec::new();
    let lecture = parcourir(contenu, &mut |operation| {
        let operandes = operation.operands.as_slice();
        match (operation.operator.as_str(), operandes) {
            ("q" | "Q", []) | ("gs", [Object::Name(_)]) => Ok(()),
            ("cm", [_, _, _, _, _, _]) if operandes.iter().all(|o| o.as_float().is_ok()) => Ok(()),
            ("Do", [Object::Name(nom)]) => {
                noms.push(nom.clone());
                Ok(())
            }
            _ => Err(Erreur::PagesImpossibles),
        }
    });
    lecture.is_ok().then_some(noms)
}

/// Contenu décodé, ou tel quel si `lopdf` ne sait pas le décoder.
pub(super) fn clair(flux: &Stream) -> Vec<u8> {
    decoder(flux, CONTENU_MAX).unwrap_or_else(|_| flux.content.clone())
}

pub(super) fn empreinte(valeur: &(impl Hash + ?Sized)) -> u64 {
    let mut calcul = DefaultHasher::new();
    valeur.hash(&mut calcul);
    calcul.finish()
}
