use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, Resource, Serialize, Deserialize)]
pub struct Fitness {
    pub progress: f32,
    pub energy_efficiency: f32,
    pub survival_time: f32,
}

impl Fitness {
    pub fn score(self) -> f32 {
        self.progress + self.energy_efficiency + self.survival_time
    }
}
