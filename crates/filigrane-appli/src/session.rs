use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use filigrane_core::{
    apercu_garde, est_photo, fichiers_du_dossier, reunir, traiter_lot, Document, Erreur, Evenement,
    Moteur, PageGardee, Pages, Reunion, Tache, Zone, Zones,
};
use image::codecs::jpeg::JpegEncoder;
use serde::{Deserialize, Serialize};

use crate::{Message, Reglages, Usage};

const FINESSE_APERCU: u16 = 100;
const ZONES_PAR_PAGE: usize = 200;
/// Même fin que les autres résultats : un dossier déposé de nouveau l'ignore.
const NOM_REUNION: &str = "dossier_filigrane";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EtatFichier {
    Pret,
    MotDePasse,
    Erreur,
}

/// Fichier vu par l'interface : un numéro et un nom, jamais le chemin.
#[derive(Debug, Clone, Serialize)]
pub struct FichierVu {
    pub id: u32,
    pub nom: String,
    pub photo: bool,
    pub pages: u32,
    pub etat: EtatFichier,
    pub message: Option<String>,
    /// Parties masquées. En mémoire seulement, jusqu'au retrait du fichier.
    pub zones: Zones,
    /// Pages à garder, numérotées depuis 0 ; `None` : toutes. Comme les zones, en mémoire seulement.
    pub gardees: Option<Pages>,
}

/// Où recopier les zones d'une page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Portee {
    /// Les autres pages du même fichier.
    Pages,
    /// La page de même numéro des autres fichiers.
    Fichiers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sens {
    Haut,
    Bas,
}

#[derive(Debug, Clone, Serialize)]
pub struct Repetition {
    pub fichiers: Vec<FichierVu>,
    /// Fichiers sans cette page, ou qui ne sont pas ouverts.
    pub ignores: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Progression {
    Debut {
        id: u32,
        pages: u32,
    },
    /// `page` commence à 1.
    Page {
        id: u32,
        page: u32,
    },
    Fini {
        id: u32,
        nom: String,
    },
    Echec {
        id: u32,
        message: Message,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct BilanVu {
    pub reussis: usize,
    pub echecs: usize,
    /// Photos laissées de côté en « Autre PDF ».
    pub ignores: usize,
    pub annule: bool,
    /// Nom du PDF unique, si les fichiers ont été réunis.
    pub reuni: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub enum Choix {
    Sortie,
    Logo,
    Police,
}

struct Fichier {
    vu: FichierVu,
    source: PathBuf,
    mot_de_passe: Option<String>,
    graine: u64,
}

impl Fichier {
    fn tache(&self) -> Tache {
        Tache {
            source: self.source.clone(),
            mot_de_passe: self.mot_de_passe.clone(),
            graine: self.graine,
            zones: self.vu.zones.clone(),
            empreinte: Some(self.graine),
            pages: self.vu.gardees.clone(),
        }
    }
}

#[derive(Default)]
struct Donnees {
    fichiers: Vec<Fichier>,
    /// Chemins de `fichiers`, pour écarter vite les doublons.
    sources: HashSet<PathBuf>,
    /// Page du dernier aperçu, oubliée dès qu'un fichier est retiré.
    page_gardee: Option<Arc<PageGardee>>,
    dernier_id: u32,
    sortie: Option<PathBuf>,
    logo: Option<PathBuf>,
    police: Option<PathBuf>,
    dernier_resultat: Option<PathBuf>,
}

impl Donnees {
    fn vues(&self) -> Vec<FichierVu> {
        self.fichiers.iter().map(|f| f.vu.clone()).collect()
    }

    fn trouver(&mut self, id: u32) -> Result<&mut Fichier, Message> {
        let inconnu = || Message::nouveau("inconnu", "Ce fichier n'est plus dans la liste.");
        self.fichiers
            .iter_mut()
            .find(|f| f.vu.id == id)
            .ok_or_else(inconnu)
    }
}

/// Tout l'état de l'application, partagé entre les commandes.
pub struct Session {
    moteur: &'static Moteur,
    donnees: Mutex<Donnees>,
    annuler: AtomicBool,
    occupe: AtomicBool,
}

impl Session {
    pub fn nouvelle(moteur: &'static Moteur) -> Self {
        Self {
            moteur,
            donnees: Mutex::default(),
            annuler: AtomicBool::new(false),
            occupe: AtomicBool::new(false),
        }
    }

    fn donnees(&self) -> MutexGuard<'_, Donnees> {
        self.donnees.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Ajoute fichiers et contenu de dossiers, sauf ceux déjà présents.
    pub fn ajouter(&self, chemins: &[PathBuf]) -> Vec<FichierVu> {
        for chemin in chemins {
            let sources = if chemin.is_dir() {
                fichiers_du_dossier(chemin, true).unwrap_or_default()
            } else {
                vec![chemin.clone()]
            };
            for source in sources {
                if self.donnees().sources.contains(&source) {
                    continue;
                }
                // Hors verrou : ouvrir un gros fichier peut prendre du temps
                let mut fichier = self.examiner(source);
                let mut donnees = self.donnees();
                // Un autre ajout a pu passer entre-temps
                if !donnees.sources.insert(fichier.source.clone()) {
                    continue;
                }
                donnees.dernier_id += 1;
                fichier.vu.id = donnees.dernier_id;
                donnees.fichiers.push(fichier);
            }
        }
        self.lister()
    }

    fn examiner(&self, source: PathBuf) -> Fichier {
        let vu = FichierVu {
            id: 0,
            nom: nom_de(&source),
            photo: est_photo(&source),
            pages: 0,
            etat: EtatFichier::Pret,
            message: None,
            zones: Zones::new(),
            gardees: None,
        };
        let graine = Tache::nouvelle(source.clone()).graine;
        let mut fichier = Fichier {
            vu,
            source,
            mot_de_passe: None,
            graine,
        };
        // L'échec éventuel est noté dans `vu`
        let _ = self.ouvrir(&mut fichier.vu, &fichier.source, None);
        fichier
    }

    fn ouvrir(&self, vu: &mut FichierVu, source: &Path, mdp: Option<&str>) -> Result<(), Erreur> {
        let resultat = Document::ouvrir(self.moteur, source, mdp).map(|d| d.nombre_pages());
        match resultat {
            Ok(pages) => {
                (vu.pages, vu.etat, vu.message) = (pages, EtatFichier::Pret, None);
                Ok(())
            }
            Err(e) => {
                vu.etat = match e {
                    Erreur::MotDePasseRequis | Erreur::MotDePasseIncorrect => {
                        EtatFichier::MotDePasse
                    }
                    _ => EtatFichier::Erreur,
                };
                vu.message = Some(Message::from(&e).texte);
                Err(e)
            }
        }
    }

    pub fn lister(&self) -> Vec<FichierVu> {
        self.donnees().vues()
    }

    pub fn retirer(&self, id: u32) -> Vec<FichierVu> {
        let mut donnees = self.donnees();
        if let Some(position) = donnees.fichiers.iter().position(|f| f.vu.id == id) {
            let retire = donnees.fichiers.remove(position);
            donnees.sources.remove(&retire.source);
            donnees.page_gardee = None;
        }
        donnees.vues()
    }

    /// Échange un fichier avec son voisin ; sans effet au bout de la liste.
    pub fn deplacer(&self, id: u32, sens: Sens) -> Result<Vec<FichierVu>, Message> {
        let mut donnees = self.donnees();
        donnees.trouver(id)?;
        if let Some(position) = donnees.fichiers.iter().position(|f| f.vu.id == id) {
            let voisin = match sens {
                Sens::Haut => position.checked_sub(1),
                Sens::Bas => Some(position + 1).filter(|v| *v < donnees.fichiers.len()),
            };
            if let Some(voisin) = voisin {
                donnees.fichiers.swap(position, voisin);
            }
        }
        Ok(donnees.vues())
    }

    pub fn vider(&self) -> Vec<FichierVu> {
        let mut donnees = self.donnees();
        donnees.fichiers.clear();
        donnees.sources.clear();
        donnees.page_gardee = None;
        Vec::new()
    }

    /// Le mot de passe reste en mémoire, jusqu'au retrait du fichier.
    pub fn definir_mot_de_passe(&self, id: u32, mdp: &str) -> Result<FichierVu, Message> {
        let (mut vu, source) = {
            let mut donnees = self.donnees();
            let fichier = donnees.trouver(id)?;
            (fichier.vu.clone(), fichier.source.clone())
        };
        let resultat = self.ouvrir(&mut vu, &source, Some(mdp));
        let mut donnees = self.donnees();
        let fichier = donnees.trouver(id)?;
        fichier.vu = vu.clone();
        resultat?;
        fichier.mot_de_passe = Some(mdp.to_owned());
        Ok(vu)
    }

    /// Remplace les zones d'une page. Une liste vide n'en laisse aucune.
    pub fn definir_zones(&self, id: u32, page: u32, zones: &[Zone]) -> Result<FichierVu, Message> {
        let zones = zones
            .iter()
            .map(|z| Zone::nouvelle(z.x0, z.y0, z.x1, z.y1))
            .collect::<Result<Vec<_>, _>>()?;
        verifier_nombre(&zones)?;
        let mut donnees = self.donnees();
        let vu = &mut donnees.trouver(id)?.vu;
        if page >= vu.pages {
            return Err(page_absente());
        }
        if zones.is_empty() {
            vu.zones.remove(&page);
        } else {
            vu.zones.insert(page, zones);
        }
        Ok(vu.clone())
    }

    /// Choisit les pages à garder. Il en faut au moins une.
    pub fn definir_pages(&self, id: u32, pages: &[u32]) -> Result<FichierVu, Message> {
        let choix: Pages = pages.iter().copied().collect();
        let mut donnees = self.donnees();
        let vu = &mut donnees.trouver(id)?.vu;
        // Un fichier qui n'est pas ouvert a zéro page : tout choix y est refusé
        if choix.last().is_none_or(|derniere| *derniere >= vu.pages) {
            return Err(Erreur::PagesInvalides.into());
        }
        // Tout garder, c'est ne rien choisir : une copie perdrait les signets
        vu.gardees = Some(choix).filter(|c| c.len() < vu.pages as usize);
        Ok(vu.clone())
    }

    /// Recopie les zones d'une page ailleurs, en gardant celles qui s'y trouvent.
    /// Tout ou rien : une erreur laisse chaque fichier comme il était.
    pub fn repeter_zones(&self, id: u32, page: u32, portee: Portee) -> Result<Repetition, Message> {
        let mut donnees = self.donnees();
        let source = &donnees.trouver(id)?.vu;
        if page >= source.pages {
            return Err(page_absente());
        }
        let modele = source.zones.get(&page).cloned().unwrap_or_default();

        let mut ignores = 0;
        let mut cibles = Vec::new();
        for (position, fichier) in donnees.fichiers.iter().enumerate() {
            let vu = &fichier.vu;
            match portee {
                Portee::Pages if vu.id == id => {
                    let autres = (0..vu.pages).filter(|p| *p != page);
                    cibles.extend(autres.map(|p| (position, p)));
                }
                Portee::Fichiers if vu.id != id && page < vu.pages => cibles.push((position, page)),
                Portee::Fichiers if vu.id != id => ignores += 1,
                _ => {}
            }
        }
        let mut nouvelles = Vec::with_capacity(cibles.len());
        for (position, p) in cibles {
            let presentes = donnees.fichiers[position].vu.zones.get(&p);
            let mut zones = presentes.cloned().unwrap_or_default();
            for zone in &modele {
                if !zones.contains(zone) {
                    zones.push(*zone);
                }
            }
            verifier_nombre(&zones)?;
            if !zones.is_empty() {
                nouvelles.push((position, p, zones));
            }
        }
        for (position, p, zones) in nouvelles {
            donnees.fichiers[position].vu.zones.insert(p, zones);
        }
        Ok(Repetition {
            fichiers: donnees.vues(),
            ignores,
        })
    }

    /// Retire les zones d'un fichier, ou de tous avec `None`.
    pub fn effacer_zones(&self, id: Option<u32>) -> Vec<FichierVu> {
        let mut donnees = self.donnees();
        for fichier in &mut donnees.fichiers {
            if id.is_none_or(|id| id == fichier.vu.id) {
                fichier.vu.zones.clear();
            }
        }
        donnees.vues()
    }

    /// Retient un chemin choisi dans une boîte de dialogue et rend son nom.
    pub fn choisir(&self, choix: Choix, chemin: Option<PathBuf>) -> Option<String> {
        let nom = chemin.as_deref().map(|c| {
            c.file_name()
                .unwrap_or(c.as_os_str())
                .to_string_lossy()
                .into_owned()
        });
        let mut donnees = self.donnees();
        match choix {
            Choix::Sortie => donnees.sortie = chemin,
            Choix::Logo => donnees.logo = chemin,
            Choix::Police => donnees.police = chemin,
        }
        nom
    }

    /// La fenêtre vient de s'ouvrir ou d'être rechargée.
    ///
    /// Elle affiche les choix de départ : ceux d'avant ne doivent plus agir.
    pub fn recommencer(&self) {
        self.annuler();
        let mut donnees = self.donnees();
        (donnees.sortie, donnees.logo, donnees.police) = (None, None, None);
    }

    /// Page filigranée, en JPEG. `fin` : à la finesse du résultat, pour zoomer.
    pub fn apercu(
        &self,
        id: u32,
        page: u32,
        reglages: &Reglages,
        fin: bool,
    ) -> Result<Vec<u8>, Message> {
        let finesse = if fin {
            reglages.apparence.finesse
        } else {
            FINESSE_APERCU
        };
        let (tache, logo, police, mut gardee) = {
            let mut donnees = self.donnees();
            let tache = donnees.trouver(id)?.tache();
            let gardee = donnees.page_gardee.clone();
            (tache, donnees.logo.clone(), donnees.police.clone(), gardee)
        };
        let style = reglages.style(logo.as_deref(), police.as_deref())?;
        let image = apercu_garde(self.moteur, &tache, page, &style, finesse, &mut gardee)?;
        {
            let mut donnees = self.donnees();
            // Le fichier a pu être retiré pendant le calcul
            if donnees.trouver(id).is_ok() {
                donnees.page_gardee = gardee;
            }
        }
        let mut octets = Vec::new();
        JpegEncoder::new_with_quality(&mut octets, 92)
            .encode_image(&image)
            .map_err(|_| Message::nouveau("apercu", "L'aperçu n'a pas pu être créé."))?;
        Ok(octets)
    }

    /// `reunis` : un seul PDF pour ces fichiers, dans cet ordre. Ce doit être la liste
    /// entière. Sans effet en « Autre PDF » ou avec un seul fichier.
    pub fn proteger(
        &self,
        reglages: &Reglages,
        reunis: Option<&[u32]>,
        signaler: &mut dyn FnMut(Progression),
    ) -> Result<BilanVu, Message> {
        if self.occupe.swap(true, Ordering::AcqRel) {
            return Err(Message::nouveau(
                "occupe",
                "Un traitement est déjà en cours.",
            ));
        }
        let _libre = Liberer(&self.occupe);
        self.annuler.store(false, Ordering::Release);

        let (ids, taches, total, sortie, logo, police) = {
            let d = self.donnees();
            let interne = reglages.apparence.usage == Usage::Interne;
            // Un ajout peut être en cours : le PDF ne doit contenir que ce qui est à l'écran
            if let Some(affiches) = reunis.filter(|_| !interne) {
                if !d.fichiers.iter().map(|f| &f.vu.id).eq(affiches) {
                    return Err(Message::nouveau(
                        "liste",
                        "Aucun PDF créé : la liste vient de changer. Vérifie-la, puis recommence.",
                    ));
                }
            }
            // Avant d'écarter les photos : leurs zones non plus ne doivent pas se perdre
            if interne && d.fichiers.iter().any(|f| !f.vu.zones.is_empty()) {
                return Err(Erreur::MasquageImpossible.into());
            }
            let (ids, taches): (Vec<_>, Vec<_>) = d
                .fichiers
                .iter()
                .filter(|f| !(interne && f.vu.photo))
                .map(|f| (f.vu.id, f.tache()))
                .unzip();
            (
                ids,
                taches,
                d.fichiers.len(),
                d.sortie.clone(),
                d.logo.clone(),
                d.police.clone(),
            )
        };
        if taches.is_empty() {
            let texte = if total == 0 {
                "Ajoute d'abord un fichier."
            } else {
                "« Autre PDF » n'accepte que les PDF."
            };
            return Err(Message::nouveau("vide", texte));
        }
        let style = reglages.style(logo.as_deref(), police.as_deref())?;
        let mut suivre = |evenement| {
            signaler(match evenement {
                Evenement::Debut { index, pages } => Progression::Debut {
                    id: ids[index],
                    pages,
                },
                Evenement::Page { index, page } => Progression::Page {
                    id: ids[index],
                    page: page + 1,
                },
                Evenement::Fini { index, sortie } => {
                    let nom = nom_de(&sortie);
                    self.donnees().dernier_resultat = Some(sortie);
                    Progression::Fini {
                        id: ids[index],
                        nom,
                    }
                }
                Evenement::Echec { index, erreur } => Progression::Echec {
                    id: ids[index],
                    message: erreur.into(),
                },
            });
        };
        if reunis.is_some() && reglages.apparence.usage == Usage::Identite && taches.len() > 1 {
            let reunion = reunir(
                self.moteur,
                &taches,
                &style,
                sortie.as_deref(),
                NOM_REUNION,
                &self.annuler,
                &mut suivre,
            )
            .map_err(|erreur| {
                let message = Message::from(erreur);
                Message::nouveau(message.code, format!("Aucun PDF créé. {}", message.texte))
            })?;
            let mut bilan = BilanVu {
                reussis: 0,
                echecs: 0,
                ignores: 0,
                annule: false,
                reuni: None,
            };
            match reunion {
                Reunion::Finie(chemin) => {
                    bilan.reussis = taches.len();
                    bilan.reuni = Some(nom_de(&chemin));
                    self.donnees().dernier_resultat = Some(chemin);
                }
                Reunion::Echouee => bilan.echecs = 1,
                Reunion::Annulee => bilan.annule = true,
            }
            return Ok(bilan);
        }
        let bilan = traiter_lot(
            self.moteur,
            &taches,
            &style,
            sortie.as_deref(),
            &self.annuler,
            &mut suivre,
        )?;
        Ok(BilanVu {
            reussis: bilan.reussis,
            echecs: bilan.echecs,
            ignores: total - taches.len(),
            annule: bilan.annule,
            reuni: None,
        })
    }

    pub fn annuler(&self) {
        self.annuler.store(true, Ordering::Release);
    }

    pub fn dernier_resultat(&self) -> Option<PathBuf> {
        self.donnees().dernier_resultat.clone()
    }
}

fn nom_de(chemin: &Path) -> String {
    let nom = chemin.file_name().unwrap_or_default();
    nom.to_string_lossy().into_owned()
}

fn verifier_nombre(zones: &[Zone]) -> Result<(), Message> {
    if zones.len() > ZONES_PAR_PAGE {
        let texte = format!("{ZONES_PAR_PAGE} zones au maximum par page.");
        return Err(Message::nouveau("masquage", texte));
    }
    Ok(())
}

fn page_absente() -> Message {
    Message::nouveau("inconnu", "Cette page n'existe pas.")
}

/// Rend la session disponible, même si le traitement s'interrompt.
struct Liberer<'a>(&'a AtomicBool);

impl Drop for Liberer<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
