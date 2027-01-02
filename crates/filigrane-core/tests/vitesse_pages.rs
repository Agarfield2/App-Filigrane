//! Petits PDF piégés, dont l'examen ne doit ni figer ni fermer l'application. Seuls
//! dans leur fichier, et l'un après l'autre : d'autres tests fausseraient la mesure.

mod commun;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use commun::moteur;
use filigrane_core::*;
use lopdf::{dictionary, Dictionary, Document as Pdf, Object, ObjectId, Stream};

/// Large : les machines de vérification sont lentes.
const DUREE_MAX: Duration = Duration::from_secs(10);
/// Document sans piège, qui doit rester accepté.
const ORDINAIRE: &str = "images communes";
/// Sans compter PDFium, qui a son propre allocateur.
const MEMOIRE_MAX: usize = 500_000_000;

/// Allocateur ordinaire, qui retient le plus haut niveau atteint.
struct Compteur;

static OCCUPEE: AtomicUsize = AtomicUsize::new(0);
static SOMMET: AtomicUsize = AtomicUsize::new(0);

// SAFETY: tout est confié à `System`, sans rien changer.
unsafe impl GlobalAlloc for Compteur {
    unsafe fn alloc(&self, forme: Layout) -> *mut u8 {
        let occupee = OCCUPEE.fetch_add(forme.size(), Relaxed) + forme.size();
        SOMMET.fetch_max(occupee, Relaxed);
        System.alloc(forme)
    }

    unsafe fn dealloc(&self, place: *mut u8, forme: Layout) {
        OCCUPEE.fetch_sub(forme.size(), Relaxed);
        System.dealloc(place, forme)
    }
}

#[global_allocator]
static COMPTEUR: Compteur = Compteur;

fn cadre(valeurs: [i64; 4]) -> Object {
    Object::Array(valeurs.map(Object::from).to_vec())
}

fn contenu(doc: &mut Pdf, texte: String) -> ObjectId {
    doc.add_object(Stream::new(dictionary! {}, texte.into_bytes()))
}

fn image(doc: &mut Pdf) -> ObjectId {
    let dict = dictionary! {
        "Type" => "XObject", "Subtype" => "Image", "Width" => 8, "Height" => 8,
        "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
    };
    doc.add_object(Stream::new(dict, (0..64).collect()))
}

/// Ressources où l'objet s'appelle `/O`.
fn ressources(objet: ObjectId) -> Dictionary {
    dictionary! { "XObject" => dictionary! { "O" => objet } }
}

/// PDF compressé, dont les pages héritent de `communes`.
fn assembler(mut doc: Pdf, pages: Vec<Dictionary>, communes: Dictionary) -> Vec<u8> {
    let racine = doc.new_object_id();
    let mut enfants: Vec<Object> = vec![];
    for mut page in pages {
        page.set("Type", "Page");
        page.set("Parent", racine);
        enfants.push(doc.add_object(page).into());
    }
    let nombre = enfants.len() as i64;
    let arbre = dictionary! {
        "Type" => "Pages", "Kids" => enfants, "Count" => nombre,
        "MediaBox" => cadre([0, 0, 200, 200]), "Resources" => communes,
    };
    doc.objects.insert(racine, Object::Dictionary(arbre));
    let catalogue = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => racine });
    doc.trailer.set("Root", catalogue);
    doc.compress();
    let mut octets = Vec::new();
    doc.save_to(&mut octets).unwrap();
    octets
}

/// Beaucoup de pages, qui héritent toutes de beaucoup de noms.
fn noms_herites(pages: usize) -> Vec<u8> {
    let mut doc = Pdf::with_version("1.7");
    let im = image(&mut doc);
    let noms = (0..20_000).map(|i| (format!("Im{i}"), Object::from(im)));
    let communes = dictionary! { "XObject" => Dictionary::from_iter(noms) };
    let pages = (0..pages)
        .map(|_| {
            let dessin = "q 50 0 0 50 10 10 cm /Im0 Do Q";
            dictionary! { "Contents" => contenu(&mut doc, dessin.into()) }
        })
        .collect();
    assembler(doc, pages, communes)
}

/// La même image partout, presque au même endroit d'une page à l'autre.
fn places_voisines() -> Vec<u8> {
    let mut doc = Pdf::with_version("1.7");
    let im = image(&mut doc);
    let pages = (0..2)
        .map(|page| {
            let dessins = (0..60_000).map(|i| {
                let (x, y) = (2 * (i % 300) + 1, 2 * (i / 300) + 1);
                format!("q 300 0 0 300 -{x}.{page} -{y} cm /O Do Q\n")
            });
            let dessins = contenu(&mut doc, dessins.collect());
            dictionary! { "Contents" => dessins, "Resources" => ressources(im) }
        })
        .collect();
    assembler(doc, pages, dictionary! {})
}

/// Un formulaire à la matrice démesurée, affiché beaucoup de fois.
fn matrice_demesuree() -> Vec<u8> {
    let mut doc = Pdf::with_version("1.7");
    let forme = dictionary! {
        "Type" => "XObject", "Subtype" => "Form", "BBox" => cadre([0, 0, 20, 20]),
        "Matrix" => vec![Object::from(1); 100_000],
    };
    let forme = doc.add_object(Stream::new(forme, b"0 0 9 9 re f".to_vec()));
    let dessins = (0..20_000).map(|i| format!("1 0 0 1 0 .{i:06} cm /O Do\n"));
    let page = dictionary! {
        "Contents" => contenu(&mut doc, dessins.collect()),
        "Resources" => ressources(forme),
    };
    assembler(doc, vec![page, dictionary! {}], dictionary! {})
}

/// Une annotation aux états innombrables, citée beaucoup de fois.
fn etats_innombrables() -> Vec<u8> {
    let mut doc = Pdf::with_version("1.7");
    let etats = (0..50_000).map(|i| (format!("E{i}"), Object::Null));
    let etats = doc.add_object(Dictionary::from_iter(etats));
    let tampon = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Stamp", "Rect" => cadre([0, 0, 20, 20]),
        "AP" => dictionary! { "N" => etats },
    });
    let page = dictionary! { "Annots" => vec![Object::from(tampon); 20_000] };
    assembler(doc, vec![page, dictionary! {}], dictionary! {})
}

/// Une annotation au long texte, citée beaucoup de fois.
fn annotation_repetee() -> Vec<u8> {
    let mut doc = Pdf::with_version("1.7");
    let note = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Text", "Rect" => cadre([0, 0, 20, 20]),
        "Contents" => Object::string_literal("a".repeat(1_000_000)),
    });
    let page = dictionary! { "Annots" => vec![Object::from(note); 1000] };
    assembler(doc, vec![page, dictionary! {}], dictionary! {})
}

/// Un même contenu, énorme une fois décompressé, pour toutes les pages.
fn contenu_commun() -> Vec<u8> {
    let mut doc = Pdf::with_version("1.7");
    let commun = contenu(&mut doc, "0 0 9 9 re f\n".repeat(1_150_000));
    let pages = vec![dictionary! { "Contents" => commun }; 20];
    assembler(doc, pages, dictionary! {})
}

/// Beaucoup d'images, qui partagent une longue liste de réglages JBIG2.
fn reglages_partages() -> Vec<u8> {
    let mut doc = Pdf::with_version("1.7");
    let symboles = doc.add_object(Stream::new(dictionary! {}, vec![1; 9]));
    let reglage = Object::from(dictionary! { "JBIG2Globals" => symboles });
    let liste = doc.add_object(Object::Array(vec![reglage; 6000]));
    let mut noms = Dictionary::new();
    for i in 0..6000 {
        let id = image(&mut doc);
        let im = doc.get_object_mut(id).unwrap().as_stream_mut().unwrap();
        im.allows_compression = false;
        im.dict.set("Filter", "JBIG2Decode");
        im.dict.set("DecodeParms", liste);
        noms.set(format!("Im{i}"), id);
    }
    let retiree = dictionary! { "Resources" => dictionary! { "XObject" => noms } };
    assembler(doc, vec![dictionary! {}, retiree], dictionary! {})
}

/// Beaucoup de noms pour une même longue liste de propriétés, un seul étant cité.
fn proprietes_repetees() -> Vec<u8> {
    let mut doc = Pdf::with_version("1.7");
    let liste = doc.add_object(dictionary! {
        "ActualText" => Object::string_literal("a".repeat(1_000_000)),
    });
    let noms = (0..1000).map(|i| (format!("MC{i}"), Object::from(liste)));
    let page = dictionary! {
        "Contents" => contenu(&mut doc, "/P /MC0 BDC 0 0 9 9 re f EMC".into()),
        "Resources" => dictionary! { "Properties" => Dictionary::from_iter(noms) },
    };
    assembler(doc, vec![page, dictionary! {}], dictionary! {})
}

/// Beaucoup de formulaires, qui partagent un grand dictionnaire d'images.
fn formulaires_aux_noms_partages() -> Vec<u8> {
    let mut doc = Pdf::with_version("1.7");
    let im = image(&mut doc);
    let noms = (0..20_000).map(|i| (format!("Im{i}"), Object::from(im)));
    let noms = doc.add_object(Dictionary::from_iter(noms));
    let (mut formes, mut dessins) = (Dictionary::new(), String::new());
    for i in 0..400 {
        let forme = dictionary! {
            "Type" => "XObject", "Subtype" => "Form", "BBox" => cadre([0, 0, 20, 20]),
            "Resources" => dictionary! { "XObject" => noms },
        };
        let trace = format!("0 0 {i} 9 re f").into_bytes();
        formes.set(format!("F{i}"), doc.add_object(Stream::new(forme, trace)));
        dessins += &format!("/F{i} Do ");
    }
    let page = dictionary! {
        "Contents" => contenu(&mut doc, dessins),
        "Resources" => dictionary! { "XObject" => formes },
    };
    assembler(doc, vec![page, dictionary! {}], dictionary! {})
}

/// Des logiciels courants rangent toutes les images dans un seul dictionnaire, cité
/// par chaque page.
fn images_communes() -> Vec<u8> {
    let mut doc = Pdf::with_version("1.7");
    let mut noms = Dictionary::new();
    for i in 0..2000 {
        noms.set(format!("I{i}"), image(&mut doc));
    }
    let communes = doc.add_object(dictionary! { "XObject" => noms });
    let pages = (0..2000)
        .map(|i| {
            let dessin = format!("q 50 0 0 50 10 10 cm /I{i} Do Q");
            dictionary! { "Contents" => contenu(&mut doc, dessin), "Resources" => communes }
        })
        .collect();
    assembler(doc, pages, dictionary! {})
}

#[test]
fn pdf_pieges_examines_sans_figer() {
    let mut demesures = Vec::new();
    for (nom, pdf, gardees) in [
        ("noms hérités", noms_herites(1000), 1),
        (
            "noms hérités, tout garder sauf une page",
            noms_herites(300),
            299,
        ),
        ("places voisines", places_voisines(), 1),
        ("matrice démesurée", matrice_demesuree(), 1),
        ("états innombrables", etats_innombrables(), 1),
        ("annotation répétée", annotation_repetee(), 1),
        ("contenu commun", contenu_commun(), 19),
        ("réglages partagés", reglages_partages(), 1),
        ("propriétés répétées", proprietes_repetees(), 1),
        ("formulaires", formulaires_aux_noms_partages(), 1),
        (ORDINAIRE, images_communes(), 1999),
    ] {
        let taille = pdf.len();
        assert!(taille < 2_000_000, "{nom} : {taille} octets");
        SOMMET.store(OCCUPEE.load(Relaxed), Relaxed);
        let depart = Instant::now();
        let resultat = extraire_pages(moteur(), pdf, None, &(0..gardees).collect());
        let (duree, memoire) = (depart.elapsed(), SOMMET.load(Relaxed));
        let resultat = resultat.map(|copie| copie.len());
        assert!(nom != ORDINAIRE || resultat.is_ok(), "{nom} : {resultat:?}");
        let bilan = format!(
            "{nom} : {duree:?}, {} Mo, {resultat:?}",
            memoire / 1_000_000
        );
        println!("{bilan}");
        if duree > DUREE_MAX || memoire > MEMOIRE_MAX {
            demesures.push(bilan);
        }
    }
    assert!(demesures.is_empty(), "{demesures:#?}");
}
