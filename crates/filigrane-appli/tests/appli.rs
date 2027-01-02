use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use filigrane_appli::*;
use filigrane_core::{Erreur, Moteur, Motif, Style, Teinte};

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

#[test]
fn les_reglages_donnent_le_bon_style() {
    let Style::Etat(o) = reglages().style(None, None).unwrap() else {
        panic!()
    };
    assert_eq!(o.texte, "Location - Agence Dupont - 29/12/2026");
    assert_eq!(
        (o.dpi, o.taille, o.angle, o.teinte),
        (50, 13.5, 25.0, Teinte::Multicolore)
    );

    let mut r = reglages();
    r.saisie.libre = " Texte libre ".into();
    r.apparence.teinte = "#cc0000".into();
    r.apparence.renforce = true;
    let Style::Etat(o) = r.style(None, None).unwrap() else {
        panic!()
    };
    assert_eq!(o.texte, "Texte libre");
    assert!(o.renforce);
    assert_eq!(o.teinte, Teinte::Unie("#cc0000".parse().unwrap()));

    let Style::Simple(o) = interne().style(None, None).unwrap() else {
        panic!()
    };
    assert_eq!(
        (o.angle, o.couleur, o.unique),
        (45.0, "#000000".parse().unwrap(), false)
    );
    let logo = donnee("transparent.png");
    let Style::Simple(o) = interne().style(Some(&logo), None).unwrap() else {
        panic!()
    };
    assert!(matches!(o.motif, Motif::Logo(l) if l == logo));
}

#[test]
fn refuse_un_texte_absent_ou_une_couleur_fausse() {
    let mut r = reglages();
    r.saisie = Saisie {
        date: "29/12/2026".into(),
        ..Saisie::default()
    };
    assert!(matches!(r.style(None, None), Err(Erreur::TexteVide)));
    // Un logo se passe de texte, mais seulement en « Autre PDF »
    assert!(matches!(
        r.style(Some(Path::new("x.png")), None),
        Err(Erreur::TexteVide)
    ));
    r.apparence.usage = Usage::Interne;
    assert!(r.style(Some(Path::new("x.png")), None).is_ok());
    let mut r = reglages();
    r.apparence.teinte = "bleu".into();
    assert!(r.style(None, None).is_err());
}

#[test]
fn chaque_erreur_a_un_message_clair() {
    let acces = std::io::Error::new(
        std::io::ErrorKind::PermissionDenied,
        "C:\\secret\\carte.pdf",
    );
    let absent = std::io::Error::new(std::io::ErrorKind::NotFound, "C:\\secret\\carte.pdf");
    let plein = std::io::Error::new(std::io::ErrorKind::StorageFull, "x");
    let erreurs = [
        Erreur::TexteVide,
        Erreur::OptionInvalide { champ: "taille" },
        Erreur::CaractereManquant('🏠'),
        Erreur::FormatNonPrisEnCharge,
        Erreur::MotDePasseRequis,
        Erreur::MotDePasseIncorrect,
        Erreur::PdfIllisible,
        Erreur::PdfVide,
        Erreur::PhotoIllisible,
        Erreur::PoliceIllisible,
        Erreur::MasquageImpossible,
        Erreur::PagesInvalides,
        Erreur::PagesImpossibles,
        Erreur::FichierModifie,
        Erreur::Annule,
        Erreur::Io(acces),
        Erreur::Io(absent),
        Erreur::Io(plein),
        Erreur::Pdfium("détail interne".into()),
    ];
    let mut vus = std::collections::HashSet::new();
    for e in &erreurs {
        let m = Message::from(e).texte;
        assert!(
            m.ends_with('.') && !m.contains("secret") && !m.contains("interne"),
            "{m}"
        );
        assert!(vus.insert(m));
    }
    assert!(Message::from(&Erreur::CaractereManquant('🏠'))
        .texte
        .contains('🏠'));
    assert_eq!(
        Message::from(&Erreur::MotDePasseRequis).code,
        "mot_de_passe"
    );
}

#[test]
fn ajoute_fichiers_et_dossiers_sans_doublon() {
    let (d, chemins) = dossier(&[
        ("a4.pdf", "a.pdf"),
        ("exif.jpg", "b.jpg"),
        ("chiffre.pdf", "c.pdf"),
        ("tronque.pdf", "d.pdf"),
        ("a4.pdf", "e_filigrane.pdf"),
        ("a4.pdf", "notes.txt"),
    ]);
    let s = Session::nouvelle(moteur());
    assert_eq!(s.ajouter(&chemins[..1]).len(), 1);
    let liste = s.ajouter(&[d.path().to_owned(), chemins[0].clone()]);
    let resume: Vec<_> = liste
        .iter()
        .map(|f| (f.nom.as_str(), f.etat, f.pages, f.photo))
        .collect();
    assert_eq!(
        resume,
        [
            ("a.pdf", EtatFichier::Pret, 1, false),
            ("b.jpg", EtatFichier::Pret, 1, true),
            ("c.pdf", EtatFichier::MotDePasse, 0, false),
            ("d.pdf", EtatFichier::Erreur, 0, false),
        ]
    );
    assert!(liste[3].message.is_some());
    // Choisi exprès, un ancien résultat ou un mauvais format apparaît quand même
    let liste = s.ajouter(&chemins[4..]);
    assert_eq!(liste[4].etat, EtatFichier::Pret);
    assert_eq!(liste[5].etat, EtatFichier::Erreur);
    let id = liste[0].id;
    assert!(s.retirer(id).iter().all(|f| f.id != id));
    assert!(s.vider().is_empty());
}

#[test]
fn un_identifiant_inconnu_est_refuse() {
    let s = Session::nouvelle(moteur());
    assert_eq!(
        s.apercu(99, 0, &reglages(), false).unwrap_err().code,
        "inconnu"
    );
    assert_eq!(s.definir_mot_de_passe(99, "x").unwrap_err().code, "inconnu");
}

#[test]
fn deverrouille_un_pdf() {
    let (_d, chemins) = dossier(&[("chiffre.pdf", "c.pdf")]);
    let s = Session::nouvelle(moteur());
    let id = s.ajouter(&chemins)[0].id;
    assert_eq!(
        s.apercu(id, 0, &reglages(), false).unwrap_err().code,
        "mot_de_passe"
    );
    assert_eq!(
        s.definir_mot_de_passe(id, "faux").unwrap_err().code,
        "mot_de_passe_incorrect"
    );
    let f = s.definir_mot_de_passe(id, "secret").unwrap();
    assert_eq!((f.etat, f.pages), (EtatFichier::Pret, 1));
    let jpeg = s.apercu(id, 0, &reglages(), false).unwrap();
    assert!(image::load_from_memory(&jpeg).unwrap().width() > 500);
}

#[test]
fn protege_les_fichiers_et_rend_compte() {
    let (d, chemins) = dossier(&[
        ("melange.pdf", "a.pdf"),
        ("tronque.pdf", "b.pdf"),
        ("exif.jpg", "c.jpg"),
    ]);
    let s = Session::nouvelle(moteur());
    let ids: Vec<_> = s.ajouter(&chemins).iter().map(|f| f.id).collect();
    let mut suivi = Vec::new();
    let bilan = s
        .proteger(&reglages(), None, &mut |p| {
            suivi.push(serde_json::to_value(p).unwrap())
        })
        .unwrap();
    assert_eq!((bilan.reussis, bilan.echecs, bilan.annule), (2, 1, false));
    assert_eq!(
        suivi[0],
        serde_json::json!({"type": "debut", "id": ids[0], "pages": 3})
    );
    assert_eq!(
        suivi[1],
        serde_json::json!({"type": "page", "id": ids[0], "page": 1})
    );
    assert!(suivi
        .contains(&serde_json::json!({"type": "fini", "id": ids[0], "nom": "a_filigrane.pdf"})));
    assert!(suivi
        .iter()
        .any(|p| p["type"] == "echec" && p["id"] == ids[1]));
    assert_eq!(s.dernier_resultat(), Some(d.path().join("c_filigrane.pdf")));

    // Autre PDF : la photo est ignorée, sans compter comme un échec
    let sortie = d.path().join("sortie");
    std::fs::create_dir(&sortie).unwrap();
    s.choisir(Choix::Sortie, Some(sortie.clone()));
    let bilan = s.proteger(&interne(), None, &mut |_| {}).unwrap();
    assert_eq!((bilan.reussis, bilan.echecs, bilan.ignores), (1, 1, 1));
    assert!(sortie.join("a_filigrane.pdf").is_file());
}

#[test]
fn un_seul_lot_a_la_fois_et_annulable() {
    let (d, chemins) = dossier(&[("long.pdf", "a.pdf")]);
    let s = Session::nouvelle(moteur());
    assert_eq!(
        s.proteger(&reglages(), None, &mut |_| {}).unwrap_err().code,
        "vide"
    );
    s.ajouter(&chemins);
    let mut refus = None;
    let bilan = s
        .proteger(&reglages(), None, &mut |_| {
            if refus.is_none() {
                refus = Some(s.proteger(&reglages(), None, &mut |_| {}).unwrap_err().code);
                s.annuler();
            }
        })
        .unwrap();
    assert_eq!(refus, Some("occupe"));
    assert!(bilan.annule);
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    // L'annulation ne contamine pas le lot suivant
    s.vider();
    let (_d, chemins) = dossier(&[("a4.pdf", "a.pdf")]);
    s.ajouter(&chemins);
    assert_eq!(
        s.proteger(&reglages(), None, &mut |_| {}).unwrap().reussis,
        1
    );
}

#[test]
fn les_preferences_ne_gardent_que_l_apparence() {
    let d = tempfile::tempdir().unwrap();
    let fichier = d.path().join("nouveau/preferences.json");
    assert_eq!(lire_preferences(&fichier), Apparence::default());
    let voulu = Apparence {
        usage: Usage::Interne,
        angle: Some(-10.0),
        ..Apparence::default()
    };
    enregistrer_preferences(&fichier, &voulu).unwrap();
    assert_eq!(lire_preferences(&fichier), voulu);
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&fichier).unwrap()).unwrap();
    let mut cles: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
    cles.sort();
    assert_eq!(
        cles,
        [
            "angle",
            "dessous",
            "espacement",
            "finesse",
            "opacite",
            "renforce",
            "taille",
            "teinte",
            "unique",
            "usage"
        ]
    );
    for abime in ["{", "{\"finesse\": \"x\"}", "{\"finesse\": 9000}"] {
        std::fs::write(&fichier, abime).unwrap();
        assert_eq!(lire_preferences(&fichier), Apparence::default(), "{abime}");
    }
    std::fs::write(&fichier, "{\"unique\": true}").unwrap();
    assert!(lire_preferences(&fichier).unique);
}

/// Une fenêtre rechargée affiche les choix de départ : la session doit suivre.
#[test]
fn une_fenetre_rechargee_oublie_les_chemins_choisis() {
    let (d, chemins) = dossier(&[("a4.pdf", "a.pdf")]);
    let ailleurs = tempfile::tempdir().unwrap();
    let session = Session::nouvelle(moteur());
    session.ajouter(&chemins);
    session.choisir(Choix::Sortie, Some(ailleurs.path().into()));
    session.choisir(Choix::Police, Some(donnee("a4.pdf")));
    session.recommencer();
    assert_eq!(session.lister().len(), 1);
    assert_eq!(
        session
            .proteger(&reglages(), None, &mut |_| {})
            .unwrap()
            .reussis,
        1
    );
    assert!(d.path().join("a_filigrane.pdf").exists());
}

#[test]
fn le_dessin_ne_depend_que_du_document() {
    let (_d, chemins) = dossier(&[("a4.pdf", "a.pdf"), ("a4.pdf", "b.pdf")]);
    // Même page à l'écran, mais un autre fichier
    let mut autre = std::fs::read(&chemins[1]).unwrap();
    autre.push(b'\n');
    std::fs::write(&chemins[1], autre).unwrap();
    let voir = |chemin: &PathBuf| {
        let s = Session::nouvelle(moteur());
        let id = s.ajouter(std::slice::from_ref(chemin))[0].id;
        s.apercu(id, 0, &reglages(), false).unwrap()
    };
    assert!(voir(&chemins[0]) == voir(&chemins[0]));
    assert!(voir(&chemins[0]) != voir(&chemins[1]));
}

#[test]
fn un_fichier_retire_peut_etre_ajoute_de_nouveau() {
    let (_d, chemins) = dossier(&[("a4.pdf", "a.pdf"), ("a4.pdf", "b.pdf")]);
    let s = Session::nouvelle(moteur());
    let id = s.ajouter(&chemins)[0].id;
    assert_eq!(s.ajouter(&chemins).len(), 2);
    assert_eq!(s.retirer(id).len(), 1);
    assert_eq!(s.ajouter(&chemins).len(), 2);
    s.vider();
    assert_eq!(s.ajouter(&chemins).len(), 2);
}

/// Plus bas, le filigrane serait presque invisible, mais annoncé comme réussi.
#[test]
fn opacite_de_dix_pour_cent_au_moins() {
    for usage in [Usage::Identite, Usage::Interne] {
        let style = |opacite| {
            let mut r = reglages();
            (r.apparence.usage, r.apparence.opacite) = (usage, opacite);
            r.style(None, None).map_err(|e| Message::from(e).texte)
        };
        for acceptee in [None, Some(0.1), Some(1.0)] {
            assert!(style(acceptee).is_ok(), "{acceptee:?}");
        }
        for refusee in [0.0, 0.01, 0.09] {
            let texte = style(Some(refusee)).unwrap_err();
            assert!(texte.contains("10 % au moins"), "{refusee} : {texte}");
        }
    }
}

/// Word ou Acrobat gardent parfois le fichier pour eux.
#[cfg(windows)]
#[test]
fn un_fichier_verrouille_est_explique() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_d, chemins) = dossier(&[("a4.pdf", "a.pdf")]);
    let session = Session::nouvelle(moteur());
    session.ajouter(&chemins);
    let _verrou = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&chemins[0])
        .unwrap();
    let mut texte = String::new();
    session
        .proteger(&reglages(), None, &mut |p| {
            if let Progression::Echec { message, .. } = p {
                texte = message.texte;
            }
        })
        .unwrap();
    assert!(texte.contains("ouvert dans un autre programme"), "{texte}");
}
