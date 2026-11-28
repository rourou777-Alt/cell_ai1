use crate::{
    cell::components::{CellId, CellState, Energy, GridPosition},
    config::Config,
};
use bevy::prelude::*;

pub fn energy_scale(energy: Energy) -> f32 {
    energy.0.max(0.0).sqrt().max(0.25)
}

pub fn role_color(state: CellState) -> [f32; 3] {
    match state {
        CellState::Idle => [0.5, 0.5, 0.5],
        CellState::Active => [0.2, 0.8, 0.3],
    }
}

pub fn add_cell_sprites(mut commands: Commands, cells: Query<Entity, Added<CellId>>) {
    for entity in &cells {
        commands
            .entity(entity)
            .insert(Sprite::from_color(Color::WHITE, Vec2::splat(18.0)));
    }
}

pub fn update_cell_sprites(
    config: Res<Config>,
    mut cells: Query<(
        &CellState,
        &Energy,
        &GridPosition,
        &mut Sprite,
        &mut Transform,
    )>,
) {
    for (state, energy, position, mut sprite, mut transform) in &mut cells {
        let [red, green, blue] = role_color(*state);
        sprite.color = Color::srgb(red, green, blue);
        sprite.custom_size = Some(Vec2::splat(
            18.0 * energy_scale(Energy(energy.0 / crate::sim::MAX_ENERGY)),
        ));
        transform.translation = Vec3::new(
            (position.x as f32 - config.grid_width as f32 / 2.0) * 28.0,
            (position.y as f32 - config.grid_height as f32 / 2.0) * 28.0,
            0.0,
        );
    }
}
