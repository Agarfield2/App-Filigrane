mod commun;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use commun::{donnee, moteur};
use filigrane_core::*;
use image::RgbImage;

const NOM: &str = "dossier_filigrane";

fn tache(source: &Path) -> Tache {
    Tache::nouvelle(source.into())
}

fn avec_zone(source: &Path) -> Tache {
    let mut t = tache(source);
    let zone = Zone::nouvelle(0.3, 0.3, 0.6, 0.6).unwrap();
    t.zones.insert(0, vec![zone]);
    t
}

fn style() -> Style {
    Style::Etat(OptionsEtat {
        dpi: 72,
        ..OptionsEtat::nouveau("Location - Agence Dupont")
    })
}

fn lancer(taches: &[Tache], sortie: Option<&Path>) -> (Reunion, Vec<Evenement>) {
    let mut evenements = Vec::new();
    let reunion = reunir(
        moteur(),
        taches,
        &style(),
        sortie,
        NOM,
        &AtomicBool::new(false),
        &mut |e| evenements.push(e),
    )
    .unwrap();
    (reunion, evenements)
}

fn reussir(taches: &[Tache], sortie: Option<&Path>) -> PathBuf {
    match lancer(taches, sortie).0 {
        Reunion::Finie(chemin) => chemin,
        autre => panic!("{autre:?}"),
    }
}

fn pages(pdf: &Path) -> Vec<RgbImage> {
    let doc = Document::ouvrir(moteur(), pdf, None).unwrap();
    (0..doc.nombre_pages())
        .map(|i| doc.rendre_page(i, 72).unwrap().image)
        .collect()
}

fn vide(dossier: &Path) -> bool {
    std::fs::read_dir(dossier).map_or(true, |mut d| d.next().is_none())
}

#[test]
fn les_pages_suivent_l_ordre_des_taches() {
    let d = tempfile::tempdir().unwrap();
    let largeurs = |noms: &[&str]| -> Vec<u32> {
        let taches: Vec<_> = noms.iter().map(|n| tache(&donnee(n))).collect();
        let pdf = reussir(&taches, Some(d.path()));
        pages(&pdf).iter().map(RgbImage::width).collect()
    };
    let photo = largeurs(&["exif.jpg"]);
    let melange = largeurs(&["melange.pdf"]);
    assert_eq!(melange, [595, 400, 300]);
    let ordre = largeurs(&["exif.jpg", "melange.pdf", "a4.pdf"]);
    assert_eq!(ordre, [&photo[..], &melange[..], &[595]].concat());
    let inverse = largeurs(&["a4.pdf", "melange.pdf", "exif.jpg"]);
    assert_eq!(inverse, [&[595], &melange[..], &photo[..]].concat());
}

#[test]
fn chaque_page_est_celle_du_fichier_seul() {
    let d = tempfile::tempdir().unwrap();
    let creer = || {
        [
            tache(&donnee("exif.jpg")),
            avec_zone(&donnee("melange.pdf")),
            tache(&donnee("a4.pdf")),
        ]
    };
    let mut seules = Vec::new();
    traiter_lot(
        moteur(),
        &creer(),
        &style(),
        Some(d.path()),
        &AtomicBool::new(false),
        &mut |e| {
            if let Evenement::Fini { sortie, .. } = e {
                seules.extend(pages(&sortie));
            }
        },
    )
    .unwrap();
    let reunies = pages(&reussir(&creer(), Some(d.path())));
    assert_eq!(reunies.len(), 5);
    assert!(reunies == seules);
}

#[test]
fn un_echec_ne_laisse_rien() {
    let d = tempfile::tempdir().unwrap();
    let sortie = d.path().join("sortie");
    let bon = donnee("a4.pdf");
    for mauvais in [
        donnee("tronque.pdf"),
        donnee("chiffre.pdf"),
        d.path().join("absent.pdf"),
    ] {
        for (taches, attendu) in [
            ([tache(&mauvais), tache(&bon)], 0),
            ([tache(&bon), tache(&mauvais)], 1),
        ] {
            let (reunion, evenements) = lancer(&taches, Some(&sortie));
            assert_eq!(reunion, Reunion::Echouee);
            let echecs: Vec<usize> = evenements
                .iter()
                .filter_map(|e| match e {
                    Evenement::Echec { index, .. } => Some(*index),
                    _ => None,
                })
                .collect();
            assert_eq!(echecs, [attendu]);
            assert!(vide(&sortie));
        }
    }
}

#[test]
fn un_fichier_modifie_arrete_tout() {
    let d = tempfile::tempdir().unwrap();
    let sortie = d.path().join("sortie");
    let source = d.path().join("a.pdf");
    std::fs::copy(donnee("a4.pdf"), &source).unwrap();
    let taches = [tache(&donnee("a4.pdf")), avec_zone(&source)];
    std::fs::copy(donnee("pivote.pdf"), &source).unwrap();
    let (reunion, evenements) = lancer(&taches, Some(&sortie));
    assert_eq!(reunion, Reunion::Echouee);
    assert!(matches!(
        evenements.last(),
        Some(Evenement::Echec {
            index: 1,
            erreur: Erreur::FichierModifie
        })
    ));
    assert!(vide(&sortie));
}

#[test]
fn l_annulation_ne_laisse_rien() {
    let d = tempfile::tempdir().unwrap();
    let annuler = AtomicBool::new(false);
    let taches = [tache(&donnee("a4.pdf")), tache(&donnee("long.pdf"))];
    let reunion = reunir(
        moteur(),
        &taches,
        &style(),
        Some(d.path()),
        NOM,
        &annuler,
        &mut |e| match e {
            Evenement::Page { index: 1, .. } => annuler.store(true, Ordering::Relaxed),
            Evenement::Echec { .. } => panic!("{e:?}"),
            _ => {}
        },
    );
    assert_eq!(reunion.unwrap(), Reunion::Annulee);
    assert!(vide(d.path()));
}

#[test]
fn n_ecrase_pas_un_dossier_precedent() {
    let d = tempfile::tempdir().unwrap();
    let taches = [tache(&donnee("a4.pdf")), tache(&donnee("pivote.pdf"))];
    let premier = reussir(&taches, Some(d.path()));
    assert_eq!(premier, d.path().join("dossier_filigrane.pdf"));
    let avant = std::fs::read(&premier).unwrap();
    let second = reussir(&taches[..1], Some(d.path()));
    assert_eq!(second, d.path().join("dossier_filigrane (2).pdf"));
    assert_eq!(std::fs::read(&premier).unwrap(), avant);
}

#[test]
fn va_a_cote_du_premier_fichier() {
    let (un, deux) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let copier = |d: &Path| {
        let cible = d.join("a.pdf");
        std::fs::copy(donnee("a4.pdf"), &cible).unwrap();
        cible
    };
    let taches = [tache(&copier(un.path())), tache(&copier(deux.path()))];
    let pdf = reussir(&taches, None);
    assert_eq!(pdf.parent(), Some(un.path()));
}

#[test]
fn une_ecriture_impossible_est_une_erreur() {
    let d = tempfile::tempdir().unwrap();
    let occupe = d.path().join("fichier");
    std::fs::write(&occupe, "x").unwrap();
    let r = reunir(
        moteur(),
        &[tache(&donnee("a4.pdf"))],
        &style(),
        Some(&occupe),
        NOM,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert!(matches!(r, Err(Erreur::Io(_))), "{r:?}");
}

#[test]
fn refuse_le_style_simple() {
    let r = reunir(
        moteur(),
        &[tache(&donnee("a4.pdf"))],
        &Style::Simple(OptionsSimple::nouveau(Motif::Texte("COPIE".into()))),
        None,
        NOM,
        &AtomicBool::new(false),
        &mut |e| panic!("{e:?}"),
    );
    assert!(matches!(
        r,
        Err(Erreur::OptionInvalide { champ: "réunion" })
    ));
}
