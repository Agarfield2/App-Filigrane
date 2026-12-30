use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use filigrane_appli::*;
use filigrane_core::{Document, Moteur, Zone};

fn moteur() -> &'static Moteur {
    static MOTEUR: OnceLock<Moteur> = OnceLock::new();
    MOTEUR.get_or_init(|| {
        let defaut = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/pdfium");
        Moteur::charger(&std::env::var_os("PDFIUM_DIR").map_or(defaut, PathBuf::from)).unwrap()
    })
}

fn donnee(nom: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../filigrane-core/tests/donnees")
        .join(nom)
}

fn dossier(copies: &[(&str, &str)]) -> (tempfile::TempDir, Vec<PathBuf>) {
    let d = tempfile::tempdir().unwrap();
    let copier = |(modele, nom): &(&str, &str)| {
        let cible = d.path().join(nom);
        std::fs::copy(donnee(modele), &cible).unwrap();
        cible
    };
    let chemins = copies.iter().map(copier).collect();
    (d, chemins)
}

fn reglages() -> Reglages {
    Reglages {
        saisie: Saisie {
            motif: "Location".into(),
            destinataire: "Agence Dupont".into(),
            date: "29/12/2026".into(),
            libre: String::new(),
        },
        apparence: Apparence {
            finesse: 50,
            ..Apparence::default()
        },
    }
}

fn interne() -> Reglages {
    let mut r = reglages();
    r.apparence.usage = Usage::Interne;
    r
}

const A: Zone = Zone {
    x0: 0.3,
    y0: 0.3,
    x1: 0.6,
    y1: 0.6,
};
const B: Zone = Zone {
    x0: 0.1,
    y0: 0.1,
    x1: 0.2,
    y1: 0.2,
};

/// Zones de chaque fichier, dans l'ordre de la liste.
fn zones(s: &Session) -> Vec<Vec<(u32, Vec<Zone>)>> {
    let en_liste = |f: FichierVu| f.zones.into_iter().collect();
    s.lister().into_iter().map(en_liste).collect()
}

fn session(copies: &[(&str, &str)]) -> (tempfile::TempDir, Vec<PathBuf>, Session, Vec<u32>) {
    let (d, chemins) = dossier(copies);
    let s = Session::nouvelle(moteur());
    let ids = s.ajouter(&chemins).iter().map(|f| f.id).collect();
    (d, chemins, s, ids)
}

/// Deux cents zones distinctes.
fn beaucoup() -> Vec<Zone> {
    (0..200)
        .map(|i| {
            let x0 = f64::from(i) / 250.0;
            Zone {
                x0,
                y0: 0.0,
                x1: x0 + 0.01,
                y1: 0.1,
            }
        })
        .collect()
}

#[test]
fn les_zones_sont_verifiees() {
    let (_d, _, s, ids) = session(&[("a4.pdf", "a.pdf")]);
    let recu = s.definir_zones(ids[0], 0, &[A]).unwrap();
    assert_eq!(recu.zones[&0], [A]);
    let fausse = Zone { x0: f64::NAN, ..A };
    assert!(s.definir_zones(ids[0], 0, &[B, fausse]).is_err());
    assert!(s.definir_zones(ids[0], 1, &[B]).is_err(), "page absente");
    assert!(s.definir_zones(99, 0, &[B]).is_err(), "fichier absent");
    let mut trop = beaucoup();
    trop.push(A);
    assert!(s.definir_zones(ids[0], 0, &trop).is_err());
    assert_eq!(zones(&s), [[(0, vec![A])]]);
    assert!(s.definir_zones(ids[0], 0, &beaucoup()).is_ok());
}

#[test]
fn une_liste_vide_retire_la_page() {
    let (_d, _, s, ids) = session(&[("a4.pdf", "a.pdf")]);
    s.definir_zones(ids[0], 0, &[A]).unwrap();
    assert!(s.definir_zones(ids[0], 0, &[]).unwrap().zones.is_empty());
}

#[test]
fn repete_sur_les_pages_sans_doublon() {
    let (_d, _, s, ids) = session(&[("melange.pdf", "a.pdf"), ("a4.pdf", "b.pdf")]);
    s.definir_zones(ids[0], 0, &[A]).unwrap();
    s.definir_zones(ids[0], 2, &[B]).unwrap();
    let attendu = vec![
        vec![(0, vec![A]), (1, vec![A]), (2, vec![B, A])],
        Vec::new(),
    ];
    for _ in 0..2 {
        let r = s.repeter_zones(ids[0], 0, Portee::Pages).unwrap();
        assert_eq!((r.ignores, r.fichiers.len()), (0, 2));
        assert_eq!(zones(&s), attendu);
    }
}

#[test]
fn repete_sur_la_page_de_meme_numero() {
    let (_d, _, s, ids) = session(&[
        ("melange.pdf", "a.pdf"),
        ("a4.pdf", "b.pdf"),
        ("chiffre.pdf", "c.pdf"),
        ("melange.pdf", "d.pdf"),
    ]);
    s.definir_zones(ids[0], 1, &[A]).unwrap();
    let r = s.repeter_zones(ids[0], 1, Portee::Fichiers).unwrap();
    assert_eq!(r.ignores, 2);
    let une = vec![(1, vec![A])];
    assert_eq!(zones(&s), [une.clone(), vec![], vec![], une]);
}

#[test]
fn une_repetition_trop_grande_ne_change_rien() {
    let copies = [
        ("a4.pdf", "a.pdf"),
        ("a4.pdf", "b.pdf"),
        ("a4.pdf", "c.pdf"),
    ];
    let (_d, _, s, ids) = session(&copies);
    s.definir_zones(ids[0], 0, &[A]).unwrap();
    s.definir_zones(ids[2], 0, &beaucoup()).unwrap();
    let avant = zones(&s);
    let erreur = s.repeter_zones(ids[0], 0, Portee::Fichiers).err().unwrap();
    assert_eq!(erreur.code, "masquage");
    assert_eq!(zones(&s), avant);
}

#[test]
fn efface_un_fichier_ou_tous() {
    let copies = [
        ("a4.pdf", "a.pdf"),
        ("a4.pdf", "b.pdf"),
        ("a4.pdf", "c.pdf"),
    ];
    let (_d, _, s, ids) = session(&copies);
    s.definir_zones(ids[0], 0, &[A]).unwrap();
    s.repeter_zones(ids[0], 0, Portee::Fichiers).unwrap();
    let nombres =
        |liste: Vec<FichierVu>| -> Vec<usize> { liste.iter().map(|f| f.zones.len()).collect() };
    assert_eq!(nombres(s.effacer_zones(Some(ids[0]))), [0, 1, 1]);
    assert_eq!(nombres(s.effacer_zones(None)), [0, 0, 0]);
}

#[test]
fn autre_pdf_est_refuse_si_une_photo_a_des_zones() {
    let (d, _, s, ids) = session(&[("exif.jpg", "a.jpg"), ("a4.pdf", "b.pdf")]);
    s.definir_zones(ids[0], 0, &[A]).unwrap();
    let erreur = s
        .proteger(&interne(), false, &mut |p| panic!("{p:?}"))
        .err()
        .unwrap();
    assert_eq!(erreur.code, "masquage");
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2);
}

#[test]
fn le_resultat_porte_les_zones_de_la_session() {
    let (d, _, s, ids) = session(&[("a4.pdf", "a.pdf")]);
    s.definir_zones(ids[0], 0, &[A]).unwrap();
    let mut r = reglages();
    r.apparence.opacite = Some(0.01);
    assert_eq!(s.proteger(&r, false, &mut |_| {}).unwrap().reussis, 1);
    let image = Document::ouvrir(moteur(), &d.path().join("a_filigrane.pdf"), None)
        .unwrap()
        .rendre_page(0, 72)
        .unwrap()
        .image;
    let (l, h) = (f64::from(image.width()), f64::from(image.height()));
    for i in 0..=20 {
        let part = 0.32 + 0.26 * f64::from(i) / 20.0;
        let pixel = image.get_pixel((part * l) as u32, (part * h) as u32);
        assert!(pixel.0.iter().all(|c| *c < 40), "{pixel:?}");
    }
}

#[test]
fn un_fichier_modifie_apres_ajout_est_refuse() {
    let (_d, chemins, s, ids) = session(&[("a4.pdf", "a.pdf"), ("a4.pdf", "b.pdf")]);
    s.definir_zones(ids[0], 0, &[A]).unwrap();
    std::fs::copy(donnee("pivote.pdf"), &chemins[0]).unwrap();
    let mut codes = Vec::new();
    let bilan = s
        .proteger(&reglages(), false, &mut |p| {
            if let Progression::Echec { id, message } = p {
                codes.push((id, message.code));
            }
        })
        .unwrap();
    assert_eq!((bilan.reussis, bilan.echecs), (1, 1));
    assert_eq!(codes, [(ids[0], "masquage")]);
}

#[test]
fn retirer_puis_ajouter_oublie_les_zones() {
    let (_d, chemins, s, ids) = session(&[("a4.pdf", "a.pdf")]);
    s.definir_zones(ids[0], 0, &[A]).unwrap();
    s.retirer(ids[0]);
    assert!(s.ajouter(&chemins)[0].zones.is_empty());
}

#[test]
fn l_apercu_fin_suit_la_finesse() {
    let (_d, _, s, ids) = session(&[("a4.pdf", "a.pdf")]);
    let mut r = reglages();
    r.apparence.finesse = 200;
    let largeur = |fin| {
        let octets = s.apercu(ids[0], 0, &r, fin).unwrap();
        image::load_from_memory(&octets).unwrap().width()
    };
    assert!((largeur(false) * 2).abs_diff(largeur(true)) <= 1);
}

#[test]
fn les_preferences_ne_contiennent_pas_de_zone() {
    let d = tempfile::tempdir().unwrap();
    let fichier = d.path().join("preferences.json");
    enregistrer_preferences(&fichier, &Apparence::default()).unwrap();
    assert!(!std::fs::read_to_string(&fichier).unwrap().contains("zone"));
}
