use crate::cell::{components::CellState, genome::Genome};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Rest,
    Explore,
    Work,
}

pub fn decide(state: CellState, genome: &Genome, energy: f32) -> Action {
    if energy <= 0.0 {
        Action::Rest
    } else if state == CellState::Active || genome.exploration > 0.5 {
        Action::Work
    } else {
        Action::Explore
    }
}
