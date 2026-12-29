use super::Kept;
use crate::{LoomBridgeAnswer, find, keep, with_pair};
use loom_runtime::{
    display::physics_plans::{LetterBodies, Letters, letter_settings},
    session::packet::value,
};
use std::sync::Mutex;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Placement {
    x: f64,
    y: f64,
    clock: f64,
    used: usize,
    limit: usize,
    scale: f32,
}

#[repr(C)]
#[derive(Default)]
pub struct State {
    active: bool,
    snapping: bool,
    ground: bool,
    changed: bool,
}

struct Group {
    world: u64,
    scale: f32,
    letters: Mutex<Letters>,
}

pub fn begin(
    world: u64,
    p: Placement,
    bytes: &[u8],
    frames: &[[f64; 4]],
    ids: &mut [i32],
) -> LoomBridgeAnswer {
    keep(
        |_| frames.len(),
        || {
            if frames.len() != ids.len()
                || frames.len() > 4000
                || !p.clock.is_finite()
                || !p.x.is_finite()
                || !p.y.is_finite()
                || frames.iter().flatten().any(|n| !n.is_finite())
            {
                return None;
            }
            let settings = value(bytes, |v, r| letter_settings(v, r).ok())??;
            let kept = find::<Kept>(world)?;
            let mut solver = kept.lock().ok()?;
            let set = Letters::begin(
                &mut LetterBodies(&mut solver, false),
                frames,
                [p.x, p.y],
                p.scale,
                p.used,
                p.limit,
                settings,
                p.clock,
            )?;
            for (out, body) in ids.iter_mut().zip(set.bodies()) {
                *out = body;
            }
            Some(Group {
                world,
                scale: p.scale,
                letters: Mutex::new(set),
            })
        },
    )
}

pub fn step(world: u64, id: u64, alpha: f32, clock: f64, out: &mut [[f64; 4]]) -> Option<State> {
    if !alpha.is_finite() || !clock.is_finite() {
        return None;
    }
    with_pair::<Kept, Group, _>(world, id, |solver, group| {
        if group.world != world {
            return None;
        }
        let mut solver = solver.lock().ok()?;
        let mut set = group.letters.lock().ok()?;
        if set.transforms().len() != out.len() || out.is_empty() {
            return None;
        }
        let gravity = solver.def().gravity;
        let bodies = set.bodies().len();
        let others = solver.body_count().checked_sub(bodies)?;
        let joints = solver.joint_count();
        let shown = set.step(
            &mut LetterBodies(&mut solver, false),
            [gravity.x, gravity.y],
            group.scale,
            alpha,
            clock,
        );
        for (to, pose) in out.iter_mut().zip(shown) {
            *to = [
                pose.offset[0],
                pose.offset[1],
                pose.rotation[0],
                pose.rotation[1],
            ];
        }
        let active = !shown.is_empty();
        let left = set.bodies().len();
        Some(State {
            active,
            snapping: left == 0,
            ground: solver.body_count() > others + left,
            changed: bodies != left || joints != solver.joint_count(),
        })
    })?
}

#[test]
fn letter_group_keeps_the_world_and_output_paired_until_snap() {
    let open = || super::open(super::Kernels::default()).id;
    let world = open();
    let other = open();
    let spec = b"LPI1\x07\0\0\0\0";
    let frames = [[10., 20., 40., 100.], [60., 20., 40., 100.]];
    let mut ids = [-1; 2];
    let place = Placement {
        x: 5.,
        y: 7.,
        clock: 0.,
        used: 0,
        limit: 2,
        scale: 50.,
    };
    let full = Placement { used: 1, ..place };
    assert_eq!(
        begin(world, full, spec, &frames, &mut ids).state,
        crate::REFUSED
    );
    assert_eq!(
        begin(world, place, &[], &frames, &mut ids).state,
        crate::REFUSED
    );
    assert_eq!(ids, [-1; 2]);
    let group = begin(world, place, spec, &frames, &mut ids);
    assert_eq!(group.state, crate::DONE);
    assert_eq!(ids, [0, 1]);
    let mut out = [[0.; 4]; 2];
    assert!(step(other, group.id, 1., 0., &mut out).is_none());
    assert!(step(world, group.id, 1., 0., &mut out[..1]).is_none());
    assert!(step(world, group.id, 1., f64::NAN, &mut out).is_none());
    let first = step(world, group.id, 1., 0., &mut out).unwrap();
    assert!(first.ground && first.changed && first.active && !first.snapping);
    let kept = find::<Kept>(world).unwrap();
    for (i, x) in [35., 85.].into_iter().enumerate() {
        let position = kept.lock().unwrap().position(ids[i]);
        assert_eq!(
            out[i],
            [
                position.x as f64 * 50. - x,
                position.y as f64 * 50. - 77.,
                1.,
                0.
            ]
        );
        assert!(out[i][0].abs() < 1e-5 && out[i][1].abs() < 1e-5);
    }
    let snap = step(world, group.id, 1., 0.26, &mut out).unwrap();
    assert!(!snap.ground && snap.changed && snap.active && snap.snapping);
    assert!(!step(world, group.id, 1., 0.39, &mut out).unwrap().active);
    assert_eq!(kept.lock().unwrap().body_count(), 1);
    assert!(crate::free(group.id) && crate::free(world) && crate::free(other));
}
