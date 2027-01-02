//! Emplacement de chaque objet affiché.
//!
//! Les navigateurs impriment une image haute en la plaçant entière sur chaque page,
//! plus ou moins décalée. La garder livrerait ce que seules les pages retirées
//! montrent. Un logo ou un papier à en-tête, partagés eux aussi, restent acceptés.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use lopdf::content::Operation;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use super::lecture::parcourir;
use super::original::{clair, cotes, emballage, empreinte};
use super::{contenu, decoder, porteur, refus, Lecture, Pages, CONTENU_MAX};
use crate::Erreur;

/// Débord accepté autour de la partie visible, en points. Un fond perdu d'imprimeur
/// déborde de 3 mm ou d'un huitième de pouce (9 points), arrondis compris. Une ligne
/// de texte courant est plus haute : elle ne peut pas s'y cacher entière.
const DEBORD_MAX: f64 = 10.0;
/// Débord accepté en part du petit côté, pour les très petites pages.
const PART_DEBORD_MAX: f64 = 0.05;
/// Écart entre deux emplacements tenus pour identiques, en millièmes de point : un
/// point absorbe les arrondis des logiciels.
const ECART_MAX: u64 = 1000;

/// Travail total. Des formulaires imbriqués peuvent multiplier les dessins sans fin.
const TRAVAIL_MAX: usize = 10_000_000;
/// Travail compté pour un dessin, dont l'emplacement est retenu.
const TRAVAIL_DESSIN: usize = 10;
/// Appels retenus pour un contenu, et pour tous les formulaires.
const APPELS_MAX: usize = 1_000_000;
/// États `q` ouverts en même temps.
const PILE_MAX: usize = 100_000;
/// Formulaires imbriqués.
const PROFONDEUR_MAX: usize = 50;

/// Refuse un objet qui dépasse nettement d'une page gardée, et qu'une page retirée
/// montre ailleurs. Un emplacement impossible à calculer compte comme un dépassement.
pub(super) fn refuser_debords(
    doc: &Document,
    garder: &Pages,
    lecture: Lecture,
) -> Result<(), Erreur> {
    let mut pages = Vec::new();
    for id in doc.page_iter() {
        pages.push(doc.get_dictionary(id).map_err(refus)?);
    }
    let choisies = |gardee: bool| {
        let pages = (0u32..).zip(pages.iter().copied());
        pages.filter_map(move |(n, page)| (garder.contains(&n) == gardee).then_some(page))
    };
    let mut lecteur = Lecteur {
        doc,
        programmes: HashMap::new(),
        retenus: 0,
        travail: 0,
        lecture,
        empreintes: HashMap::new(),
    };
    // Par dimensions, puis par données : seules celles d'images de même taille sont lues
    let mut debords: HashMap<Dimensions, HashMap<u64, Vec<Vues>>> = HashMap::new();
    for page in choisies(true) {
        for (objet, vues) in lecteur.page(page)? {
            if vues.deborde {
                let donnees = lecteur.donnees(objet)?;
                let memes = debords.entry(lecteur.dimensions(objet)?).or_default();
                let memes = memes.entry(donnees).or_default();
                // Chaque comparaison peut parcourir tous les emplacements
                lecteur.travailler(memes.len().saturating_mul(vues.places.len()))?;
                if !memes.contains(&vues) {
                    memes.push(vues);
                }
            }
        }
    }
    if debords.is_empty() {
        return Ok(());
    }
    for page in choisies(false) {
        for (objet, vues) in lecteur.page(page)? {
            let Some(memes) = debords.get(&lecteur.dimensions(objet)?) else {
                continue;
            };
            let gardees = memes.get(&lecteur.donnees(objet)?);
            for gardees in gardees.into_iter().flatten() {
                if !lecteur.couvrent(gardees, &vues)? {
                    return Err(Erreur::PagesImpossibles);
                }
            }
        }
    }
    Ok(())
}

type Matrice = [f64; 6];
/// `None` si elle est impossible à calculer.
type Position = Option<Matrice>;
type Cadre = [f64; 4];
type Dimensions = Option<(i64, i64)>;
/// Trois coins de l'objet par rapport à celui de la partie visible, puis la taille de
/// celle-ci, en millièmes de point.
type Place = [i64; 8];

const IDENTITE: Matrice = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
/// Une image occupe toujours ce carré, que la matrice agrandit.
const CARRE: Cadre = [0.0, 0.0, 1.0, 1.0];

/// Applique `a`, puis `b`.
fn composer(a: Matrice, b: Matrice) -> Matrice {
    let [e, f] = appliquer(b, [a[4], a[5]]);
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        e,
        f,
    ]
}

fn appliquer(m: Matrice, [x, y]: [f64; 2]) -> [f64; 2] {
    [x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5]]
}

fn coins(m: Matrice, [x0, y0, x1, y1]: Cadre) -> [[f64; 2]; 4] {
    [[x0, y0], [x1, y0], [x0, y1], [x1, y1]].map(|coin| appliquer(m, coin))
}

fn englober(coins: [[f64; 2]; 4]) -> Cadre {
    let [mut x0, mut y0] = coins[0];
    let [mut x1, mut y1] = coins[0];
    for [x, y] in coins {
        (x0, y0) = (x0.min(x), y0.min(y));
        (x1, y1) = (x1.max(x), y1.max(y));
    }
    [x0, y0, x1, y1]
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Objet {
    Flux(ObjectId),
    /// Image écrite dans un contenu : empreinte de ses données.
    EnLigne(u64),
}

/// Tous les emplacements d'un objet sur une page.
#[derive(Default, PartialEq)]
struct Vues {
    places: HashSet<Place>,
    inconnue: bool,
    deborde: bool,
}

fn proches(a: &Place, b: &Place) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= ECART_MAX)
}

/// Ce qu'une page affiche.
struct Releve<'d> {
    /// Partie visible.
    cadre: Cadre,
    ressources: Option<&'d Dictionary>,
    vues: HashMap<Objet, Vues>,
}

impl Releve<'_> {
    fn noter(&mut self, objet: Objet, position: Position, cadre: Option<Cadre>) {
        let vues = self.vues.entry(objet).or_default();
        let coins = position.zip(cadre).map(|(m, c)| coins(m, c));
        let coins = coins.filter(|c| c.iter().flatten().all(|v| v.is_finite()));
        let Some(coins) = coins else {
            vues.inconnue = true;
            vues.deborde = true;
            return;
        };
        let [x0, y0, x1, y1] = self.cadre;
        let (largeur, hauteur) = (x1 - x0, y1 - y0);
        let debord = DEBORD_MAX.min(PART_DEBORD_MAX * largeur.min(hauteur));
        let objet = englober(coins);
        vues.deborde |= objet[0] < x0 - debord
            || objet[1] < y0 - debord
            || objet[2] > x1 + debord
            || objet[3] > y1 + debord;
        let [a, b, c, _] = coins;
        let place = [
            a[0] - x0,
            a[1] - y0,
            b[0] - x0,
            b[1] - y0,
            c[0] - x0,
            c[1] - y0,
            largeur,
            hauteur,
        ];
        vues.places
            .insert(place.map(|v| (v * 1000.0).round() as i64));
    }
}

/// Ce qu'un contenu affiche ou choisit, par nom.
#[derive(PartialEq, Eq, Hash)]
enum Appel {
    Objet(Vec<u8>),
    Etat(Vec<u8>),
    Motif(Vec<u8>),
    Police(Vec<u8>),
    EnLigne(u64),
}

/// Appels d'un contenu, sans doublon, avec leur position par rapport à son début.
struct Programme {
    /// Les nombres sont rangés par leurs bits, pour pouvoir être comparés.
    appels: HashSet<(Appel, Option<[u64; 6]>)>,
    /// Il ne fait qu'afficher des objets, examinés à part.
    emballage: bool,
}

impl Programme {
    fn lire(contenu: &[u8]) -> Result<Programme, Erreur> {
        let mut appels = HashSet::new();
        let mut position: Position = Some(IDENTITE);
        let mut pile = Vec::new();
        parcourir(contenu, &mut |operation: &Operation| {
            if appels.len() > APPELS_MAX {
                return Err(Erreur::PagesImpossibles);
            }
            let operandes = &operation.operands;
            let nom = || operandes.iter().rev().find_map(|o| o.as_name().ok());
            let appel: fn(Vec<u8>) -> Appel = match operation.operator.as_str() {
                "q" if pile.len() == PILE_MAX => return Err(Erreur::PagesImpossibles),
                "q" => {
                    pile.push(position);
                    return Ok(());
                }
                "Q" => {
                    position = pile.pop().unwrap_or(position);
                    return Ok(());
                }
                "cm" => {
                    let ajout = nombres(operandes);
                    position = ajout.zip(position).map(|(a, b)| composer(a, b));
                    return Ok(());
                }
                "BI" => {
                    let [Object::Stream(image)] = operandes.as_slice() else {
                        return Err(Erreur::PagesImpossibles);
                    };
                    let image = Appel::EnLigne(empreinte(image.content.as_slice()));
                    appels.insert((image, position.map(|m| m.map(f64::to_bits))));
                    return Ok(());
                }
                "Do" => Appel::Objet,
                "gs" => Appel::Etat,
                "scn" | "SCN" => Appel::Motif,
                "Tf" => Appel::Police,
                _ => return Ok(()),
            };
            if let Some(nom) = nom() {
                let appel = appel(nom.to_vec());
                // Leur emplacement ne dépend pas de `cm`
                let fixe = matches!(appel, Appel::Motif(_) | Appel::Police(_));
                let position = if fixe { Some(IDENTITE) } else { position };
                appels.insert((appel, position.map(|m| m.map(f64::to_bits))));
            }
            Ok(())
        })?;
        Ok(Programme {
            appels,
            emballage: emballage(contenu.trim_ascii()).is_some(),
        })
    }
}

/// Exactement `N` nombres écrits sur place.
fn nombres<const N: usize>(valeurs: &[Object]) -> Option<[f64; N]> {
    let nombres: Option<Vec<_>> = valeurs
        .iter()
        .map(|v| v.as_float().ok().map(f64::from))
        .collect();
    nombres?.try_into().ok()
}

struct Lecteur<'d> {
    doc: &'d Document,
    programmes: HashMap<ObjectId, Rc<Programme>>,
    /// Appels de tous ces programmes.
    retenus: usize,
    travail: usize,
    lecture: Lecture,
    empreintes: HashMap<ObjectId, u64>,
}

impl<'d> Lecteur<'d> {
    fn page(&mut self, page: &'d Dictionary) -> Result<HashMap<Objet, Vues>, Erreur> {
        let mut releve = Releve {
            cadre: self.visible(page)?,
            ressources: self.dictionnaire(porteur(self.doc, page, b"Resources")?, b"Resources"),
            vues: HashMap::new(),
        };
        let contenu = contenu(self.doc, page)?;
        self.lecture.compter(&contenu)?;
        let programme = Programme::lire(&contenu)?;
        let ressources = releve.ressources;
        let mut ancetres = Vec::new();
        self.executer(
            &mut releve,
            &programme,
            ressources,
            Some(IDENTITE),
            &mut ancetres,
        )?;
        if let Ok(annotations) = page
            .get_deref(b"Annots", self.doc)
            .and_then(Object::as_array)
        {
            for annotation in annotations {
                self.annotation(&mut releve, annotation)?;
            }
        }
        Ok(releve.vues)
    }

    /// Comme PDFium : le rognage, limité à la page.
    fn visible(&self, page: &Dictionary) -> Result<Cadre, Erreur> {
        const DEFAUT: Cadre = [0.0, 0.0, 612.0, 792.0];
        let lire = |cle| -> Result<Option<Cadre>, Erreur> {
            let cadre = cotes(self.doc, page, cle)?;
            Ok(cadre.map(|c| c.map(|v| f64::from(f32::from_bits(v)))))
        };
        let page = lire(b"MediaBox")?.unwrap_or(DEFAUT);
        let rogne = lire(b"CropBox")?.unwrap_or(page);
        Ok([
            rogne[0].max(page[0]),
            rogne[1].max(page[1]),
            rogne[2].min(page[2]),
            rogne[3].min(page[3]),
        ])
    }

    fn dictionnaire(&self, dict: &'d Dictionary, cle: &[u8]) -> Option<&'d Dictionary> {
        dict.get_deref(cle, self.doc).and_then(Object::as_dict).ok()
    }

    fn flux(&self, valeur: &Object) -> Option<(ObjectId, &'d Stream)> {
        let id = valeur.as_reference().ok()?;
        let (dernier, _) = self.doc.dereference(valeur).ok()?;
        let id = dernier.unwrap_or(id);
        Some((id, self.doc.get_object(id).ok()?.as_stream().ok()?))
    }

    /// Valeur absente : `defaut`. Valeur illisible : `None`.
    fn valeurs<const N: usize>(
        &self,
        dict: &Dictionary,
        cle: &[u8],
        defaut: Option<[f64; N]>,
    ) -> Option<[f64; N]> {
        if !dict.has(cle) {
            return defaut;
        }
        let liste = dict.get_deref(cle, self.doc).ok()?.as_array().ok()?;
        // Avant de la copier : elle peut être démesurée, et relue à chaque dessin
        if liste.len() != N {
            return None;
        }
        let liste: Option<Vec<_>> = liste
            .iter()
            .map(|v| Some(self.doc.dereference(v).ok()?.1.clone()))
            .collect();
        nombres(&liste?)
    }

    fn travailler(&mut self, quantite: usize) -> Result<(), Erreur> {
        self.travail += quantite;
        if self.travail > TRAVAIL_MAX {
            return Err(Erreur::PagesImpossibles);
        }
        Ok(())
    }

    /// `gardees` contient tous les emplacements de `autres`, aux arrondis près.
    fn couvrent(&mut self, gardees: &Vues, autres: &Vues) -> Result<bool, Erreur> {
        if gardees.inconnue || autres.inconnue {
            return Ok(false);
        }
        for place in &autres.places {
            self.travailler(1)?;
            if gardees.places.contains(place) {
                continue;
            }
            self.travailler(gardees.places.len())?;
            if !gardees.places.iter().any(|p| proches(p, place)) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn programme(&mut self, id: ObjectId, flux: &Stream) -> Result<Rc<Programme>, Erreur> {
        if let Some(programme) = self.programmes.get(&id) {
            return Ok(programme.clone());
        }
        let contenu = decoder(flux, CONTENU_MAX)?;
        self.lecture.compter(&contenu)?;
        let programme = Rc::new(Programme::lire(&contenu)?);
        self.retenus += programme.appels.len();
        if self.retenus > APPELS_MAX {
            return Err(Erreur::PagesImpossibles);
        }
        self.programmes.insert(id, programme.clone());
        Ok(programme)
    }

    /// `depart` est la position au début du contenu.
    fn executer(
        &mut self,
        releve: &mut Releve<'d>,
        programme: &Programme,
        ressources: Option<&'d Dictionary>,
        depart: Position,
        ancetres: &mut Vec<ObjectId>,
    ) -> Result<(), Erreur> {
        for (appel, relative) in &programme.appels {
            self.travailler(1)?;
            let position = relative
                .zip(depart)
                .map(|(r, depart)| composer(r.map(f64::from_bits), depart));
            let (categorie, nom) = match appel {
                Appel::Objet(nom) => ("XObject", nom),
                Appel::Etat(nom) => ("ExtGState", nom),
                Appel::Motif(nom) => ("Pattern", nom),
                Appel::Police(nom) => ("Font", nom),
                Appel::EnLigne(image) => {
                    self.travailler(TRAVAIL_DESSIN)?;
                    releve.noter(Objet::EnLigne(*image), position, Some(CARRE));
                    continue;
                }
            };
            // Comme PDFium : une catégorie absente se cherche dans la page
            let valeur = [ressources, releve.ressources]
                .into_iter()
                .flatten()
                .find_map(|r| self.dictionnaire(r, categorie.as_bytes()))
                .and_then(|noms| noms.get(nom).ok());
            let Some(valeur) = valeur else { continue };
            match appel {
                Appel::Objet(_) => {
                    if let Some((id, flux)) = self.flux(valeur) {
                        self.objet(releve, id, flux, ressources, position, ancetres)?;
                    }
                }
                Appel::Etat(_) => self.etat(releve, valeur, ressources, position, ancetres)?,
                Appel::Motif(_) => self.motif(releve, valeur, ressources, depart, ancetres)?,
                _ => self.police(releve, valeur, ressources, ancetres)?,
            }
        }
        Ok(())
    }

    fn objet(
        &mut self,
        releve: &mut Releve<'d>,
        id: ObjectId,
        flux: &'d Stream,
        ressources: Option<&'d Dictionary>,
        position: Position,
        ancetres: &mut Vec<ObjectId>,
    ) -> Result<(), Erreur> {
        let genre = flux.dict.get_deref(b"Subtype", self.doc);
        if genre.and_then(Object::as_name).ok() != Some(b"Image") {
            return self.formulaire(releve, id, flux, ressources, position, ancetres);
        }
        // Un masque est une image de plus, au même endroit
        let masques = [b"SMask".as_slice(), b"Mask"]
            .into_iter()
            .filter_map(|cle| Some(self.flux(flux.dict.get(cle).ok()?)?.0));
        for id in masques.chain([id]).collect::<Vec<_>>() {
            self.travailler(TRAVAIL_DESSIN)?;
            releve.noter(Objet::Flux(id), position, Some(CARRE));
        }
        Ok(())
    }

    fn formulaire(
        &mut self,
        releve: &mut Releve<'d>,
        id: ObjectId,
        flux: &'d Stream,
        ressources: Option<&'d Dictionary>,
        position: Position,
        ancetres: &mut Vec<ObjectId>,
    ) -> Result<(), Erreur> {
        self.travailler(TRAVAIL_DESSIN)?;
        if ancetres.contains(&id) {
            return Ok(());
        }
        let programme = self.programme(id, flux)?;
        let matrice = self.valeurs(&flux.dict, b"Matrix", Some(IDENTITE));
        let depart = matrice.zip(position).map(|(m, p)| composer(m, p));
        if !programme.emballage {
            let cadre = self.valeurs(&flux.dict, b"BBox", None);
            releve.noter(Objet::Flux(id), depart, cadre);
        }
        self.entrer(
            releve, id, &flux.dict, &programme, ressources, depart, ancetres,
        )
    }

    /// Exécute un contenu imbriqué, avec ses ressources ou celles de l'appelant.
    #[allow(clippy::too_many_arguments)]
    fn entrer(
        &mut self,
        releve: &mut Releve<'d>,
        id: ObjectId,
        dict: &'d Dictionary,
        programme: &Programme,
        ressources: Option<&'d Dictionary>,
        depart: Position,
        ancetres: &mut Vec<ObjectId>,
    ) -> Result<(), Erreur> {
        if ancetres.len() == PROFONDEUR_MAX {
            return Err(Erreur::PagesImpossibles);
        }
        ancetres.push(id);
        let ressources = self.dictionnaire(dict, b"Resources").or(ressources);
        self.executer(releve, programme, ressources, depart, ancetres)?;
        ancetres.pop();
        Ok(())
    }

    /// Un masque se place là où l'état est choisi.
    fn etat(
        &mut self,
        releve: &mut Releve<'d>,
        valeur: &'d Object,
        ressources: Option<&'d Dictionary>,
        position: Position,
        ancetres: &mut Vec<ObjectId>,
    ) -> Result<(), Erreur> {
        let Ok(etat) = self.doc.dereference(valeur).and_then(|(_, e)| e.as_dict()) else {
            return Ok(());
        };
        let groupe = self
            .dictionnaire(etat, b"SMask")
            .and_then(|masque| self.flux(masque.get(b"G").ok()?));
        if let Some((id, flux)) = groupe {
            self.formulaire(releve, id, flux, ressources, position, ancetres)?;
        }
        let police = etat.get_deref(b"Font", self.doc).and_then(Object::as_array);
        if let Some(police) = police.ok().and_then(|p| p.first()) {
            self.police(releve, police, ressources, ancetres)?;
        }
        Ok(())
    }

    /// La position d'un motif ne dépend que du début du contenu qui l'utilise. Seul
    /// son premier carreau compte : il montre déjà tout le motif.
    fn motif(
        &mut self,
        releve: &mut Releve<'d>,
        valeur: &'d Object,
        ressources: Option<&'d Dictionary>,
        depart: Position,
        ancetres: &mut Vec<ObjectId>,
    ) -> Result<(), Erreur> {
        if let Some((id, flux)) = self.flux(valeur) {
            if ancetres.contains(&id) {
                return Ok(());
            }
            let programme = self.programme(id, flux)?;
            let matrice = self.valeurs(&flux.dict, b"Matrix", Some(IDENTITE));
            let depart = matrice.zip(depart).map(|(m, d)| composer(m, d));
            if !programme.emballage {
                self.travailler(TRAVAIL_DESSIN)?;
                let cadre = self.valeurs(&flux.dict, b"BBox", None);
                releve.noter(Objet::Flux(id), depart, cadre);
            }
            return self.entrer(
                releve, id, &flux.dict, &programme, ressources, depart, ancetres,
            );
        }
        let degrade = self.doc.dereference(valeur).and_then(|(_, d)| d.as_dict());
        if let Some(etat) = degrade.ok().and_then(|d| d.get(b"ExtGState").ok()) {
            self.etat(releve, etat, ressources, depart, ancetres)?;
        }
        Ok(())
    }

    /// Un glyphe peut afficher une image, à une position qui dépend du texte.
    fn police(
        &mut self,
        releve: &mut Releve<'d>,
        valeur: &'d Object,
        ressources: Option<&'d Dictionary>,
        ancetres: &mut Vec<ObjectId>,
    ) -> Result<(), Erreur> {
        let Ok(police) = self.doc.dereference(valeur).and_then(|(_, p)| p.as_dict()) else {
            return Ok(());
        };
        let Some(glyphes) = self.dictionnaire(police, b"CharProcs") else {
            return Ok(());
        };
        let ressources = self.dictionnaire(police, b"Resources").or(ressources);
        for (_, glyphe) in glyphes {
            self.travailler(1)?;
            let Some((id, flux)) = self.flux(glyphe) else {
                continue;
            };
            let programme = self.programme(id, flux)?;
            // Le cas courant : un tracé, ou un petit masque écrit sur place
            let simple = |(a, _): &(Appel, _)| matches!(a, Appel::EnLigne(_));
            if !ancetres.contains(&id) && !programme.appels.iter().all(simple) {
                self.entrer(
                    releve, id, &flux.dict, &programme, ressources, None, ancetres,
                )?;
            }
        }
        Ok(())
    }

    /// Toutes les apparences comptent, même celles qui ne s'affichent pas : la copie
    /// les garde.
    fn annotation(&mut self, releve: &mut Releve<'d>, annotation: &Object) -> Result<(), Erreur> {
        self.travailler(1)?;
        let doc = self.doc;
        let Ok(annotation) = doc.dereference(annotation).and_then(|(_, a)| a.as_dict()) else {
            return Ok(());
        };
        let Some(apparences) = self.dictionnaire(annotation, b"AP") else {
            return Ok(());
        };
        let mut flux = Vec::new();
        for cle in [b"N", b"R", b"D"] {
            let Ok(apparence) = apparences.get(cle) else {
                continue;
            };
            match self.dictionnaire(apparences, cle) {
                Some(etats) => {
                    self.travailler(etats.len())?;
                    flux.extend(etats.iter().filter_map(|(_, e)| self.flux(e)));
                }
                None => flux.extend(self.flux(apparence)),
            }
        }
        let rect = self.valeurs(annotation, b"Rect", None);
        for (id, flux) in flux {
            let cadre = self.valeurs(&flux.dict, b"BBox", None);
            let matrice = self.valeurs(&flux.dict, b"Matrix", Some(IDENTITE));
            let position = rect
                .zip(matrice.zip(cadre))
                .map(|(rect, (m, cadre))| ajuster(englober(coins(m, cadre)), rect));
            let ressources = releve.ressources;
            self.formulaire(releve, id, flux, ressources, position, &mut Vec::new())?;
        }
        Ok(())
    }

    /// Largeur et hauteur d'une image.
    fn dimensions(&self, objet: Objet) -> Result<Dimensions, Erreur> {
        let Objet::Flux(id) = objet else {
            return Ok(None);
        };
        let flux = self.doc.get_object(id).and_then(Object::as_stream);
        let dict = &flux.map_err(refus)?.dict;
        let lire = |cle: &[u8]| dict.get_deref(cle, self.doc).and_then(Object::as_i64).ok();
        Ok(lire(b"Width").zip(lire(b"Height")))
    }

    /// Empreinte des données : le même objet peut être enregistré plusieurs fois.
    fn donnees(&mut self, objet: Objet) -> Result<u64, Erreur> {
        let id = match objet {
            Objet::EnLigne(empreinte) => return Ok(empreinte),
            Objet::Flux(id) => id,
        };
        if let Some(connue) = self.empreintes.get(&id) {
            return Ok(*connue);
        }
        let flux = self.doc.get_object(id).and_then(Object::as_stream);
        let calculee = empreinte(clair(flux.map_err(refus)?).as_slice());
        self.empreintes.insert(id, calculee);
        Ok(calculee)
    }
}

/// Matrice qui amène l'apparence d'une annotation dans son cadre. Comme PDFium, sans
/// agrandir une apparence vide.
fn ajuster(apparence: Cadre, rect: Cadre) -> Matrice {
    let echelle = |de: f64, a: f64, vers: f64, jusque: f64| {
        if (a - de).abs() < 0.001 {
            1.0
        } else {
            (jusque - vers) / (a - de)
        }
    };
    let rect = englober(coins(IDENTITE, rect));
    let x = echelle(apparence[0], apparence[2], rect[0], rect[2]);
    let y = echelle(apparence[1], apparence[3], rect[1], rect[3]);
    let origine = [rect[0] - apparence[0] * x, rect[1] - apparence[1] * y];
    [x, 0.0, 0.0, y, origine[0], origine[1]]
}
