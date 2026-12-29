use crate::{LoomBridgeAnswer, bytes};
use loom_render::scene_pictures::{Alphabet, ParticleSettings, particle_budget};
use loom_terrain_particles::particles::{Spec, pack_glyphs};

#[repr(C)]
pub struct GlyphList {
    codes: LoomBridgeAnswer,
    additions: LoomBridgeAnswer,
    dropped: usize,
}

impl Default for GlyphList {
    fn default() -> Self {
        Self {
            codes: crate::FAILED_ANSWER,
            additions: crate::FAILED_ANSWER,
            dropped: 0,
        }
    }
}

impl GlyphList {
    fn new(codes: Vec<u8>, alphabet: Alphabet, start: usize) -> Self {
        Self {
            codes: bytes(|| Some(codes)),
            ..Self::changes(alphabet, start)
        }
    }

    pub(super) fn changes(alphabet: Alphabet, start: usize) -> Self {
        let additions = if alphabet.table.len() > start {
            bytes(|| {
                Some(
                    alphabet.table[start..]
                        .iter()
                        .flat_map(|&c| (c as u32).to_le_bytes())
                        .collect(),
                )
            })
        } else {
            crate::FAILED_ANSWER
        };
        Self {
            codes: crate::FAILED_ANSWER,
            additions,
            dropped: alphabet.dropped,
        }
    }
}

pub fn codes(text: &[u8], assigned: &[u32], extended: bool, limit: usize) -> Option<GlyphList> {
    let mut alphabet = Alphabet::new(assigned, extended)?;
    let codes = alphabet.text(std::str::from_utf8(text).ok()?, limit);
    Some(GlyphList::new(codes, alphabet, assigned.len()))
}

#[repr(C)]
#[derive(Default)]
pub struct Cloud {
    glyphs: GlyphList,
    config: Config,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct Letters {
    pub packed: Packed,
    pub count: usize,
}

impl From<&[u8]> for Letters {
    fn from(bytes: &[u8]) -> Self {
        Self {
            packed: Packed(pack_glyphs(bytes)),
            count: bytes.len(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct Config {
    pub glyphs: Letters,
    pub splashes: Letters,
    pub count: usize,
    pub splash_count: usize,
    pub at: [f32; 3],
    pub area: [f32; 3],
    pub velocity_low: [f32; 3],
    pub velocity_high: [f32; 3],
    pub gravity: [f32; 3],
    pub wind: f32,
    pub drag: f32,
    pub wander: f32,
    pub life: [f32; 2],
    pub cycle: [f32; 2],
    pub size: [f32; 2],
    pub stretch: f32,
    pub spin: [f32; 2],
    pub bounce: f32,
    pub splash_size: f32,
    pub splash_life: f32,
    pub rings: f32,
    pub far_fade: f32,
    pub color_start: [f32; 3],
    pub color_end: [f32; 3],
    pub seed: u32,
    pub follow_camera: bool,
    pub collide: bool,
    pub lit: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self::new([0.; 3], Spec::default(), 0.)
    }
}

impl Config {
    pub(super) fn new(at: [f32; 3], s: Spec<'_>, rings: f32) -> Self {
        Self {
            glyphs: s.glyphs.into(),
            splashes: s.splash_glyphs.into(),
            at,
            rings,
            count: s.count,
            splash_count: s.splash_count,
            area: s.area,
            velocity_low: s.velocity_low,
            velocity_high: s.velocity_high,
            gravity: s.gravity,
            wind: s.wind,
            drag: s.drag,
            wander: s.wander,
            life: s.life,
            cycle: s.cycle,
            size: s.size,
            stretch: s.stretch,
            spin: s.spin,
            bounce: s.bounce,
            splash_size: s.splash_size,
            splash_life: s.splash_life,
            far_fade: s.far_fade,
            color_start: loom_terrain_particles::particles::rgb(s.color_start),
            color_end: loom_terrain_particles::particles::rgb(s.color_end),
            seed: s.seed,
            follow_camera: s.follow_camera,
            collide: s.collide,
            lit: s.lit,
        }
    }
}

pub fn settings(input: &[u8], assigned: &[u32], extended: bool) -> Option<Cloud> {
    let mut alphabet = Alphabet::new(assigned, extended)?;
    let c = loom_runtime::session::packet::value(input, |v, r| {
        ParticleSettings::read(v, r, &mut alphabet)
    })?;
    Some(Cloud {
        glyphs: GlyphList::changes(alphabet, assigned.len()),
        config: Config::new(
            c.at,
            Spec {
                glyphs: &c.glyphs,
                splash_glyphs: &c.splashes,
                ..c.spec
            },
            c.rings,
        ),
    })
}

pub fn budget(trust: u8) -> usize {
    particle_budget(super::emitter::trust(trust))
}

#[repr(C)]
#[derive(Default, Clone, Copy, PartialEq)]
pub struct Packed(pub [u32; 4]);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_settings_use_the_particle_defaults_without_extending_the_alphabet() {
        let fallback = settings(&[], &[], true).unwrap_or_default();
        assert!(fallback.config == Config::default());
        assert_eq!(fallback.glyphs.dropped, 0);
        assert_eq!(fallback.glyphs.additions.id, 0);
        assert_eq!(fallback.glyphs.codes.id, 0);
    }
}
