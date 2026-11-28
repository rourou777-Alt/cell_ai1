use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Coord {
    pub x: u32,
    pub y: u32,
}

#[derive(Debug, Clone, Resource, Serialize, Deserialize)]
pub struct CellGrid {
    pub width: u32,
    pub height: u32,
}

impl CellGrid {
    pub fn contains(&self, coord: Coord) -> bool {
        coord.x < self.width && coord.y < self.height
    }

    pub fn neighbors(&self, coord: Coord) -> Vec<Coord> {
        [
            coord.x.checked_sub(1).map(|x| Coord { x, y: coord.y }),
            (coord.x + 1 < self.width).then_some(Coord {
                x: coord.x + 1,
                y: coord.y,
            }),
            coord.y.checked_sub(1).map(|y| Coord { x: coord.x, y }),
            (coord.y + 1 < self.height).then_some(Coord {
                x: coord.x,
                y: coord.y + 1,
            }),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}
