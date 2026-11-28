use crate::core::rng::SeededRng;
use bevy::prelude::Component;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Component, Serialize, Deserialize)]
pub struct Genome {
    pub metabolism: f32,
    pub exploration: f32,
    pub cooperation: f32,
}

impl Genome {
    pub fn mutate(&mut self, rng: &mut SeededRng, strength: f32) {
        let strength = if strength.is_finite() { strength } else { 0.0 };
        self.metabolism = mutate_gene(self.metabolism, rng, strength);
        self.exploration = mutate_gene(self.exploration, rng, strength);
        self.cooperation = mutate_gene(self.cooperation, rng, strength);
    }
}

fn mutate_gene(value: f32, rng: &mut SeededRng, strength: f32) -> f32 {
    let value = if value.is_finite() { value } else { 0.0 };
    (value + (rng.next_f32() * 2.0 - 1.0) * strength).clamp(0.0, 1.0)
}

impl Default for Genome {
    fn default() -> Self {
        Self {
            metabolism: 0.2,
            exploration: 0.3,
            cooperation: 0.5,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutation_clamps_every_gene_to_the_supported_range() {
        let mut genome = Genome {
            metabolism: -1.0,
            exploration: 2.0,
            cooperation: f32::NAN,
        };
        genome.mutate(&mut SeededRng::new(1), f32::NAN);
        assert_eq!(genome.metabolism, 0.0);
        assert_eq!(genome.exploration, 1.0);
        assert_eq!(genome.cooperation, 0.0);
    }
}
