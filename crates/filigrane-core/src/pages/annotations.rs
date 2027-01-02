//! Annotations d'une page gardée : réduites à ce qui s'affiche.

use lopdf::{Dictionary, Object};

use super::{garder_cles, refus, Nettoyage, Parcours};
use crate::Erreur;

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

impl Nettoyage {
    /// Annotation réduite à son aspect. `None` si elle disparaît.
    pub(super) fn annotation(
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
        let visible = self.visible(annotation)?;
        if let Some(apparence) = apparence.as_ref().filter(|_| visible) {
            self.exiger_etat(annotation, apparence)?;
        }
        if genre == b"Widget" {
            if apparence.is_none() || self.original.perimees {
                return self.champ_sans_apparence(annotation, visible);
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

    /// Ni cachée, ni réduite à rien.
    fn visible(&self, annotation: &Dictionary) -> Result<bool, Erreur> {
        const CACHEE: i64 = 2 | 32;
        let drapeaux = self.lire(annotation.get(b"F").ok())?;
        let drapeaux = drapeaux.and_then(|f| f.as_i64().ok()).unwrap_or(0);
        let cadre = self.lire(annotation.get(b"Rect").ok())?;
        let vide = cadre.is_some_and(|c| {
            let cotes = c.as_array().map(Vec::as_slice).unwrap_or_default();
            let cotes: Vec<_> = cotes.iter().filter_map(|c| c.as_float().ok()).collect();
            matches!(cotes[..], [x0, y0, x1, y1] if x0 == x1 || y0 == y1)
        });
        Ok(!vide && drapeaux & CACHEE == 0)
    }

    /// Une case à cocher sans état `AS` suit sa valeur ou celle de son parent, que
    /// la copie perd : elle pourrait se décocher.
    fn exiger_etat(&self, annotation: &Dictionary, apparence: &Dictionary) -> Result<(), Erreur> {
        let a_etats = matches!(
            self.lire(apparence.get(b"N").ok())?,
            Some(Object::Dictionary(_))
        );
        let etat = self.lire(annotation.get(b"AS").ok())?;
        let choisi = etat.is_some_and(|e| e.as_name().is_ok_and(|nom| !nom.is_empty()));
        if a_etats && !choisi {
            return Err(Erreur::PagesImpossibles);
        }
        Ok(())
    }

    /// Un champ visible sans apparence à jour disparaîtrait du résultat : c'est refusé.
    fn champ_sans_apparence(
        &self,
        champ: &Dictionary,
        visible: bool,
    ) -> Result<Option<Dictionary>, Erreur> {
        // La valeur ou le décor peuvent venir du parent, perdu par la copie
        let decor = self.lire(champ.get(b"MK").ok())?;
        let decore = decor.is_some_and(|d| {
            let visibles = ["BC", "BG", "CA", "I"];
            d.as_dict()
                .is_ok_and(|d| visibles.iter().any(|c| d.has(c.as_bytes())))
        });
        let rempli = decore || champ.has(b"V") || champ.has(b"Parent");
        if rempli && visible {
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
