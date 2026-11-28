use bevy::prelude::Component;
use std::collections::VecDeque;

#[derive(Debug, Clone, Component)]
pub struct CellMemory<T> {
    pub short_term: VecDeque<T>,
    pub capacity: usize,
}

impl<T> CellMemory<T> {
    pub fn new(capacity: usize) -> Self {
        Self {
            short_term: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    pub fn remember(&mut self, item: T) {
        if self.short_term.len() == self.capacity {
            self.short_term.pop_front();
        }
        self.short_term.push_back(item);
    }
}
