use crate::terrain_particles::rig::{
    LoomRigMatrix as Matrix, LoomRigVector as Vector,
};
use loom_render::scene_pictures::Camera;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SceneLens {
    pub shift_x: f32,
    pub shift_y: f32,
    pub fov: f32,
    pub ortho: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ViewPlanes {
    pub planes: [[f32; 4]; 6],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct View {
    pub matrix: Matrix,
    pub frustum: ViewPlanes,
    pub right: Vector,
    pub up: Vector,
    pub distance: f32,
}

impl SceneLens {
    #[inline(always)]
    fn camera(self) -> Camera {
        Camera {
            shift: [self.shift_x, self.shift_y],
            fov: self.fov,
            ortho_size: (self.ortho > 0.).then_some(self.ortho),
            ..Camera::default()
        }
    }

    pub fn lens(self, distance: f32, aspect: f32) -> Matrix {
        self.camera().lens(distance, aspect).into()
    }

    #[inline(always)]
    pub fn view(self, position: Vector, target: Vector, up: Vector, w: f32, h: f32) -> View {
        let projection = Camera {
            position: position.into(),
            target: target.into(),
            up: up.into(),
            ..self.camera()
        }
        .project([w, h]);
        View {
            matrix: projection.matrix.into(),
            frustum: ViewPlanes {
                planes: projection.planes,
            },
            right: projection.right.into(),
            up: projection.up.into(),
            distance: projection.distance,
        }
    }
}

use crate::{LoomBridgeAnswer, keep, with};
use loom_render::scene_pictures::{GameCamera, GameCommand};
use loom_runtime::{model::Value, session::packet};
use std::sync::Mutex;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Look {
    pub eye: Vector,
    pub target: Vector,
    pub up: Vector,
    pub fov: f32,
    pub settled: bool,
}

pub fn rig() -> LoomBridgeAnswer {
    keep(|_| 1, || Some(Mutex::new(GameCamera::default())))
}

pub fn update<T>(id: u64, action: impl FnOnce(&mut GameCamera) -> T) -> Option<T> {
    with(id, |state: &Mutex<GameCamera>| {
        state.lock().ok().map(|mut camera| action(&mut camera))
    })?
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Settings {
    pub position: Vector,
    pub target: Vector,
    pub offset: Vector,
    pub lens: SceneLens,
    pub smoothing: f32,
    pub needs_velocity: bool,
}

pub fn configure(id: u64, input: &[u8], seed: u64, active: bool, reset: bool) -> Settings {
    packet::value(input, |values, value| {
        let read = |game: &mut GameCamera| {
            game.configure_follow(values, value, seed, active, reset);
            let c = game.camera;
            Settings {
                position: c.position.into(),
                target: c.target.into(),
                offset: game.follow.map_or([0., 7., 7.], |f| f.offset).into(),
                lens: SceneLens {
                    shift_x: c.shift[0],
                    shift_y: c.shift[1],
                    fov: c.fov,
                    ortho: c.ortho_size.unwrap_or(0.),
                },
                smoothing: game.rig.smoothing,
                needs_velocity: game.rigged,
            }
        };
        if id == 0 { Some(read(&mut GameCamera::default())) } else { update(id, read) }
    }).flatten().unwrap_or_default()
}

pub fn command(id: u64, input: &[u8], shake: bool) {
    packet::value(input, |values, value| {
        let Value::List(range) = value else { return None };
        let name = if shake { "g3d.cameraShake" } else { "g3d.setCamera" };
        let action = GameCommand::read(name, values.list(range).ok()?, values, |_| None)?;
        update(id, |game| match action {
            GameCommand::Shake(amount) => game.shake(amount),
            GameCommand::SetCamera(view) => game.override_view = view,
            GameCommand::Navigate { .. } => {}
        })
    });
}

pub fn look(id: u64, eye: Vector, target: Vector, fov: f32, position: Vector, velocity: Vector, found: bool, moving: bool, dt: f64, preview: bool) -> Look {
    let translate = |game: &mut GameCamera| {
        game.camera.position = eye.into();
        game.camera.target = target.into();
        game.camera.fov = fov;
        let view = game.look_at_target(found.then(|| position.into()), dt, |_| moving.then(|| velocity.into()));
        Look {
            eye: view.position.into(),
            target: view.target.into(),
            up: view.up.into(),
            fov: view.fov,
            settled: game.settled,
        }
    };
    update(id, |game| {
        if preview { translate(&mut game.clone()) } else { translate(game) }
    }).unwrap_or_default()
}
