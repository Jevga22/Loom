use loom_terrain_particles::rules;

#[repr(C)]
#[derive(Default)]
pub(crate) struct LoomSpriteEmitter {
    rate: f64,
    count: usize,
    strength: f32,
}

pub(crate) fn sprite_emitter(rate: f64, life: f64, count: usize, limit: usize, strength: f64) -> LoomSpriteEmitter {
    LoomSpriteEmitter {
        rate: rules::sprite_rate(rate, life, limit as f64),
        count: rules::sprite_count(count as u64, limit) as usize,
        strength: rules::sprite_strength(strength),
    }
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct LoomSpriteChange {
    rate: f64,
    changed: bool,
    reset: bool,
}

pub(crate) fn sprite_change(playing: bool, next: bool, count: usize, requested: f64, archive: bool, rate: f64) -> LoomSpriteChange {
    let Some((reset, rate)) = rules::sprite_playback(playing, next, count as u64, requested, archive, rate) else {
        return LoomSpriteChange::default();
    };
    LoomSpriteChange { rate, changed: true, reset }
}
