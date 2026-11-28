use bevy::prelude::Resource;
use std::time::Duration;

#[derive(Debug, Clone, Copy, Resource)]
pub struct TickRate(pub f32);

impl TickRate {
    pub fn interval(self) -> Duration {
        Duration::from_secs_f32(1.0 / self.0.max(f32::EPSILON))
    }
}

#[derive(Debug, Clone, Copy, Resource)]
pub struct SimulationSpeed(pub f32);
