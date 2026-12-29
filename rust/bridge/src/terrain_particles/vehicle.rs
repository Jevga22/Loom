use super::rig::{LoomRigPose, LoomRigQuaternion, LoomRigVector};
use super::character::Actors;
use loom_render::scene_pictures::Vehicle;
use loom_physics_ffi::protocol;

#[repr(C)]
#[derive(Default)]
pub struct Stats {
    speed: f32,
    wheels: usize,
    contacts: usize,
    steer: f32,
}

pub fn update<T>(world: u64, body: i32, action: impl FnOnce(&mut Vehicle) -> T) -> Option<T> {
    protocol::drive(world, |actors: &mut Actors| actors.vehicles.get_mut(&body).map(action))?
}

pub fn placement(id: u64, body: i32, index: usize, p: LoomRigVector, q: LoomRigQuaternion) -> LoomRigPose {
    update(id, body, |car| car.placement(index, p.into(), q.into()))
        .flatten()
        .map(|(t, r)| LoomRigPose {
            translation: t.into(),
            rotation: r.into(),
            scale: [1.; 3].into(),
        })
        .unwrap_or_default()
}

pub fn stats(id: u64, body: i32, velocity: LoomRigVector, rotation: LoomRigQuaternion) -> Stats {
    update(id, body, |car| {
        let (speed, wheels, contacts, steer) = car.status(velocity.into(), rotation.into());
        Stats {
            speed,
            wheels,
            contacts,
            steer,
        }
    })
    .unwrap_or_default()
}
