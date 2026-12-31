use super::pipelines::{Pipeline, Row, SHADER, STRIP};
use super::resources::{Resource, stride};
use crate::{Error, MAX_SIDE, Wrap, WrapMode};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Slot {
    Screen,
    Color,
    Depth,
    Shadow,
    Scene,
    SceneDepth,
    Info,
    Dog,
    Edge,
    Ink,
    Paper,
    FineInk,
    FinePaper,
    Half,
    Quarter,
    Eighth,
    Sixteenth,
    Smaller,
    Smallest,
}

const SLOTS: usize = 19;

impl Slot {
    pub(super) const BLURS: [Self; 6] =
        [Self::Half, Self::Quarter, Self::Eighth, Self::Sixteenth, Self::Smaller, Self::Smallest];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum Format {
    None = 0,
    Alpha = 10,
    Real = 55,
    Rgba = 70,
    Bgra = 80,
    BgraLinear = 81,
    Depth = 252,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Load {
    Anything = 0,
    Kept = 1,
    Cleared = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Depth {
    Nearer = 1,
    Behind = 3,
    Any = 7,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Cull {
    None = 0,
    Front = 1,
    Back = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Stage {
    Vertex = 0,
    Fragment = 1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sampler(u16);

impl Sampler {
    const LINEAR: u16 = 1 << 4;
    const NEAREST_LEVEL: u16 = 1 << 5;
    const BETWEEN_LEVELS: u16 = 2 << 5;
    pub const PLAIN: Self = Self(5 | Self::LINEAR);
    pub const SHADOW: Self = Self(5 | Self::LINEAR | 1 << 8);
    pub const LETTERS: Self = Self(5 | Self::LINEAR | Self::BETWEEN_LEVELS | 1 << 7);
    pub const SPRITE: Self = Self(5 | Self::LINEAR | Self::NEAREST_LEVEL);

    pub fn of(wrap: Wrap) -> Self {
        Self(wrap.u as u16 | (wrap.v as u16) << 2 | Self::LINEAR)
    }

    pub fn map(wrap: WrapMode, filter: crate::Filter) -> Self {
        let wrap = wrap as u16 | (wrap as u16) << 2;
        Self(wrap | match filter {
            crate::Filter::Nearest => 0,
            crate::Filter::Linear => Self::LINEAR,
            crate::Filter::Trilinear => Self::LINEAR | Self::BETWEEN_LEVELS,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pass {
    pub colors: [Option<Slot>; 2],
    pub resolve: Option<Slot>,
    pub depth: Option<Slot>,
    pub load: Load,
    pub keeps_depth: bool,
    pub clear: [[f32; 4]; 2],
}

impl Pass {
    pub fn of(colors: [Option<Slot>; 2], load: Load) -> Self {
        Self { colors, resolve: None, depth: None, load, keeps_depth: false, clear: [[0.; 4]; 2] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Surface { size: [usize; 2], linear: bool, is_read: bool, keeps: u8 },
    Target { slot: Slot, format: Format, size: [usize; 2], samples: u8, is_passing: bool },
    Pass(Pass),
    End,
    Pipeline(Pipeline),
    Program { pipeline: Pipeline, id: u64 },
    Raster { depth: Depth, cull: Cull, is_biased: bool },
    Scissor { left: usize, top: usize, width: usize, height: usize },
    Buffer { stage: Stage, index: u8, offset: usize, stride: usize, count: usize },
    Mesh(u64),
    Texture { index: u8, id: u64, is_decoded: bool },
    Shown { index: u8, slot: Slot },
    Sampler { index: u8, sampler: Sampler },
    Draw { vertices: usize, instances: usize },
    Strip { instances: usize },
    Indexed { count: usize, instances: usize },
    Shader(u8),
    Uniforms { offset: usize },
    Kept { slot: Slot, key: u64 },
}

pub(super) const REGISTERS: usize = 40;
pub const SHADER_UNIFORMS: usize = 160;

impl Command {
    pub(super) fn register(self) -> Option<usize> {
        Some(match self {
            Self::Pipeline(_) | Self::Program { .. } => 0,
            Self::Raster { .. } => 1,
            Self::Scissor { .. } => 2,
            Self::Mesh(_) => 3,
            Self::Buffer { stage, index, .. } => 4 + stage as usize * 8 + usize::from(index & 7),
            Self::Texture { index, .. } | Self::Shown { index, .. } => 20 + usize::from(index & 7),
            Self::Sampler { index, .. } => 28 + usize::from(index & 7),
            _ => return None,
        })
    }

    pub(super) fn shared(self) -> Option<usize> {
        match self {
            Self::Mesh(_) => Some(4),
            Self::Buffer { stage: Stage::Vertex, index: 0, .. } => Some(3),
            _ => None,
        }
    }

    fn write(self, words: &mut Vec<u64>) {
        let pair = |[a, b]: [usize; 2]| (a as u64) << 32 | (b as u64) << 48;
        let slot = |slot: Option<Slot>| slot.map_or(0xff, |slot| slot as u64);
        match self {
            Self::Surface { size, linear, is_read, keeps } => {
                let flags = u64::from(linear) << 8 | u64::from(is_read) << 16 | u64::from(keeps) << 24;
                words.push(1 | flags | pair(size));
            }
            Self::Target { slot, format, size, samples, is_passing } => {
                let kind = u64::from(samples) << 16 | u64::from(is_passing) << 24;
                words.extend([2 | (slot as u64) << 8 | kind | pair(size), format as u64]);
            }
            Self::Pass(pass) => {
                let [first, second] = pass.colors.map(slot);
                let depth = slot(pass.depth) << 32 | u64::from(pass.keeps_depth) << 48;
                words.push(3 | first << 8 | second << 16 | slot(pass.resolve) << 24 | depth | (pass.load as u64) << 40);
                for color in pass.clear {
                    let [r, g, b, a] = color.map(|part| u64::from(part.to_bits()));
                    words.extend([r | g << 32, b | a << 32]);
                }
            }
            Self::End => words.push(4),
            Self::Pipeline(pipeline) => words.push(5 | (pipeline as u64) << 8),
            Self::Program { pipeline, id } => words.extend([15 | (pipeline as u64) << 8, id]),
            Self::Raster { depth, cull, is_biased } => {
                words.push(6 | (depth as u64) << 8 | (cull as u64) << 16 | u64::from(is_biased) << 24);
            }
            Self::Scissor { left, top, width, height } => {
                words.extend([7 | pair([left, top]), pair([width, height])]);
            }
            Self::Buffer { stage, index, offset, stride, count } => {
                let place = u64::from(index) | (stage as u64) << 4;
                words.extend([8 | place << 8 | (stride as u64) << 16 | (offset as u64) << 32, count as u64]);
            }
            Self::Mesh(id) => words.extend([9, id]),
            Self::Texture { index, id, is_decoded } => {
                words.extend([10 | u64::from(index) << 8 | u64::from(is_decoded) << 16, id]);
            }
            Self::Shown { index, slot } => words.push(11 | u64::from(index) << 8 | (slot as u64) << 16),
            Self::Sampler { index, sampler } => words.push(12 | u64::from(index) << 8 | u64::from(sampler.0) << 16),
            Self::Draw { vertices, instances } => words.extend([13 | (vertices as u64) << 32, instances as u64]),
            Self::Strip { instances } => words.extend([13 | 1 << 8 | 4 << 32, instances as u64]),
            Self::Indexed { count, instances } => words.extend([14 | (count as u64) << 32, instances as u64]),
            Self::Shader(index) => words.push(16 | u64::from(index) << 8),
            Self::Uniforms { offset } => words.push(17 | (offset as u64) << 32),
            Self::Kept { slot, key } => words.extend([18 | (slot as u64) << 8, key]),
        }
    }
}

pub fn words(commands: &[Command]) -> Vec<u64> {
    let mut words = Vec::with_capacity(commands.len() * 2);
    commands.iter().for_each(|command| command.write(&mut words));
    words
}

#[derive(Clone, Copy)]
struct Picture {
    size: [usize; 2],
    format: Format,
    samples: u8,
    is_passing: bool,
}

struct Open {
    size: [usize; 2],
    formats: [Format; 3],
    samples: u8,
    row: Option<&'static Row>,
    is_shader: bool,
    is_set: bool,
    bound: [[[usize; 2]; 8]; 2],
    pictures: [u32; 2],
    mesh: Option<usize>,
    slots: [Option<Slot>; 4],
}

impl Open {
    fn reads(&self, row: &Row) -> Result<(), Error> {
        let given = self.bound[0].iter().take(4).chain(&self.bound[1]);
        let has_records = row.records.iter().zip(given).all(|(&size, given)| size == 0 || size == given[0]);
        let has_pictures = row.pictures.iter().zip(self.pictures).all(|(&wanted, bound)| wanted & !bound == 0);
        if has_records && has_pictures { Ok(()) } else { Err(Error::Limit) }
    }
}

pub fn check(commands: &[Command], bytes: usize, resources: &[Resource]) -> Result<(), Error> {
    let known: HashMap<u64, &Resource> = resources.iter().map(|resource| (resource.id(), resource)).collect();
    let mut pictures: [Option<Picture>; SLOTS] = [None; SLOTS];
    let mut open: Option<Open> = None;
    let fits = |[width, height]: [usize; 2]| (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height);
    let sound = |is_sound: bool| if is_sound { Ok(()) } else { Err(Error::Limit) };
    sound(resources.iter().all(|resource| match resource {
        Resource::Texture(texture) => fits([texture.width(), texture.height()]),
        _ => true,
    }))?;
    for &command in commands {
        match command {
            Command::Surface { size, linear, .. } => {
                sound(open.is_none() && fits(size))?;
                let format = if linear { Format::BgraLinear } else { Format::Bgra };
                pictures[Slot::Screen as usize] = Some(Picture { size, format, samples: 1, is_passing: false });
            }
            Command::Target { slot, format, size, samples, is_passing } => {
                sound(open.is_none() && fits(size) && slot != Slot::Screen && format != Format::None)?;
                sound(matches!(samples, 1 | 4))?;
                pictures[slot as usize] = Some(Picture { size, format, samples, is_passing });
            }
            Command::Pass(pass) => {
                let slots = [pass.colors[0], pass.colors[1], pass.depth, pass.resolve];
                let used: Vec<_> = slots.iter().flatten().collect();
                sound(open.is_none() && used.iter().enumerate().all(|(i, slot)| !used[..i].contains(slot)))?;
                let picture = |slot: Option<Slot>| slot.map(|slot| pictures[slot as usize].ok_or(Error::Limit)).transpose();
                let [first, second, depth] = [pass.colors[0], pass.colors[1], pass.depth].map(picture);
                let shown = [first?, second?, depth?];
                let Some(like) = shown.iter().flatten().next().copied() else { return Err(Error::Limit) };
                sound(shown.iter().flatten().all(|one| one.size == like.size && one.samples == like.samples))?;
                let is_sound = |(one, is_depth, is_read): (Option<Picture>, bool, bool)| {
                    one.is_none_or(|one| (one.format == Format::Depth) == is_depth && !(one.is_passing && is_read))
                };
                let is_kept = pass.load == Load::Kept;
                let [first, second, depth] = shown;
                let uses = [(first, false, is_kept), (second, false, is_kept), (depth, true, pass.keeps_depth)];
                sound(uses.into_iter().all(is_sound))?;
                if let Some(whole) = picture(pass.resolve)? {
                    sound(like.samples == 4 && whole.samples == 1 && whole.size == like.size && whole.format == like.format)?;
                }
                sound(pass.clear.iter().flatten().all(|part| part.is_finite()))?;
                open = Some(Open {
                    size: like.size,
                    formats: shown.map(|one| one.map_or(Format::None, |one| one.format)),
                    samples: like.samples,
                    row: None,
                    is_shader: false,
                    is_set: false,
                    bound: Default::default(),
                    pictures: [0; 2],
                    mesh: None,
                    slots,
                });
            }
            Command::End => {
                open.take().ok_or(Error::Limit)?;
            }
            Command::Kept { slot, .. } => sound(open.is_none() && pictures[slot as usize].is_some())?,
            _ => {
                let open = open.as_mut().ok_or(Error::Limit)?;
                match command {
                    Command::Pipeline(pipeline) => {
                        let row = pipeline.row();
                        sound(!matches!(pipeline, Pipeline::Material | Pipeline::Sprites))?;
                        sound(row.formats == open.formats && row.samples == open.samples)?;
                        open.row = Some(row);
                    }
                    Command::Program { pipeline, id } => {
                        let row = pipeline.row();
                        let is_known = |resource: &&Resource| matches!(resource, Resource::Program(program) if program.pipeline == pipeline);
                        sound(known.get(&id).is_some_and(is_known))?;
                        sound(row.formats == open.formats && row.samples == open.samples)?;
                        open.row = Some(row);
                    }
                    Command::Shader(_) => {
                        sound(SHADER.formats == open.formats && SHADER.samples == open.samples)?;
                        open.row = Some(&SHADER);
                        open.is_shader = true;
                    }
                    Command::Uniforms { offset } => {
                        sound(open.is_shader && offset.is_multiple_of(16))?;
                        sound(offset.checked_add(SHADER_UNIFORMS).is_some_and(|end| end <= bytes))?;
                        open.is_set = true;
                    }
                    Command::Raster { .. } => open.is_set = true,
                    Command::Scissor { left, top, width, height } => {
                        let end = |from: usize, side: usize| from.checked_add(side).ok_or(Error::Limit);
                        sound(width > 0 && height > 0)?;
                        sound(end(left, width)? <= open.size[0] && end(top, height)? <= open.size[1])?;
                    }
                    Command::Buffer { stage, index, offset, stride, count } => {
                        let end = stride.checked_mul(count).and_then(|size| size.checked_add(offset));
                        sound(index < 8 && count > 0 && stride > 0 && stride <= usize::from(u16::MAX))?;
                        sound(offset.is_multiple_of(16) && end.is_some_and(|end| end <= bytes))?;
                        open.bound[stage as usize][usize::from(index)] = [stride, count];
                        open.mesh = open.mesh.filter(|_| stage != Stage::Vertex || index != 0);
                    }
                    Command::Mesh(id) => {
                        let Some(Resource::Mesh(mesh)) = known.get(&id) else { return Err(Error::InvalidMesh) };
                        open.mesh = Some(mesh.indices().len());
                        open.bound[0][0] = [stride(mesh), 0];
                    }
                    Command::Texture { index, id, is_decoded } => {
                        let is_picture = |resource: &&Resource| matches!(resource, Resource::Texture(_) | Resource::Sheet(_)) || !is_decoded && matches!(resource, Resource::Numbers(_));
                        sound(index < 8 && known.get(&id).is_some_and(is_picture))?;
                        open.pictures[0] |= 1 << index;
                    }
                    Command::Shown { index, slot } => {
                        sound(index < 8 && pictures[slot as usize].is_some_and(|picture| picture.samples == 1))?;
                        sound(!open.slots.contains(&Some(slot)))?;
                        open.pictures[0] |= 1 << index;
                    }
                    Command::Sampler { index, .. } => {
                        sound(index < 8)?;
                        open.pictures[1] |= 1 << index;
                    }
                    Command::Strip { instances } => {
                        let row = open.row.ok_or(Error::Limit)?;
                        let given = open.bound[0][1][1];
                        let most = if open.is_shader && given > 0 { given } else { 1 << 24 };
                        sound(open.is_set && (open.is_shader || row.stepped == Some(STRIP)))?;
                        sound((1..=most).contains(&instances))?;
                        open.reads(row)?;
                    }
                    Command::Draw { vertices: count, instances } | Command::Indexed { count, instances } => {
                        let is_indexed = matches!(command, Command::Indexed { .. });
                        let row = open.row.ok_or(Error::Limit)?;
                        sound(open.is_set && count > 0 && count.is_multiple_of(3) && count <= u32::MAX as usize)?;
                        sound(row.stepped != Some(STRIP))?;
                        open.reads(row)?;
                        let most = row.stepped.map_or(1 << 24, |place| open.bound[0][place][1]);
                        sound((1..=most).contains(&instances))?;
                        let is_alone = row.records[0] == 0 || row.stepped == Some(0);
                        sound(if is_indexed { open.mesh.is_some_and(|indices| count <= indices) } else { is_alone })?;
                    }
                    _ => return Err(Error::Limit),
                }
            }
        }
    }
    sound(open.is_none())
}
