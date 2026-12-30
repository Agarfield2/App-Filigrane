use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use filigrane_appli::*;
use filigrane_core::{Document, Moteur, Pages, Zone};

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

fn session(copies: &[(&str, &str)]) -> (tempfile::TempDir, Vec<PathBuf>, Session, Vec<u32>) {
    let (d, chemins) = dossier(copies);
    let s = Session::nouvelle(moteur());
    let ids = s.ajouter(&chemins).iter().map(|f| f.id).collect();
    (d, chemins, s, ids)
}

/// Largeur de chaque page d'un résultat, en points.
fn largeurs(pdf: &Path) -> Vec<u32> {
    let doc = Document::ouvrir(moteur(), pdf, None).unwrap();
    (0..doc.nombre_pages())
        .map(|i| doc.rendre_page(i, 72).unwrap().largeur_pt.round() as u32)
        .collect()
}

#[test]
fn choix_garde_en_session() {
    let (_d, _, s, ids) = session(&[("melange.pdf", "a.pdf")]);
    let recu = s.definir_pages(ids[0], &[2, 0, 0]).unwrap();
    assert_eq!(recu.gardees, Some(Pages::from([0, 2])));
    let vu = &s.lister()[0];
    assert_eq!((&vu.gardees, vu.pages), (&recu.gardees, 3));
    let json = serde_json::to_value(vu).unwrap();
    assert_eq!(json["gardees"], serde_json::json!([0, 2]));
}

#[test]
fn tout_garder_revient_au_depart() {
    let (_d, _, s, ids) = session(&[("melange.pdf", "a.pdf")]);
    s.definir_pages(ids[0], &[0]).unwrap();
    let recu = s.definir_pages(ids[0], &[0, 1, 2]).unwrap();
    assert_eq!(recu.gardees, None);
    let json = serde_json::to_value(recu).unwrap();
    assert_eq!(json.get("gardees"), Some(&serde_json::Value::Null));
}

#[test]
fn choix_refuse_sans_rien_changer() {
    let copies = [
        ("melange.pdf", "a.pdf"),
        ("chiffre.pdf", "b.pdf"),
        ("tronque.pdf", "c.pdf"),
    ];
    let (_d, _, s, ids) = session(&copies);
    s.definir_pages(ids[0], &[1]).unwrap();
    for refuse in [&[][..], &[3], &[0, 3]] {
        let erreur = s.definir_pages(ids[0], refuse).unwrap_err();
        assert_eq!(erreur.code, "pages", "{refuse:?}");
    }
    // Fichier verrouillé ou illisible : aucune page à choisir
    for id in &ids[1..] {
        assert_eq!(s.definir_pages(*id, &[0]).unwrap_err().code, "pages");
    }
    assert_eq!(s.definir_pages(99, &[0]).unwrap_err().code, "inconnu");
    let gardees: Vec<_> = s.lister().into_iter().map(|f| f.gardees).collect();
    assert_eq!(gardees, [Some(Pages::from([1])), None, None]);
}

#[test]
fn proteger_respecte_le_choix() {
    for reglages in [reglages(), interne()] {
        let (d, _, s, ids) = session(&[("melange.pdf", "a.pdf")]);
        s.definir_pages(ids[0], &[1]).unwrap();
        assert_eq!(s.proteger(&reglages, None, &mut |_| {}).unwrap().reussis, 1);
        assert_eq!(largeurs(&d.path().join("a_filigrane.pdf")), [400]);
    }
}

#[test]
fn reunir_respecte_le_choix() {
    let (d, _, s, ids) = session(&[("melange.pdf", "a.pdf"), ("a4.pdf", "b.pdf")]);
    s.definir_pages(ids[0], &[1]).unwrap();
    let bilan = s.proteger(&reglages(), Some(&ids), &mut |_| {}).unwrap();
    assert_eq!(bilan.reussis, 2);
    let pdf = d.path().join("dossier_filigrane.pdf");
    assert_eq!(largeurs(&pdf), [400, 595]);
}

#[test]
fn les_zones_survivent() {
    let (_d, _, s, ids) = session(&[("melange.pdf", "a.pdf")]);
    s.definir_zones(ids[0], 0, &[A]).unwrap();
    let recu = s.definir_pages(ids[0], &[1]).unwrap();
    assert_eq!(recu.zones[&0], [A]);
    // Les pages retirées reçoivent aussi les zones répétées
    let r = s.repeter_zones(ids[0], 0, Portee::Pages).unwrap();
    let vu = &r.fichiers[0];
    assert_eq!(vu.zones.keys().copied().collect::<Vec<_>>(), [0, 1, 2]);
    assert_eq!(vu.gardees, Some(Pages::from([1])));
    // Et changer les zones ne change pas le choix
    let recu = s.definir_zones(ids[0], 2, &[]).unwrap();
    assert_eq!(recu.gardees, Some(Pages::from([1])));
    let recu = s.definir_pages(ids[0], &[0, 1, 2]).unwrap();
    assert_eq!(recu.zones[&0], [A]);
}

#[test]
fn l_apercu_montre_une_page_retiree() {
    let (_d, _, s, ids) = session(&[("melange.pdf", "a.pdf")]);
    s.definir_pages(ids[0], &[1]).unwrap();
    for reglages in [reglages(), interne()] {
        assert!(s.apercu(ids[0], 0, &reglages, false).is_ok());
    }
}
