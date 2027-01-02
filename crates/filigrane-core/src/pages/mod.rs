//! Copie de quelques pages dans un PDF neuf, sans rien laisser des autres.
//!
//! PDFium copie les pages, mais emporte aussi ce qu'elles partagent avec les
//! autres : images, liens, valeurs de champs. [`nettoyer`] reconstruit donc
//! chaque page à partir de ce que son contenu cite vraiment. Dans le doute, le
//! PDF est refusé.

mod annotations;
mod emplacement;
mod lecture;
mod original;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use lopdf::content::Operation;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use self::lecture::parcourir;
use self::original::{examiner, Original};
use crate::document::ouvrir_octets;
use crate::rendu_simple::sans_protection;
use crate::{Erreur, Moteur};

/// Pages à garder, numérotées à partir de zéro.
pub type Pages = BTreeSet<u32>;

/// Contenu décodé d'une page, ou d'un seul formulaire.
const CONTENU_MAX: usize = 16 * 1024 * 1024;
/// Place des noms retenus pour tout le document, en octets.
const NOMS_MAX: usize = 64 * 1024 * 1024;

/// Place des ressources recopiées en même temps : celles que PDFium fait hériter à
/// chaque page gardée, puis celles de tout ce qu'une page affiche.
const HERITAGE_MAX: usize = 128 * 1024 * 1024;
/// Place des ressources recopiées l'une après l'autre, pour borner la durée.
const RECOPIES_MAX: usize = 2 * 1024 * 1024 * 1024;
/// Place des annotations et des listes de propriétés gardées : une même valeur peut
/// être citée sans fin.
const ANNEXES_MAX: usize = 64 * 1024 * 1024;

/// Contenus décodés qu'il reste permis de lire, en octets. Un même contenu compte à
/// chaque lecture : un petit fichier peut le citer sur toutes ses pages.
struct Lecture(usize);

impl Lecture {
    /// Un gros document a droit à plus : un contenu ordinaire se compresse bien moins
    /// de 30 fois.
    fn nouvelle(fichier: usize) -> Lecture {
        Lecture(64 * 1024 * 1024 + fichier.saturating_mul(30))
    }

    fn compter(&mut self, contenu: &[u8]) -> Result<(), Erreur> {
        let reste = self.0.checked_sub(contenu.len());
        self.0 = reste.ok_or(Erreur::PagesImpossibles)?;
        Ok(())
    }
}

/// Ressource citée par un contenu : sa catégorie, puis son nom.
type Nom = (&'static str, Vec<u8>);

const CATEGORIES: [&str; 7] = [
    "XObject",
    "Font",
    "ExtGState",
    "Pattern",
    "Shading",
    "ColorSpace",
    "Properties",
];
/// Utilisés sans être cités.
const COULEURS_PAR_DEFAUT: [&str; 3] = ["DefaultGray", "DefaultRGB", "DefaultCMYK"];
/// Ce qu'une liste de propriétés dit du texte de la page. Le reste ne s'affiche pas,
/// et peut décrire tout le document.
const CLES_PROPRIETES: [&str; 5] = ["MCID", "ActualText", "Alt", "E", "Lang"];
const HERITABLES: [&str; 4] = ["Resources", "MediaBox", "CropBox", "Rotate"];
const CLES_PAGE: [&str; 13] = [
    "Type",
    "Parent",
    "Resources",
    "MediaBox",
    "CropBox",
    "BleedBox",
    "TrimBox",
    "ArtBox",
    "Rotate",
    "UserUnit",
    "Contents",
    "Annots",
    "Group",
];
/// Informations annexes d'un flux, sans effet sur le rendu.
const CLES_ANNEXES: [&str; 9] = [
    "Metadata",
    "PieceInfo",
    "LastModified",
    "StructParent",
    "StructParents",
    "OPI",
    "Ref",
    "Alternates",
    "AF",
];
/// Objets qui n'ont rien à faire dans le résultat.
const TYPES_INTERDITS: [&[u8]; 6] = [
    b"StructTreeRoot",
    b"StructElem",
    b"Outlines",
    b"Filespec",
    b"EmbeddedFile",
    b"Sig",
];
/// PDFium ne met pas à jour ces références en copiant : elles visent n'importe quoi.
const CLES_FAUSSEES: [&[u8]; 3] = [b"Parent", b"Prev", b"First"];

/// Copie les pages gardées dans un PDF neuf, sans mot de passe, dans leur ordre
/// d'origine.
pub fn extraire_pages(
    moteur: &Moteur,
    octets: Vec<u8>,
    mot_de_passe: Option<&str>,
    garder: &Pages,
) -> Result<Vec<u8>, Erreur> {
    let source = ouvrir_octets(moteur, octets.clone(), mot_de_passe)?;
    let total = source.pages().len() as u32;
    if garder.last().is_none_or(|derniere| *derniere >= total) {
        return Err(Erreur::PagesInvalides);
    }
    let libre = sans_protection(moteur, &octets, mot_de_passe)?;
    let original = examiner(&libre, garder, total)?;

    let numeros: Vec<_> = garder.iter().map(|page| (page + 1).to_string()).collect();
    let mut copie = moteur.pdfium.create_new_pdf()?;
    copie
        .pages_mut()
        .copy_pages_from_document(&source, &numeros.join(","), 0)
        .map_err(refus)?;
    if copie.pages().len() as usize != garder.len() {
        return Err(Erreur::PagesImpossibles);
    }
    nettoyer(&copie.save_to_bytes()?, original)
}

fn refus<E>(_: E) -> Erreur {
    Erreur::PagesImpossibles
}

fn nettoyer(octets: &[u8], original: Original) -> Result<Vec<u8>, Erreur> {
    let mut nettoyage = Nettoyage {
        doc: Document::load_mem(octets).map_err(refus)?,
        cites: HashMap::new(),
        poids: 0,
        annexes: 0,
        recopies: 0,
        lecture: Lecture::nouvelle(octets.len()),
        original,
    };
    let pages: Vec<_> = nettoyage.doc.page_iter().collect();
    for page in &pages {
        nettoyage.page(*page)?;
    }
    let Nettoyage {
        mut doc, original, ..
    } = nettoyage;

    let catalogue = doc.catalog_mut().map_err(refus)?;
    garder_cles(catalogue, &["Type", "Pages"]);
    let racine = doc.trailer.get(b"Root").map_err(refus)?.clone();
    doc.trailer = Dictionary::from_iter([("Root", racine)]);
    for objet in doc.objects.values_mut() {
        // Une police ou une liste de propriétés peut aussi en porter
        if est_description(objet) {
            *objet = Object::Null;
        }
        if let Object::Stream(flux) = objet {
            for cle in CLES_ANNEXES {
                flux.dict.remove(cle.as_bytes());
            }
        }
    }
    doc.prune_objects();
    controler(&doc, pages.len())?;
    original.refuser_symboles_partages(&doc)?;

    let mut resultat = Vec::new();
    doc.save_to(&mut resultat)?;
    Ok(resultat)
}

/// Flux de métadonnées : auteur, titre, historique…
fn est_description(objet: &Object) -> bool {
    let Object::Stream(flux) = objet else {
        return false;
    };
    let est =
        |cle: &[u8], nom: &[u8]| flux.dict.get(cle).and_then(Object::as_name).ok() == Some(nom);
    // Ce qui s'affiche reste, même mal étiqueté
    let affiche = est(b"Subtype", b"Image") || est(b"Subtype", b"Form");
    est(b"Subtype", b"XML") || (est(b"Type", b"Metadata") && !affiche)
}

/// Place approximative d'une valeur en mémoire, sans suivre ses références.
fn place(objet: &Object) -> usize {
    let dans = |dict: &Dictionary| -> usize { dict.iter().map(|(k, v)| k.len() + place(v)).sum() };
    100 + match objet {
        Object::String(octets, _) | Object::Name(octets) => octets.len(),
        Object::Array(liste) => liste.iter().map(place).sum(),
        Object::Dictionary(dict) => dans(dict),
        Object::Stream(flux) => dans(&flux.dict) + flux.content.len(),
        _ => 0,
    }
}

/// Dernier filet : rien d'inattendu ne doit rester accessible.
fn controler(doc: &Document, pages: usize) -> Result<(), Erreur> {
    fn sain(objet: &Object, doc: &Document) -> bool {
        let dict = match objet {
            Object::Reference(id) => return doc.has_object(*id),
            Object::Array(liste) => return liste.iter().all(|o| sain(o, doc)),
            Object::Dictionary(dict) => dict,
            Object::Stream(flux) => &flux.dict,
            _ => return true,
        };
        let genre = dict.get_type().unwrap_or_default();
        let arbre = genre == b"Page" || genre == b"Pages";
        !TYPES_INTERDITS.contains(&genre)
            && dict.iter().all(|(cle, valeur)| {
                let faussee = CLES_FAUSSEES.contains(&cle.as_slice());
                (arbre || !faussee || valeur.as_reference().is_err()) && sain(valeur, doc)
            })
    }
    let compter = |genre: &[u8]| {
        let objets = doc.objects.values();
        objets
            .filter(|o| o.type_name().is_ok_and(|g| g == genre))
            .count()
    };
    if compter(b"Page") == pages
        && compter(b"Catalog") == 1
        && doc.objects.values().all(|o| sain(o, doc))
    {
        Ok(())
    } else {
        Err(Erreur::PagesImpossibles)
    }
}

fn garder_cles(dict: &mut Dictionary, cles: &[&str]) {
    dict.as_hashmap_mut()
        .retain(|cle, _| cles.iter().any(|c| c.as_bytes() == cle.as_slice()));
}

/// Dictionnaire de ressources d'une page, d'un formulaire, d'un motif ou d'une
/// police, avec les noms réellement utilisés.
struct Portee {
    ressources: HashMap<&'static str, Dictionary>,
    gardes: HashSet<Nom>,
}

/// Parcours de tout ce qu'une page affiche.
struct Parcours {
    page: ObjectId,
    /// Rangées selon l'objet qui porte les ressources.
    portees: HashMap<ObjectId, Portee>,
    /// Flux à lire, avec les ressources de celui qui les appelle.
    a_lire: Vec<(ObjectId, ObjectId)>,
    lus: HashSet<(ObjectId, ObjectId)>,
    /// Place occupée par `portees`.
    place: usize,
}

struct Nettoyage {
    doc: Document,
    /// Noms cités par chaque flux déjà décodé.
    cites: HashMap<ObjectId, Rc<Cites>>,
    /// Place occupée par `cites`.
    poids: usize,
    /// Place occupée par les annotations et les listes de propriétés gardées.
    annexes: usize,
    /// Place de toutes les ressources déjà recopiées.
    recopies: usize,
    lecture: Lecture,
    original: Original,
}

impl Nettoyage {
    fn page(&mut self, id: ObjectId) -> Result<(), Erreur> {
        let mut page = self.doc.get_dictionary(id).map_err(refus)?.clone();
        heriter(&self.doc, &mut page)?;
        garder_cles(&mut page, &CLES_PAGE);

        let mut parcours = Parcours {
            page: id,
            portees: HashMap::new(),
            a_lire: Vec::new(),
            lus: HashSet::new(),
            place: 0,
        };
        let ressources = self.lire(page.get(b"Resources").ok())?;
        let portee = self.portee(ressources.as_ref(), &mut parcours)?;
        parcours.portees.insert(id, portee);

        if let Some(annotations) = self.lire(page.get(b"Annots").ok())? {
            let mut gardees = Vec::new();
            for annotation in annotations.as_array().map_err(refus)? {
                if let Some(a) = self.annotation(annotation, &mut parcours)? {
                    let a = Object::Dictionary(a);
                    self.annexer(&a)?;
                    gardees.push(Object::Reference(self.doc.add_object(a)));
                }
            }
            page.set("Annots", gardees);
        }

        let contenu = contenu(&self.doc, &page)?;
        self.lecture.compter(&contenu)?;
        let cites = noms_cites(&contenu)?;
        self.citer(&mut parcours, id, &cites.noms)?;
        while let Some((flux, appelant)) = parcours.a_lire.pop() {
            if !parcours.lus.insert((flux, appelant)) {
                continue;
            }
            let dict = &self.flux(flux)?.dict;
            let propres = self.lire(dict.get(b"Resources").ok())?;
            let portee = self.ouvrir_portee(&mut parcours, flux, propres, appelant)?;
            let cites = self.noms_du_flux(flux)?;
            self.citer(&mut parcours, portee, &cites.noms)?;
        }

        self.doc.objects.insert(id, Object::Dictionary(page));
        for (porteur, portee) in parcours.portees {
            let dict = match self.doc.get_object_mut(porteur).map_err(refus)? {
                Object::Stream(flux) => &mut flux.dict,
                autre => autre.as_dict_mut().map_err(refus)?,
            };
            dict.set("Resources", portee.filtrer());
        }
        Ok(())
    }

    /// Valeur sans ses références. `None` si elle est absente ou nulle.
    fn lire(&self, objet: Option<&Object>) -> Result<Option<Object>, Erreur> {
        let Some(objet) = objet else { return Ok(None) };
        let (_, valeur) = self.doc.dereference(objet).map_err(refus)?;
        Ok((!valeur.is_null()).then(|| valeur.clone()))
    }

    fn flux(&self, id: ObjectId) -> Result<&Stream, Erreur> {
        self.doc
            .get_object(id)
            .and_then(Object::as_stream)
            .map_err(refus)
    }

    fn noms_du_flux(&mut self, id: ObjectId) -> Result<Rc<Cites>, Erreur> {
        if let Some(cites) = self.cites.get(&id) {
            return Ok(cites.clone());
        }
        let contenu = decoder(self.flux(id)?, CONTENU_MAX)?;
        self.lecture.compter(&contenu)?;
        let cites = Rc::new(noms_cites(&contenu)?);
        self.poids += cites.poids;
        if self.poids > NOMS_MAX {
            return Err(Erreur::PagesImpossibles);
        }
        self.cites.insert(id, cites.clone());
        Ok(cites)
    }

    fn portee(
        &mut self,
        ressources: Option<&Object>,
        parcours: &mut Parcours,
    ) -> Result<Portee, Erreur> {
        let mut portee = Portee {
            ressources: HashMap::new(),
            gardes: HashSet::new(),
        };
        if let Some(ressources) = ressources {
            let ressources = ressources.as_dict().map_err(refus)?;
            for categorie in CATEGORIES {
                if let Some(dict) = self.lire(ressources.get(categorie.as_bytes()).ok())? {
                    let dict = dict.as_dict().map_err(refus)?.clone();
                    let place = dict.iter().map(|(k, v)| k.len() + place(v)).sum::<usize>();
                    parcours.place += place;
                    self.recopies += place;
                    if parcours.place > HERITAGE_MAX || self.recopies > RECOPIES_MAX {
                        return Err(Erreur::PagesImpossibles);
                    }
                    portee.ressources.insert(categorie, dict);
                }
            }
        }
        Ok(portee)
    }

    fn annexer(&mut self, valeur: &Object) -> Result<(), Erreur> {
        self.annexes += place(valeur);
        if self.annexes > ANNEXES_MAX {
            return Err(Erreur::PagesImpossibles);
        }
        Ok(())
    }

    fn proprietes(&self, liste: &Object) -> Result<Object, Erreur> {
        let mut propres = Dictionary::new();
        if let Some(Object::Dictionary(liste)) = self.lire(Some(liste))? {
            for cle in CLES_PROPRIETES {
                let valeur = self.lire(liste.get(cle.as_bytes()).ok())?;
                if let Some(valeur @ (Object::String(..) | Object::Integer(_))) = valeur {
                    propres.set(cle, valeur);
                }
            }
        }
        Ok(propres.into())
    }

    /// Ressources utilisées par `porteur` : les siennes, sinon celles de l'appelant.
    fn ouvrir_portee(
        &mut self,
        parcours: &mut Parcours,
        porteur: ObjectId,
        propres: Option<Object>,
        appelant: ObjectId,
    ) -> Result<ObjectId, Erreur> {
        if propres.is_none() {
            return Ok(appelant);
        }
        if !parcours.portees.contains_key(&porteur) {
            let portee = self.portee(propres.as_ref(), parcours)?;
            parcours.portees.insert(porteur, portee);
        }
        Ok(porteur)
    }

    /// Garde ces ressources, et prévoit de lire les flux qu'elles contiennent.
    fn citer(
        &mut self,
        parcours: &mut Parcours,
        portee: ObjectId,
        noms: &HashSet<Nom>,
    ) -> Result<(), Erreur> {
        for (categorie, nom) in noms {
            // Comme PDFium : une catégorie absente se cherche dans la page
            let cherchee = [portee, parcours.page].into_iter().find_map(|id| {
                let ressources = &parcours.portees.get(&id)?.ressources;
                Some((id, ressources.get(categorie)?.get(nom).ok().cloned()))
            });
            let Some((id, Some(valeur))) = cherchee else {
                continue;
            };
            if let Some(p) = parcours.portees.get_mut(&id) {
                let nouveau = p.gardes.insert((categorie, nom.clone()));
                let liste = p.ressources.get_mut(categorie);
                if let (true, "Properties", Some(listes)) = (nouveau, *categorie, liste) {
                    let propres = self.proprietes(&valeur)?;
                    self.annexer(&propres)?;
                    listes.set(nom.clone(), propres);
                }
            }
            match *categorie {
                "XObject" => self.objet(&valeur, parcours, portee)?,
                "Font" => self.police(&valeur, parcours, portee)?,
                "ExtGState" => self.etat(&valeur, parcours, portee)?,
                "Pattern" => self.motif(&valeur, parcours, portee)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn objet(
        &self,
        valeur: &Object,
        parcours: &mut Parcours,
        portee: ObjectId,
    ) -> Result<(), Erreur> {
        let id = self.identifiant(valeur)?;
        match self
            .flux(id)?
            .dict
            .get(b"Subtype")
            .and_then(Object::as_name)
        {
            Ok(b"Image") => self.refuser_couleurs_nommees(id)?,
            Ok(b"Form") => parcours.a_lire.push((id, portee)),
            _ => return Err(Erreur::PagesImpossibles),
        }
        Ok(())
    }

    /// Un tel nom se cherche dans les ressources de la page, dont la copie retire ce
    /// que le contenu ne cite pas : l'image changerait de couleurs. Seul dans un
    /// tableau, il reste un nom.
    fn refuser_couleurs_nommees(&self, image: ObjectId) -> Result<(), Erreur> {
        const CONNUES: [&[u8]; 4] = [b"DeviceGray", b"DeviceRGB", b"DeviceCMYK", b"Pattern"];
        const TABLEAUX_MAX: usize = 10;
        let mut couleurs = self.lire(self.flux(image)?.dict.get(b"ColorSpace").ok())?;
        for _ in 0..TABLEAUX_MAX {
            couleurs = match couleurs {
                Some(Object::Name(nom)) if !CONNUES.contains(&nom.as_slice()) => break,
                Some(Object::Array(liste)) if liste.len() == 1 => self.lire(liste.first())?,
                _ => return Ok(()),
            };
        }
        Err(Erreur::PagesImpossibles)
    }

    fn motif(
        &mut self,
        valeur: &Object,
        parcours: &mut Parcours,
        portee: ObjectId,
    ) -> Result<(), Erreur> {
        match self.lire(Some(valeur))? {
            Some(Object::Stream(_)) => {
                parcours.a_lire.push((self.identifiant(valeur)?, portee));
            }
            Some(Object::Dictionary(degrade)) => {
                if let Ok(etat) = degrade.get(b"ExtGState") {
                    self.etat(etat, parcours, portee)?;
                }
            }
            _ => return Err(Erreur::PagesImpossibles),
        }
        Ok(())
    }

    /// Un état graphique peut porter un masque et une police.
    fn etat(
        &mut self,
        valeur: &Object,
        parcours: &mut Parcours,
        portee: ObjectId,
    ) -> Result<(), Erreur> {
        let Some(etat) = self.lire(Some(valeur))? else {
            return Ok(());
        };
        let etat = etat.as_dict().map_err(refus)?;
        if let Some(Object::Dictionary(masque)) = self.lire(etat.get(b"SMask").ok())? {
            let groupe = masque.get(b"G").map_err(refus)?;
            parcours.a_lire.push((self.identifiant(groupe)?, portee));
        }
        if let Some(police) = self.lire(etat.get(b"Font").ok())? {
            let police = police.as_array().map_err(refus)?.first();
            self.police(police.ok_or(Erreur::PagesImpossibles)?, parcours, portee)?;
        }
        Ok(())
    }

    /// Les glyphes d'une police Type 3 sont de petits contenus, partagés entre
    /// toutes les pages. Seuls les tracés et les masques d'un bit, ordinaires dans
    /// une police, sont acceptés : le reste peut être l'image d'une page retirée.
    fn police(
        &mut self,
        valeur: &Object,
        parcours: &mut Parcours,
        portee: ObjectId,
    ) -> Result<(), Erreur> {
        let Some(police) = self.lire(Some(valeur))? else {
            return Ok(());
        };
        let police = police.as_dict().map_err(refus)?;
        if police.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Type3") {
            return Ok(());
        }
        let id = self.identifiant(valeur)?;
        let propres = self.lire(police.get(b"Resources").ok())?;
        let portee = self.ouvrir_portee(parcours, id, propres, portee)?;
        let glyphes = self.lire(police.get(b"CharProcs").ok())?;
        let glyphes = glyphes.ok_or(Erreur::PagesImpossibles)?;
        for (_, glyphe) in glyphes.as_dict().map_err(refus)? {
            let glyphe = self.identifiant(glyphe)?;
            let cites = self.noms_du_flux(glyphe)?;
            let traces = |(categorie, _): &Nom| ["ColorSpace", "Properties"].contains(categorie);
            if cites.image || !cites.noms.iter().all(traces) {
                return Err(Erreur::PagesImpossibles);
            }
            parcours.a_lire.push((glyphe, portee));
        }
        Ok(())
    }

    fn identifiant(&self, valeur: &Object) -> Result<ObjectId, Erreur> {
        let (id, _) = self.doc.dereference(valeur).map_err(refus)?;
        id.ok_or(Erreur::PagesImpossibles)
    }
}

impl Portee {
    /// Une catégorie vidée reste présente : son absence renverrait à la page.
    fn filtrer(self) -> Dictionary {
        let mut ressources = Dictionary::new();
        for categorie in CATEGORIES {
            let Some(dict) = self.ressources.get(categorie) else {
                continue;
            };
            let gardes = dict
                .iter()
                .filter(|(nom, _)| self.gardes.contains(&(categorie, nom.to_vec())))
                .map(|(nom, valeur)| (nom.clone(), valeur.clone()));
            ressources.set(categorie, Dictionary::from_iter(gardes));
        }
        ressources
    }
}

/// Recopie dans la page ce qu'elle hérite de l'arbre des pages.
fn heriter(doc: &Document, page: &mut Dictionary) -> Result<(), Erreur> {
    let mut parent = page.get(b"Parent").ok().cloned();
    let mut vus = HashSet::new();
    while let Some(Object::Reference(id)) = parent {
        if !vus.insert(id) {
            return Err(Erreur::PagesImpossibles);
        }
        let noeud = doc.get_dictionary(id).map_err(refus)?;
        for cle in HERITABLES {
            if let (false, Ok(valeur)) = (page.has(cle.as_bytes()), noeud.get(cle.as_bytes())) {
                page.set(cle, valeur.clone());
            }
        }
        parent = noeud.get(b"Parent").ok().cloned();
    }
    Ok(())
}

/// La page, ou le nœud dont elle hérite cette valeur. Rien n'est copié : des milliers
/// de pages peuvent hériter du même grand dictionnaire.
fn porteur<'d>(
    doc: &'d Document,
    page: &'d Dictionary,
    cle: &[u8],
) -> Result<&'d Dictionary, Erreur> {
    let mut noeud = page;
    let mut vus = HashSet::new();
    while !noeud.has(cle) {
        let Ok(Object::Reference(parent)) = noeud.get(b"Parent") else {
            return Ok(page);
        };
        if !vus.insert(*parent) {
            return Err(Erreur::PagesImpossibles);
        }
        noeud = doc.get_dictionary(*parent).map_err(refus)?;
    }
    Ok(noeud)
}

/// Flux qui forment le contenu de la page, dans l'ordre.
fn morceaux<'d>(
    doc: &'d Document,
    page: &'d Dictionary,
) -> Result<Vec<(ObjectId, &'d Stream)>, Erreur> {
    let Ok(contents) = page.get(b"Contents") else {
        return Ok(Vec::new());
    };
    let liste = match doc.dereference(contents).map_err(refus)?.1 {
        Object::Array(liste) => liste.as_slice(),
        _ => std::slice::from_ref(contents),
    };
    let mut flux = Vec::new();
    for morceau in liste {
        match doc.dereference(morceau).map_err(refus)? {
            (_, Object::Null) => {}
            (Some(id), Object::Stream(f)) => flux.push((id, f)),
            _ => return Err(Erreur::PagesImpossibles),
        }
    }
    Ok(flux)
}

/// Contenu complet de la page, qui peut être réparti en plusieurs flux.
fn contenu(doc: &Document, page: &Dictionary) -> Result<Vec<u8>, Erreur> {
    let mut contenu = Vec::new();
    for (_, flux) in morceaux(doc, page)? {
        contenu.extend(decoder(flux, CONTENU_MAX.saturating_sub(contenu.len()))?);
        contenu.push(b'\n');
    }
    Ok(contenu)
}

fn decoder(flux: &Stream, limite: usize) -> Result<Vec<u8>, Erreur> {
    // `lopdf` ne suit pas une référence ici, et rendrait un contenu faux
    for cle in [b"Filter".as_slice(), b"DecodeParms"] {
        if flux.dict.get(cle).is_ok_and(|v| v.as_reference().is_ok()) {
            return Err(Erreur::PagesImpossibles);
        }
    }
    flux.get_plain_content_with_limit(limite).map_err(refus)
}

/// Ce qu'un contenu utilise.
struct Cites {
    noms: HashSet<Nom>,
    /// Il contient une image en ligne autre qu'un masque d'un bit.
    image: bool,
    /// Place approximative des noms, en octets.
    poids: usize,
}

/// Ressources citées par un contenu.
///
/// Chaque opérateur ne cherche que dans sa catégorie : une police et l'image
/// d'une autre page peuvent porter le même nom.
fn noms_cites(contenu: &[u8]) -> Result<Cites, Erreur> {
    let mut cites = Cites {
        noms: HashSet::new(),
        image: false,
        poids: 0,
    };
    for couleur in COULEURS_PAR_DEFAUT {
        cites.ajouter("ColorSpace", couleur.as_bytes())?;
    }
    parcourir(contenu, &mut |operation| cites.lire(operation))?;
    Ok(cites)
}

impl Cites {
    fn lire(&mut self, operation: &Operation) -> Result<(), Erreur> {
        let operandes = &operation.operands;
        let categorie = match operation.operator.as_str() {
            "Do" => "XObject",
            "Tf" => "Font",
            "gs" => "ExtGState",
            "scn" | "SCN" => "Pattern",
            "sh" => "Shading",
            "cs" | "CS" => "ColorSpace",
            // Sans nom à la fin, les propriétés sont écrites sur place
            "BDC" | "DP" if matches!(operandes.last(), Some(Object::Name(_))) => "Properties",
            "BI" => {
                // Une image que `lopdf` n'a pas su lire arrive sans opérande
                let [Object::Stream(image)] = operandes.as_slice() else {
                    return Err(Erreur::PagesImpossibles);
                };
                return self.image_en_ligne(&image.dict);
            }
            _ => return Ok(()),
        };
        match operandes.iter().rev().find_map(|o| o.as_name().ok()) {
            Some(nom) => self.ajouter(categorie, nom),
            None => Ok(()),
        }
    }

    fn ajouter(&mut self, categorie: &'static str, nom: &[u8]) -> Result<(), Erreur> {
        if self.noms.insert((categorie, nom.to_vec())) {
            self.poids += nom.len() + 100;
        }
        if self.poids > NOMS_MAX {
            return Err(Erreur::PagesImpossibles);
        }
        Ok(())
    }

    fn image_en_ligne(&mut self, image: &Dictionary) -> Result<(), Erreur> {
        let masque = [b"IM".as_slice(), b"ImageMask"]
            .iter()
            .any(|cle| image.get(cle).and_then(Object::as_bool).unwrap_or(false));
        self.image |= !masque;
        for cle in [b"CS".as_slice(), b"ColorSpace"] {
            let espace = match image.get(cle) {
                Ok(Object::Array(liste)) => liste.as_slice(),
                Ok(seul) => std::slice::from_ref(seul),
                Err(_) => &[],
            };
            for nom in espace.iter().filter_map(|o| o.as_name().ok()) {
                self.ajouter("ColorSpace", nom)?;
            }
        }
        Ok(())
    }
}
