use super::cloud::{GlyphList, Packed};
use super::rig::LoomRigVector;
use crate::{FAILED_ANSWER, LoomBridgeAnswer, keep, with};
use loom_raster_3d::{GlyphMaterial, LiveGlyphs};
use loom_render::scene_pictures::Alphabet;
use loom_render::scene_pictures::{Dust, GrassBlade, Meadow};
use std::sync::Mutex;

fn live(g: LiveGlyphs) -> [f32; 4] {
    [
        g.rate,
        g.motion,
        g.wind,
        f32::from(g.rate > 0. || g.motion > 0. || g.wind > 0. || g.light > 0.),
    ]
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Style {
    cell: [f32; 4],
    ink: [f32; 4],
    codes: Packed,
    extra: [f32; 4],
    live: [f32; 4],
    key: usize,
    end: usize,
}

impl Style {
    fn new(key: usize, end: usize, g: GlyphMaterial) -> Self {
        Self {
            cell: [g.cell[0], g.cell[1], g.fill, g.grain],
            ink: [
                g.codes.len() as f32,
                g.sparse,
                g.ink,
                f32::from(g.weight) + if g.water { 4. } else { 0. },
            ],
            codes: Packed(loom_terrain_particles::particles::pack_glyphs(&g.codes)),
            extra: [g.cutout, g.ink_floor, g.live.light, 0.],
            live: live(g.live),
            key,
            end,
        }
    }
}

#[repr(C)]
pub struct Styles {
    base: Style,
    changes: GlyphList,
    variants: LoomBridgeAnswer,
}

impl Default for Styles {
    fn default() -> Self {
        Self {
            base: Style::new(0, 0, GlyphMaterial::default()),
            changes: GlyphList::default(),
            variants: FAILED_ANSWER,
        }
    }
}

pub fn styles(input: &[u8], assigned: &[u32], extended: bool, water: bool) -> Option<Styles> {
    let mut alphabet = Alphabet::new(assigned, extended)?;
    let (base, variants) = loom_runtime::session::packet::value(input, |values, value| {
        alphabet.styles(values, value, water)
    })?;
    let variants = if variants.is_empty() {
        FAILED_ANSWER
    } else {
        keep(Vec::len, || {
            Some(
                variants
                    .into_iter()
                    .map(|(key, end, style)| Style::new(key, end, style))
                    .collect::<Vec<_>>(),
            )
        })
    };
    Some(Styles {
        base: Style::new(0, 0, base),
        changes: GlyphList::changes(alphabet, assigned.len()),
        variants,
    })
}

pub fn variants(id: u64, out: &mut [Style]) -> bool {
    with::<Vec<Style>, _>(id, |styles| {
        if styles.len() != out.len() {
            return false;
        }
        out.copy_from_slice(styles);
        true
    })
    .unwrap_or(false)
}

#[repr(C)]
pub struct Field {
    blades: LoomBridgeAnswer,
    lo: LoomRigVector,
    hi: LoomRigVector,
    sway: f32,
    radius: f32,
    weight: u32,
    live: [f32; 4],
}

impl Field {
    pub fn failed() -> Self {
        Self {
            blades: FAILED_ANSWER,
            lo: [0.; 3].into(),
            hi: [0.; 3].into(),
            sway: 0.,
            radius: 0.,
            weight: 0,
            live: [0.; 4],
        }
    }
}

pub fn field(input: &[u8], glyphs: &[u8], budget: usize) -> Option<Field> {
    let field = loom_runtime::session::packet::value(input, |values, v| {
        Meadow::read(values, v, glyphs, budget)
    })?;
    Some(Field {
        lo: field.lo.into(),
        hi: field.hi.into(),
        sway: field.sway,
        radius: field.radius,
        weight: field.weight.into(),
        live: live(field.live),
        blades: keep(Vec::len, || Some(field.blades)),
    })
}

pub fn blades(id: u64, out: &mut [GrassBlade]) -> bool {
    with::<Vec<GrassBlade>, _>(id, |items| {
        if items.len() != out.len() {
            return false;
        }
        out.copy_from_slice(items);
        true
    })
    .unwrap_or(false)
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DustState {
    count: usize,
    end: f64,
}

pub fn dust() -> LoomBridgeAnswer {
    keep(|_| 0, || Some(Mutex::new(Dust::default())))
}

pub fn spawn(id: u64, point: LoomRigVector, color: u32, time: f64) -> DustState {
    with::<Mutex<Dust>, _>(id, |d| {
        let (count, end) = d.lock().ok()?.spawn(point.into(), color, time);
        Some(DustState { count, end })
    })
    .flatten()
    .unwrap_or_default()
}

pub fn cards(id: u64, time: f64, out: &mut [GrassBlade]) -> usize {
    with::<Mutex<Dust>, _>(id, |d| d.lock().map_or(0, |dust| dust.cards(time, out))).unwrap_or(0)
}
