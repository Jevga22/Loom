use super::rig::{LoomRigPose, LoomRigQuaternion, LoomRigVector};
use crate::{LoomBridgeAnswer, keep, with};
use loom_render::scene_pictures::Vehicle;
use std::sync::Mutex;

#[repr(C)]
#[derive(Default)]
pub struct Stats {
    speed: f32,
    wheels: usize,
    contacts: usize,
    steer: f32,
}

pub fn create(input: &[u8], body: i32, extent: f32) -> LoomBridgeAnswer {
    keep(
        |_| 1,
        || {
            if !extent.is_finite() || extent < 0.02 || body < 0 {
                return None;
            }
            let vehicle = loom_runtime::session::packet::value(input, |values, v| {
                Vehicle::from_value(values, v, body, extent)
            })?;
            Some(Mutex::new(vehicle))
        },
    )
}

pub fn update<T>(id: u64, action: impl FnOnce(&mut Vehicle) -> T) -> Option<T> {
    with(id, |state: &Mutex<Vehicle>| {
        state.lock().ok().map(|mut v| action(&mut v))
    })?
}

pub fn step(world: u64, id: u64, dt: f32) {
    update(id, |car| {
        loom_physics_ffi::protocol::with_world(world, |w| car.advance(w, dt))
    });
}

pub fn placement(id: u64, index: usize, p: LoomRigVector, q: LoomRigQuaternion) -> LoomRigPose {
    update(id, |car| car.placement(index, p.into(), q.into()))
        .flatten()
        .map(|(t, r)| LoomRigPose {
            translation: t.into(),
            rotation: r.into(),
            scale: [1.; 3].into(),
        })
        .unwrap_or_default()
}

pub fn stats(id: u64, velocity: LoomRigVector, rotation: LoomRigQuaternion) -> Stats {
    update(id, |car| {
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
