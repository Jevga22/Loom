use crate::scroll::ControlRect;
use loom_render::word_dust::native::{self, Change, Playback};

#[derive(Default)]
#[repr(C)]
pub struct Decision {
    state: Playback,
    duration: f64,
    until: f64,
    opacity: f32,
    kind: u8,
}

pub fn change(mut state: Playback, action: u8, value: bool, animated: bool, generation: u64) -> Decision {
    let mut result = Decision::default();
    match action {
        0 => result.kind = u8::from(state.freeze_window(value)),
        1 => match state.reveal(value, animated) {
            Change::None => {}
            Change::Cut(opacity) => {
                result.opacity = opacity;
                result.kind = 1;
            }
            Change::Out(duration, until) => {
                result.duration = duration;
                result.until = until;
                result.kind = 2;
            }
            Change::In(duration) => {
                result.duration = duration;
                result.kind = 3;
            }
        },
        2 => result.kind = u8::from(state.finish(generation)),
        _ => {}
    }
    result.state = state;
    result
}

#[derive(Default)]
#[repr(C)]
pub struct Emitter {
    rect: ControlRect,
    radius: f64,
    falloff: f64,
    rate: f32,
}

pub fn emitter(width: f64, height: f64) -> Emitter {
    let ([x, y, width_inset, height_inset], rate) = native::word(width, height);
    let (radius, falloff) = native::attractor(width, height);
    Emitter {
        rect: ControlRect { x, y, width: width_inset, height: height_inset },
        radius,
        falloff,
        rate,
    }
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Strip {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    alpha: f64,
}

pub fn strips(band: loom_runtime::display::MaskBand, bounds: Strip, scale: f64, by: f64, from: f64, out: &mut [Strip]) -> usize {
    use loom_render::geometry::Edges;
    let Strip { left, top, right, bottom, .. } = bounds;
    let area = Edges { left, top, right, bottom };
    let mut used = 0;
    loom_render::mask_strips::visit(band, area, scale, [by, from], |Edges { left, top, right, bottom }, alpha| {
        if let Some(slot) = out.get_mut(used) {
            *slot = Strip { left, top, right, bottom, alpha };
            used += 1;
        }
    });
    used
}
