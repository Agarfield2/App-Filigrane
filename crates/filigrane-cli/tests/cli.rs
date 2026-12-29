use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn donnee(nom: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../filigrane-core/tests/donnees")
        .join(nom)
}

fn lancer(arguments: &[&str]) -> Output {
    let defaut = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/pdfium");
    let pdfium = std::env::var_os("PDFIUM_DIR").map_or(defaut, PathBuf::from);
    Command::new(env!("CARGO_BIN_EXE_filigrane"))
        .args(arguments)
        .env("PDFIUM_DIR", pdfium)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

/// Dossier temporaire contenant ces documents de test : (modèle, nom).
fn dossier(copies: &[(&str, &str)]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for (modele, nom) in copies {
        std::fs::copy(donnee(modele), d.path().join(nom)).unwrap();
    }
    d
}

fn fichiers(d: &Path) -> Vec<String> {
    let mut noms: Vec<_> = std::fs::read_dir(d)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    noms.sort();
    noms
}

fn texte(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn filigrane_un_fichier_a_cote_de_l_original() {
    let d = dossier(&[("a4.pdf", "carte.pdf")]);
    let source = d.path().join("carte.pdf");
    let o = lancer(&[source.to_str().unwrap(), "-t", "Dossier de location"]);
    assert_eq!(o.status.code(), Some(0), "{}", texte(&o));
    assert_eq!(fichiers(d.path()), ["carte.pdf", "carte_filigrane.pdf"]);
    assert!(
        texte(&o).contains("carte_filigrane.pdf (1 page)"),
        "{}",
        texte(&o)
    );
}

#[test]
fn accepte_toutes_les_options_du_script() {
    let d = dossier(&[("a4.pdf", "a.pdf")]);
    let source = d.path().join("a.pdf");
    let source = source.to_str().unwrap();
    let logo = donnee("transparent.png");
    let police = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../filigrane-core/assets/LiberationSans-Regular.ttf");
    let police = police.to_str().unwrap();
    let cas: [&[&str]; 9] = [
        &[
            "-t",
            "X",
            "--style",
            "etat",
            "--dpi",
            "50",
            "--gris",
            "--renforce",
        ],
        &[
            "--texte",
            "X",
            "--opacite",
            "0.9",
            "--taille",
            "10",
            "--espacement",
            "0.5",
            "--dpi",
            "50",
        ],
        &[
            "-t",
            "X",
            "--couleur",
            "#0000cc",
            "--angle",
            "-30",
            "--dpi",
            "50",
        ],
        &["-t", "X", "--police", police, "--dpi", "50"],
        &["-t", "X", "--style", "simple"],
        &["-t", "X", "--unique"],
        &["-t", "X", "--dessous"],
        &["--image", logo.to_str().unwrap()],
        &[
            "-t",
            "X",
            "--style",
            "simple",
            "--police",
            police,
            "--couleur",
            "#cc0000",
        ],
    ];
    for (i, options) in cas.iter().enumerate() {
        let sortie = d.path().join(format!("s{i}"));
        let mut arguments = vec![source, "-o", sortie.to_str().unwrap()];
        arguments.extend(*options);
        let o = lancer(&arguments);
        assert_eq!(o.status.code(), Some(0), "{options:?} : {}", texte(&o));
        assert_eq!(fichiers(&sortie), ["a_filigrane.pdf"]);
        // Logo, motif unique ou dessous : style simple, qui avertit
        assert_eq!(
            texte(&o).contains("s'enlève facilement"),
            i >= 4,
            "{options:?}"
        );
    }
}

#[test]
fn traite_un_dossier_sans_refaire_les_resultats() {
    let d = dossier(&[
        ("a4.pdf", "un.PDF"),
        ("exif.jpg", "deux.jpg"),
        ("a4.pdf", "vieux_filigrane.pdf"),
        ("a4.pdf", "vieux_filigrane (2).pdf"),
        ("a4.pdf", "notes.txt"),
    ]);
    std::fs::create_dir(d.path().join("sous.pdf")).unwrap();
    let s = d.path().join("sortie");
    let base = [
        d.path().to_str().unwrap(),
        "-t",
        "X",
        "-o",
        s.to_str().unwrap(),
    ];
    let o = lancer(&[&base[..], &["--dpi", "50"]].concat());
    assert_eq!(o.status.code(), Some(0), "{}", texte(&o));
    assert_eq!(fichiers(&s), ["deux_filigrane.pdf", "un_filigrane.pdf"]);
    // Le style simple laisse les photos de côté
    std::fs::remove_dir_all(&s).unwrap();
    assert_eq!(
        lancer(&[&base[..], &["--unique"]].concat()).status.code(),
        Some(0)
    );
    assert_eq!(fichiers(&s), ["un_filigrane.pdf"]);
}

#[test]
fn un_fichier_en_echec_donne_le_code_1() {
    let d = dossier(&[("a4.pdf", "bon.pdf"), ("chiffre.pdf", "ferme.pdf")]);
    let o = lancer(&[d.path().to_str().unwrap(), "-t", "X", "--dpi", "50"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(texte(&o).contains("ferme.pdf") && texte(&o).contains("mot de passe"));
    assert!(d.path().join("bon_filigrane.pdf").is_file());
}

#[test]
fn une_mauvaise_utilisation_donne_le_code_2() {
    let d = dossier(&[("a4.pdf", "a.pdf"), ("a4.pdf", "b.txt")]);
    let a = d.path().join("a.pdf");
    let (a, b) = (a.to_str().unwrap(), d.path().join("b.txt"));
    let logo = donnee("transparent.png");
    let cas: [&[&str]; 9] = [
        &[],
        &[a, "-t", "X", "--image", logo.to_str().unwrap()],
        &[a, "--image", "absent.png"],
        &[a, "-t", "X", "--dpi", "49"],
        &[a, "-t", "X", "--couleur", "rouge"],
        &[a, "-t", "Prix 🏠"],
        &[a, "-t", "X", "--police", "absente.ttf"],
        &["absent.pdf", "-t", "X"],
        &[b.to_str().unwrap(), "-t", "X"],
    ];
    for options in cas {
        let o = lancer(options);
        assert_eq!(o.status.code(), Some(2), "{options:?} : {}", texte(&o));
        assert!(!texte(&o).contains("panicked"));
    }
    assert_eq!(fichiers(d.path()), ["a.pdf", "b.txt"]);
}

/// Le fichier est refusé avant d'être chargé, et le suivant est quand même traité.
#[test]
#[cfg(windows)]
fn la_memoire_est_plafonnee() {
    let d = dossier(&[("a4.pdf", "b.pdf")]);
    let chemin = d.path().join("a.pdf");
    let enorme = std::fs::File::create(&chemin).unwrap();
    // Fichier creux : 5 Go annoncés, aucune place prise sur le disque
    let creux = Command::new("fsutil")
        .args(["sparse", "setflag"])
        .arg(&chemin)
        .output()
        .unwrap();
    assert!(creux.status.success(), "{}", texte(&creux));
    enorme.set_len(5 << 30).unwrap();
    let o = lancer(&[d.path().to_str().unwrap(), "-t", "COPIE"]);
    assert_eq!(o.status.code(), Some(1), "{}", texte(&o));
    assert!(
        texte(&o).contains("a.pdf : accès au fichier impossible"),
        "{}",
        texte(&o)
    );
    assert!(d.path().join("b_filigrane.pdf").exists());
}
