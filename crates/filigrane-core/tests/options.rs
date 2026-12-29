use filigrane_core::*;

fn etat() -> OptionsEtat {
    OptionsEtat::nouveau("COPIE")
}

fn champ_refuse(style: Style, attendu: &str) {
    match style.valider() {
        Err(Erreur::OptionInvalide { champ }) => assert_eq!(champ, attendu),
        autre => panic!("{attendu} : {autre:?}"),
    }
}

#[test]
fn compose_le_texte_en_omettant_les_champs_vides() {
    let date = "29/12/2026";
    assert_eq!(
        composer_texte("Location", "Agence Dupont", date).unwrap(),
        "Location - Agence Dupont - 29/12/2026"
    );
    assert_eq!(
        composer_texte("", " Agence Dupont ", date).unwrap(),
        "Agence Dupont - 29/12/2026"
    );
    assert_eq!(
        composer_texte("Location", "", date).unwrap(),
        "Location - 29/12/2026"
    );
    assert_eq!(
        composer_texte("Location", "Agence", " ").unwrap(),
        "Location - Agence"
    );
    assert!(composer_texte(" ", "", date).is_none());
}

#[test]
fn valeurs_par_defaut_du_script() {
    let e = etat();
    assert_eq!(
        (e.taille, e.espacement, e.angle, e.dpi),
        (13.5, 1.0, 25.0, 200)
    );
    assert!(matches!(e.teinte, Teinte::Multicolore) && e.opacite.is_none());
    let s = OptionsSimple::nouveau(Motif::Texte("COPIE".into()));
    assert_eq!(
        (s.espacement, s.angle, s.unique, s.dessous),
        (1.0, 45.0, false, false)
    );
    assert_eq!(s.couleur, Couleur { r: 0, v: 0, b: 0 });
    assert!(Style::Etat(e).valider().is_ok() && Style::Simple(s).valider().is_ok());
}

#[test]
fn refuse_un_texte_vide() {
    assert!(matches!(
        Style::Etat(OptionsEtat::nouveau("  ")).valider(),
        Err(Erreur::TexteVide)
    ));
    let s = OptionsSimple::nouveau(Motif::Texte("\n".into()));
    assert!(matches!(Style::Simple(s).valider(), Err(Erreur::TexteVide)));
}

#[test]
fn refuse_les_valeurs_hors_limites() {
    for dpi in [49, 401] {
        champ_refuse(Style::Etat(OptionsEtat { dpi, ..etat() }), "finesse");
    }
    for espacement in [0.29, f32::NAN, f32::INFINITY] {
        champ_refuse(
            Style::Etat(OptionsEtat {
                espacement,
                ..etat()
            }),
            "espacement",
        );
    }
    for o in [0.0, 1.1, f32::NAN] {
        champ_refuse(
            Style::Etat(OptionsEtat {
                opacite: Some(o),
                ..etat()
            }),
            "opacité",
        );
    }
    for taille in [0.0, -1.0, f32::NAN] {
        champ_refuse(Style::Etat(OptionsEtat { taille, ..etat() }), "taille");
        let base = OptionsSimple::nouveau(Motif::Texte("a".into()));
        champ_refuse(
            Style::Simple(OptionsSimple {
                taille: Some(taille),
                ..base
            }),
            "taille",
        );
    }
    champ_refuse(
        Style::Etat(OptionsEtat {
            angle: f32::NAN,
            ..etat()
        }),
        "angle",
    );
    for dpi in [50, 400] {
        assert!(Style::Etat(OptionsEtat {
            dpi,
            espacement: 0.3,
            ..etat()
        })
        .valider()
        .is_ok());
    }
}

#[test]
fn lit_les_couleurs() {
    assert_eq!(
        "#cc0010".parse::<Couleur>().unwrap(),
        Couleur {
            r: 204,
            v: 0,
            b: 16
        }
    );
    for faux in ["rouge", "#ccc", "cc0000", "#+c0000", "#cc00é"] {
        assert!(faux.parse::<Couleur>().is_err(), "{faux}");
    }
}

#[test]
fn parametres_reproductibles_et_bornes() {
    assert_eq!(ParametresRendu::tirer(7, 0), ParametresRendu::tirer(7, 0));
    assert_ne!(ParametresRendu::tirer(7, 0), ParametresRendu::tirer(7, 1));
    assert_ne!(ParametresRendu::tirer(7, 0), ParametresRendu::tirer(8, 0));
    for g in 0..1000 {
        let p = ParametresRendu::tirer(g, 3);
        assert!((0.52..=0.60).contains(&p.opacite));
        assert!((8.0..=10.0).contains(&p.divisions));
        assert!((0.3..=0.7).contains(&p.decalage));
        assert_eq!(p.teintes.len(), 40);
        for bloc in p.teintes.chunks(5) {
            let mut b = bloc.to_vec();
            b.sort();
            assert_eq!(b, [0, 1, 2, 3, 4]);
        }
    }
}
