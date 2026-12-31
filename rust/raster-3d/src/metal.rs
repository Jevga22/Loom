mod ascii;
mod blur;
mod cards;
mod commands;
mod gloss;
mod letters;
mod pipelines;
mod plan;
mod programs;
mod resources;

pub use ascii::{Ascii, Fine};
pub use commands::{Command, Format, Load, Pass, SHADER_UNIFORMS, Sampler, Slot, Stage, check, words};
pub use pipelines::{ASCII, PLAIN, library, table};
pub use programs::{Bound, Paint, Program, Sprites};
pub use resources::{Numbers, Resource, Sheet, Upload};

use crate::{Error, IDENTITY, Scene, Surface};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQUENCE: AtomicU64 = AtomicU64::new(1);
const MAX_BUFFER: usize = 256 << 20;
const UNIFORMS: usize = 1024;

pub(super) fn next_resource() -> u64 {
    SEQUENCE.fetch_add(1, Ordering::Relaxed)
}

#[derive(Default)]
pub struct Draw {
    bytes: Vec<u8>,
    commands: Vec<Command>,
    resources: Vec<Resource>,
}

#[derive(Clone, Debug, Default)]
pub struct Shot {
    pub size: [usize; 2],
    pub tilt: Option<[f32; 4]>,
    pub moves: bool,
    pub ascii: Option<Ascii>,
}

#[derive(Default)]
pub struct Frames {
    letters: Option<letters::Letters>,
    shown: Option<Arc<Draw>>,
    spare: Option<Arc<Draw>>,
}

impl Frames {
    pub fn shown(&self) -> Option<&Arc<Draw>> {
        self.shown.as_ref()
    }

    pub fn draw(&mut self, scene: &Scene, shot: &Shot) -> Result<&Arc<Draw>, Error> {
        letters::Letters::refresh(&mut self.letters, &scene.detail)?;
        let mut next = self.spare.take().unwrap_or_default();
        if Arc::get_mut(&mut next).is_none() {
            next = Arc::default();
        }
        let draw = Arc::get_mut(&mut next).ok_or(Error::Limit)?;
        draw.write(scene, shot, self.letters.as_ref().map(|letters| &letters.sheet))?;
        self.spare = self.shown.replace(next);
        self.shown.as_ref().ok_or(Error::Limit)
    }
}

fn floats(bytes: &mut Vec<u8>, values: impl IntoIterator<Item = f32>) {
    bytes.extend(values.into_iter().flat_map(f32::to_le_bytes));
}

fn vector([x, y, z]: [f32; 3], w: f32) -> [f32; 4] {
    [x, y, z, w]
}

fn uniforms(scene: &Scene, bytes: &mut Vec<u8>) {
    let view = &scene.view;
    let light = &view.light;
    let detail = &scene.detail;
    let phase = detail.phases;
    let shadow = scene.shadow();
    let points = light.points.len().min(4);
    let contacts = light.contacts.len().min(8);
    let ripples = detail.water.ripples.len().min(4);
    let mut u = [[0.; 4]; UNIFORMS / 16];
    u[..4].copy_from_slice(&view.view_proj);
    if view.linear {
        u[4] = vector(view.eye, 1.);
        u[5] = vector(view.right, 0.);
        u[6] = vector(view.up, 0.);
        u[7] = vector(light.ambient, points as f32);
        u[8] = vector(light.towards_sun, 0.);
        u[9] = vector(light.sun, 0.);
        for (i, point) in light.points.iter().take(points).enumerate() {
            u[10 + i] = vector(point.position, point.range);
            u[14 + i] = vector(point.color, 0.);
        }
        return floats(bytes, u.into_iter().flatten());
    }
    u[4..8].copy_from_slice(&shadow.map_or(IDENTITY, |s| s.matrix));
    u[8] = vector(view.eye, 1.);
    u[9] = vector(light.towards_sun.map(|v| -v), f32::from(shadow.is_some()));
    u[10] = vector(light.sun, 0.);
    u[11] = vector(light.ambient, points as f32);
    u[12] = vector(light.fog_color, 1.);
    let [near, far] = light.fog.unwrap_or_default();
    u[13] = [near, far, f32::from(light.fog.is_some()), 1024.];
    for (i, point) in light.points.iter().take(points).enumerate() {
        u[14 + i] = vector(point.position, point.range);
        u[18 + i] = vector(point.color, 0.);
    }
    u[22] = [(detail.time % 4096.) as f32, view.vignette, ripples as f32, contacts as f32];
    for (i, &[x, z]) in detail.water.ripples.iter().take(ripples).enumerate() {
        u[23 + i] = [x, 0., z, 1.];
    }
    u[27] = shadow.map_or([0., 0., light.strength, 1.], |s| [s.texel, s.bias, light.strength, light.shadow_ambient]);
    for (k, contact) in light.contacts.iter().take(contacts).enumerate() {
        u[28 + k * 2..30 + k * 2].copy_from_slice(&contact.endpoints());
    }
    for (k, &[x, z, radius]) in detail.pushers.iter().take(4).enumerate() {
        u[44 + k] = [x, 0., z, radius];
    }
    u[48] = vector(view.right, 0.);
    u[49] = vector(view.up, 0.);
    u[50] = [phase.direction[0], phase.direction[2], phase.wind as f32, detail.water.rain];
    u[51] = [light.mist, detail.frost, phase.gust as f32, detail.wetness];
    if let Some(clouds) = &light.clouds {
        u[52..54].copy_from_slice(&clouds.uniforms());
    }
    u[54] = [
        (detail.time / 4096.).floor() as f32,
        (phase.gust_turns / 4096.).floor() as f32,
        phase.gust_turns.rem_euclid(4096.) as f32,
        phase.sway as f32,
    ];
    floats(bytes, u.into_iter().flatten());
}

fn marks(style: u8, set: u8) -> u32 {
    let set = u32::from(set);
    (set & 3) << 26 | u32::from(style & 7) << 28 | (set >> 2) << 31
}

fn parameters(surface: &Surface, model: bool) -> u32 {
    let byte = |value: f32| (value * 255.).round().clamp(0., 255.) as u32;
    let flags = if model {
        u32::from(surface.texture.is_some()) << 4
            | u32::from(!surface.culls) << 5
            | u32::from(surface.normal_map.is_some()) << 24
            | u32::from(surface.finish_map.is_some()) << 25
    } else {
        0
    };
    let material = if surface.kind == 3 {
        surface
            .glyph
            .filter(|&k| k < 128)
            .map_or(1 | 128 << 8, |k| 3 | (k as u32) << 8 | ((surface.motion * 8.).clamp(0., 255.) as u32) << 16)
    } else {
        u32::from(surface.kind) | byte(1. - surface.gloss) << 8 | byte(surface.metalness) << 16
    };
    material
        | flags
        | u32::from(surface.casts) << 2
        | u32::from(surface.receives) << 3
        | marks(surface.ascii_style, surface.ascii_set)
}

impl Draw {
    pub fn new(bytes: Vec<u8>, commands: Vec<Command>) -> Result<Self, Error> {
        check(&commands, bytes.len(), &[])?;
        Ok(Self { bytes, commands, resources: Vec::new() })
    }

    pub fn describes(scene: &Scene) -> bool {
        let detail = &scene.detail;
        scene.instances.iter().all(|item| {
            item.surface.shader.is_none() && (item.surface.paint.is_none() || item.mesh.0.model.is_none())
        }) && (scene.view.ascii || detail.sprites_behind.is_none() && detail.sprites_in_front.is_none())
    }

    fn write(&mut self, scene: &Scene, shot: &Shot, sheet: Option<&Sheet>) -> Result<(), Error> {
        self.bytes.clear();
        self.commands.clear();
        self.resources.clear();
        let glyphs = &scene.detail.glyphs;
        if glyphs.len() > 128 || glyphs.iter().any(|glyph| glyph.weight > 2 || !(1..=16).contains(&glyph.codes.len())) {
            return Err(Error::InvalidTexture);
        }
        self.bytes.try_reserve(UNIFORMS + scene.instances.len().min(20_000) * 80).map_err(|_| Error::Limit)?;
        uniforms(scene, &mut self.bytes);
        plan::Plan::new(&mut self.bytes, &mut self.commands, &mut self.resources).scene(scene, shot, sheet)?;
        if self.bytes.len() > MAX_BUFFER {
            return Err(Error::Limit);
        }
        self.resources.sort_unstable_by_key(Resource::id);
        self.resources.dedup_by_key(|resource| resource.id());
        check(&self.commands, self.bytes.len(), &self.resources)
    }

    pub fn size(&self) -> [usize; 2] {
        match self.commands.first() {
            Some(&Command::Surface { size, .. }) => size,
            _ => [0; 2],
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    pub fn resources(&self) -> &[Resource] {
        &self.resources
    }

    pub fn pipelines(&self) -> u64 {
        self.commands.iter().fold(0, |bits, command| match command {
            Command::Pipeline(pipeline) => bits | 1 << *pipeline as u64,
            Command::Program { .. } => bits | PLAIN,
            _ => bits,
        })
    }
}

#[cfg(test)]
mod tests;
