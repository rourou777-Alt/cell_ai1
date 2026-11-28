use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Resource, Serialize, Deserialize)]
pub struct MissionGoal {
    pub target: f32,
    pub progress: f32,
    #[serde(default)]
    pub completed: bool,
}

impl MissionGoal {
    pub fn is_complete(&self) -> bool {
        self.progress >= self.target
    }
}
