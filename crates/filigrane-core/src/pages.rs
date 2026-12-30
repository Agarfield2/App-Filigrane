//! Copie de quelques pages dans un PDF neuf, sans rien laisser des autres.
//!
//! PDFium copie les pages, mais emporte aussi ce qu'elles partagent avec les
//! autres : images, liens, valeurs de champs. [`nettoyer`] reconstruit donc
//! chaque page à partir de ce que son contenu cite vraiment. Dans le doute, le
//! PDF est refusé.

use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, DEFAULT_MAX_DECOMPRESSED_SIZE};

use crate::document::ouvrir_octets;
use crate::rendu_simple::sans_protection;
use crate::{Erreur, Moteur};

/// Pages à garder, numérotées à partir de zéro.
pub type Pages = BTreeSet<u32>;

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
/// Aspect et texte propres à une annotation : aucune ne mène à une autre page.
const CLES_ANNOTATION: [&str; 35] = [
    "Type",
    "Subtype",
    "Rect",
    "F",
    "AS",
    "C",
    "CA",
    "ca",
    "BM",
    "IC",
    "BS",
    "BE",
    "Border",
    "QuadPoints",
    "InkList",
    "Vertices",
    "L",
    "LE",
    "LL",
    "LLE",
    "LLO",
    "CL",
    "RD",
    "DA",
    "DS",
    "Q",
    "H",
    "Contents",
    "RC",
    "T",
    "Subj",
    "IT",
    "Name",
    "Open",
    "Sy",
];
/// Un champ ne garde que son apparence : ni nom, ni valeur.
const CLES_CHAMP: [&str; 4] = ["Type", "Rect", "F", "AS"];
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
    let perimees = examiner(&sans_protection(moteur, &octets, mot_de_passe)?)?;

    let numeros: Vec<_> = garder.iter().map(|page| (page + 1).to_string()).collect();
    let mut copie = moteur.pdfium.create_new_pdf()?;
    copie
        .pages_mut()
        .copy_pages_from_document(&source, &numeros.join(","), 0)
        .map_err(refus)?;
    if copie.pages().len() as usize != garder.len() {
        return Err(Erreur::PagesImpossibles);
    }
    nettoyer(&copie.save_to_bytes()?, perimees)
}

fn refus<E>(_: E) -> Erreur {
    Erreur::PagesImpossibles
}

/// Contrôle ce que la copie perd avec le catalogue. Indique si les apparences des
/// champs sont périmées, donc à recalculer par le lecteur.
fn examiner(original: &[u8]) -> Result<bool, Erreur> {
    let doc = Document::load_mem(original).map_err(refus)?;
    let catalogue = doc.catalog().map_err(refus)?;
    // Sans l'état des calques, un contenu masqué deviendrait visible
    if catalogue.has(b"OCProperties") {
        return Err(Erreur::PagesImpossibles);
    }
    let Ok(formulaire) = catalogue.get_deref(b"AcroForm", &doc) else {
        return Ok(false);
    };
    let perimees = formulaire
        .as_dict()
        .and_then(|f| f.get_deref(b"NeedAppearances", &doc))
        .and_then(Object::as_bool);
    Ok(perimees.unwrap_or(false))
}

fn nettoyer(octets: &[u8], perimees: bool) -> Result<Vec<u8>, Erreur> {
    let mut nettoyage = Nettoyage {
        doc: Document::load_mem(octets).map_err(refus)?,
        cites: HashMap::new(),
        perimees,
    };
    let pages: Vec<_> = nettoyage.doc.page_iter().collect();
    for page in &pages {
        nettoyage.page(*page)?;
    }
    let mut doc = nettoyage.doc;

    let catalogue = doc.catalog_mut().map_err(refus)?;
    garder_cles(catalogue, &["Type", "Pages"]);
    let racine = doc.trailer.get(b"Root").map_err(refus)?.clone();
    doc.trailer = Dictionary::from_iter([("Root", racine)]);
    for objet in doc.objects.values_mut() {
        if let Object::Stream(flux) = objet {
            for cle in CLES_ANNEXES {
                flux.dict.remove(cle.as_bytes());
            }
        }
    }
    doc.prune_objects();
    controler(&doc, pages.len())?;

    let mut resultat = Vec::new();
    doc.save_to(&mut resultat)?;
    Ok(resultat)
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
}

struct Nettoyage {
    doc: Document,
    /// Noms cités par chaque flux déjà décodé.
    cites: HashMap<ObjectId, Rc<Vec<Nom>>>,
    /// Les apparences des champs ne sont pas à jour.
    perimees: bool,
}

impl Nettoyage {
    fn page(&mut self, id: ObjectId) -> Result<(), Erreur> {
        let mut page = self.doc.get_dictionary(id).map_err(refus)?.clone();
        self.heriter(&mut page)?;
        garder_cles(&mut page, &CLES_PAGE);

        let mut parcours = Parcours {
            page: id,
            portees: HashMap::new(),
            a_lire: Vec::new(),
            lus: HashSet::new(),
        };
        let ressources = self.lire(page.get(b"Resources").ok())?;
        let portee = self.portee(ressources.as_ref())?;
        parcours.portees.insert(id, portee);

        if let Some(annotations) = self.lire(page.get(b"Annots").ok())? {
            let mut gardees = Vec::new();
            for annotation in annotations.as_array().map_err(refus)? {
                if let Some(a) = self.annotation(annotation, &mut parcours)? {
                    gardees.push(Object::Reference(self.doc.add_object(a)));
                }
            }
            page.set("Annots", gardees);
        }

        let noms = noms_cites(&self.contenu(&page)?)?;
        self.citer(&mut parcours, id, &noms)?;
        while let Some((flux, appelant)) = parcours.a_lire.pop() {
            if !parcours.lus.insert((flux, appelant)) {
                continue;
            }
            let dict = &self.flux(flux)?.dict;
            let propres = self.lire(dict.get(b"Resources").ok())?;
            let portee = self.ouvrir_portee(&mut parcours, flux, propres, appelant)?;
            let noms = self.noms_du_flux(flux)?;
            self.citer(&mut parcours, portee, &noms)?;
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

    /// Recopie dans la page ce qu'elle hérite de l'arbre des pages.
    fn heriter(&self, page: &mut Dictionary) -> Result<(), Erreur> {
        let mut parent = page.get(b"Parent").ok().cloned();
        let mut vus = HashSet::new();
        while let Some(Object::Reference(id)) = parent {
            if !vus.insert(id) {
                return Err(Erreur::PagesImpossibles);
            }
            let noeud = self.doc.get_dictionary(id).map_err(refus)?;
            for cle in HERITABLES {
                if let (false, Ok(valeur)) = (page.has(cle.as_bytes()), noeud.get(cle.as_bytes())) {
                    page.set(cle, valeur.clone());
                }
            }
            parent = noeud.get(b"Parent").ok().cloned();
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

    /// Contenu complet de la page, qui peut être réparti en plusieurs flux.
    fn contenu(&self, page: &Dictionary) -> Result<Vec<u8>, Erreur> {
        let contents = page.get(b"Contents").ok();
        let morceaux = match self.lire(contents)? {
            None => Vec::new(),
            Some(Object::Array(liste)) => liste,
            Some(seul) => vec![seul],
        };
        let mut contenu = Vec::new();
        for morceau in &morceaux {
            if let Some(flux) = self.lire(Some(morceau))? {
                contenu.extend(decoder(flux.as_stream().map_err(refus)?)?);
                contenu.push(b'\n');
            }
        }
        Ok(contenu)
    }

    fn noms_du_flux(&mut self, id: ObjectId) -> Result<Rc<Vec<Nom>>, Erreur> {
        if let Some(noms) = self.cites.get(&id) {
            return Ok(noms.clone());
        }
        let noms = Rc::new(noms_cites(&decoder(self.flux(id)?)?)?);
        self.cites.insert(id, noms.clone());
        Ok(noms)
    }

    fn portee(&self, ressources: Option<&Object>) -> Result<Portee, Erreur> {
        let mut portee = Portee {
            ressources: HashMap::new(),
            gardes: HashSet::new(),
        };
        if let Some(ressources) = ressources {
            let ressources = ressources.as_dict().map_err(refus)?;
            for categorie in CATEGORIES {
                if let Some(dict) = self.lire(ressources.get(categorie.as_bytes()).ok())? {
                    let dict = dict.as_dict().map_err(refus)?.clone();
                    portee.ressources.insert(categorie, dict);
                }
            }
        }
        Ok(portee)
    }

    /// Ressources utilisées par `porteur` : les siennes, sinon celles de l'appelant.
    fn ouvrir_portee(
        &self,
        parcours: &mut Parcours,
        porteur: ObjectId,
        propres: Option<Object>,
        appelant: ObjectId,
    ) -> Result<ObjectId, Erreur> {
        if propres.is_none() {
            return Ok(appelant);
        }
        if let Entry::Vacant(place) = parcours.portees.entry(porteur) {
            place.insert(self.portee(propres.as_ref())?);
        }
        Ok(porteur)
    }

    /// Garde ces ressources, et prévoit de lire les flux qu'elles contiennent.
    fn citer(
        &mut self,
        parcours: &mut Parcours,
        portee: ObjectId,
        noms: &[Nom],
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
                p.gardes.insert((categorie, nom.clone()));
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
            Ok(b"Image") => {}
            Ok(b"Form") => parcours.a_lire.push((id, portee)),
            _ => return Err(Erreur::PagesImpossibles),
        }
        Ok(())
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
    /// toutes les pages : ils ne doivent rien afficher d'autre que des tracés.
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
            let noms = self.noms_du_flux(glyphe)?;
            if noms
                .iter()
                .any(|(c, _)| ["XObject", "Font", "Pattern"].contains(c))
            {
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

    /// Annotation réduite à son aspect. `None` si elle disparaît.
    fn annotation(
        &self,
        annotation: &Object,
        parcours: &mut Parcours,
    ) -> Result<Option<Dictionary>, Erreur> {
        let Some(annotation) = self.lire(Some(annotation))? else {
            return Ok(None);
        };
        let annotation = annotation.as_dict().map_err(refus)?;
        let genre = annotation
            .get(b"Subtype")
            .and_then(Object::as_name)
            .map_err(refus)?;
        let action = self.lien_web(annotation)?;
        if genre == b"Link" && action.is_none() {
            return Ok(None);
        }

        let mut propre = annotation.clone();
        let apparence = self.apparence(annotation, parcours)?;
        if genre == b"Widget" {
            if apparence.is_none() || self.perimees {
                return self.champ_sans_apparence(annotation);
            }
            // PDFium n'affiche pas un champ hors d'un formulaire, que la copie n'a
            // plus : son apparence devient un simple tampon
            garder_cles(&mut propre, &CLES_CHAMP);
            propre.set("Subtype", "Stamp");
        } else {
            garder_cles(&mut propre, &CLES_ANNOTATION);
            if let Some(action) = action {
                propre.set("A", action);
            }
        }
        if let Some(apparence) = apparence {
            propre.set("AP", apparence);
        }
        Ok(Some(propre))
    }

    /// Un champ visible sans apparence à jour disparaîtrait du résultat : c'est refusé.
    fn champ_sans_apparence(&self, champ: &Dictionary) -> Result<Option<Dictionary>, Erreur> {
        const MASQUE: i64 = 2 | 32;
        let drapeaux = self.lire(champ.get(b"F").ok())?;
        let drapeaux = drapeaux.and_then(|f| f.as_i64().ok()).unwrap_or(0);
        let cadre = self.lire(champ.get(b"Rect").ok())?;
        let vide = cadre.is_some_and(|c| {
            let cotes = c.as_array().map(Vec::as_slice).unwrap_or_default();
            let cotes: Vec<_> = cotes.iter().filter_map(|c| c.as_float().ok()).collect();
            matches!(cotes[..], [x0, y0, x1, y1] if x0 == x1 || y0 == y1)
        });
        // La valeur ou le décor peuvent venir du parent, perdu par la copie
        let decor = self.lire(champ.get(b"MK").ok())?;
        let decore = decor.is_some_and(|d| {
            let visibles = ["BC", "BG", "CA", "I"];
            d.as_dict()
                .is_ok_and(|d| visibles.iter().any(|c| d.has(c.as_bytes())))
        });
        let rempli = decore || champ.has(b"V") || champ.has(b"Parent");
        if rempli && !vide && drapeaux & MASQUE == 0 {
            return Err(Erreur::PagesImpossibles);
        }
        Ok(None)
    }

    /// Action `URI`, sans les actions qui la suivent.
    fn lien_web(&self, annotation: &Dictionary) -> Result<Option<Dictionary>, Erreur> {
        let Some(Object::Dictionary(mut action)) = self.lire(annotation.get(b"A").ok())? else {
            return Ok(None);
        };
        if action.get(b"S").and_then(Object::as_name).ok() != Some(b"URI") {
            return Ok(None);
        }
        garder_cles(&mut action, &["S", "URI", "IsMap"]);
        Ok(Some(action))
    }

    /// Apparences de l'annotation, dont les flux restent à lire.
    fn apparence(
        &self,
        annotation: &Dictionary,
        parcours: &mut Parcours,
    ) -> Result<Option<Dictionary>, Erreur> {
        let Some(Object::Dictionary(mut apparence)) = self.lire(annotation.get(b"AP").ok())? else {
            return Ok(None);
        };
        garder_cles(&mut apparence, &["N", "R", "D"]);
        for (_, etats) in &apparence {
            match self.lire(Some(etats))? {
                Some(Object::Stream(_)) => {
                    let flux = self.identifiant(etats)?;
                    parcours.a_lire.push((flux, parcours.page));
                }
                // Une case à cocher a un flux par état
                Some(Object::Dictionary(etats)) => {
                    for (_, etat) in &etats {
                        if self.lire(Some(etat))?.is_some() {
                            let flux = self.identifiant(etat)?;
                            parcours.a_lire.push((flux, parcours.page));
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(apparence.has(b"N").then_some(apparence))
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

fn decoder(flux: &Stream) -> Result<Vec<u8>, Erreur> {
    // `lopdf` ne suit pas une référence ici, et rendrait un contenu faux
    for cle in [b"Filter".as_slice(), b"DecodeParms"] {
        if flux.dict.get(cle).is_ok_and(|v| v.as_reference().is_ok()) {
            return Err(Erreur::PagesImpossibles);
        }
    }
    flux.get_plain_content_with_limit(DEFAULT_MAX_DECOMPRESSED_SIZE)
        .map_err(refus)
}

/// Ressources citées par un contenu.
///
/// Chaque opérateur ne cherche que dans sa catégorie : une police et l'image
/// d'une autre page peuvent porter le même nom.
fn noms_cites(contenu: &[u8]) -> Result<Vec<Nom>, Erreur> {
    let mut noms: HashSet<Nom> = COULEURS_PAR_DEFAUT
        .iter()
        .map(|c| ("ColorSpace", c.as_bytes().to_vec()))
        .collect();
    let contenu = Content::decode_strict(contenu).map_err(refus)?;
    for operation in &contenu.operations {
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
                for cle in [b"CS".as_slice(), b"ColorSpace"] {
                    let espace = match image.dict.get(cle) {
                        Ok(Object::Array(liste)) => liste.as_slice(),
                        Ok(seul) => std::slice::from_ref(seul),
                        Err(_) => &[],
                    };
                    let cites = espace.iter().filter_map(|o| o.as_name().ok());
                    noms.extend(cites.map(|nom| ("ColorSpace", nom.to_vec())));
                }
                continue;
            }
            _ => continue,
        };
        if let Some(nom) = operandes.iter().rev().find_map(|o| o.as_name().ok()) {
            noms.insert((categorie, nom.to_vec()));
        }
    }
    Ok(noms.into_iter().collect())
}
