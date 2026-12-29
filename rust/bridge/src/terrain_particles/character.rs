use loom_physics_ffi::protocol::{self, Drivers, World};
use loom_render::scene_pictures::{Vehicle, Walker};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Actors {
    pub walkers: BTreeMap<i32, Walker>,
    pub vehicles: BTreeMap<i32, Vehicle>,
}

impl Drivers for Actors {
    fn step(&mut self, world: &mut World, dt: f32) {
        for (&body, walker) in &mut self.walkers {
            walker.step(world, body, dt);
        }
        for car in self.vehicles.values_mut() {
            car.advance(world, dt);
        }
    }

    fn remove(&mut self, body: i32) {
        self.walkers.remove(&body);
        self.vehicles.remove(&body);
    }
}

pub fn update<T>(world: u64, body: i32, action: impl FnOnce(&mut Walker) -> T) -> Option<T> {
    protocol::drive(world, |actors: &mut Actors| actors.walkers.get_mut(&body).map(action))?
}
