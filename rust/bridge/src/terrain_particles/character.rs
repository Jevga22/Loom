use super::rig::LoomRigVector;
use crate::{LoomBridgeAnswer, keep, with};
use loom_render::scene_pictures::Walker;
use std::sync::Mutex;

type State = Mutex<Walker>;

pub fn create(
    input: &[u8],
    half: LoomRigVector,
    offset: LoomRigVector,
    mask: u32,
    extent: f32,
) -> LoomBridgeAnswer {
    keep(
        |_| 1,
        || {
            if !extent.is_finite() || extent < 0.02 {
                return None;
            }
            let walker = loom_runtime::session::packet::value(input, |values, v| {
                Walker::from_value(values, v, half.into(), offset.into(), mask, extent)
            })?;
            Some(Mutex::new(walker))
        },
    )
}

pub fn update<T>(id: u64, action: impl FnOnce(&mut Walker) -> T) -> Option<T> {
    with(id, |state: &State| {
        state.lock().ok().map(|mut v| action(&mut v))
    })?
}

pub fn step(world: u64, body: i32, id: u64, dt: f32) {
    update(id, |actor| {
        loom_physics_ffi::protocol::with_world(world, |w| actor.step(w, body, dt))
    });
}
