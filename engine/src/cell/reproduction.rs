use crate::{cell::genome::Genome, core::rng::SeededRng};

pub fn divide(parent: &Genome, rng: &mut SeededRng, mutation: f32) -> (Genome, Genome) {
    let mut offspring_a = parent.clone();
    let mut offspring_b = parent.clone();
    offspring_a.mutate(rng, mutation);
    offspring_b.mutate(rng, mutation);
    (offspring_a, offspring_b)
}
