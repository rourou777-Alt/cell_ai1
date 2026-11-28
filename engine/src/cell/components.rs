use bevy::prelude::Component;

#[derive(Debug, Clone, Copy, Component, PartialEq, Eq, Hash)]
pub struct CellId(pub u32);

#[derive(Debug, Clone, Copy, Component, PartialEq, Eq)]
pub enum CellState {
    Idle,
    Active,
}

#[derive(Debug, Default, Clone, Copy, Component)]
pub struct Workload(pub f32);

#[derive(Debug, Clone, Copy, Component)]
pub struct Energy(pub f32);

#[derive(Debug, Clone, Copy, Component, PartialEq, Eq)]
pub struct GridPosition {
    pub x: u32,
    pub y: u32,
}
