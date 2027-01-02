//! Lecture d'un contenu avec une mémoire bornée.
//!
//! `lopdf` garde en mémoire tout ce qui précède un opérateur, et chaque valeur y
//! occupe des centaines d'octets : quelques Mo de `[]` suffisent à épuiser la
//! mémoire. Le contenu lui est donc donné par tranches.

use lopdf::content::{Content, Operation};

use super::refus;
use crate::Erreur;

/// Taille à partir de laquelle une tranche s'arrête, à la fin d'une opération.
const TRANCHE: usize = 256 * 1024;
/// Valeurs qu'une tranche peut contenir. Une seule opération peut dépasser
/// `TRANCHE`, mais pas cette limite.
const VALEURS_MAX: usize = 1_000_000;

/// Appelle `visiter` pour chaque opération. Un contenu mal formé est refusé.
///
/// La découpe n'a pas besoin d'être juste pour borner la mémoire : `lopdf` ne voit
/// jamais plus d'une tranche. Mal placée, elle donne une tranche mal formée.
pub(super) fn parcourir(
    contenu: &[u8],
    visiter: &mut dyn FnMut(&Operation) -> Result<(), Erreur>,
) -> Result<(), Erreur> {
    // La lecture s'arrête en silence à la première erreur : elle doit atteindre ce
    // repère, ajouté à la fin. Le contenu ne doit donc pas pouvoir l'imiter
    const REPERE: &str = "FinDuContenu";
    if contenu
        .windows(REPERE.len())
        .any(|mot| mot == REPERE.as_bytes())
    {
        return Err(Erreur::PagesImpossibles);
    }
    let mut reste = contenu;
    while !reste.is_empty() {
        let (tranche, suite) = reste.split_at(fin_de_tranche(reste));
        reste = suite;
        if valeurs(tranche) > VALEURS_MAX {
            return Err(Erreur::PagesImpossibles);
        }
        let mut octets = tranche.to_vec();
        octets.push(b'\n');
        octets.extend(REPERE.as_bytes());
        let mut complet = false;
        for operation in Content::decode_iter(&octets) {
            let operation = operation.map_err(refus)?;
            if operation.operator == REPERE {
                complet = operation.operands.is_empty();
            } else {
                visiter(&operation)?;
            }
        }
        if !complet {
            return Err(Erreur::PagesImpossibles);
        }
    }
    Ok(())
}

/// Nombre maximal de valeurs que `lopdf` peut lire dans ces octets, où qu'elles
/// soient : compter aussi l'intérieur des textes ne fait que surestimer.
fn valeurs(octets: &[u8]) -> usize {
    let mut nombre = 0;
    let mut chiffre = false;
    for c in octets {
        let suite = chiffre;
        chiffre = c.is_ascii_digit();
        // `t`, `f` et `n` commencent `true`, `false` et `null`
        nombre += usize::from(b"/(<[+-.tfn".contains(c) || (chiffre && !suite));
    }
    nombre
}

/// Fin de la première opération qui termine après `TRANCHE` octets.
fn fin_de_tranche(octets: &[u8]) -> usize {
    let mut i = 0;
    // Tableaux et dictionnaires ouverts
    let mut ouverts = 0usize;
    while i < octets.len() {
        let debut = i;
        i += 1;
        match octets[debut] {
            b'%' => i = sauter(octets, i, |c| c != b'\r' && c != b'\n'),
            b'(' => i = fin_du_texte(octets, i),
            b'<' if octets.get(i) == Some(&b'<') => {
                ouverts += 1;
                i += 1;
            }
            b'<' => i = sauter(octets, i, |c| c != b'>'),
            b'>' if octets.get(i) == Some(&b'>') => {
                ouverts = ouverts.saturating_sub(1);
                i += 1;
            }
            b'[' => ouverts += 1,
            b']' => ouverts = ouverts.saturating_sub(1),
            b'/' => i = sauter(octets, i, ordinaire),
            c if ordinaire(c) => {
                i = sauter(octets, i, ordinaire);
                let mot = &octets[debut..i];
                let operateur = (c.is_ascii_alphabetic() || c == b'\'' || c == b'"')
                    && !matches!(mot, b"true" | b"false" | b"null");
                if !operateur || ouverts > 0 {
                    continue;
                }
                if mot == b"BI" {
                    i = fin_de_l_image(octets, i);
                }
                if i >= TRANCHE {
                    return i;
                }
            }
            _ => {}
        }
    }
    octets.len()
}

/// Caractère d'un nombre, d'un nom ou d'un opérateur.
fn ordinaire(c: u8) -> bool {
    !blanc(c) && !b"()<>[]{}/%".contains(&c)
}

fn blanc(c: u8) -> bool {
    matches!(c, 0 | b'\t' | b'\n' | 12 | b'\r' | b' ')
}

fn sauter(octets: &[u8], debut: usize, garder: impl Fn(u8) -> bool) -> usize {
    let longueur = octets[debut..].iter().take_while(|c| garder(**c)).count();
    debut + longueur
}

/// Les parenthèses s'emboîtent, et `\` protège le caractère suivant.
fn fin_du_texte(octets: &[u8], mut i: usize) -> usize {
    let mut ouvertes = 1;
    while i < octets.len() && ouvertes > 0 {
        match octets[i] {
            b'\\' => i += 1,
            b'(' => ouvertes += 1,
            b')' => ouvertes -= 1,
            _ => {}
        }
        i += 1;
    }
    i.min(octets.len())
}

/// `EI` peut apparaître par hasard dans les données : ce qui suit le vrai est du
/// texte lisible.
fn fin_de_l_image(octets: &[u8], debut: usize) -> usize {
    let lisible = |c: &u8| (blanc(*c) && *c != 0) || matches!(c, b' '..=b'~');
    let trouve = octets[debut..].windows(3).enumerate().find(|(i, mot)| {
        let suite = &octets[debut + i + 3..];
        blanc(mot[0])
            && &mot[1..] == b"EI"
            && suite.first().is_none_or(|c| blanc(*c))
            && suite.iter().take(10).all(lisible)
    });
    trouve.map_or(octets.len(), |(i, _)| debut + i + 3)
}
