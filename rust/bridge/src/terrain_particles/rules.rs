use loom_terrain_particles::rules::{self, CellRates, ColorKeyframe, MOST_KEYFRAMES};

pub(crate) use rules::{even_times, radians, seed};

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

pub(crate) fn duration(value: f64) -> f64 {
    rules::duration(value).unwrap_or(0.0)
}

pub(crate) fn burst_duration(value: f64, maximum: f64) -> f64 {
    rules::burst_duration(value, maximum).unwrap_or(0.0)
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct LoomParticleArea {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

pub(crate) fn area(width: f64, height: f64, x: f64, y: f64, w: f64, h: f64) -> LoomParticleArea {
    let area = rules::Area::new([width, height], [x, y, w, h].map(Some));
    let [x, y] = area.center;
    let [width, height] = area.size;
    LoomParticleArea {
        x,
        y,
        width,
        height,
    }
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct LoomParticlePoint {
    x: f64,
    y: f64,
}

pub(crate) fn circle(x: f64, y: f64, width: f64, angle: f64, fraction: f64) -> LoomParticlePoint {
    let area = rules::Area {
        center: [x, y],
        size: [width, 0.0],
    };
    let [x, y] = area.circle(angle, fraction);
    LoomParticlePoint { x, y }
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct LoomParticleCellRates {
    birth_rate: f64,
    lifetime: f64,
    lifetime_range: f64,
}

impl From<LoomParticleCellRates> for CellRates {
    fn from(cell: LoomParticleCellRates) -> Self {
        let LoomParticleCellRates {
            birth_rate,
            lifetime,
            lifetime_range,
        } = cell;
        Self {
            birth_rate,
            lifetime,
            lifetime_range,
        }
    }
}

impl From<CellRates> for LoomParticleCellRates {
    fn from(cell: CellRates) -> Self {
        let CellRates {
            birth_rate,
            lifetime,
            lifetime_range,
        } = cell;
        Self {
            birth_rate,
            lifetime,
            lifetime_range,
        }
    }
}

pub(crate) fn clamp_cells(
    cells: &[LoomParticleCellRates],
    max_duration: f64,
    max_life: Option<f64>,
    output: &mut [LoomParticleCellRates],
) -> bool {
    if cells.len() != output.len() {
        return false;
    }
    for (&cell, out) in cells.iter().zip(output) {
        let mut cell = CellRates::from(cell);
        cell.clamp(max_duration, max_life);
        *out = cell.into();
    }
    true
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct LoomParticleRate {
    birth_rate: f64,
    span: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct LoomParticleRateF32 {
    birth_rate: f32,
    span: f32,
}

pub(crate) fn cell_rate_scale(cells: &[LoomParticleRate], limit: f64) -> f64 {
    rules::cell_rate_scale_from_spans(cells.iter().map(|cell| (cell.birth_rate, cell.span)), limit)
}

pub(crate) fn cell_rate_scale_f32(cells: &[LoomParticleRateF32], limit: f32) -> f32 {
    rules::cell_rate_scale_from_spans_f32(
        cells.iter().map(|cell| (cell.birth_rate, cell.span)),
        limit,
    )
}

pub(crate) fn normalized_times(input: &[f64], output: &mut [f64]) -> bool {
    if input.len() != output.len() {
        return false;
    }
    output
        .iter_mut()
        .zip(rules::normalize_times(input.iter().copied()))
        .for_each(|(out, time)| *out = time);
    true
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct LoomParticleKeyframe {
    time: f64,
    red: f64,
    green: f64,
    blue: f64,
    alpha: f64,
}

impl From<LoomParticleKeyframe> for ColorKeyframe {
    fn from(frame: LoomParticleKeyframe) -> Self {
        let LoomParticleKeyframe {
            time,
            red,
            green,
            blue,
            alpha,
        } = frame;
        Self {
            time,
            rgba: [red, green, blue, alpha],
        }
    }
}

impl From<ColorKeyframe> for LoomParticleKeyframe {
    fn from(frame: ColorKeyframe) -> Self {
        let ColorKeyframe {
            time,
            rgba: [red, green, blue, alpha],
        } = frame;
        Self {
            time,
            red,
            green,
            blue,
            alpha,
        }
    }
}

pub(crate) fn keyframes(
    has_times: bool,
    input: &[LoomParticleKeyframe],
    output: &mut [LoomParticleKeyframe],
) -> bool {
    if input.is_empty() || input.len() > MOST_KEYFRAMES || input.len() != output.len() {
        return false;
    }
    let mut frames = [ColorKeyframe {
        time: 0.0,
        rgba: [0.0; 4],
    }; MOST_KEYFRAMES];
    let mut times = [0.0; MOST_KEYFRAMES];
    let frames = &mut frames[..input.len()];
    let times = &mut times[..input.len()];
    for ((frame, time), &value) in frames.iter_mut().zip(&mut *times).zip(input) {
        *frame = value.into();
        *time = frame.time;
    }
    if rules::prepare_keyframes(frames, has_times.then_some(times)).is_err() {
        return false;
    }
    for (out, &frame) in output.iter_mut().zip(frames.iter()) {
        *out = frame.into();
    }
    true
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct LoomParticleFade {
    found: bool,
    has_speed: bool,
    start: LoomParticleKeyframe,
    speed: LoomParticleKeyframe,
}

pub(crate) fn fade(frames: &[LoomParticleKeyframe], lifetime: f64) -> LoomParticleFade {
    let Some((start, speed)) =
        rules::fade_frames(frames.iter().copied().map(ColorKeyframe::from), lifetime)
    else {
        return LoomParticleFade::default();
    };
    LoomParticleFade {
        found: true,
        has_speed: speed.is_some(),
        start: start.into(),
        speed: speed.map(Into::into).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_clamp_cells_before_applying_the_shared_budget() {
        let first = LoomParticleCellRates {
            birth_rate: 100.0,
            lifetime: 1.0,
            lifetime_range: 4.0,
        };
        let second = LoomParticleCellRates {
            birth_rate: -5.0,
            lifetime: 1.0,
            lifetime_range: -1.0,
        };
        let mut cells = [LoomParticleCellRates::default(); 2];
        assert!(clamp_cells(&[first, second], 5.0, Some(2.0), &mut cells));
        assert_eq!(
            cells,
            [
                LoomParticleCellRates {
                    lifetime_range: 1.0,
                    ..first
                },
                LoomParticleCellRates {
                    birth_rate: 0.0,
                    lifetime_range: 0.0,
                    ..second
                },
            ]
        );
        let rates = [
            LoomParticleRate {
                birth_rate: cells[0].birth_rate,
                span: cells[0].lifetime + cells[0].lifetime_range,
            },
            LoomParticleRate {
                birth_rate: cells[1].birth_rate,
                span: 0.0,
            },
        ];
        assert_eq!(cell_rate_scale(&rates, 100.0), 0.5);
        assert!(!clamp_cells(
            &[first, second],
            5.0,
            Some(2.0),
            &mut cells[..1]
        ));
        assert_eq!(cells[0].lifetime_range, 1.0);
    }

    #[test]
    fn rules_frames_preserve_ties_and_encode_missing_fade_speed() {
        let red = LoomParticleKeyframe {
            time: 0.5,
            red: 1.0,
            alpha: 1.0,
            ..LoomParticleKeyframe::default()
        };
        let blue = LoomParticleKeyframe {
            time: 0.5,
            blue: 1.0,
            alpha: 1.0,
            ..LoomParticleKeyframe::default()
        };
        let input = [red, LoomParticleKeyframe::default(), blue];
        let mut frames = [LoomParticleKeyframe::default(); 3];
        assert!(keyframes(true, &input, &mut frames));
        assert_eq!(frames[1], LoomParticleKeyframe { alpha: 0.0, ..red });
        let fade = fade(&frames, 2.0);
        assert!(fade.found);
        assert_eq!(fade.start, red);
        assert!(!fade.has_speed);
    }
}
