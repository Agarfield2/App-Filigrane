use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use clap::{Parser, ValueEnum};
use filigrane_core::*;

/// Ajoute un filigrane sur un PDF, une photo, ou tous ceux d'un dossier.
#[derive(Parser)]
#[command(name = "filigrane", version)]
struct Arguments {
    /// PDF, photo (JPG, PNG) ou dossier
    source: Option<PathBuf>,
    /// Texte du filigrane
    #[arg(short, long, conflicts_with = "image")]
    texte: Option<String>,
    /// Logo à utiliser à la place du texte (PNG, JPG)
    #[arg(long)]
    image: Option<PathBuf>,
    /// Dossier de sortie [défaut : à côté de l'original]
    #[arg(short = 'o', long)]
    sortie: Option<PathBuf>,
    /// etat = difficile à retirer ; simple = le PDF reste modifiable
    #[arg(long, value_enum, default_value = "etat")]
    style: ChoixStyle,
    /// Style etat : tout en gris foncé
    #[arg(long)]
    gris: bool,
    /// Style etat : finesse de l'image, de 50 à 400
    #[arg(long, default_value_t = 200)]
    dpi: u16,
    /// De 0 à 1 [défaut : selon le style]
    #[arg(long)]
    opacite: Option<f32>,
    /// Inclinaison en degrés [défaut : 25, ou 45 en style simple]
    #[arg(long, allow_negative_numbers = true)]
    angle: Option<f32>,
    /// Une seule couleur, par exemple "#cc0000"
    #[arg(long, value_parser = |s: &str| s.parse::<Couleur>())]
    couleur: Option<Couleur>,
    /// Taille du texte ou largeur du logo, en points
    #[arg(long)]
    taille: Option<f32>,
    /// Fichier de police .ttf
    #[arg(long)]
    police: Option<PathBuf>,
    /// 0.7 = plus serré, 1.5 = plus aéré
    #[arg(long, default_value_t = 1.0)]
    espacement: f32,
    /// Style simple : un seul grand filigrane au centre
    #[arg(long)]
    unique: bool,
    /// Style simple : derrière le contenu
    #[arg(long)]
    dessous: bool,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum ChoixStyle {
    Etat,
    Simple,
}

fn main() -> ExitCode {
    match executer(Arguments::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(message) => {
            eprintln!("Erreur : {message}");
            ExitCode::from(2)
        }
    }
}

/// Renvoie `true` si tous les fichiers ont réussi, un message si la demande est invalide.
fn executer(mut args: Arguments) -> Result<bool, String> {
    let source = match args.source.take() {
        Some(source) => source,
        None => {
            let saisie = demander("Fichier (PDF, photo) ou dossier : ")?;
            // Un fichier glissé dans la fenêtre arrive entre guillemets
            PathBuf::from(saisie.trim_matches(['"', '\'']))
        }
    };
    if source.as_os_str().is_empty() {
        return Err("aucun fichier indiqué".into());
    }
    if args.texte.is_none() && args.image.is_none() {
        let saisie = demander("Texte du filigrane [CONFIDENTIEL] : ")?;
        args.texte = Some(if saisie.is_empty() {
            "CONFIDENTIEL".into()
        } else {
            saisie
        });
    }
    if args.image.as_ref().is_some_and(|i| !i.is_file()) {
        return Err("logo introuvable".into());
    }

    let sortie = args.sortie.take();
    let style = choisir_style(args);
    let fichiers = lister(&source, matches!(style, Style::Etat(_)))?;
    if matches!(style, Style::Simple(_)) {
        println!(
            "Attention : le style simple garde le texte, les métadonnées et les pièces \
             jointes du PDF, et son filigrane s'enlève facilement.\n\
             Pour une pièce d'identité, utilise plutôt le style par défaut."
        );
    }

    let moteur = Moteur::installe().map_err(|e| e.to_string())?;
    let nom = |i: usize| {
        fichiers[i]
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
    };
    let taches: Vec<_> = fichiers.iter().cloned().map(Tache::nouvelle).collect();
    let mut total = 0;
    let mut signaler = |evenement| match evenement {
        Evenement::Debut { pages, .. } => total = pages,
        Evenement::Page { .. } => {}
        Evenement::Fini { index, sortie } => {
            let s = if total > 1 { "s" } else { "" };
            println!(
                "OK      {} -> {} ({total} page{s})",
                nom(index),
                sortie.display()
            );
        }
        Evenement::Echec { index, erreur } => eprintln!("ERREUR  {} : {erreur}", nom(index)),
    };
    let non = AtomicBool::new(false);
    let bilan = traiter_lot(
        &moteur,
        &taches,
        &style,
        sortie.as_deref(),
        &non,
        &mut signaler,
    )
    .map_err(|e| e.to_string())?;
    Ok(bilan.echecs == 0)
}

fn demander(question: &str) -> Result<String, String> {
    let lire = || {
        print!("{question}");
        io::stdout().flush()?;
        let mut saisie = String::new();
        io::stdin().read_line(&mut saisie)?;
        Ok(saisie.trim().to_owned())
    };
    lire().map_err(|e: io::Error| e.to_string())
}

fn choisir_style(args: Arguments) -> Style {
    let simple =
        args.style == ChoixStyle::Simple || args.image.is_some() || args.unique || args.dessous;
    let texte = args.texte.unwrap_or_default();
    if simple {
        let base = OptionsSimple::nouveau(args.image.map_or(Motif::Texte(texte), Motif::Logo));
        Style::Simple(OptionsSimple {
            couleur: args.couleur.unwrap_or(base.couleur),
            opacite: args.opacite,
            taille: args.taille,
            espacement: args.espacement,
            angle: args.angle.unwrap_or(base.angle),
            unique: args.unique,
            dessous: args.dessous,
            police: args.police,
            ..base
        })
    } else {
        let base = OptionsEtat::nouveau(&texte);
        Style::Etat(OptionsEtat {
            teinte: match args.couleur {
                Some(couleur) => Teinte::Unie(couleur),
                None if args.gris => Teinte::Unie(Couleur::GRIS),
                None => Teinte::Multicolore,
            },
            opacite: args.opacite,
            taille: args.taille.unwrap_or(base.taille),
            espacement: args.espacement,
            angle: args.angle.unwrap_or(base.angle),
            dpi: args.dpi,
            police: args.police,
            ..base
        })
    }
}

fn lister(source: &Path, photos: bool) -> Result<Vec<PathBuf>, String> {
    let accepte = |f: &Path| {
        let extension = f
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        extension == "pdf" || photos && ["jpg", "jpeg", "png"].contains(&extension.as_str())
    };
    if source.is_file() {
        return if accepte(source) {
            Ok(vec![source.to_owned()])
        } else {
            Err("format non pris en charge pour ce style".into())
        };
    }
    if !source.is_dir() {
        return Err(format!("introuvable : {}", source.display()));
    }
    let entrees = std::fs::read_dir(source).map_err(|e| e.to_string())?;
    let mut fichiers: Vec<_> = entrees
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|f| f.is_file() && accepte(f) && !est_un_resultat(f))
        .collect();
    fichiers.sort();
    if fichiers.is_empty() {
        return Err("aucun fichier à traiter".into());
    }
    Ok(fichiers)
}

/// Reconnaît `x_filigrane` et `x_filigrane (2)`.
fn est_un_resultat(fichier: &Path) -> bool {
    let nom = fichier.file_stem().unwrap_or_default().to_string_lossy();
    let base = match nom.strip_suffix(')').and_then(|n| n.rsplit_once(" (")) {
        Some((base, n)) if !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) => base,
        _ => &nom,
    };
    base.ends_with("_filigrane")
}
