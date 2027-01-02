mod commun;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use commun::{donnee, moteur};
use filigrane_core::*;
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Dictionary, Document as Pdf, Object, ObjectId, Stream};
use pdfium_render::prelude::Pdfium;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Piege {
    Aucun,
    Lien,
    Champ,
    Signets,
    Calques,
    ImageImbriquee,
    /// Ressources atteintes par un motif, un masque, une apparence ou un cycle.
    Cachettes,
    /// Police dont un glyphe affiche une image.
    Glyphes,
    /// Champ rempli, mais sans apparence enregistrée.
    SansApparence,
    /// Champ dont le lecteur doit recalculer l'apparence, qui n'est plus à jour.
    ApparencePerimee,
}

const ACCEPTES: [Piege; 6] = [
    Piege::Aucun,
    Piege::Lien,
    Piege::Champ,
    Piege::Signets,
    Piege::ImageImbriquee,
    Piege::Cachettes,
];

fn flux(dict: Dictionary, contenu: impl Into<Vec<u8>>) -> Stream {
    Stream::new(dict, contenu.into())
}

/// Image grise de 8 × 8, dont les octets commencent par la marque.
fn image(marque: &str) -> Stream {
    let mut octets = marque.as_bytes().to_vec();
    octets.extend((octets.len()..64).map(|i| i as u8 * 3));
    let dict = dictionary! {
        "Type" => "XObject", "Subtype" => "Image", "Width" => 8, "Height" => 8,
        "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
    };
    flux(dict, octets)
}

fn formulaire(ressources: Option<ObjectId>, contenu: &str) -> Stream {
    let mut dict = dictionary! {
        "Type" => "XObject", "Subtype" => "Form",
        "BBox" => vec![0.into(), 0.into(), 200.into(), 200.into()],
    };
    if let Some(r) = ressources {
        dict.set("Resources", r);
    }
    flux(dict, contenu)
}

/// PDF de trois pages qui partagent un seul dictionnaire de ressources.
fn document(piege: Piege) -> Vec<u8> {
    let mut doc = Pdf::with_version("1.7");
    let racine = doc.new_object_id();
    let ressources = doc.new_object_id();
    let pages: Vec<_> = (0..3).map(|_| doc.new_object_id()).collect();

    let police = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let mut polices = dictionary! { "F1" => police };
    let mut objets = Dictionary::new();
    for n in 1..=3 {
        let im = doc.add_object(image(&format!("IMAGE-{n}")));
        objets.set(format!("Im{n}"), im);
    }
    let mut dessin = "q 200 0 0 200 100 300 cm /Im1 Do Q".to_owned();
    let mut commun = dictionary! {};
    let mut annotations: Vec<Vec<Object>> = vec![vec![]; 3];
    let mut catalogue = dictionary! { "Type" => "Catalog", "Pages" => racine };

    match piege {
        Piege::Aucun => {}
        Piege::Lien => {
            let rect = |y: i64| vec![50.into(), y.into(), 200.into(), (y + 20).into()];
            let interne = doc.add_object(dictionary! {
                "Type" => "Annot", "Subtype" => "Link", "Rect" => rect(100),
                "Dest" => vec![pages[2].into(), "Fit".into()],
            });
            let web = doc.add_object(dictionary! {
                "Type" => "Annot", "Subtype" => "Link", "Rect" => rect(150), "P" => pages[0],
                "A" => dictionary! {
                    "S" => "URI", "URI" => Object::string_literal("https://example.org"),
                    "Next" => dictionary! {
                        "S" => "GoTo", "D" => vec![pages[2].into(), "Fit".into()],
                    },
                },
            });
            annotations[0] = vec![interne.into(), web.into()];
        }
        Piege::Champ => {
            let parent = doc.new_object_id();
            let mut widgets = vec![];
            for n in [1, 3] {
                let apparence = doc.add_object(formulaire(
                    Some(ressources),
                    &format!("0.8 g 0 0 200 30 re f 0 g BT /F1 12 Tf 5 8 Td (CHAMP-{n}) Tj ET"),
                ));
                let widget = doc.add_object(dictionary! {
                    "Type" => "Annot", "Subtype" => "Widget", "F" => 4, "Parent" => parent,
                    "Rect" => vec![100.into(), 600.into(), 300.into(), 800.into()],
                    "P" => pages[n - 1], "V" => Object::string_literal(format!("CHAMP-{n}")),
                    "AP" => dictionary! { "N" => apparence },
                });
                annotations[n - 1].push(widget.into());
                widgets.push(widget.into());
            }
            doc.objects.insert(
                parent,
                Object::Dictionary(dictionary! {
                    "FT" => "Tx", "T" => Object::string_literal("nom"), "Kids" => widgets,
                    "V" => Object::string_literal("CHAMP-3"),
                    "DA" => Object::string_literal("/F1 12 Tf 0 g"),
                }),
            );
            catalogue.set(
                "AcroForm",
                dictionary! {
                    "Fields" => vec![parent.into()],
                    "DR" => dictionary! { "Font" => dictionary! { "F1" => police } },
                },
            );
        }
        Piege::Signets => {
            let signets = doc.new_object_id();
            let signet = doc.add_object(dictionary! {
                "Title" => Object::string_literal("SIGNET-3"), "Parent" => signets,
                "Dest" => vec![pages[2].into(), "Fit".into()],
            });
            doc.objects.insert(
                signets,
                Object::Dictionary(dictionary! {
                    "Type" => "Outlines", "First" => signet, "Last" => signet, "Count" => 1,
                }),
            );
            catalogue.set("Outlines", signets);
            let piece = doc.add_object(flux(dictionary! { "Type" => "EmbeddedFile" }, "PIECE-3"));
            let fichier = doc.add_object(dictionary! {
                "Type" => "Filespec", "F" => Object::string_literal("PIECE-3.txt"),
                "EF" => dictionary! { "F" => piece },
            });
            let noms = vec![Object::string_literal("PIECE-3"), fichier.into()];
            catalogue.set(
                "Names",
                dictionary! { "EmbeddedFiles" => dictionary! { "Names" => noms } },
            );
            let infos =
                doc.add_object(dictionary! { "Title" => Object::string_literal("TITRE-3") });
            doc.trailer.set("Info", infos);
        }
        Piege::Calques => {
            let calque = doc.add_object(dictionary! {
                "Type" => "OCG", "Name" => Object::string_literal("masqué"),
            });
            commun.set("Properties", dictionary! { "C1" => calque });
            dessin = format!("/OC /C1 BDC {dessin} EMC");
            catalogue.set(
                "OCProperties",
                dictionary! {
                    "OCGs" => vec![calque.into()],
                    "D" => dictionary! { "OFF" => vec![calque.into()] },
                },
            );
        }
        Piege::ImageImbriquee => {
            let f = doc.add_object(formulaire(None, "200 0 0 200 0 0 cm /Im1 Do"));
            objets.set("Fm1", f);
            dessin = "q 1 0 0 1 100 300 cm /Fm1 Do Q".to_owned();
        }
        Piege::Cachettes => {
            // Même nom qu'une police utilisée page 1, et image à l'historique bavard
            objets.set("F1", objets.get(b"Im3").unwrap().clone());
            let historique = doc.add_object(flux(dictionary! {}, "TEXTE-3"));
            let mut bavarde = image("IMAGE-1");
            bavarde.dict.set("Metadata", historique);
            let bavarde = doc.add_object(bavarde);
            objets.set("Im1", bavarde);
            // Un formulaire qui s'appelle lui-même
            let boucle = "q 80 0 0 80 0 0 cm /Im1 Do Q /Fm1 Do";
            let boucle = doc.add_object(formulaire(Some(ressources), boucle));
            objets.set("Fm1", boucle);
            let motif = doc.add_object(flux(
                dictionary! {
                    "Type" => "Pattern", "PatternType" => 1, "PaintType" => 1, "TilingType" => 1,
                    "BBox" => vec![0.into(), 0.into(), 20.into(), 20.into()],
                    "XStep" => 20, "YStep" => 20, "Resources" => ressources,
                },
                "q 10 0 0 10 0 0 cm /Im1 Do Q",
            ));
            commun.set("Pattern", dictionary! { "P1" => motif, "P3" => motif });
            let mut masque = formulaire(Some(ressources), "0.5 g 0 0 200 200 re f");
            masque.dict.set(
                "Group",
                dictionary! { "S" => "Transparency", "CS" => "DeviceGray" },
            );
            let masque = doc.add_object(masque);
            commun.set(
                "ExtGState",
                dictionary! { "G1" => dictionary! {
                    "SMask" => dictionary! { "S" => "Luminosity", "G" => masque },
                } },
            );
            dessin = "/Pattern cs /P1 scn 300 300 100 100 re f q /G1 gs /Fm1 Do Q".to_owned();
            let voisin = doc.add_object(dictionary! {
                "Type" => "Annot", "Subtype" => "Widget", "P" => pages[2],
                "Rect" => vec![0.into(), 0.into(), 9.into(), 9.into()],
                "V" => Object::string_literal("CHAMP-3"),
            });
            let apparence = doc.add_object(formulaire(
                Some(ressources),
                "q 90 0 0 90 0 0 cm /Im1 Do Q /DeviceRGB cs 1 0 0 sc 100 0 50 50 re f",
            ));
            let tampon = doc.add_object(dictionary! {
                "Type" => "Annot", "Subtype" => "Stamp", "F" => 4, "Kids" => vec![voisin.into()],
                "Rect" => vec![300.into(), 500.into(), 500.into(), 700.into()],
                "AP" => dictionary! { "N" => apparence }, "IRT" => voisin, "Popup" => voisin,
                "Dest" => vec![pages[2].into(), "Fit".into()],
            });
            // Un commentaire et sa bulle, qui renvoient l'un à l'autre
            let bulle = doc.new_object_id();
            let note = doc.add_object(dictionary! {
                "Type" => "Annot", "Subtype" => "Highlight", "F" => 4, "Popup" => bulle,
                "Rect" => vec![100.into(), 690.into(), 200.into(), 720.into()],
                "QuadPoints" => [100, 720, 200, 720, 100, 690, 200, 690].map(Object::from).to_vec(),
                "C" => vec![1.into(), 1.into(), 0.into()],
                "Contents" => Object::string_literal("à relire"),
            });
            doc.objects.insert(
                bulle,
                Object::Dictionary(dictionary! {
                    "Type" => "Annot", "Subtype" => "Popup", "Parent" => note, "Open" => true,
                    "Rect" => vec![400.into(), 100.into(), 550.into(), 200.into()],
                }),
            );
            annotations[0].extend([tampon.into(), note.into(), bulle.into()]);
        }
        Piege::Glyphes => {
            let glyphe = doc.add_object(flux(dictionary! {}, "1000 0 d0 /Im3 Do"));
            let largeurs: Vec<Object> = vec![1000.into()];
            let differences: Vec<Object> = vec![97.into(), "a".into()];
            let police = doc.add_object(dictionary! {
                "Type" => "Font", "Subtype" => "Type3", "FirstChar" => 97, "LastChar" => 97,
                "FontBBox" => vec![0.into(), 0.into(), 1000.into(), 1000.into()],
                "FontMatrix" => vec![0.001.into(), 0.into(), 0.into(), 0.001.into(), 0.into(), 0.into()],
                "Widths" => largeurs, "CharProcs" => dictionary! { "a" => glyphe },
                "Encoding" => dictionary! { "Type" => "Encoding", "Differences" => differences },
                "Resources" => ressources,
            });
            polices.set("T3", police);
            dessin.push_str(" BT /T3 10 Tf 50 50 Td (b) Tj ET");
        }
        Piege::SansApparence | Piege::ApparencePerimee => {
            let perimee = piege == Piege::ApparencePerimee;
            let mut widget = dictionary! {
                "Type" => "Annot", "Subtype" => "Widget", "F" => 4, "FT" => "Tx",
                "T" => Object::string_literal("nom"), "V" => Object::string_literal("CHAMP-1"),
                "Rect" => vec![100.into(), 600.into(), 300.into(), 630.into()],
                "DA" => Object::string_literal("/F1 12 Tf 0 g"),
            };
            if perimee {
                let ancienne = doc.add_object(formulaire(None, "0.5 g 0 0 200 200 re f"));
                widget.set("AP", dictionary! { "N" => ancienne });
            }
            let widget = doc.add_object(widget);
            annotations[0].push(widget.into());
            catalogue.set(
                "AcroForm",
                dictionary! {
                    "Fields" => vec![widget.into()], "NeedAppearances" => perimee,
                    "DR" => dictionary! { "Font" => dictionary! { "F1" => police } },
                },
            );
        }
    }

    commun.set("Font", polices);
    commun.set("XObject", objets);
    doc.objects.insert(ressources, Object::Dictionary(commun));
    for (i, id) in pages.iter().enumerate() {
        let n = i + 1;
        let dessin = if n == 1 {
            dessin.clone()
        } else {
            format!("q 200 0 0 200 100 300 cm /Im{n} Do Q")
        };
        let contenu = format!("BT /F1 24 Tf 100 700 Td (TEXTE-{n}) Tj ET {dessin}");
        let contenu = doc.add_object(flux(dictionary! {}, contenu));
        let mut page = dictionary! {
            "Type" => "Page", "Parent" => racine, "Contents" => contenu,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        };
        if !annotations[i].is_empty() {
            page.set("Annots", annotations[i].clone());
        }
        doc.objects.insert(*id, Object::Dictionary(page));
    }
    // Ressources héritées : un seul dictionnaire pour les trois pages
    let enfants: Vec<Object> = pages.iter().map(|id| (*id).into()).collect();
    doc.objects.insert(
        racine,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => enfants, "Count" => 3, "Resources" => ressources,
        }),
    );
    let catalogue = doc.add_object(catalogue);
    doc.trailer.set("Root", catalogue);
    let mut octets = Vec::new();
    doc.save_to(&mut octets).unwrap();
    octets
}

/// Cherche la marque partout : octets bruts, tous les objets, tous les flux.
fn contient(pdf: &[u8], marque: &str) -> bool {
    let utf16: Vec<u8> = marque.encode_utf16().flat_map(u16::to_be_bytes).collect();
    let dans = |octets: &[u8]| {
        [marque.as_bytes(), &utf16]
            .iter()
            .any(|m| octets.windows(m.len()).any(|f| f == *m))
    };
    if dans(pdf) {
        return true;
    }
    // Flux compressés pris dans les octets, même absents de la table des objets
    // (objets effacés, flux d'objets)
    let debuts = pdf.windows(6).enumerate().filter(|(_, f)| *f == b"stream");
    for (i, _) in debuts {
        let mut reste = &pdf[i + 6..];
        while let [b'\r' | b'\n', suite @ ..] = reste {
            reste = suite;
        }
        let brut = Stream::new(dictionary! { "Filter" => "FlateDecode" }, reste.to_vec());
        if brut.decompressed_content().is_ok_and(|c| dans(&c)) {
            return true;
        }
    }
    fn chercher(objet: &Object, dans: &dyn Fn(&[u8]) -> bool) -> bool {
        let dans_dict = |d: &Dictionary| d.iter().any(|(k, v)| dans(k) || chercher(v, dans));
        match objet {
            Object::String(s, _) | Object::Name(s) => dans(s),
            Object::Array(a) => a.iter().any(|o| chercher(o, dans)),
            Object::Dictionary(d) => dans_dict(d),
            Object::Stream(s) => {
                let clair = s.get_plain_content().unwrap_or_default();
                // Un texte écrit autrement, en hexadécimal par exemple
                let textes = Content::decode(&clair).map_or(vec![], |c| c.operations);
                let texte = |o: &Operation| {
                    o.operands.iter().any(|x| match x {
                        Object::Stream(_) => false,
                        x => chercher(x, dans),
                    })
                };
                dans(&clair) || dans_dict(&s.dict) || textes.iter().any(texte)
            }
            _ => false,
        }
    }
    let doc = Pdf::load_mem(pdf).unwrap();
    doc.objects.values().any(|o| chercher(o, &dans))
        || chercher(&Object::Dictionary(doc.trailer.clone()), &dans)
}

fn extraire(pdf: Vec<u8>, garder: &[u32]) -> Result<Vec<u8>, Erreur> {
    extraire_pages(moteur(), pdf, None, &garder.iter().copied().collect())
}

fn rendre(pdf: &[u8]) -> image::RgbImage {
    let d = tempfile::tempdir().unwrap();
    let chemin = d.path().join("page.pdf");
    std::fs::write(&chemin, pdf).unwrap();
    let doc = Document::ouvrir(moteur(), &chemin, None).unwrap();
    doc.rendre_page(0, 100).unwrap().image
}

#[test]
fn la_marque_est_trouvee_dans_l_original() {
    let pdf = document(Piege::Aucun);
    assert!(contient(&pdf, "TEXTE-3") && contient(&pdf, "IMAGE-3"));
    assert!(!contient(&pdf, "TEXTE-4"));
    // Même compressée, ou rangée dans un flux d'objets
    let mut doc = Pdf::load_mem(&document(Piege::Signets)).unwrap();
    doc.compress();
    let mut moderne = Vec::new();
    doc.save_modern(&mut moderne).unwrap();
    for marque in ["TEXTE-3", "SIGNET-3", "PIECE-3", "TITRE-3"] {
        assert!(contient(&moderne, marque), "{marque}");
    }
}

#[test]
fn garde_les_pages_dans_l_ordre() {
    for garder in [[0, 1], [1, 2], [0, 2]] {
        let pdf = extraire(document(Piege::Aucun), &garder).unwrap();
        let doc = Pdf::load_mem(&pdf).unwrap();
        assert_eq!(doc.get_pages().len(), 2);
        for (i, page) in garder.iter().enumerate() {
            let texte = doc.extract_text(&[i as u32 + 1]).unwrap();
            assert_eq!(texte.trim(), format!("TEXTE-{}", page + 1));
        }
        for page in 0..3 {
            for nom in ["TEXTE", "IMAGE"] {
                let marque = format!("{nom}-{}", page + 1);
                assert_eq!(contient(&pdf, &marque), garder.contains(&page), "{marque}");
            }
        }
    }
}

#[test]
fn rien_des_pages_retirees() {
    let pdf = extraire(document(Piege::Aucun), &[0]).unwrap();
    for marque in ["TEXTE-2", "TEXTE-3", "IMAGE-2", "IMAGE-3"] {
        assert!(!contient(&pdf, marque), "{marque}");
    }
    assert!(contient(&pdf, "TEXTE-1") && contient(&pdf, "IMAGE-1"));
}

#[test]
fn lien_interne_retire_lien_web_garde() {
    let pdf = extraire(document(Piege::Lien), &[0]).unwrap();
    for marque in ["TEXTE-2", "TEXTE-3", "IMAGE-2", "IMAGE-3", "GoTo"] {
        assert!(!contient(&pdf, marque), "{marque}");
    }
    assert!(contient(&pdf, "example.org"));
    let doc = Pdf::load_mem(&pdf).unwrap();
    let page = doc.get_pages()[&1];
    assert_eq!(doc.get_page_annotations(page).unwrap().len(), 1);
}

#[test]
fn champ_partage() {
    let original = document(Piege::Champ);
    assert!(contient(&original, "CHAMP-3"));
    let pdf = extraire(original, &[0]).unwrap();
    for marque in ["CHAMP-3", "TEXTE-3", "IMAGE-3"] {
        assert!(!contient(&pdf, marque), "{marque}");
    }
    assert!(contient(&pdf, "CHAMP-1"));
}

#[test]
fn ni_signets_ni_pieces_jointes() {
    let pdf = extraire(document(Piege::Signets), &[0]).unwrap();
    for marque in ["SIGNET-3", "PIECE-3", "TITRE-3", "TEXTE-3", "IMAGE-3"] {
        assert!(!contient(&pdf, marque), "{marque}");
    }
}

#[test]
fn calques_refuses() {
    let e = extraire(document(Piege::Calques), &[0])
        .map(|_| ())
        .unwrap_err();
    assert!(matches!(e, Erreur::PagesImpossibles), "{e}");
}

#[test]
fn image_imbriquee_gardee() {
    let pdf = extraire(document(Piege::ImageImbriquee), &[0]).unwrap();
    assert!(contient(&pdf, "IMAGE-1") && !contient(&pdf, "IMAGE-3"));
}

#[test]
fn ressources_cachees_nettoyees() {
    let original = document(Piege::Cachettes);
    assert!(contient(&original, "CHAMP-3"));
    let pdf = extraire(original, &[0]).unwrap();
    for marque in ["TEXTE-2", "TEXTE-3", "IMAGE-2", "IMAGE-3", "CHAMP-3"] {
        assert!(!contient(&pdf, marque), "{marque}");
    }
    assert!(contient(&pdf, "TEXTE-1") && contient(&pdf, "IMAGE-1"));
}

#[test]
fn cas_douteux_refuses() {
    for piege in [
        Piege::Glyphes,
        Piege::SansApparence,
        Piege::ApparencePerimee,
    ] {
        let e = extraire(document(piege), &[0]).map(|_| ()).unwrap_err();
        assert!(matches!(e, Erreur::PagesImpossibles), "{piege:?} : {e}");
    }
}

#[test]
fn rendu_inchange() {
    let fichiers = [
        "melange.pdf",
        "pivote.pdf",
        "rogne.pdf",
        "formulaire.pdf",
        "complet.pdf",
    ];
    let pieges = ACCEPTES.map(|p| (format!("{p:?}"), document(p)));
    let fichiers = fichiers.map(|f| (f.to_owned(), std::fs::read(donnee(f)).unwrap()));
    for (nom, pdf) in pieges.into_iter().chain(fichiers) {
        let avant = rendre(&pdf);
        let apres = rendre(&extraire(pdf, &[0]).unwrap());
        assert!(avant == apres, "{nom} : rendu différent");
    }
}

#[test]
fn avec_mot_de_passe() {
    let pdf = std::fs::read(donnee("chiffre.pdf")).unwrap();
    let garder = Pages::from([0]);
    let copie = extraire_pages(moteur(), pdf.clone(), Some("secret"), &garder).unwrap();
    assert!(rendre(&copie).pixels().any(|p| p.0 != [255; 3]));
    let e = extraire_pages(moteur(), pdf, None, &garder)
        .map(|_| ())
        .unwrap_err();
    assert!(matches!(e, Erreur::MotDePasseRequis), "{e}");
}

#[test]
fn choix_invalide() {
    for garder in [&[][..], &[3], &[0, 3]] {
        let e = extraire(document(Piege::Aucun), garder)
            .map(|_| ())
            .unwrap_err();
        assert!(matches!(e, Erreur::PagesInvalides), "{e}");
    }
}

fn cadre(valeurs: [i64; 4]) -> Object {
    Object::Array(valeurs.map(Object::from).to_vec())
}

/// PDF fait de ces pages, chacune de 200 × 200 sauf indication contraire.
fn assembler(mut doc: Pdf, pages: Vec<Dictionary>, mut catalogue: Dictionary) -> Vec<u8> {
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
        "MediaBox" => cadre([0, 0, 200, 200]),
    };
    doc.objects.insert(racine, Object::Dictionary(arbre));
    catalogue.set("Type", "Catalog");
    catalogue.set("Pages", racine);
    let catalogue = doc.add_object(catalogue);
    doc.trailer.set("Root", catalogue);
    let mut octets = Vec::new();
    doc.save_to(&mut octets).unwrap();
    octets
}

fn nouveau() -> Pdf {
    Pdf::with_version("1.7")
}

fn verifier_refus(nom: &str, pdf: Vec<u8>) {
    let resultat = extraire(pdf, &[0]).map(|_| ());
    assert!(
        matches!(resultat, Err(Erreur::PagesImpossibles)),
        "{nom} : {resultat:?}"
    );
}

#[test]
fn planche_decoupee_refusee() {
    let planche = "BT /F1 24 Tf 50 100 Td (PUBLIC-1) Tj 400 0 Td (SECRET-2) Tj ET";
    let gauche = dictionary! { "MediaBox" => cadre([0, 0, 400, 400]) };
    let droite = dictionary! { "MediaBox" => cadre([400, 0, 800, 400]) };
    let rognee = |x| {
        dictionary! {
            "MediaBox" => cadre([0, 0, 800, 400]), "CropBox" => cadre([x, 0, x + 400, 400]),
        }
    };
    for (nom, duplique, cadres) in [
        ("même flux", false, [gauche.clone(), droite.clone()]),
        ("flux dupliqué", true, [gauche.clone(), droite]),
        ("même flux, rogné", false, [rognee(0), rognee(400)]),
        // Le cadre de la première page vient de l'arbre des pages
        ("cadre hérité", false, [Dictionary::new(), gauche]),
    ] {
        let mut doc = nouveau();
        let premier = doc.add_object(flux(dictionary! {}, planche));
        let mut second = premier;
        if duplique {
            let mut copie = flux(dictionary! {}, format!("{planche}\n"));
            copie.compress().unwrap();
            second = doc.add_object(copie);
        }
        let mut pages = cadres.to_vec();
        pages[0].set("Contents", premier);
        pages[1].set("Contents", vec![second.into()]);
        verifier_refus(nom, assembler(doc, pages, dictionary! {}));
    }
}

/// Deux pages au même cadre : pour chacune, les contenus dans l'ordre. Les mêmes
/// textes sont un même flux.
fn deux_pages(contenus: [&[&str]; 2]) -> Vec<u8> {
    let mut doc = nouveau();
    let mut connus = std::collections::HashMap::new();
    let pages = contenus.map(|textes| {
        let morceaux: Vec<Object> = textes
            .iter()
            .map(|t| {
                let mut morceau = flux(dictionary! {}, *t);
                morceau.compress().unwrap();
                let ajouter = || doc.add_object(morceau);
                (*connus.entry(t.to_string()).or_insert_with(ajouter)).into()
            })
            .collect();
        dictionary! { "Contents" => morceaux }
    });
    assembler(doc, pages.to_vec(), dictionary! {})
}

#[test]
fn planche_decalee_refusee() {
    let planche = "BT /F1 24 Tf 50 100 Td (PUBLIC-1) Tj 200 0 Td (SECRET-2) Tj ET";
    let propre = "BT /F1 12 Tf 20 20 Td (TEXTE-1) Tj ET";
    for (nom, pages) in [
        (
            "décalage",
            [
                &["q 1 0 0 1 0 0 cm", planche, "Q"][..],
                &["q 1 0 0 1 -200 0 cm", planche, "Q"],
            ],
        ),
        (
            "décalage d'une seule page",
            [&[planche], &["1 0 0 1 -200 0 cm", planche]],
        ),
        (
            "ordre différent",
            [
                &["2 0 0 2 0 0 cm", "1 0 0 1 9 0 cm", planche],
                &["1 0 0 1 9 0 cm", "2 0 0 2 0 0 cm", planche],
            ],
        ),
        ("contenu propre avant", [&[propre, planche], &[planche]]),
        // Montrée une fois par la page gardée, mais aussi décalée par l'autre
        (
            "deux emplacements",
            [&[planche], &[planche, "1 0 0 1 -200 0 cm", planche]],
        ),
    ] {
        verifier_refus(nom, deux_pages(pages));
    }
}

#[test]
fn en_tete_en_premier_accepte() {
    let en_tete = "0 0 1 rg 0 180 200 20 re f";
    let texte = |n| format!("BT /F1 12 Tf 20 20 Td (TEXTE-{n}) Tj ET");
    let pdf = deux_pages([&[en_tete, &texte(1)], &[en_tete, &texte(2)]]);
    let copie = extraire(pdf, &[0]).unwrap();
    assert!(contient(&copie, "TEXTE-1") && !contient(&copie, "TEXTE-2"));
    // Deux pages entièrement identiques, avec un contenu répété
    let motif = &[en_tete, "1 0 0 1 0 -50 cm", en_tete];
    assert!(extraire(deux_pages([motif, motif]), &[0]).is_ok());
}

#[test]
fn en_tete_partage_accepte() {
    // Même cadre pour l'en-tête commun ; seuls `q` et `Q` sont communs à la troisième page
    let mut doc = nouveau();
    let mut ajouter = |texte: &str| Object::from(doc.add_object(flux(dictionary! {}, texte)));
    let (q, fin) = (ajouter("q"), ajouter("Q\n"));
    let en_tete = ajouter("0 0 1 rg 0 180 200 20 re f");
    let pages = (1..=3)
        .map(|n| {
            let texte = ajouter(&format!("BT /F1 12 Tf 20 20 Td (TEXTE-{n}) Tj ET"));
            if n == 3 {
                let contenu = vec![q.clone(), texte, fin.clone()];
                dictionary! { "Contents" => contenu, "MediaBox" => cadre([0, 0, 300, 300]) }
            } else {
                dictionary! { "Contents" => vec![q.clone(), en_tete.clone(), fin.clone(), texte] }
            }
        })
        .collect();
    let pdf = assembler(doc, pages, dictionary! {});
    let copie = extraire(pdf.clone(), &[0]).unwrap();
    assert!(rendre(&pdf) == rendre(&copie));
    assert!(contient(&copie, "TEXTE-1") && !contient(&copie, "TEXTE-2"));
}

/// Case à cocher, dont l'état est donné par `AS`, `V` ou le `V` du parent.
fn case_a_cocher(etat: &str) -> Vec<u8> {
    let mut doc = nouveau();
    let mut ajouter = |contenu| Object::from(doc.add_object(formulaire(None, contenu)));
    let etats = dictionary! {
        "Oui" => ajouter("1 0 0 rg 0 0 200 200 re f"),
        "Off" => ajouter("0 0 1 RG 20 20 160 160 re S"),
    };
    let parent = doc.new_object_id();
    let mut champ = dictionary! {
        "Type" => "Annot", "Subtype" => "Widget", "F" => 4, "FT" => "Btn", "Parent" => parent,
        "Rect" => cadre([50, 50, 100, 100]), "AP" => dictionary! { "N" => etats },
    };
    let mut groupe = dictionary! { "FT" => "Btn", "T" => Object::string_literal("case") };
    match etat {
        "AS" => champ.set("AS", "Oui"),
        "V" => champ.set("V", "Oui"),
        _ => groupe.set("V", "Oui"),
    }
    let champ = doc.add_object(champ);
    groupe.set("Kids", vec![champ.into()]);
    doc.objects.insert(parent, Object::Dictionary(groupe));
    let formulaire = dictionary! { "Fields" => vec![parent.into()] };
    let pages = vec![
        dictionary! { "Annots" => vec![champ.into()] },
        dictionary! {},
    ];
    assembler(doc, pages, dictionary! { "AcroForm" => formulaire })
}

#[test]
fn case_cochee_fidele_ou_refusee() {
    let pdf = case_a_cocher("AS");
    let avant = rendre(&pdf);
    assert!(avant.pixels().any(|p| p.0 == [255, 0, 0]));
    assert!(avant == rendre(&extraire(pdf, &[0]).unwrap()));
    for etat in ["V", "V du parent"] {
        verifier_refus(etat, case_a_cocher(etat));
    }
}

/// Deux pages, une image JBIG2 chacune.
fn numerise(partage: bool) -> Vec<u8> {
    let mut doc = nouveau();
    let commun = doc.add_object(flux(dictionary! {}, "SYMBOLES-1"));
    let autre = doc.add_object(flux(dictionary! {}, "SYMBOLES-2"));
    let mut pages = vec![];
    for (n, symboles) in [(1, commun), (2, if partage { commun } else { autre })] {
        let image = doc.add_object(flux(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => 8, "Height" => 8,
                "BitsPerComponent" => 1, "ColorSpace" => "DeviceGray", "Filter" => "JBIG2Decode",
                "DecodeParms" => dictionary! { "JBIG2Globals" => symboles },
            },
            format!("NUMERISE-{n}"),
        ));
        let contenu = doc.add_object(flux(dictionary! {}, "/I Do"));
        pages.push(dictionary! {
            "Contents" => contenu,
            "Resources" => dictionary! { "XObject" => dictionary! { "I" => image } },
        });
    }
    assembler(doc, pages, dictionary! {})
}

#[test]
fn symboles_jbig2_partages_refuses() {
    verifier_refus("symboles partagés", numerise(true));
    // Toutes les images qui s'en servent sont gardées
    assert!(extraire(numerise(true), &[0, 1]).is_ok());
    let copie = extraire(numerise(false), &[0]).unwrap();
    assert!(contient(&copie, "SYMBOLES-1") && !contient(&copie, "SYMBOLES-2"));
}

/// Une page de 200 × 200 par contenu. `objet` donne ce que chacune appelle `/O`.
fn placer(contenus: &[&str], objet: impl Fn(&mut Pdf, usize) -> ObjectId) -> Vec<u8> {
    let mut doc = nouveau();
    let pages = contenus
        .iter()
        .enumerate()
        .map(|(i, contenu)| {
            let contenu = doc.add_object(flux(dictionary! {}, *contenu));
            let objets = dictionary! { "O" => objet(&mut doc, i) };
            dictionary! {
                "Contents" => contenu, "Resources" => dictionary! { "XObject" => objets },
            }
        })
        .collect();
    assembler(doc, pages, dictionary! {})
}

/// Le même objet pour toutes les pages.
fn partage(objet: Stream) -> impl Fn(&mut Pdf, usize) -> ObjectId {
    let connu = std::cell::Cell::new(None);
    move |doc, _| {
        let id = connu.get().unwrap_or_else(|| doc.add_object(objet.clone()));
        connu.set(Some(id));
        id
    }
}

/// Image de 600 de haut, dont chaque page montre un tiers, comme les navigateurs.
const TIERS: [&str; 3] = [
    "q 180 0 0 600 10 -400 cm /O Do Q",
    "q 180 0 0 600 10 -200 cm /O Do Q",
    "q 180 0 0 600 10 0 cm /O Do Q",
];

fn verifier_choix_refuses(nom: &str, pdf: &[u8], choix: &[&[u32]]) {
    for garder in choix {
        let resultat = extraire(pdf.to_vec(), garder).map(|_| ());
        assert!(
            matches!(resultat, Err(Erreur::PagesImpossibles)),
            "{nom}, {garder:?} : {resultat:?}"
        );
    }
}

#[test]
fn image_etalee_refusee() {
    let pdf = placer(&TIERS, partage(image("IMAGE-1")));
    verifier_choix_refuses("début, milieu, fin", &pdf, &[&[0], &[1], &[2], &[0, 1]]);
    // Rien n'est retiré de ce que l'image montre
    assert!(extraire(pdf, &[0, 1, 2]).is_ok());
}

#[test]
fn image_etalee_en_plusieurs_exemplaires_refusee() {
    let pdf = placer(&TIERS, |doc, i| {
        let mut exemplaire = image("IMAGE-1");
        exemplaire.dict.set("Height", 100);
        let mut octets = exemplaire.content.clone();
        octets.resize(800, 0);
        exemplaire.set_content(octets);
        if i == 1 {
            exemplaire.compress().unwrap();
            assert!(exemplaire.content.len() < 800);
        }
        doc.add_object(exemplaire)
    });
    verifier_choix_refuses("copies", &pdf, &[&[0], &[1], &[2]]);
}

/// Formulaire haut de 600, avec l'image dans ses propres ressources.
fn formulaire_haut(doc: &mut Pdf, image: ObjectId, contenu: &str, matrice: [i64; 6]) -> ObjectId {
    let objets = dictionary! { "Im1" => image };
    doc.add_object(flux(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form", "BBox" => cadre([0, 0, 200, 600]),
            "Matrix" => matrice.map(Object::from).to_vec(),
            "Resources" => dictionary! { "XObject" => objets },
        },
        contenu,
    ))
}

#[test]
fn image_etalee_dans_un_formulaire_refusee() {
    let dessin = "q 180 0 0 600 10 0 cm /Im1 Do Q";
    let connu = partage(image("IMAGE-1"));
    // Le décalage est écrit dans la page, sur un seul formulaire
    let unique = std::cell::Cell::new(None);
    let pages = pages_decalees();
    let pdf = placer(&pages.each_ref().map(String::as_str), |doc, i| {
        let id = unique.get().unwrap_or_else(|| {
            let im = connu(doc, i);
            formulaire_haut(doc, im, dessin, [1, 0, 0, 1, 0, 0])
        });
        unique.set(Some(id));
        id
    });
    verifier_choix_refuses("formulaire décalé", &pdf, &[&[0], &[1], &[2]]);

    // Ou dans la matrice du formulaire de chaque page
    let connu = partage(image("IMAGE-1"));
    let pages = ["/O Do", "q /O Do Q", " q  /O Do Q"];
    let pdf = placer(&pages, |doc, i| {
        let im = connu(doc, i);
        formulaire_haut(doc, im, dessin, [1, 0, 0, 1, 0, 200 * i as i64 - 400])
    });
    verifier_choix_refuses("matrice", &pdf, &[&[0], &[1], &[2]]);

    // Sans image : le dessin du formulaire suffit
    let texte = "BT /F1 24 Tf 20 500 Td (PUBLIC) Tj 0 -200 Td (SECRET) Tj ET";
    let mut haut = formulaire(None, texte);
    haut.dict.set("BBox", cadre([0, 0, 200, 600]));
    let pages = pages_decalees();
    let pdf = placer(&pages.each_ref().map(String::as_str), partage(haut));
    verifier_choix_refuses("texte", &pdf, &[&[0], &[1], &[2]]);
}

fn pages_decalees() -> [String; 3] {
    [-400, -200, 0].map(|y| format!("q 1 0 0 1 0 {y} cm /O Do Q"))
}

#[test]
fn image_etalee_ailleurs_que_le_premier_dessin_refusee() {
    let vignette = "q 20 0 0 60 10 10 cm /O Do Q";
    let grandes = TIERS.map(|t| format!("{vignette} {t}"));
    let pdf = placer(
        &grandes.each_ref().map(String::as_str),
        partage(image("IMAGE-1")),
    );
    verifier_choix_refuses("vignette d'abord", &pdf, &[&[0], &[1], &[2]]);
    // `Q` rétablit l'emplacement, même après un `cm` hors de `q`
    let imbriquee = "2 0 0 2 0 0 cm q q 9 0 0 9 0 0 cm Q 90 0 0 300 5 -200 cm /O Do Q";
    let pdf = placer(&[imbriquee, TIERS[1]], partage(image("IMAGE-1")));
    verifier_choix_refuses("cm imbriqués", &pdf, &[&[0], &[1]]);
}

#[test]
fn image_etalee_par_un_detour_refusee() {
    // Le cadre visible change, pas l'emplacement
    let mut doc = nouveau();
    let im = doc.add_object(image("IMAGE-1"));
    let pages = (0..2)
        .map(|n| {
            let contenu = format!("q 200 0 0 400 0 0 cm /O Do Q % {n}");
            dictionary! {
                "Contents" => doc.add_object(flux(dictionary! {}, contenu)),
                "MediaBox" => cadre([0, 0, 200, 400]),
                "CropBox" => cadre([0, 200 * n, 200, 200 * n + 200]),
                "Resources" => dictionary! { "XObject" => dictionary! { "O" => im } },
            }
        })
        .collect();
    let pdf = assembler(doc, pages, dictionary! {});
    verifier_choix_refuses("rognage", &pdf, &[&[0], &[1]]);

    // Motif, masque d'un état graphique ou apparence d'une annotation
    for detour in ["motif", "masque", "annotation"] {
        let mut doc = nouveau();
        let im = doc.add_object(image("IMAGE-1"));
        let pages = (0..2)
            .map(|n| {
                let y = -200 * n;
                let objets = dictionary! { "XObject" => dictionary! { "Im1" => im } };
                let dessin = format!("q 200 0 0 400 0 {y} cm /Im1 Do Q");
                let mut forme = formulaire(None, &dessin);
                forme.dict.set("Resources", objets);
                let mut page = Dictionary::new();
                let mut contenu = format!("0 0 {n} rg");
                match detour {
                    "motif" => {
                        forme.dict.remove(b"Subtype");
                        for (cle, valeur) in [
                            ("PatternType", 1),
                            ("PaintType", 1),
                            ("TilingType", 1),
                            ("XStep", 200),
                            ("YStep", 200),
                        ] {
                            forme.dict.set(cle, valeur);
                        }
                        forme.dict.set("Type", "Pattern");
                        let motifs = dictionary! { "P" => doc.add_object(forme) };
                        page.set("Resources", dictionary! { "Pattern" => motifs });
                        contenu += " /Pattern cs /P scn 0 0 200 200 re f";
                    }
                    "masque" => {
                        let groupe = dictionary! { "S" => "Transparency", "CS" => "DeviceGray" };
                        forme.dict.set("Group", groupe);
                        let masque = dictionary! {
                            "S" => "Luminosity", "G" => doc.add_object(forme),
                        };
                        let etats = dictionary! { "G" => dictionary! { "SMask" => masque } };
                        page.set("Resources", dictionary! { "ExtGState" => etats });
                        contenu += " /G gs 0 0 200 200 re f";
                    }
                    _ => {
                        let apparence = doc.add_object(forme);
                        let tampon = doc.add_object(dictionary! {
                            "Type" => "Annot", "Subtype" => "Stamp", "F" => 4,
                            "Rect" => cadre([0, 0, 200, 200]),
                            "AP" => dictionary! { "N" => apparence },
                        });
                        page.set("Annots", vec![tampon.into()]);
                    }
                }
                page.set("Contents", doc.add_object(flux(dictionary! {}, contenu)));
                page
            })
            .collect();
        let pdf = assembler(doc, pages, dictionary! {});
        verifier_choix_refuses(detour, &pdf, &[&[0], &[1]]);
    }

    // Image écrite dans le contenu même de la page
    let pages = [-200, 0]
        .map(|y| format!("q 200 0 0 400 0 {y} cm BI /W 8 /H 1 /BPC 8 /CS /G ID IMAGE-22 EI Q"));
    let pdf = placer(&pages.each_ref().map(String::as_str), partage(image("X")));
    verifier_choix_refuses("image en ligne", &pdf, &[&[0], &[1]]);
}

/// Trois pages remplies par un même motif tracé, haut de 600, que `Matrix` décale.
#[test]
fn motif_trace_etale_refuse() {
    let mut doc = nouveau();
    let trace = "BT /F1 24 Tf 20 500 Td (SECRET-1) Tj 0 -200 Td (SECRET-2) Tj \
         0 -200 Td (SECRET-3) Tj ET";
    let pages = [-400, -200, 0]
        .map(|y| {
            let motif = dictionary! {
                "Type" => "Pattern", "PatternType" => 1, "PaintType" => 1, "TilingType" => 1,
                "BBox" => cadre([0, 0, 200, 600]), "XStep" => 200, "YStep" => 600,
                "Matrix" => [1, 0, 0, 1, 0, y].map(Object::from).to_vec(),
                "Resources" => dictionary! {},
            };
            let motifs = dictionary! { "P" => doc.add_object(flux(motif, trace)) };
            let contenu = format!("/Pattern cs /P scn 0 0 200 200 re f % {y}");
            dictionary! {
                "Contents" => doc.add_object(flux(dictionary! {}, contenu)),
                "Resources" => dictionary! { "Pattern" => motifs },
            }
        })
        .to_vec();
    let pdf = assembler(doc, pages, dictionary! {});
    verifier_choix_refuses("motif tracé", &pdf, &[&[0], &[1], &[2]]);
}

/// InDesign, par exemple, décrit ainsi les images placées.
#[test]
fn proprietes_du_contenu_nettoyees() {
    let mut doc = nouveau();
    let xmp = dictionary! { "Type" => "Metadata", "Subtype" => "XML" };
    let xmp = doc.add_object(flux(xmp, "AUTEUR-1"));
    let police = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Metadata" => xmp,
    });
    let liste = doc.add_object(dictionary! {
        "Metadata" => xmp, "Prive" => Object::string_literal("PRIVE-1"),
        "ActualText" => Object::string_literal("VISIBLE-1"),
    });
    let contenu = "/Place /MC0 BDC BT /F1 24 Tf 20 20 Td (abc) Tj ET EMC";
    let page = dictionary! {
        "Contents" => doc.add_object(flux(dictionary! {}, contenu)),
        "Resources" => dictionary! {
            "Properties" => dictionary! { "MC0" => liste },
            "Font" => dictionary! { "F1" => police },
        },
    };
    let pdf = assembler(doc, vec![page, dictionary! {}], dictionary! {});
    let copie = extraire(pdf.clone(), &[0]).unwrap();
    let restes = ["AUTEUR-1", "PRIVE-1"].map(|m| contient(&copie, m));
    assert_eq!(restes, [false, false]);
    // Le texte de remplacement appartient à la page gardée
    assert!(contient(&copie, "VISIBLE-1"));
    assert!(rendre(&pdf) == rendre(&copie));
}

#[test]
fn emplacement_inconnu_refuse() {
    // Emplacement illisible
    let pdf = placer(&["q 1 0 0 cm /O Do Q", TIERS[2]], partage(image("IMAGE-1")));
    verifier_choix_refuses("cm incomplet", &pdf, &[&[0], &[1]]);
    // La page retirée ne se lit pas : elle peut montrer la même image
    let pdf = placer(&[TIERS[0], "q Q ) /O Do"], partage(image("IMAGE-1")));
    verifier_choix_refuses("page retirée illisible", &pdf, &[&[0]]);
}

#[test]
fn formulaires_en_cascade_refuses() {
    // Chaque niveau affiche dix fois le suivant : 10^12 dessins
    let mut doc = nouveau();
    let mut suivant = doc.add_object(image("IMAGE-1"));
    for _ in 0..12 {
        let mut forme = formulaire(None, &"1 0 0 1 9 0 cm /O Do ".repeat(10));
        let objets = dictionary! { "O" => suivant };
        forme
            .dict
            .set("Resources", dictionary! { "XObject" => objets });
        suivant = doc.add_object(forme);
    }
    let page = dictionary! {
        "Contents" => doc.add_object(flux(dictionary! {}, "/O Do")),
        "Resources" => dictionary! { "XObject" => dictionary! { "O" => suivant } },
    };
    let pdf = assembler(doc, vec![page, dictionary! {}], dictionary! {});
    verifier_refus("cascade", pdf);
}

#[test]
fn images_partagees_ordinaires_acceptees() {
    let logo = [
        "q 50 0 0 50 10 140 cm /O Do Q",
        "q 50 0 0 50 140 10 cm /O Do Q",
        "q 80 0 0 80 60 60 cm /O Do Q",
    ];
    // Fond perdu, ou papier à en-tête, plus grand que la page
    let fond = "q 300 0 0 300 -50 -50 cm /O Do Q";
    let fonds = [1, 2, 3].map(|n| format!("{fond} 0 0 {n} 9 re f"));
    // Le même fond, aux arrondis près
    let arrondis = [
        fond,
        "q 300.01 0 0 299.99 -50.02 -50 cm /O Do Q",
        "q 299.98 0 0 300 -49.99 -50.01 cm /O Do Q",
    ];
    // Débord d'imprimeur, un peu différent d'une page à l'autre
    let debords = [
        "q 208 0 0 208 -4 -4 cm /O Do Q",
        "q 204 0 0 204 -2 -2 cm /O Do Q",
        "q 200 0 0 200 0 0 cm /O Do Q",
    ];
    // Décor qui dépasse à deux endroits, les mêmes sur chaque page
    let coins = [1, 2, 3].map(|n| {
        format!("q 90 0 0 90 -40 -40 cm /O Do Q q 90 0 0 90 150 150 cm /O Do Q 0 0 {n} 9 re f")
    });
    // Seules des pages gardées s'en servent
    let gardees = [TIERS[0], TIERS[1], "0 0 9 9 re f"];
    for (nom, pages, choix) in [
        ("logo", logo, &[&[0][..], &[1], &[2], &[0, 2]][..]),
        (
            "fond",
            fonds.each_ref().map(String::as_str),
            &[&[0], &[1], &[2]],
        ),
        ("arrondis", arrondis, &[&[0], &[1], &[2]]),
        ("débord", debords, &[&[0], &[1], &[2]]),
        (
            "coins",
            coins.each_ref().map(String::as_str),
            &[&[0], &[1], &[2]],
        ),
        ("pages gardées", gardees, &[&[0, 1]]),
    ] {
        let pdf = placer(&pages, partage(image("IMAGE-1")));
        for garder in choix {
            let copie = extraire(pdf.clone(), garder);
            let copie = copie.unwrap_or_else(|e| panic!("{nom}, {garder:?} : {e}"));
            assert!(contient(&copie, "IMAGE-1"), "{nom}");
        }
    }

    // Un même emballage, qui dépasse, autour d'une image propre à chaque page
    let emballages = pages_decalees();
    let pdf = placer(&emballages.each_ref().map(String::as_str), |doc, i| {
        let im = doc.add_object(image(&format!("IMAGE-{}", i + 1)));
        let dessin = "q 200 0 0 600 0 0 cm /Im1 Do Q";
        formulaire_haut(doc, im, dessin, [1, 0, 0, 1, 0, 0])
    });
    let copie = extraire(pdf, &[1]).unwrap();
    assert!(contient(&copie, "IMAGE-2") && !contient(&copie, "IMAGE-3"));
}

#[test]
fn couleurs_nommees_refusees() {
    let avec = |couleurs: Object| {
        let mut im = image("IMAGE-1");
        im.dict.set("ColorSpace", couleurs);
        let mut doc = nouveau();
        let objets = dictionary! { "O" => doc.add_object(im) };
        let espaces = dictionary! {
            "CS0" => vec!["Indexed".into(), "DeviceRGB".into(), 1.into(),
                Object::string_literal("\x7f\x00\x00\x00\x7f\x00")],
        };
        let page = dictionary! {
            "Contents" => doc.add_object(flux(dictionary! {}, "q 90 0 0 90 9 9 cm /O Do Q")),
            "Resources" => dictionary! { "XObject" => objets, "ColorSpace" => espaces },
        };
        assembler(doc, vec![page, dictionary! {}], dictionary! {})
    };
    // Ce nom se cherche dans les ressources de la page, que la copie réduit
    verifier_refus("nom", avec("CS0".into()));
    // Seul dans un tableau, il reste un nom
    let seul = Object::Array(vec!["CS0".into()]);
    verifier_refus("tableau", avec(seul.clone()));
    verifier_refus("tableaux", avec(vec![seul].into()));
    assert!(extraire(avec(vec!["DeviceGray".into()].into()), &[0]).is_ok());
    assert!(extraire(avec("DeviceGray".into()), &[0]).is_ok());
}

#[test]
fn formulaire_commun_a_deux_pages_gardees() {
    let texte = "0 0.5 0 rg 0 0 60 60 re f q 40 0 0 40 10 10 cm /Im1 Do Q";
    let commun = std::cell::Cell::new(None);
    let pages = [
        "q 1 0 0 1 20 20 cm /O Do Q",
        "BT /F1 9 Tf 20 20 Td (SECRET) Tj ET",
        "0 0 1 rg 0 0 99 9 re f",
        "q 2 0 0 2 50 50 cm /O Do Q",
    ];
    let pdf = placer(&pages, |doc, _| {
        let id = commun.get().unwrap_or_else(|| {
            let im = doc.add_object(image("IMAGE-1"));
            formulaire_haut(doc, im, texte, [1, 0, 0, 1, 0, 0])
        });
        commun.set(Some(id));
        id
    });
    // Un formulaire à la taille de son dessin
    let mut doc = Pdf::load_mem(&pdf).unwrap();
    let forme = doc.objects.get_mut(&commun.get().unwrap()).unwrap();
    let forme = forme.as_stream_mut().unwrap();
    forme.dict.set("BBox", cadre([0, 0, 60, 60]));
    let mut pdf = Vec::new();
    doc.save_to(&mut pdf).unwrap();

    let copie = extraire(pdf.clone(), &[0, 3]).unwrap();
    assert!(!contient(&copie, "SECRET"));
    let (avant, apres) = (pages_rendues(&pdf), pages_rendues(&copie));
    assert_eq!(apres.len(), 2);
    for (i, page) in [0, 3].into_iter().enumerate() {
        assert!(avant[page].image.pixels().any(|p| p.0 != [255; 3]));
        assert!(avant[page].image == apres[i].image, "page {}", page + 1);
    }
}

/// Police Type 3 commune à deux pages ; le glyphe `b` ne sert qu'à la seconde.
fn police_dessinee(glyphe_b: &str) -> Vec<u8> {
    let mut doc = nouveau();
    let mut ajouter = |texte: &str| Object::from(doc.add_object(flux(dictionary! {}, texte)));
    let glyphes = dictionary! {
        "a" => ajouter("1000 0 0 0 800 800 d1 800 0 0 800 0 0 cm BI /W 8 /H 2 /IM true ID \x0f\x33 EI"),
        "b" => ajouter(glyphe_b),
    };
    let contenus = [
        ajouter("BT /T 40 Tf 20 20 Td (a) Tj ET"),
        ajouter("BT /T 40 Tf 20 20 Td (b) Tj ET"),
    ];
    let matrice: Vec<Object> = [0.001, 0.0, 0.0, 0.001, 0.0, 0.0]
        .map(Object::from)
        .to_vec();
    let noms: Vec<Object> = vec![97.into(), "a".into(), "b".into()];
    let largeurs: Vec<Object> = vec![1000.into(), 1000.into()];
    let police = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type3", "FirstChar" => 97, "LastChar" => 98,
        "Widths" => largeurs, "FontBBox" => cadre([0, 0, 1000, 1000]), "FontMatrix" => matrice,
        "CharProcs" => glyphes, "Encoding" => dictionary! { "Differences" => noms },
        "Resources" => dictionary! {},
    });
    let pages = contenus
        .map(|c| {
            let polices = dictionary! { "T" => police };
            dictionary! { "Contents" => c, "Resources" => dictionary! { "Font" => polices } }
        })
        .to_vec();
    assembler(doc, pages, dictionary! {})
}

#[test]
fn glyphes_en_image_refuses_sauf_masques() {
    for glyphe in [
        "1000 0 d0 1000 0 0 1000 0 0 cm BI /W 8 /H 1 /BPC 8 /CS /G ID IMAGE-22 EI",
        "1000 0 d0 BI /W 8 /H 1 /BPC 8 /CS /G /IM false ID IMAGE-22 EI",
        "1000 0 d0 /S1 sh",
        // Un état graphique peut porter un masque, donc une image
        "1000 0 d0 /G1 gs 0 0 9 9 re f",
    ] {
        verifier_refus(glyphe, police_dessinee(glyphe));
    }
    let pdf = police_dessinee("1000 0 d0 BI /W 8 /H 1 /ImageMask true ID \x0f EI");
    let avant = rendre(&pdf);
    assert!(avant.pixels().any(|p| p.0 != [255; 3]));
    assert!(avant == rendre(&extraire(pdf, &[0]).unwrap()));
}

#[test]
fn contenu_demesure_refuse() {
    // Peu d'octets, mais beaucoup de mémoire une fois lus : tout est retenu jusqu'à
    // l'opérateur
    let barres = format!("[{}]", "/".repeat(4097));
    let melange = format!("[{}{}]", "[]".repeat(29), "/".repeat(996));
    for motif in ["/", "[]", "()", "<<//1>>", "0 ", "null", &barres, &melange] {
        let contenu = motif.repeat(15_000_000 / motif.len()) + " n";
        verifier_refus(&motif[..motif.len().min(9)], deux_pages([&[&contenu], &[]]));
    }

    let mut morceau = flux(dictionary! {}, "1 0 0 1 0 0 cm\n".repeat(700_000));
    morceau.compress().unwrap();
    // Un seul flux de 10 Mo, cité vingt fois
    let mut doc = nouveau();
    let id = doc.add_object(morceau);
    let page = dictionary! { "Contents" => vec![Object::from(id); 20] };
    verifier_refus(
        "contenu répété",
        assembler(doc, vec![page.clone(), page], dictionary! {}),
    );
}

#[test]
fn contenu_mal_forme_refuse() {
    // Ce qui suit l'erreur serait perdu en silence
    for contenu in [
        "q Q ) /Im1 Do",
        "q Q (abc",
        "q Q 1 2",
        "q Q /Im1",
        // Le repère de fin, imité
        "q Q FinDuContenu ) /Im1 Do",
        "q Q FinDuContenu",
    ] {
        let mut doc = nouveau();
        let id = doc.add_object(flux(dictionary! {}, contenu));
        let page = dictionary! { "Contents" => id };
        verifier_refus(
            contenu,
            assembler(doc, vec![page, dictionary! {}], dictionary! {}),
        );
    }
}

#[test]
fn long_contenu_garde() {
    // Ce qui ressemble à un opérateur, ou à une fin d'image, ne coupe pas le contenu
    let pieges = "BT /F1 9 Tf 20 20 Td (un \\) Do \\( (Q) texte) Tj <4142> Tj ET % Q ( Do\n\
         /P <</MCID 0 /T [(Q) <</a (Do)>>]>> BDC EMC \
         q 9 0 0 9 50 50 cm BI /W 4 /H 2 /BPC 8 /CS /G ID a EI b\u{1}c EI Q\n";
    let tableau = format!(
        "BT /F1 1 Tf 0 90 Td [{}] TJ ET\n",
        "(ab) -12.5 ".repeat(60_000)
    );
    let contenu = pieges.repeat(9000) + &tableau + "q 80 0 0 80 100 100 cm /Im1 Do Q";
    assert!(contenu.len() > 2_000_000);

    let mut doc = nouveau();
    let police = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let images = dictionary! {
        "Im1" => doc.add_object(image("IMAGE-1")), "Im3" => doc.add_object(image("IMAGE-3")),
    };
    let page = dictionary! {
        "Contents" => doc.add_object(flux(dictionary! {}, contenu)),
        "Resources" => dictionary! {
            "Font" => dictionary! { "F1" => police }, "XObject" => images,
        },
    };
    let pdf = assembler(doc, vec![page, dictionary! {}], dictionary! {});
    let copie = extraire(pdf.clone(), &[0]).unwrap();
    assert!(contient(&copie, "IMAGE-1") && !contient(&copie, "IMAGE-3"));
    assert!(rendre(&pdf) == rendre(&copie));
}

/// Deux scans de tailles différentes, affichés par le même petit contenu.
fn scans(contenu: &str, objets: [&[(&str, u8)]; 2]) -> Vec<u8> {
    let mut doc = nouveau();
    let formes = [1, 2].map(|n| {
        let texte = format!("BT /F1 9 Tf 20 20 Td (SCAN-{n}) Tj ET");
        doc.add_object(formulaire(None, &texte))
    });
    let commun = doc.add_object(flux(dictionary! {}, contenu));
    let pages = objets
        .iter()
        .zip([200, 201])
        .map(|(noms, hauteur)| {
            let mut xobjets = Dictionary::new();
            for (nom, forme) in *noms {
                xobjets.set(*nom, formes[usize::from(*forme) - 1]);
            }
            dictionary! {
                "Contents" => commun, "MediaBox" => cadre([0, 0, 200, hauteur]),
                "Resources" => dictionary! { "XObject" => xobjets },
            }
        })
        .collect();
    assembler(doc, pages, dictionary! {})
}

#[test]
fn emballage_de_scans() {
    let simple = "q 1 0 0 1 0 0 cm /G0 gs /Fm0 Do Q";
    let copie = extraire(scans(simple, [&[("Fm0", 1)], &[("Fm0", 2)]]), &[0]).unwrap();
    assert!(contient(&copie, "SCAN-1") && !contient(&copie, "SCAN-2"));

    let double = "q /A Do /B Do Q";
    for (nom, contenu, objets) in [
        ("même objet", simple, [&[("Fm0", 1)][..], &[("Fm0", 1)]]),
        (
            "un seul commun",
            double,
            [&[("A", 1), ("B", 1)], &[("A", 2), ("B", 1)]],
        ),
        (
            "noms échangés",
            double,
            [&[("A", 1), ("B", 2)], &[("A", 2), ("B", 1)]],
        ),
        ("objet introuvable", simple, [&[("Fm0", 1)], &[]]),
        (
            "autre opérateur",
            "/Fm0 Do 0 0 9 9 re f",
            [&[("Fm0", 1)], &[("Fm0", 2)]],
        ),
        (
            "texte caché",
            "/Fm0 Do (SECRET) gs",
            [&[("Fm0", 1)], &[("Fm0", 2)]],
        ),
        (
            "commentaire",
            "/Fm0 Do % SECRET",
            [&[("Fm0", 1)], &[("Fm0", 2)]],
        ),
    ] {
        verifier_refus(nom, scans(contenu, objets));
    }
}

#[test]
fn emballage_compte_dans_l_emplacement() {
    // Les objets diffèrent, mais le contenu commun qui suit n'est plus au même endroit
    let commun = "0 0 9 9 re f";
    let pdf = deux_pages([&["q 2 0 0 2 0 0 cm /X gs", commun], &["q /X gs", commun]]);
    verifier_refus("emballages différents", pdf);
}

fn choisir(source: &Path, garder: &[u32]) -> Tache {
    Tache {
        pages: Some(garder.iter().copied().collect()),
        ..Tache::nouvelle(source.into())
    }
}

fn etat() -> Style {
    Style::Etat(OptionsEtat {
        dpi: 50,
        ..OptionsEtat::nouveau("Location - Agence Dupont")
    })
}

fn simple() -> Style {
    Style::Simple(OptionsSimple::nouveau(Motif::Texte("COPIE".into())))
}

fn lancer(tache: Tache, style: &Style, sortie: &Path) -> Vec<Evenement> {
    let mut evenements = Vec::new();
    traiter_lot(
        moteur(),
        &[tache],
        style,
        Some(sortie),
        &AtomicBool::new(false),
        &mut |e| evenements.push(e),
    )
    .unwrap();
    evenements
}

/// Octets du PDF produit par une tâche qui doit réussir.
fn produire(tache: Tache, style: &Style) -> Vec<u8> {
    let d = tempfile::tempdir().unwrap();
    let evenements = lancer(tache, style, d.path());
    match evenements.last() {
        Some(Evenement::Fini { sortie, .. }) => std::fs::read(sortie).unwrap(),
        autre => panic!("{autre:?}"),
    }
}

fn pages_rendues(pdf: &[u8]) -> Vec<PageImage> {
    let d = tempfile::tempdir().unwrap();
    let chemin = d.path().join("resultat.pdf");
    std::fs::write(&chemin, pdf).unwrap();
    let doc = Document::ouvrir(moteur(), &chemin, None).unwrap();
    (0..doc.nombre_pages())
        .map(|i| doc.rendre_page(i, 50).unwrap())
        .collect()
}

fn tailles(pdf: &[u8]) -> Vec<(u32, u32)> {
    pages_rendues(pdf)
        .iter()
        .map(|p| (p.largeur_pt.round() as u32, p.hauteur_pt.round() as u32))
        .collect()
}

fn textes(pdf: &[u8]) -> Vec<String> {
    moteur();
    let pdfium = Pdfium::default();
    let doc = pdfium.load_pdf_from_byte_slice(pdf, None).unwrap();
    doc.pages()
        .iter()
        .map(|p| p.text().unwrap().all())
        .collect()
}

#[test]
fn identite_ne_garde_que_le_choix() {
    let source = donnee("melange.pdf");
    let entier = tailles(&produire(Tache::nouvelle(source.clone()), &etat()));
    let choisi = tailles(&produire(choisir(&source, &[0, 2]), &etat()));
    assert_eq!(entier.len(), 3);
    assert_eq!(choisi, [entier[0], entier[2]]);
}

#[test]
fn page_gardee_identique() {
    let source = donnee("melange.pdf");
    let zone = Zone::nouvelle(0.2, 0.2, 0.6, 0.4).unwrap();
    let zonee = |mut t: Tache| {
        t.zones.insert(2, vec![zone]);
        t
    };
    let entier = produire(zonee(Tache::nouvelle(source.clone())), &etat());
    let choisi = produire(zonee(choisir(&source, &[2])), &etat());
    let (entier, choisi) = (pages_rendues(&entier), pages_rendues(&choisi));
    assert_eq!(choisi.len(), 1);
    assert!(choisi[0].image == entier[2].image);
}

#[test]
fn simple_ne_garde_que_le_choix() {
    let pdf = produire(choisir(&donnee("melange.pdf"), &[1]), &simple());
    let textes = textes(&pdf);
    assert_eq!(textes.len(), 1);
    assert!(textes[0].contains("Page fictive 2"), "{textes:?}");
    assert!(textes[0].contains("COPIE"), "{textes:?}");
    let original = std::fs::read(donnee("melange.pdf")).unwrap();
    assert!(contient(&original, "Page fictive 1"));
    assert!(!contient(&pdf, "Page fictive 1"));
}

#[test]
fn simple_page_gardee_identique() {
    let source = donnee("melange.pdf");
    let entier = produire(Tache::nouvelle(source.clone()), &simple());
    let choisi = produire(choisir(&source, &[2]), &simple());
    let (entier, choisi) = (pages_rendues(&entier), pages_rendues(&choisi));
    assert_eq!(choisi.len(), 1);
    assert!(choisi[0].image == entier[2].image);
}

#[test]
fn progression_des_pages_gardees() {
    for style in [etat(), simple()] {
        let d = tempfile::tempdir().unwrap();
        let tache = choisir(&donnee("melange.pdf"), &[0, 2]);
        let evenements = lancer(tache, &style, d.path());
        assert!(
            matches!(
                evenements[..],
                [
                    Evenement::Debut { pages: 2, .. },
                    Evenement::Page { page: 0, .. },
                    Evenement::Page { page: 1, .. },
                    Evenement::Fini { .. },
                ]
            ),
            "{evenements:?}"
        );
    }
}

#[test]
fn fichier_modifie_refuse() {
    for style in [etat(), simple()] {
        let d = tempfile::tempdir().unwrap();
        let source = d.path().join("source.pdf");
        std::fs::copy(donnee("melange.pdf"), &source).unwrap();
        let tache = choisir(&source, &[0]);
        std::fs::copy(donnee("a4.pdf"), &source).unwrap();
        let sortie = d.path().join("sortie");
        let evenements = lancer(tache, &style, &sortie);
        assert!(
            matches!(
                evenements[..],
                [Evenement::Echec {
                    erreur: Erreur::FichierModifie,
                    ..
                }]
            ),
            "{evenements:?}"
        );
        assert!(!sortie.exists());
    }
}

#[test]
fn choix_invalide_refuse() {
    for style in [etat(), simple()] {
        for garder in [&[][..], &[9], &[0, 9]] {
            let d = tempfile::tempdir().unwrap();
            let sortie = d.path().join("sortie");
            let tache = choisir(&donnee("melange.pdf"), garder);
            let evenements = lancer(tache, &style, &sortie);
            assert!(
                matches!(
                    evenements[..],
                    [Evenement::Echec {
                        erreur: Erreur::PagesInvalides,
                        ..
                    }]
                ),
                "{garder:?} : {evenements:?}"
            );
            assert!(!sortie.exists());
        }
    }
}

#[test]
fn reunion_des_pages_gardees() {
    let d = tempfile::tempdir().unwrap();
    let melange = donnee("melange.pdf");
    let taches = [
        choisir(&melange, &[1]),
        Tache::nouvelle(donnee("exif.jpg")),
        choisir(&melange, &[0, 2]),
    ];
    let reunion = reunir(
        moteur(),
        &taches,
        &etat(),
        Some(d.path()),
        "dossier",
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap();
    let Reunion::Finie(chemin) = reunion else {
        panic!("{reunion:?}");
    };
    let entier = tailles(&produire(Tache::nouvelle(melange), &etat()));
    let photo = tailles(&produire(Tache::nouvelle(donnee("exif.jpg")), &etat()));
    assert_eq!(
        tailles(&std::fs::read(chemin).unwrap()),
        [entier[1], photo[0], entier[0], entier[2]]
    );
}

#[test]
fn apercu_d_une_page_retiree() {
    let source = donnee("melange.pdf");
    for style in [etat(), simple()] {
        let voir = |t: &Tache| apercu(moteur(), t, 0, &style, 50).unwrap();
        let sans = voir(&Tache::nouvelle(source.clone()));
        assert!(voir(&choisir(&source, &[2])) == sans);
    }
}

/// Neuf pages de largeurs différentes, chacune avec son texte.
fn neuf_pages() -> Vec<u8> {
    let mut doc = nouveau();
    let police = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let pages = (0..9)
        .map(|n| {
            let texte = format!("BT /F1 24 Tf 20 100 Td (TEXTE-{n}) Tj ET");
            dictionary! {
                "Contents" => doc.add_object(flux(dictionary! {}, texte)),
                "MediaBox" => cadre([0, 0, 200 + 10 * n, 200]),
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => police } },
            }
        })
        .collect();
    assembler(doc, pages, dictionary! {})
}

#[test]
fn choix_sur_plusieurs_groupes() {
    let d = tempfile::tempdir().unwrap();
    let source = d.path().join("neuf.pdf");
    std::fs::write(&source, neuf_pages()).unwrap();
    let garder = [0, 2, 3, 5, 6, 8];
    let entier = pages_rendues(&produire(Tache::nouvelle(source.clone()), &etat()));

    let sortie = d.path().join("sortie");
    let evenements = lancer(choisir(&source, &garder), &etat(), &sortie);
    let progression: Vec<u32> = evenements
        .iter()
        .filter_map(|e| match e {
            Evenement::Page { page, .. } => Some(*page),
            _ => None,
        })
        .collect();
    assert!(matches!(evenements[0], Evenement::Debut { pages: 6, .. }));
    assert_eq!(progression, [0, 1, 2, 3, 4, 5]);
    let Some(Evenement::Fini { sortie, .. }) = evenements.last() else {
        panic!("{evenements:?}");
    };
    let choisi = pages_rendues(&std::fs::read(sortie).unwrap());
    assert_eq!(choisi.len(), garder.len());
    for (page, numero) in choisi.iter().zip(garder) {
        assert!(page.image == entier[numero as usize].image, "page {numero}");
    }
}

#[test]
fn simple_avec_mot_de_passe() {
    let tache = Tache {
        mot_de_passe: Some("secret".into()),
        ..choisir(&donnee("chiffre.pdf"), &[0])
    };
    let textes = textes(&produire(tache, &simple()));
    assert_eq!(textes.len(), 1);
    assert!(textes[0].contains("Page fictive 1"), "{textes:?}");
    assert!(textes[0].contains("COPIE"), "{textes:?}");
}

/// La première page laisse une découpe active : le filigrane demande un second essai,
/// sur la copie des pages gardées.
#[test]
fn simple_avec_decoupe_ouverte() {
    let mut doc = nouveau();
    let police = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let pages = ["TEXTE-1) Tj ET 0 0 60 60 re W n", "SECRET-2) Tj ET"]
        .map(|fin| {
            let contenu = format!("BT /F1 12 Tf 10 10 Td ({fin}");
            dictionary! {
                "Contents" => doc.add_object(flux(dictionary! {}, contenu)),
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => police } },
            }
        })
        .to_vec();
    let d = tempfile::tempdir().unwrap();
    let source = d.path().join("decoupe.pdf");
    std::fs::write(&source, assembler(doc, pages, dictionary! {})).unwrap();

    let pdf = produire(choisir(&source, &[0]), &simple());
    assert!(!contient(&pdf, "SECRET-2"));
    let textes = textes(&pdf);
    assert_eq!(textes.len(), 1);
    assert!(textes[0].contains("TEXTE-1"), "{textes:?}");
    assert!(textes[0].contains("COPIE"), "{textes:?}");
    // Le filigrane sort de la découpe de 60 × 60, en bas à gauche
    let image = &pages_rendues(&pdf)[0].image;
    let dehors = commun::compter(image, [0.5, 0.0, 1.0, 0.5], |p| p.0 != [255; 3]);
    assert!(dehors > 50, "{dehors}");
}

#[test]
fn annulation_entre_des_fichiers_refuses() {
    let d = tempfile::tempdir().unwrap();
    let refuse = || choisir(&donnee("melange.pdf"), &[9]);
    let annuler = AtomicBool::new(false);
    let mut echecs = 0;
    let bilan = traiter_lot(
        moteur(),
        &[refuse(), refuse(), refuse()],
        &simple(),
        Some(d.path()),
        &annuler,
        &mut |e| {
            if let Evenement::Echec { .. } = e {
                echecs += 1;
                annuler.store(true, Ordering::Relaxed);
            }
        },
    )
    .unwrap();
    assert_eq!(echecs, 1);
    assert_eq!((bilan.echecs, bilan.annule), (1, true));
}
