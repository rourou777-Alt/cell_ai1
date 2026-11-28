use crate::cell::components::Energy;

pub fn consume_energy(energy: &mut Energy, amount: f32) -> bool {
    energy.0 = (energy.0 - amount.max(0.0)).max(0.0);
    energy.0 > 0.0
}
