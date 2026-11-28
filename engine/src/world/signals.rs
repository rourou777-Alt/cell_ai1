use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Resource, Serialize, Deserialize)]
pub struct PheromoneField {
    pub width: usize,
    pub height: usize,
    pub values: Vec<f32>,
}

impl PheromoneField {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            values: vec![0.0; width * height],
        }
    }

    pub fn decay(&mut self, factor: f32) {
        let factor = factor.clamp(0.0, 1.0);
        self.values.iter_mut().for_each(|value| *value *= factor);
    }
}
