mod commun;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use commun::{donnee, moteur};
use filigrane_core::*;

fn tache(source: &Path) -> Tache {
    Tache {
        source: source.into(),
        mot_de_passe: None,
        graine: 7,
        zones: Zones::new(),
        empreinte: None,
        pages: None,
    }
}

fn style() -> Style {
    Style::Etat(OptionsEtat {
        dpi: 72,
        ..OptionsEtat::nouveau("Location - Agence Dupont")
    })
}

fn copier(dossier: &Path, modele: &str, nom: &str) -> PathBuf {
    let cible = dossier.join(nom);
    std::fs::copy(donnee(modele), &cible).unwrap();
    cible
}

/// Lance un lot et renvoie le bilan et les événements.
fn lancer(taches: &[Tache], sortie: Option<&Path>) -> (Bilan, Vec<Evenement>) {
    let mut evenements = Vec::new();
    let bilan = traiter_lot(
        moteur(),
        taches,
        &style(),
        sortie,
        &AtomicBool::new(false),
        &mut |e| evenements.push(e),
    )
    .unwrap();
    (bilan, evenements)
}

fn sorties(evenements: &[Evenement]) -> Vec<String> {
    let nom = |p: &PathBuf| p.file_name().unwrap().to_string_lossy().into_owned();
    evenements
        .iter()
        .filter_map(|e| match e {
            Evenement::Fini { sortie, .. } => Some(nom(sortie)),
            _ => None,
        })
        .collect()
}

#[test]
fn une_erreur_n_arrete_pas_le_lot() {
    let d = tempfile::tempdir().unwrap();
    let bon = copier(d.path(), "a4.pdf", "un.pdf");
    let mauvais = copier(d.path(), "tronque.pdf", "deux.pdf");
    let absent = d.path().join("absent.pdf");
    let dernier = copier(d.path(), "exif.jpg", "trois.jpg");
    let avant = std::fs::read(&bon).unwrap();

    let taches = [
        tache(&bon),
        tache(&mauvais),
        tache(&absent),
        tache(&dernier),
    ];
    let (bilan, evenements) = lancer(&taches, None);
    assert_eq!((bilan.reussis, bilan.echecs, bilan.annule), (2, 2, false));
    assert_eq!(
        sorties(&evenements),
        ["un_filigrane.pdf", "trois_filigrane.pdf"]
    );
    assert!(evenements.iter().any(|e| matches!(
        e,
        Evenement::Echec {
            index: 1,
            erreur: Erreur::PdfIllisible
        }
    )));
    assert!(evenements.iter().any(|e| matches!(
        e,
        Evenement::Echec {
            index: 2,
            erreur: Erreur::Io(_)
        }
    )));
    assert!(
        d.path().join("un_filigrane.pdf").is_file(),
        "à côté de l'original"
    );
    assert_eq!(std::fs::read(&bon).unwrap(), avant);
}

#[test]
fn distingue_les_noms_identiques() {
    let d = tempfile::tempdir().unwrap();
    let pdf = copier(d.path(), "a4.pdf", "carte.pdf");
    let jpg = copier(d.path(), "exif.jpg", "Carte.jpg");
    let sortie = d.path().join("sortie");
    let (_, e) = lancer(&[tache(&pdf), tache(&jpg)], Some(&sortie));
    assert_eq!(
        sorties(&e),
        ["carte_pdf_filigrane.pdf", "Carte_jpg_filigrane.pdf"]
    );
    let (_, e) = lancer(&[tache(&pdf), tache(&pdf)], Some(&sortie));
    assert_eq!(
        sorties(&e),
        ["carte_filigrane.pdf", "carte_filigrane (2).pdf"]
    );
}

#[test]
fn garde_l_ordre_des_pages() {
    let d = tempfile::tempdir().unwrap();
    let (_, evenements) = lancer(&[tache(&donnee("melange.pdf"))], Some(d.path()));
    let pages: Vec<u32> = evenements
        .iter()
        .filter_map(|e| {
            if let Evenement::Page { page, .. } = e {
                Some(*page)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(pages, [0, 1, 2]);
    let doc = Document::ouvrir(moteur(), &d.path().join("melange_filigrane.pdf"), None).unwrap();
    let tailles: Vec<u32> = (0..3)
        .map(|i| doc.rendre_page(i, 72).unwrap().largeur_pt.round() as u32)
        .collect();
    assert_eq!(tailles, [595, 400, 300]);
}

#[test]
fn l_annulation_est_rapide_et_propre() {
    let d = tempfile::tempdir().unwrap();
    let annuler = AtomicBool::new(false);
    let mut pages = 0;
    let depart = Instant::now();
    let taches = [tache(&donnee("long.pdf")), tache(&donnee("a4.pdf"))];
    let bilan = traiter_lot(
        moteur(),
        &taches,
        &style(),
        Some(d.path()),
        &annuler,
        &mut |e| match e {
            Evenement::Page { .. } => {
                pages += 1;
                annuler.store(true, Ordering::Relaxed);
            }
            Evenement::Echec { .. } | Evenement::Fini { .. } => panic!("{e:?}"),
            _ => {}
        },
    )
    .unwrap();
    assert!(bilan.annule && bilan.reussis == 0 && bilan.echecs == 0);
    assert!(pages <= 4 && depart.elapsed().as_secs() < 5);
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
}

#[test]
fn refuse_un_lot_mal_regle() {
    for (style, manque) in [
        (Style::Etat(OptionsEtat::nouveau("")), "texte"),
        (Style::Etat(OptionsEtat::nouveau("🏠")), "caractère"),
    ] {
        let taches = [tache(&donnee("a4.pdf"))];
        let r = traiter_lot(
            moteur(),
            &taches,
            &style,
            None,
            &AtomicBool::new(false),
            &mut |e| panic!("{e:?}"),
        );
        assert!(r.unwrap_err().to_string().contains(manque));
        assert!(apercu(moteur(), &taches[0], 0, &style, 72).is_err());
    }
}

#[test]
fn l_apercu_annonce_le_resultat() {
    let d = tempfile::tempdir().unwrap();
    let t = tache(&donnee("melange.pdf"));
    lancer(std::slice::from_ref(&t), Some(d.path()));
    let doc = Document::ouvrir(moteur(), &d.path().join("melange_filigrane.pdf"), None).unwrap();
    for page in 0..3 {
        let export = doc.rendre_page(page, 72).unwrap().image;
        let vu = apercu(moteur(), &t, page, &style(), 72).unwrap();
        assert_eq!(vu.dimensions(), export.dimensions());
        let somme: u64 = vu
            .iter()
            .zip(export.iter())
            .map(|(a, b)| a.abs_diff(*b) as u64)
            .sum();
        let ecart = somme as f64 / vu.len() as f64;
        assert!(ecart < 2.0, "page {page} : {ecart:.2}");
    }
}

/// Des lignes déplacées d'une copie à l'autre permettraient d'effacer le
/// filigrane en combinant les copies.
#[test]
fn un_meme_document_garde_le_meme_dessin() {
    let d = tempfile::tempdir().unwrap();
    let copie = d.path().join("autre nom.pdf");
    std::fs::copy(donnee("a4.pdf"), &copie).unwrap();
    let style = Style::Etat(OptionsEtat::nouveau("COPIE"));
    let voir = |source| apercu(moteur(), &Tache::nouvelle(source), 0, &style, 72).unwrap();
    assert!(voir(donnee("a4.pdf")) == voir(copie));
}

#[test]
fn deux_documents_ont_des_dessins_differents() {
    let graine = |nom| Tache::nouvelle(donnee(nom)).graine;
    assert_ne!(graine("a4.pdf"), graine("melange.pdf"));
    assert_ne!(graine("a4.pdf"), graine("pivote.pdf"));
}

#[test]
fn l_apercu_ne_relit_la_page_que_si_elle_change() {
    let d = tempfile::tempdir().unwrap();
    let source = copier(d.path(), "melange.pdf", "a.pdf");
    let mut gardee = None;
    let mut voir = |page, texte: &str| {
        let style = Style::Etat(OptionsEtat::nouveau(texte));
        let t = tache(&source);
        let image = apercu_garde(moteur(), &t, page, &style, 72, &mut gardee).unwrap();
        assert!(image == apercu(moteur(), &t, page, &style, 72).unwrap());
        gardee.clone().unwrap()
    };
    let premiere = voir(0, "COPIE");
    assert!(Arc::ptr_eq(&premiere, &voir(0, "AUTRE")), "page relue");
    voir(1, "COPIE");
    voir(0, "COPIE");
    // Le fichier est remplacé pendant que l'application est ouverte
    copier(d.path(), "pivote.pdf", "a.pdf");
    voir(0, "COPIE");
}
