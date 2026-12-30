use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::SystemTime;

use image::codecs::jpeg::JpegEncoder;
use image::RgbImage;
use rayon::prelude::*;

use crate::document::est_pdf;
use crate::{
    assembler_pdf, enregistrer, filigraner, filigraner_pdf, masquer, normaliser_texte, Document,
    Erreur, Moteur, Motif, OptionsEtat, PageImage, PageJpeg, Pages, ParametresRendu, Police, Style,
    Zone, Zones,
};

/// Pages en mémoire et calculées en même temps.
const PAGES_PARALLELES: u32 = 4;
const QUALITE_JPEG: u8 = 90;

pub struct Tache {
    pub source: PathBuf,
    pub mot_de_passe: Option<String>,
    /// La même graine donne le même dessin dans l'aperçu et le résultat.
    pub graine: u64,
    /// Parties à noircir. Refusées en style simple, qui garderait le texte dessous.
    pub zones: Zones,
    /// Empreinte du contenu sur lequel les zones ont été placées et les pages choisies.
    /// Un fichier à zones ou à pages choisies qui ne la vérifie plus est refusé.
    pub empreinte: Option<u64>,
    /// Pages du résultat, numérotées à partir de zéro ; `None` : toutes.
    pub pages: Option<Pages>,
}

impl Tache {
    /// Tâche sans mot de passe, avec une graine tirée du contenu du fichier.
    ///
    /// Deux copies du même document ont ainsi leurs lignes au même endroit : les
    /// combiner ne révèle pas ce qu'elles cachent.
    pub fn nouvelle(source: PathBuf) -> Self {
        // Un fichier illisible sera signalé à l'ouverture
        let graine = std::fs::read(&source).map_or(0, |octets| empreinte(&octets));
        Self {
            source,
            mot_de_passe: None,
            graine,
            zones: Zones::new(),
            empreinte: Some(graine),
            pages: None,
        }
    }

    fn zones_de(&self, page: u32) -> &[Zone] {
        self.zones.get(&page).map_or(&[], Vec::as_slice)
    }

    fn a_des_zones(&self) -> bool {
        self.zones.values().any(|z| !z.is_empty())
    }

    /// Contenu du fichier, vérifié : ce sont ces octets qu'il faut traiter, sans
    /// relire le fichier, qui peut changer entre-temps.
    ///
    /// Sur un autre contenu, des zones pourraient tomber à côté, et les numéros
    /// désigner d'autres pages.
    fn lire_verifie(&self) -> Result<Vec<u8>, Erreur> {
        let octets = std::fs::read(&self.source)?;
        match self.empreinte {
            Some(attendue)
                if (self.a_des_zones() || self.pages.is_some())
                    && empreinte(&octets) != attendue =>
            {
                Err(Erreur::FichierModifie)
            }
            _ => Ok(octets),
        }
    }
}

/// FNV-1a. Contrairement au hachage de Rust, son résultat ne changera jamais.
fn empreinte(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325, |h, o| {
        (h ^ u64::from(*o)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[derive(Debug)]
pub enum Evenement {
    Debut { index: usize, pages: u32 },
    Page { index: usize, page: u32 },
    Fini { index: usize, sortie: PathBuf },
    Echec { index: usize, erreur: Erreur },
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Bilan {
    pub reussis: usize,
    pub echecs: usize,
    pub annule: bool,
}

/// Traite les fichiers l'un après l'autre ; un échec n'arrête pas les suivants.
///
/// `sortie` : dossier des résultats, ou `None` pour les mettre à côté des originaux.
/// Seul un réglage invalide fait échouer le lot entier.
pub fn traiter_lot(
    moteur: &Moteur,
    taches: &[Tache],
    style: &Style,
    sortie: Option<&Path>,
    annuler: &AtomicBool,
    signaler: &mut dyn FnMut(Evenement),
) -> Result<Bilan, Erreur> {
    let police = preparer(style)?;
    refuser_zones(style, taches)?;
    let fils = creer_fils()?;

    let ambigus = noms_ambigus(taches);
    let mut bilan = Bilan::default();
    for (index, tache) in taches.iter().enumerate() {
        if annuler.load(Ordering::Relaxed) {
            bilan.annule = true;
            break;
        }
        let resultat = match style {
            Style::Etat(opt) => {
                aplatir(moteur, tache, opt, &police, &fils, annuler, index, signaler)
                    .and_then(|pages| assembler_pdf(moteur, &pages))
            }
            Style::Simple(opt) => {
                let mdp = tache.mot_de_passe.as_deref();
                let mut avant_page = |page: u32, pages: u32| {
                    if annuler.load(Ordering::Relaxed) {
                        return Err(Erreur::Annule);
                    }
                    if page == 0 {
                        signaler(Evenement::Debut { index, pages });
                    }
                    signaler(Evenement::Page { index, page });
                    Ok(())
                };
                exiger_pdf(&tache.source)
                    .and_then(|()| tache.lire_verifie())
                    .and_then(|octets| {
                        filigraner_pdf(
                            moteur,
                            octets,
                            mdp,
                            tache.pages.as_ref(),
                            opt,
                            &police,
                            None,
                            &mut avant_page,
                        )
                    })
            }
        }
        .and_then(|pdf| {
            if annuler.load(Ordering::Relaxed) {
                return Err(Erreur::Annule);
            }
            let dossier = sortie.or(tache.source.parent()).unwrap_or(Path::new("."));
            enregistrer(&pdf, dossier, &nom_sortie(tache, &ambigus))
        });
        match resultat {
            Ok(sortie) => {
                bilan.reussis += 1;
                signaler(Evenement::Fini { index, sortie });
            }
            // Une erreur arrivée après l'annulation n'est plus à signaler
            Err(erreur) if matches!(erreur, Erreur::Annule) || annuler.load(Ordering::Relaxed) => {
                bilan.annule = true;
                break;
            }
            Err(erreur) => {
                bilan.echecs += 1;
                signaler(Evenement::Echec { index, erreur });
            }
        }
    }
    Ok(bilan)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reunion {
    Finie(PathBuf),
    /// Un fichier a échoué : rien n'est écrit, un dossier incomplet semblerait complet.
    Echouee,
    Annulee,
}

/// Réunit les fichiers en un seul PDF, dans l'ordre des tâches.
///
/// `sortie` : dossier du résultat, ou `None` pour le mettre à côté du premier fichier.
/// L'échec d'un fichier est signalé par `Evenement::Echec` et arrête tout. Une erreur
/// n'est rendue que pour un réglage invalide ou une écriture impossible.
pub fn reunir(
    moteur: &Moteur,
    taches: &[Tache],
    style: &Style,
    sortie: Option<&Path>,
    nom: &str,
    annuler: &AtomicBool,
    signaler: &mut dyn FnMut(Evenement),
) -> Result<Reunion, Erreur> {
    let police = preparer(style)?;
    let Style::Etat(opt) = style else {
        return Err(Erreur::OptionInvalide { champ: "réunion" });
    };
    let fils = creer_fils()?;
    let mut pages = Vec::new();
    for (index, tache) in taches.iter().enumerate() {
        match aplatir(moteur, tache, opt, &police, &fils, annuler, index, signaler) {
            Ok(suivantes) => pages.extend(suivantes),
            Err(Erreur::Annule) => return Ok(Reunion::Annulee),
            Err(erreur) => {
                signaler(Evenement::Echec { index, erreur });
                return Ok(Reunion::Echouee);
            }
        }
    }
    let pdf = assembler_pdf(moteur, &pages)?;
    if annuler.load(Ordering::Relaxed) {
        return Ok(Reunion::Annulee);
    }
    let voisin = taches.first().and_then(|t| t.source.parent());
    let dossier = sortie.or(voisin).unwrap_or(Path::new("."));
    enregistrer(&pdf, dossier, nom).map(Reunion::Finie)
}

fn creer_fils() -> Result<rayon::ThreadPool, Erreur> {
    let fils = rayon::ThreadPoolBuilder::new()
        .num_threads(PAGES_PARALLELES as usize)
        .build();
    Ok(fils.map_err(std::io::Error::other)?)
}

/// Page lue pour un aperçu, à réutiliser tant que le fichier ne change pas.
pub struct PageGardee {
    cle: ClePage,
    image: RgbImage,
}

#[derive(PartialEq)]
struct ClePage {
    source: PathBuf,
    mot_de_passe: Option<String>,
    page: u32,
    dpi: u16,
    taille: u64,
    modifie: Option<SystemTime>,
}

impl ClePage {
    fn lire(tache: &Tache, page: u32, dpi: u16) -> Result<Self, Erreur> {
        let infos = std::fs::metadata(&tache.source)?;
        Ok(Self {
            source: tache.source.clone(),
            mot_de_passe: tache.mot_de_passe.clone(),
            page,
            dpi,
            taille: infos.len(),
            modifie: infos.modified().ok(),
        })
    }
}

/// Page filigranée telle qu'elle sera dans le résultat, à la finesse demandée.
pub fn apercu(
    moteur: &Moteur,
    tache: &Tache,
    page: u32,
    style: &Style,
    dpi: u16,
) -> Result<RgbImage, Erreur> {
    apercu_garde(moteur, tache, page, style, dpi, &mut None)
}

/// Comme [`apercu`], sans relire la page si c'est celle de `gardee`.
///
/// Sans effet sur le style simple, qui doit refaire le PDF.
pub fn apercu_garde(
    moteur: &Moteur,
    tache: &Tache,
    page: u32,
    style: &Style,
    dpi: u16,
    gardee: &mut Option<Arc<PageGardee>>,
) -> Result<RgbImage, Erreur> {
    let police = preparer(style)?;
    refuser_zones(style, std::slice::from_ref(tache))?;
    match style {
        Style::Etat(opt) => {
            let cle = ClePage::lire(tache, page, dpi)?;
            let lue = match gardee.take().filter(|g| g.cle == cle) {
                Some(lue) => lue,
                None => {
                    let mdp = tache.mot_de_passe.as_deref();
                    let doc = Document::ouvrir(moteur, &tache.source, mdp)?;
                    let image = doc.rendre_page(page, dpi)?.image;
                    Arc::new(PageGardee { cle, image })
                }
            };
            // La page gardée reste nue : ses zones peuvent encore changer
            let mut image = Cow::Borrowed(&gardee.insert(lue).image);
            let zones = tache.zones_de(page);
            if !zones.is_empty() {
                masquer(image.to_mut(), zones);
            }
            filigraner(
                &image,
                opt,
                &ParametresRendu::tirer(tache.graine, page),
                &police,
            )
        }
        Style::Simple(opt) => {
            let mdp = tache.mot_de_passe.as_deref();
            let seulement = Some(page);
            exiger_pdf(&tache.source)?;
            let pdf = filigraner_pdf(
                moteur,
                std::fs::read(&tache.source)?,
                mdp,
                // L'aperçu montre toutes les pages, même retirées
                None,
                opt,
                &police,
                seulement,
                &mut |_, _| Ok(()),
            )?;
            Ok(Document::depuis_pdf(moteur, pdf)?
                .rendre_page(page, dpi)?
                .image)
        }
    }
}

fn refuser_zones(style: &Style, taches: &[Tache]) -> Result<(), Erreur> {
    match style {
        Style::Simple(_) if taches.iter().any(Tache::a_des_zones) => {
            Err(Erreur::MasquageImpossible)
        }
        _ => Ok(()),
    }
}

/// Le style simple ne traite que les PDF.
fn exiger_pdf(source: &Path) -> Result<(), Erreur> {
    if est_pdf(source) {
        Ok(())
    } else {
        Err(Erreur::FormatNonPrisEnCharge)
    }
}

/// Vérifie les réglages et charge la police, avant de toucher aux fichiers.
fn preparer(style: &Style) -> Result<Police, Erreur> {
    style.valider()?;
    let (chemin, texte) = match style {
        Style::Etat(o) => (&o.police, Some(&o.texte)),
        Style::Simple(o) => match &o.motif {
            Motif::Texte(t) => (&o.police, Some(t)),
            Motif::Logo(_) => (&None, None),
        },
    };
    let police = Police::choisir(chemin.as_deref())?;
    if let Some(texte) = texte {
        police.verifier(&normaliser_texte(texte))?;
    }
    Ok(police)
}

/// Pages finies d'un fichier, prêtes à assembler.
#[allow(clippy::too_many_arguments)]
fn aplatir(
    moteur: &Moteur,
    tache: &Tache,
    opt: &OptionsEtat,
    police: &Police,
    fils: &rayon::ThreadPool,
    annuler: &AtomicBool,
    index: usize,
    signaler: &mut dyn FnMut(Evenement),
) -> Result<Vec<PageJpeg>, Erreur> {
    let mdp = tache.mot_de_passe.as_deref();
    let doc = Document::ouvrir_avec(moteur, &tache.source, mdp, || tache.lire_verifie())?;
    let total = doc.nombre_pages();
    // Numéros d'origine : le filigrane et les zones restent ceux de l'aperçu
    let gardees: Vec<u32> = match &tache.pages {
        Some(pages) if pages.last().is_none_or(|derniere| *derniere >= total) => {
            return Err(Erreur::PagesInvalides);
        }
        Some(pages) => pages.iter().copied().collect(),
        None => (0..total).collect(),
    };
    signaler(Evenement::Debut {
        index,
        pages: gardees.len() as u32,
    });

    let mut finies = Vec::with_capacity(gardees.len());
    for numeros in gardees.chunks(PAGES_PARALLELES as usize) {
        let mut groupe = Vec::new();
        for &page in numeros {
            if annuler.load(Ordering::Relaxed) {
                return Err(Erreur::Annule);
            }
            let mut lue = doc.rendre_page(page, opt.dpi)?;
            // Avant tout le reste : rien de ce qui est masqué ne va plus loin
            masquer(&mut lue.image, tache.zones_de(page));
            groupe.push((page, lue));
        }
        let calculees: Result<Vec<_>, _> = fils.install(|| {
            groupe
                .into_par_iter()
                .map(|(page, image)| {
                    let p = ParametresRendu::tirer(tache.graine, page);
                    compresser(PageImage {
                        image: filigraner(&image.image, opt, &p, police)?,
                        ..image
                    })
                })
                .collect()
        });
        for page in calculees? {
            signaler(Evenement::Page {
                index,
                page: finies.len() as u32,
            });
            finies.push(page);
        }
    }
    if annuler.load(Ordering::Relaxed) {
        return Err(Erreur::Annule);
    }
    Ok(finies)
}

fn compresser(page: PageImage) -> Result<PageJpeg, Erreur> {
    let mut octets = Vec::new();
    JpegEncoder::new_with_quality(&mut octets, QUALITE_JPEG)
        .encode_image(&page.image)
        .map_err(std::io::Error::other)?;
    Ok(PageJpeg {
        octets,
        largeur_pt: page.largeur_pt,
        hauteur_pt: page.hauteur_pt,
    })
}

fn en_texte(partie: Option<&OsStr>) -> String {
    partie.unwrap_or_default().to_string_lossy().into_owned()
}

/// Nom et extension, sans distinction de casse.
fn nom_et_extension(tache: &Tache) -> (String, String) {
    let (nom, extension) = (tache.source.file_stem(), tache.source.extension());
    (
        en_texte(nom).to_lowercase(),
        en_texte(extension).to_lowercase(),
    )
}

/// Noms présents dans le lot avec plusieurs extensions.
fn noms_ambigus(taches: &[Tache]) -> HashSet<String> {
    let mut extensions = HashMap::new();
    let mut ambigus = HashSet::new();
    for (nom, extension) in taches.iter().map(nom_et_extension) {
        match extensions.get(&nom) {
            Some(connue) if *connue != extension => {
                ambigus.insert(nom);
            }
            Some(_) => {}
            None => {
                extensions.insert(nom, extension);
            }
        }
    }
    ambigus
}

/// `carte.pdf` donne `carte_filigrane` ; avec `carte.jpg` dans le même lot,
/// `carte_pdf_filigrane` et `carte_jpg_filigrane`.
fn nom_sortie(tache: &Tache, ambigus: &HashSet<String>) -> String {
    let nom = en_texte(tache.source.file_stem());
    if ambigus.contains(&nom.to_lowercase()) {
        let extension = en_texte(tache.source.extension());
        format!("{nom}_{extension}_filigrane")
    } else {
        format!("{nom}_filigrane")
    }
}
