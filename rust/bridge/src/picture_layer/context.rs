use super::{Cap, Join, Pixel, Rect, Transform, change, elements};
use loom_render::picture_layer::context::{Command, Mode, Shape, Source};

#[repr(C)]
#[derive(Default)]
pub(crate) struct Bounds {
    frame: Rect,
    scale: f64,
}

pub(crate) fn bounds(id: u64) -> Bounds {
    let mut result = Bounds::default();
    change(id, |stack| {
        let (frame, scale) = stack.last()?.ink_bounds();
        result = Bounds {
            frame: frame.into(),
            scale,
        };
        Some(())
    });
    result
}

fn send(id: u64, value: Command<'_>) -> bool {
    change(id, |stack| {
        stack.last_mut()?.paint(value);
        Some(())
    })
}

pub(crate) fn state(id: u64, op: u32, value: f64, color: Pixel) -> bool {
    send(
        id,
        match op {
            0 => Command::Save,
            1 => Command::Restore,
            2 => Command::Fill(color.channels()),
            3 => Command::Stroke(color.channels()),
            4 => Command::Width(value),
            5 => Command::End(match value {
                0. => Cap::Butt,
                1. => Cap::Round,
                2. => Cap::Square,
                _ => return false,
            }),
            6 => Command::Corner(match value {
                0. => Join::Miter,
                1. => Join::Round,
                2. => Join::Bevel,
                _ => return false,
            }),
            _ => return false,
        },
    )
}

pub(crate) fn transform(id: u64, t: Transform) -> bool {
    send(id, Command::Concat(t.into()))
}

pub(crate) fn shape(id: u64, op: u32, kind: u32, frame: Rect, width: f64, numbers: &[f64]) -> bool {
    let mode = match op {
        0 => Mode::Clip,
        1 => Mode::Fill,
        2 => Mode::Stroke(width),
        3 => return send(id, Command::Dash(numbers)),
        _ => return false,
    };
    let path;
    let shape = match kind {
        0 => Shape::Rect(frame.into()),
        1 => Shape::Ellipse(frame.into()),
        2 => {
            let Some(data) = elements(numbers) else {
                return false;
            };
            path = data;
            Shape::Path(&path)
        }
        _ => return false,
    };
    send(id, Command::Draw(mode, shape))
}

pub(crate) fn image(id: u64, image: loom_pixels::Image<'_>, op: u32, frame: Rect) -> bool {
    let source = match op {
        0 => Source::Mask,
        1 => Source::Text,
        2 => Source::Image,
        _ => return false,
    };
    send(id, Command::Image(image, frame.into(), source))
}
