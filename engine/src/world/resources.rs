use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceNode {
    pub amount: f32,
    pub capacity: f32,
    pub regeneration_per_tick: f32,
}

impl ResourceNode {
    pub fn regenerate(&mut self) {
        self.amount = (self.amount + self.regeneration_per_tick).min(self.capacity);
    }

    pub fn take(&mut self, requested: f32) -> f32 {
        let received = requested.max(0.0).min(self.amount);
        self.amount -= received;
        received
    }
}
