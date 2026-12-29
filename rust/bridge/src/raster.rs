use crate::{LoomBridgeAnswer, find, keep};
use loom_raster_3d::*;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Window {
    renderer: Renderer,
    scene: Arc<Scene>,
}

pub fn gains() -> LoomBridgeAnswer {
    keep(|_| 0, || Some(Mutex::new(Vignette::default())))
}

pub fn vignette(id: u64, strength: f32, w: usize, h: usize, pixels: &mut [u8]) -> Option<usize> {
    let cache = find::<Mutex<Vignette>>(id)?;
    let mut gains = cache.lock().ok()?;
    gains.apply(strength, w, h, pixels).then(|| gains.used_bytes())
}

pub fn renderer() -> LoomBridgeAnswer {
    keep(|_| 0, || Some(Mutex::new(Window::default())))
}

pub fn bytes(id: u64) -> usize {
    find::<Mutex<Window>>(id)
        .and_then(|w| w.lock().ok().map(|w| w.renderer.bytes()))
        .unwrap_or_default()
}

pub fn mesh(kind: u32, vertices: Option<&[u32]>, indices: Option<&[u32]>) -> LoomBridgeAnswer {
    keep(
        |mesh: &Mesh| mesh.indices().len() / 3,
        || {
            let (words, indices) = vertices.zip(indices)?;
            if indices.len() > 12_000_000 || !indices.len().is_multiple_of(3) {
                return None;
            }
            match kind {
                2 if indices.is_empty() => return Mesh::smooth_tile(words, 0).ok(),
                3 if indices.is_empty() => return Mesh::block_tile(words).ok(),
                0 | 1 => (),
                _ => return None,
            }
            let stride = if kind == 0 { 5 } else { 16 };
            let count = words.len() / stride;
            if count > 12_000_000
                || !words.len().is_multiple_of(stride)
                || indices.iter().any(|&i| i as usize >= count)
            {
                return None;
            }
            let mut vertices = Vec::new();
            let mut bindings = Vec::new();
            vertices.try_reserve_exact(count).ok()?;
            if kind == 1 {
                bindings.try_reserve_exact(count).ok()?;
            }
            for row in words.chunks_exact(stride) {
                let mut r = Input(row);
                let position = r.vector()?;
                if kind == 0 {
                    let packed = r.word()?;
                    let normal = std::array::from_fn(|i| (packed >> (8 * i)) as i8 as f32 / 127.);
                    vertices.push(Vertex {
                        position,
                        normal,
                        color: r.word()?,
                        uv: [position[0] + 0.5, 0.5 - position[2]],
                    });
                } else {
                    let normal = r.vector()?;
                    let uv = r.vector()?;
                    let weights = r.vector()?;
                    let (lo, hi, card) = (r.word()?, r.word()?, r.word()?);
                    let joints = [lo as u16, (lo >> 16) as u16, hi as u16, (hi >> 16) as u16];
                    bindings.push(Binding {
                        joints,
                        weights,
                        card: [card as i16, (card >> 16) as i16],
                    });
                    vertices.push(Vertex {
                        position,
                        normal,
                        uv,
                        color: !r.word()?,
                    });
                }
            }
            if kind == 0 {
                Mesh::new(vertices, indices.to_vec()).ok()
            } else {
                Mesh::model(vertices, indices.to_vec(), bindings).ok()
            }
        },
    )
}

pub fn texture(kind: u32, width: usize, height: usize, data: Option<&[u8]>) -> LoomBridgeAnswer {
    if (2..=4).contains(&kind) {
        return keep(
            |_| 0,
            || {
                if [width, height] != [Glyph::WIDTH, Glyph::HEIGHT] {
                    return None;
                }
                if kind == 2 {
                    Glyph::new(data?).ok()
                } else {
                    Glyph::card(data?, kind == 4)
                }
            },
        );
    }
    keep(
        |_| 0,
        || {
            let bytes = data?;
            if bytes.len() > 256 << 20 || width.checked_mul(height)?.checked_mul(4)? != bytes.len()
            {
                return None;
            }
            match kind {
                0 => Texture::new(width, height, bytes.to_vec()).ok(),
                1 => Texture::sprite(width, height, bytes.to_vec()).ok(),
                _ => None,
            }
        },
    )
}

struct Input<'a>(&'a [u32]);

impl Input<'_> {
    fn word(&mut self) -> Option<u32> {
        self.0.split_off_first().copied()
    }
    fn count(&mut self, max: usize) -> Option<usize> {
        let n = self.word()? as usize;
        (n <= max).then_some(n)
    }
    fn id(&mut self) -> Option<u64> {
        Some(u64::from(self.word()?) | u64::from(self.word()?) << 32)
    }
    fn float(&mut self) -> Option<f32> {
        self.word().map(f32::from_bits)
    }
    fn double(&mut self) -> Option<f64> {
        self.id().map(f64::from_bits)
    }
    fn vector<const N: usize>(&mut self) -> Option<[f32; N]> {
        let (a, b) = self.0.split_first_chunk::<N>()?;
        self.0 = b;
        Some(a.map(f32::from_bits))
    }
    fn matrix(&mut self) -> Option<Matrix> {
        Some([
            self.vector()?,
            self.vector()?,
            self.vector()?,
            self.vector()?,
        ])
    }
    fn texture(&mut self) -> Option<Option<Texture>> {
        let id = self.id()?;
        if id == 0 {
            Some(None)
        } else {
            Some(Some((*find::<Texture>(id)?).clone()))
        }
    }
    fn wrap(&mut self) -> Option<Wrap> {
        let mode = |w| {
            Some(match w {
                0 => WrapMode::Repeat,
                1 => WrapMode::Clamp,
                2 => WrapMode::Mirror,
                _ => return None,
            })
        };
        Some(Wrap {
            u: mode(self.word()?)?,
            v: mode(self.word()?)?,
        })
    }
    fn map(&mut self) -> Option<Option<GlossMap>> {
        let Some(texture) = self.texture()? else {
            return Some(None);
        };
        let wrap = match self.word()? {
            0 => WrapMode::Clamp,
            1 => WrapMode::Repeat,
            2 => WrapMode::Mirror,
            3 => WrapMode::Zero,
            _ => return None,
        };
        let filter = match self.word()? {
            0 => Filter::Linear,
            1 => Filter::Nearest,
            2 => Filter::Trilinear,
            _ => return None,
        };
        Some(Some(GlossMap {
            texture,
            wrap,
            filter,
            transform: self.vector()?,
        }))
    }
    fn view(&mut self, view: &mut View) -> Option<()> {
        let flags = self.count(63)?;
        view.ascii = flags & 1 != 0;
        view.linear = flags & 2 != 0;
        view.clouds_moving = flags & 4 != 0;
        view.background = self.word()?;
        view.triangles = self.count(4_000_000)?;
        view.vignette = self.float()?;
        view.view_proj = self.matrix()?;
        view.eye = self.vector()?;
        view.right = self.vector()?;
        view.up = self.vector()?;
        let light = &mut view.light;
        light.sun = self.vector()?;
        light.ambient = self.vector()?;
        light.towards_sun = self.vector()?;
        light.points.clear();
        for _ in 0..self.count(4)? {
            light.points.push(PointLight {
                position: self.vector()?,
                range: self.float()?,
                color: self.vector()?,
            });
        }
        light.contacts.clear();
        for _ in 0..self.count(4)? {
            let (a, radius, b) = (self.vector()?, self.float()?, self.vector()?);
            light.contacts.push(Contact::new(a, b, radius));
        }
        light.fog_color = self.vector()?;
        light.mist = self.float()?;
        light.fog = if flags & 8 != 0 {
            Some(self.vector()?)
        } else {
            None
        };
        light.clouds = if flags & 16 != 0 {
            Some(Clouds::new(self.vector()?, self.vector()?))
        } else {
            None
        };
        light.projection = if flags & 32 != 0 {
            light.strength = self.float()?;
            light.shadow_ambient = self.float()?;
            Some(ShadowProjection {
                matrix: self.matrix()?,
                texel: self.float()?,
                bias: self.float()?,
            })
        } else {
            None
        };
        Some(())
    }

    fn instance(&mut self, linear: bool, pose: &mut Option<Arc<[Matrix]>>) -> Option<Instance> {
        let mut mesh = (*find::<Mesh>(self.id()?)?).clone();
        let transform = self.matrix()?;
        let color = self.word()?;
        let [kind, rough, metal, flags] = self.word()?.to_le_bytes();
        let mut s = Surface::new(kind, rough, metal);
        s.culls = flags & 1 != 0;
        s.flips_back = flags & 2 != 0;
        s.casts = flags & 4 != 0;
        s.receives = flags & 8 != 0;
        let [style, set, glyph, reserved] = self.word()?.to_le_bytes();
        if set > 7 || glyph > 128 || reserved > 2 || flags & 128 != 0 {
            return None;
        }
        (s.ascii_style, s.ascii_set) = (style, set);
        if reserved != 0 {
            let start = self.word()?;
            let end = self.word()?;
            if end < start || end > 8_000_000 || linear {
                return None;
            }
            if reserved == 1 {
                s.shader_range = Some(start..end);
            }
        }
        if glyph != 0 {
            s.glyph = Some(usize::from(glyph - 1));
            s.motion = self.float()?;
        }
        if flags & 16 != 0 {
            let n = self.count(256)?;
            if n != 0 {
                let matrices = (0..n).map(|_| self.matrix()).collect::<Option<Vec<_>>>()?;
                *pose = Some(matrices.into());
            }
            mesh = mesh.posed(Arc::clone(pose.as_ref()?)).ok()?;
        }
        if flags & 32 != 0 {
            s.texture = self.texture()?;
            s.normal_map = self.texture()?;
            s.normal_scale = self.float()?;
            s.finish_map = self.texture()?;
        }
        if flags & 64 != 0 {
            s.wrap = self.wrap()?;
            s.emission = self.vector()?;
            s.emission_texture = self.texture()?;
            s.emission_wrap = self.wrap()?;
            s.coverage = match self.word()? {
                0 => Coverage::Opaque,
                1 => Coverage::Mask(self.float()?),
                2 => Coverage::Blend,
                _ => return None,
            };
        }
        if linear {
            s.linear = Some(Gloss {
                texture: self.map()?,
                glow: self.map()?,
                emission: self.float()?,
                metalness: self.float()?,
                roughness: self.float()?,
                clearcoat: self.float()?,
                coat_roughness: self.float()?,
                fill: self.float()?,
                lit: self.count(1)? != 0,
            });
        }
        Some(Instance {
            mesh,
            transform,
            color,
            surface: s,
        })
    }

    fn details(&mut self, d: &mut Details) -> Option<()> {
        d.limits = match self.word()? {
            0 => DetailLimits::UNTRUSTED,
            1 => DetailLimits::USER,
            2 => DetailLimits::APP,
            _ => return None,
        };
        d.time = self.double()?;
        d.phases = Phases {
            gust: self.double()?,
            wind: self.double()?,
            gust_turns: self.double()?,
            sway: self.double()?,
            direction: self.vector()?,
        };
        d.frost = self.float()?;
        d.wetness = self.float()?;
        d.water.rain = self.float()?;
        for _ in 0..self.count(4)? {
            d.water.ripples.push(self.vector()?);
        }
        for _ in 0..self.count(4)? {
            d.pushers.push(self.vector()?);
        }
        for _ in 0..self.count(128)? {
            let [u, v, fill, grain] = self.vector()?;
            let [count, sparse, ink, mode] = self.vector()?;
            if !(0.0..=16.0).contains(&count) || !(0.0..=6.0).contains(&mode) {
                return None;
            }
            let mut codes = Vec::with_capacity(16);
            for _ in 0..4 {
                codes.extend(self.word()?.to_le_bytes());
            }
            codes.truncate(count as usize);
            let [cutout, ink_floor, light, _] = self.vector()?;
            let [rate, motion, wind, _] = self.vector()?;
            d.glyphs.push(GlyphMaterial {
                cell: [u, v],
                fill,
                grain,
                sparse,
                ink,
                water: mode >= 4.,
                weight: mode as u8 & 3,
                cutout,
                ink_floor,
                codes,
                live: LiveGlyphs {
                    rate,
                    motion,
                    wind,
                    light,
                },
            });
        }
        let mut remaining = d.limits.grass;
        for _ in 0..self.count(20_000)? {
            let transform = self.matrix()?;
            let color = self.word()?;
            let [weight, receives, ascii_style, ascii_set] = self.word()?.to_le_bytes();
            if weight > 2 || ascii_set > 7 {
                return None;
            }
            let sway = self.float()?;
            let [rate, motion, wind, _] = self.vector()?;
            let n = self.count(remaining)?;
            remaining -= n;
            let mut blades = Vec::new();
            for _ in 0..n {
                blades.push(GrassBlade {
                    root: self.vector()?,
                    height: self.float()?,
                    color: self.word()?,
                    glyph: self.word()?,
                });
            }
            d.grass.push(GrassField {
                transform,
                color,
                sway,
                weight,
                receives: receives != 0,
                ascii_style,
                ascii_set,
                live: LiveGlyphs {
                    rate,
                    motion,
                    wind,
                    light: 0.,
                },
                blades,
            });
        }
        for _ in 0..self.count(d.limits.particles * 4)? {
            let (centre, across, along, color) = (
                self.vector()?,
                self.vector()?,
                self.vector()?,
                self.vector()?,
            );
            let [code, lit, narrow, _] = self.word()?.to_le_bytes();
            d.particles.push(ParticleCard {
                centre,
                across,
                along,
                color,
                code,
                lit: lit != 0,
                narrow: narrow != 0,
            });
        }
        for _ in 0..self.count(20_000)? {
            let picture = self.texture()??;
            let extent = self.vector()?;
            let world = self.matrix()?;
            let color = self.word()?;
            let bevel = self.float()?;
            let shade = self.float()?;
            let [flags, ascii_style, ascii_set, _] = self.word()?.to_le_bytes();
            if ascii_set > 7 {
                return None;
            }
            d.panels.push(
                Panel {
                    picture,
                    extent,
                    world,
                    color,
                    bevel,
                    shade,
                    lit: flags & 1 != 0,
                    casts: flags & 2 != 0,
                    receives: flags & 4 != 0,
                    ascii_style,
                    ascii_set,
                }
                .with_shade(shade),
            );
        }
        for _ in 0..self.count(d.limits.emissions)? {
            let sprite = self.texture()??;
            let flags = self.count(3)?;
            let facing = if flags & 2 != 0 {
                Some(self.vector()?)
            } else {
                None
            };
            d.emitters.push(Emitter {
                sprite,
                place: self.vector()?,
                motion: self.vector()?,
                color: self.vector()?,
                extra: self.vector()?,
                additive: flags & 1 != 0,
                facing,
            });
        }
        for atlas in [&mut d.letters, &mut d.masks] {
            for _ in 0..self.count(768)? {
                let slot = self.count(767)?;
                let glyph = (*find::<Glyph>(self.id()?)?).clone();
                if slot >= atlas.len() {
                    atlas.resize(slot + 1, None);
                }
                atlas[slot] = Some(glyph);
            }
        }
        Some(())
    }
}

pub fn draw(
    id: u64,
    words: &[u32],
    pixels: &mut [u8],
    depth: &mut [f32],
    info: &mut [[u8; 4]],
) -> Option<u32> {
    let held = find::<Mutex<Window>>(id)?;
    let mut window = held.lock().ok()?;
    let Window { renderer, scene } = &mut *window;
    let next = Arc::get_mut(scene)?;
    next.instances.clear();
    next.detail = Details::default();
    let result = parse(words, next).and_then(|(width, height, lanes, bands)| {
        if scene
            .instances
            .iter()
            .any(|i| i.surface.shader_range.is_some())
        {
            return None;
        }
        let area = width * height;
        let samples = if scene.view.ascii { area } else { 0 };
        if pixels.len() != area * 4 || depth.len() != samples || info.len() != samples {
            return None;
        }
        let range = bands.as_ref().map_or(0..area, |b| {
            b.start * 16 * width..(b.end * 16).min(height) * width
        });
        let aux = if scene.view.ascii {
            range.clone()
        } else {
            0..0
        };
        renderer.set_lanes(lanes);
        renderer
            .draw_into(
                scene,
                Target {
                    bands,
                    width,
                    height,
                    pixels: pixels.get_mut(range.start * 4..range.end * 4)?,
                    depth: depth.get_mut(aux.clone())?,
                    info: info.get_mut(aux)?,
                },
            )
            .ok()?;
        Some(u32::from(renderer.animates_grass()) | u32::from(renderer.animates_clouds()) << 1)
    });
    if let Some(next) = Arc::get_mut(scene) {
        next.instances.clear();
        next.detail = Details::default();
    }
    result
}

type Picture = (usize, usize, usize, Option<std::ops::Range<usize>>);

fn parse(words: &[u32], next: &mut Scene) -> Option<Picture> {
    let mut input = Input(words);
    let width = input.count(MAX_SIDE)?;
    let height = input.count(MAX_SIDE)?;
    let lanes = input.count(MAX_LANES)?;
    if width == 0 || height == 0 || words.len() > 64 << 20 {
        return None;
    }
    input.view(&mut next.view)?;
    let mut remaining = 4_000_000usize;
    let mut vertices = 12_000_000usize;
    let mut pose = None;
    for _ in 0..input.count(20_000)? {
        let object = input.instance(next.view.linear, &mut pose)?;
        remaining = remaining.checked_sub(object.mesh.indices().len() / 3)?;
        vertices = vertices.checked_sub(object.mesh.vertices().len())?;
        next.instances.push(object);
    }
    let bands = match input.count(2)? {
        0 => None,
        1 => {
            input.details(&mut next.detail)?;
            None
        }
        _ => Some(input.count(height)?..input.count(height)?),
    };
    input.0.is_empty().then_some((width, height, lanes, bands))
}

struct Shading {
    window: Arc<Mutex<Window>>,
    frame: Option<MaterialFrame>,
}

impl Drop for Shading {
    fn drop(&mut self) {
        drop(self.frame.take());
        if let Ok(mut window) = self.window.lock() {
            window.renderer.drop_sources();
        }
    }
}

pub fn materials(
    id: u64,
    words: Option<&[u32]>,
    ids: Option<&[u32]>,
    colors: Option<&[u32]>,
) -> LoomBridgeAnswer {
    let mut flags = 0;
    let mut answer = keep(
        |_| 0,
        || {
            let mut scene = Scene::default();
            let (width, height, _, None) = parse(words?, &mut scene)? else {
                return None;
            };
            let held = find::<Mutex<Window>>(id)?;
            let mut window = held.lock().ok()?;
            let renderer = &mut window.renderer;
            let made = renderer.painted_materials(scene, width, height, Some(ids?), colors?);
            if made.is_err() {
                renderer.drop_sources();
                return None;
            }
            flags = usize::from(renderer.animates_grass())
                | usize::from(renderer.animates_clouds()) << 1;
            drop(window);
            Some(Shading {
                window: held,
                frame: made.ok(),
            })
        },
    );
    answer.length = flags;
    answer
}

pub fn owners(id: u64, lane: usize, band: usize, output: &mut [u32]) -> bool {
    find::<Shading>(id).is_some_and(|held| {
        held.frame
            .as_ref()
            .is_some_and(|frame| frame.owners(lane, band, output).is_ok())
    })
}

pub fn resolve(id: u64, lane: usize, band: usize, colors: &[u32], pixels: &mut [u8]) -> bool {
    find::<Shading>(id).is_some_and(|held| {
        held.frame
            .as_ref()
            .is_some_and(|frame| frame.resolve(lane, band, colors, pixels).is_ok())
    })
}
