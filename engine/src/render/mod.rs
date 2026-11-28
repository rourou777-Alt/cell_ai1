pub mod cell_visuals;

use bevy::prelude::*;

pub struct CellRenderPlugin;

impl Plugin for CellRenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_camera).add_systems(
            Update,
            (
                cell_visuals::add_cell_sprites,
                cell_visuals::update_cell_sprites,
            ),
        );
    }
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}
