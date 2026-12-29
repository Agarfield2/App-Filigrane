use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;

/// Assez pour toutes les lignes : au plus 10 divisions / 0,3 d'espacement = 34.
const LIGNES_MAX: usize = 40;

/// Part aléatoire du rendu « etat ». Rien ici ne dépend de la résolution :
/// l'aperçu et l'export d'une même graine donnent donc le même dessin.
#[derive(Debug, Clone, PartialEq)]
pub struct ParametresRendu {
    pub opacite: f32,
    /// Nombre de lignes par diagonale, avant espacement.
    pub divisions: f32,
    /// Position de la première ligne, en part d'interligne.
    pub decalage: f32,
    /// Teinte de chaque ligne ; les cinq passent avant de se répéter.
    pub teintes: Vec<u8>,
}

impl ParametresRendu {
    pub fn tirer(graine: u64, page: u32) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(graine);
        rng.set_stream(u64::from(page));
        let mut teintes = Vec::with_capacity(LIGNES_MAX);
        while teintes.len() < LIGNES_MAX {
            let mut bloc = [0, 1, 2, 3, 4];
            bloc.shuffle(&mut rng);
            teintes.extend(bloc);
        }
        Self {
            opacite: rng.random_range(0.52..=0.60),
            divisions: rng.random_range(8.0..=10.0),
            decalage: rng.random_range(0.3..=0.7),
            teintes,
        }
    }
}
