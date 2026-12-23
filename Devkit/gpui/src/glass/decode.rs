use super::{
    cache::{Cache, Fresh},
    table::{self, Kind, Slot},
};
use gpui::{
    BackdropEffect, Bounds, EffectBinding, EffectBlend, EffectContents, EffectFormat, EffectImage,
    EffectStep, EffectTarget, EffectTexture, ScaledPixels, point, size,
};
use std::rc::Rc;

pub const MAGIC: u32 = 0x4c47_4c31;
pub const MAX_BYTES: usize = 64 << 20;
pub const MAX_SIDE: u32 = 16384;
pub const MAX_TEXTURES: usize = 64;
pub const MAX_IMAGES: usize = 64;
pub const MAX_STEPS: usize = 256;
pub const MAX_TOTAL_STEPS: usize = 1024;
pub const MAX_TEXTURE_BYTES: u64 = 1 << 30;
const MAX_BINDINGS: usize = 9;
const MAX_UNIFORM: usize = 16384;
const MAX_STORAGE: usize = 1 << 16;
const MAX_WORKGROUPS: u32 = MAX_SIDE.div_ceil(8) + 1;
const MAX_COORDINATE: f32 = 1e6;
const MAX_ELEMENTS: f32 = 16.;
const ELEMENT_COUNT: usize = 130;
const MAX_SEGMENTS: f32 = 2048.;
const MAX_SIGMA: f32 = 32.;
const TEXTURE_BYTES: usize = 16;
const IMAGE_BYTES: usize = 32;
const STEP_BYTES: usize = 40;
const BINDING_BYTES: usize = 4;

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(length)?;
        let slice = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(slice)
    }

    fn word(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn wide(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn scalar(&mut self) -> Option<f32> {
        self.word().map(f32::from_bits)
    }

    fn rectangle(&mut self) -> Option<[f32; 4]> {
        Some([
            self.scalar()?,
            self.scalar()?,
            self.scalar()?,
            self.scalar()?,
        ])
    }

    fn count(&mut self, limit: usize, record: usize) -> Option<usize> {
        let count = self.word()? as usize;
        self.fits(count, limit, record)
    }

    fn fits(&self, count: usize, limit: usize, record: usize) -> Option<usize> {
        (count <= limit && count.checked_mul(record)? <= self.bytes.len() - self.at)
            .then_some(count)
    }

    fn floats(&mut self, limit: usize) -> Option<Rc<[f32]>> {
        let count = self.count(limit, 4)?;
        let data = self.take(count * 4)?;
        Some(
            data.as_chunks::<4>()
                .0
                .iter()
                .map(|word| f32::from_le_bytes(*word))
                .collect(),
        )
    }
}

#[derive(Default)]
struct Budget {
    steps: usize,
    texture_bytes: u64,
}

impl Budget {
    fn texture(&mut self, texture: &EffectTexture) -> Option<u64> {
        let [width, height] = texture.size.map(u64::from);
        let texels: u64 = (0..texture.mip_levels)
            .map(|mip| (width >> mip).max(1) * (height >> mip).max(1))
            .sum();
        let bytes = texels * u64::from(texture.format.bytes_per_texel());
        self.texture_bytes += bytes;
        (self.texture_bytes <= MAX_TEXTURE_BYTES).then_some(bytes)
    }

    fn steps(&mut self, count: usize) -> Option<()> {
        self.steps += count;
        (self.steps <= MAX_TOTAL_STEPS).then_some(())
    }
}

fn texture(reader: &mut Reader, budget: &mut Budget) -> Option<(EffectTexture, u64)> {
    let size = [reader.word()?, reader.word()?];
    let format = match reader.word()? {
        0 => EffectFormat::Rgba8Unorm,
        1 => EffectFormat::Rgba16Float,
        2 => EffectFormat::R32Float,
        3 => EffectFormat::R8Unorm,
        _ => return None,
    };
    let mip_levels = reader.word()?;
    let sized = size.iter().all(|side| (1..=MAX_SIDE).contains(side));
    let chain = 32 - size[0].max(size[1]).leading_zeros();
    if !sized || !(1..=chain).contains(&mip_levels) {
        return None;
    }
    let texture = EffectTexture {
        size,
        format,
        mip_levels,
    };
    let bytes = budget.texture(&texture)?;
    Some((texture, bytes))
}

fn textures(reader: &mut Reader, count: usize, budget: &mut Budget) -> Option<Vec<EffectTexture>> {
    let mut textures = Vec::with_capacity(count);
    for _ in 0..count {
        textures.push(texture(reader, budget)?.0);
    }
    Some(textures)
}

struct Scope<'a> {
    textures: &'a [EffectTexture],
    images: &'a [Rc<EffectImage>],
    image: Option<EffectFormat>,
}

fn steps(
    reader: &mut Reader,
    count: usize,
    scope: &Scope,
    budget: &mut Budget,
) -> Option<Vec<EffectStep>> {
    budget.steps(count)?;
    let mut steps = Vec::with_capacity(count);
    for _ in 0..count {
        steps.push(step(reader, scope)?);
    }
    Some(steps)
}

fn step(reader: &mut Reader, scope: &Scope) -> Option<EffectStep> {
    let kind = reader.word()?;
    let shader_number = reader.word()?;
    let entry = table::entry(shader_number, reader.word()?)?;
    let shader = table::shader(shader_number)?;
    let target = match (reader.word()?, reader.word()?, reader.word()?) {
        (0, 0, 0) if scope.image.is_none() => EffectTarget::Frame,
        (1, index, mip)
            if scope
                .textures
                .get(index as usize)
                .is_some_and(|texture| mip < texture.mip_levels) =>
        {
            EffectTarget::Texture {
                index: index as usize,
                mip,
            }
        }
        (2, 0, 0) if scope.image.is_some() => EffectTarget::Image,
        _ => return None,
    };
    let written = match target {
        EffectTarget::Frame => None,
        EffectTarget::Texture { index, .. } => Some(scope.textures[index].format),
        EffectTarget::Image => scope.image,
    };
    match (kind, entry.kind) {
        (0, Kind::Compute(name)) => {
            let workgroups = [reader.word()?, reader.word()?];
            if written.is_none()
                || !workgroups
                    .iter()
                    .all(|side| (1..=MAX_WORKGROUPS).contains(side))
            {
                return None;
            }
            let bindings = bindings(reader, scope, entry.slots, target, written)?;
            Some(EffectStep::Compute {
                shader,
                entry: name,
                bindings,
                target,
                workgroups,
            })
        }
        (1, Kind::Draw(vertex, fragment)) => {
            let blend = match reader.word()? {
                0 => EffectBlend::Replace,
                1 => EffectBlend::SourceOver,
                _ => return None,
            };
            let first = reader.word()?;
            let count = reader.word()?;
            let has_area = reader.word()?;
            let area = reader.rectangle()?;
            let area = match has_area {
                0 => None,
                1 => Some(bounds(area)?),
                _ => return None,
            };
            let drawable = matches!(
                written,
                None | Some(EffectFormat::Rgba8Unorm | EffectFormat::Rgba16Float)
            );
            if !drawable
                || first > 4
                || !(1..=4).contains(&count)
                || (written.is_none() && area.is_none())
            {
                return None;
            }
            let bindings = bindings(reader, scope, entry.slots, target, written)?;
            let vertices = first..first + count;
            Some(EffectStep::Draw {
                shader,
                vertex,
                fragment,
                bindings,
                target,
                blend,
                vertices,
                area,
            })
        }
        _ => None,
    }
}

fn bounds([x, y, width, height]: [f32; 4]) -> Option<Bounds<ScaledPixels>> {
    let placed = [x, y].iter().all(|v| v.abs() <= MAX_COORDINATE);
    let sized = [width, height]
        .iter()
        .all(|v| (0. ..=MAX_COORDINATE).contains(v));
    (placed && sized).then(|| {
        Bounds::new(
            point(ScaledPixels(x), ScaledPixels(y)),
            size(ScaledPixels(width), ScaledPixels(height)),
        )
    })
}

fn bindings(
    reader: &mut Reader,
    scope: &Scope,
    slots: &[Slot],
    target: EffectTarget,
    written: Option<EffectFormat>,
) -> Option<Vec<EffectBinding>> {
    if reader.count(MAX_BINDINGS, BINDING_BYTES)? != slots.len() {
        return None;
    }
    let mut bindings = Vec::with_capacity(slots.len());
    for &slot in slots {
        let binding = binding(reader, scope, target)?;
        let sampled = |format| slot == Slot::Loaded || format != EffectFormat::R32Float;
        let fits = match (slot, &binding) {
            (Slot::Sampled | Slot::Loaded, EffectBinding::Frame) => true,
            (
                Slot::Sampled | Slot::Loaded,
                EffectBinding::Texture(index) | EffectBinding::TextureMip(index, _),
            ) => sampled(scope.textures[*index].format),
            (Slot::Sampled | Slot::Loaded, EffectBinding::Image(image)) => {
                sampled(image.texture.format)
            }
            (Slot::Sampler, EffectBinding::LinearSampler) => true,
            (Slot::Uniform(length), EffectBinding::Uniform(values)) => values.len() >= length,
            (Slot::Storage(length), EffectBinding::Storage(values)) => values.len() >= length,
            (Slot::Output(format), EffectBinding::Target) => written == Some(format),
            _ => false,
        };
        if !fits {
            return None;
        }
        bindings.push(binding);
    }
    Some(bindings)
}

fn binding(reader: &mut Reader, scope: &Scope, target: EffectTarget) -> Option<EffectBinding> {
    Some(match reader.word()? {
        0 if scope.image.is_none() => EffectBinding::Frame,
        1 => {
            let index = reader.word()? as usize;
            scope.textures.get(index)?;
            if matches!(target, EffectTarget::Texture { index: written, .. } if written == index) {
                return None;
            }
            EffectBinding::Texture(index)
        }
        2 => {
            let index = reader.word()? as usize;
            let mip = reader.word()?;
            if mip >= scope.textures.get(index)?.mip_levels
                || target == (EffectTarget::Texture { index, mip })
            {
                return None;
            }
            EffectBinding::TextureMip(index, mip)
        }
        3 => EffectBinding::Image(scope.images.get(reader.word()? as usize)?.clone()),
        4 => EffectBinding::LinearSampler,
        5 => {
            let values = reader.floats(MAX_UNIFORM)?;
            let elements = values.get(ELEMENT_COUNT);
            if !values.len().is_multiple_of(4)
                || elements.is_some_and(|n| !(0. ..=MAX_ELEMENTS).contains(n))
            {
                return None;
            }
            EffectBinding::Uniform(values)
        }
        6 => {
            let values = reader.floats(MAX_STORAGE)?;
            let segments = values
                .first()
                .is_some_and(|n| (0. ..=MAX_SEGMENTS).contains(n));
            if !values.len().is_multiple_of(4) || !segments {
                return None;
            }
            EffectBinding::Storage(values)
        }
        7 if target != EffectTarget::Frame => EffectBinding::Target,
        _ => return None,
    })
}

fn blurs_within_limit(steps: &[EffectStep]) -> bool {
    steps.iter().all(|step| match step {
        EffectStep::Compute {
            entry: "blur_cs",
            bindings,
            ..
        } => match bindings.first() {
            Some(EffectBinding::Uniform(values)) => values
                .get(2)
                .is_some_and(|sigma| (0. ..=MAX_SIGMA).contains(sigma)),
            _ => false,
        },
        _ => true,
    })
}

struct Images<'a> {
    cache: &'a Cache,
    decoded: Vec<Rc<EffectImage>>,
    ids: Vec<u64>,
    fresh: Vec<Fresh>,
}

impl Images<'_> {
    fn read(&mut self, reader: &mut Reader, budget: &mut Budget) -> Option<()> {
        let id = reader.wide()?;
        if self.ids.contains(&id) {
            return None;
        }
        let start = reader.at;
        let (description, texture_bytes) = texture(reader, budget)?;
        let mut dependencies: Vec<Rc<EffectImage>> = Vec::new();
        let (contents, definition) = match reader.word()? {
            0 => {
                let length = reader.word()? as usize;
                let expected = u64::from(description.size[0])
                    * u64::from(description.size[1])
                    * u64::from(description.format.bytes_per_texel());
                if description.mip_levels != 1 || length as u64 != expected {
                    return None;
                }
                let pixels = reader.take(length)?;
                let padding = reader.take(length.next_multiple_of(4) - length)?;
                (Err(pixels), padding)
            }
            1 => {
                let count = reader.count(MAX_TEXTURES, TEXTURE_BYTES)?;
                let textures = textures(reader, count, budget)?;
                let count = reader.count(MAX_STEPS, STEP_BYTES)?;
                let scope = Scope {
                    textures: &textures,
                    images: &self.decoded,
                    image: Some(description.format),
                };
                let steps = steps(reader, count, &scope, budget)?;
                if !blurs_within_limit(&steps) {
                    return None;
                }
                for binding in steps.iter().flat_map(EffectStep::bindings) {
                    if let EffectBinding::Image(image) = binding
                        && !dependencies.iter().any(|known| Rc::ptr_eq(known, image))
                    {
                        dependencies.push(image.clone());
                    }
                }
                (Ok((textures, steps)), &reader.bytes[start..reader.at])
            }
            _ => return None,
        };
        let cached = match &contents {
            Err(pixels) => self.cache.find_pixels(id, description, pixels, definition),
            Ok(_) => self.cache.find_steps(id, definition, &dependencies),
        };
        let image = cached.unwrap_or_else(|| {
            let contents = match contents {
                Err(pixels) => EffectContents::Pixels(pixels.to_vec()),
                Ok((textures, steps)) => EffectContents::Steps { textures, steps },
            };
            let image = Rc::new(EffectImage {
                texture: description,
                contents,
            });
            self.fresh.push(Fresh {
                id,
                definition: definition.into(),
                dependencies,
                cost: (reader.at - start) as u64 + texture_bytes,
                image: image.clone(),
            });
            image
        });
        self.ids.push(id);
        self.decoded.push(image);
        Some(())
    }
}

pub fn decode(bytes: &[u8], cache: &mut Cache) -> Option<BackdropEffect> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let mut reader = Reader { bytes, at: 0 };
    if reader.word()? != MAGIC {
        return None;
    }
    let area = bounds(reader.rectangle()?)?;
    let sides = [area.size.width.0, area.size.height.0];
    if !sides
        .iter()
        .all(|side| *side > 0. && *side <= MAX_SIDE as f32)
    {
        return None;
    }
    let [texture_count, image_count, step_count] = [reader.word()?, reader.word()?, reader.word()?];
    let texture_count = reader.fits(texture_count as usize, MAX_TEXTURES, TEXTURE_BYTES)?;
    let image_count = reader.fits(image_count as usize, MAX_IMAGES, IMAGE_BYTES)?;
    let step_count = reader.fits(step_count as usize, MAX_STEPS, STEP_BYTES)?;
    let mut budget = Budget::default();
    let textures = textures(&mut reader, texture_count, &mut budget)?;
    let mut images = Images {
        cache,
        decoded: Vec::with_capacity(image_count),
        ids: Vec::with_capacity(image_count),
        fresh: Vec::new(),
    };
    for _ in 0..image_count {
        images.read(&mut reader, &mut budget)?;
    }
    let Images {
        decoded,
        ids,
        fresh,
        ..
    } = images;
    let scope = Scope {
        textures: &textures,
        images: &decoded,
        image: None,
    };
    let steps = steps(&mut reader, step_count, &scope, &mut budget)?;
    if reader.at != bytes.len() || !blurs_within_limit(&steps) {
        return None;
    }
    cache.commit(&ids, fresh);
    Some(BackdropEffect {
        bounds: area,
        textures,
        steps,
    })
}
