#![forbid(unsafe_code)]

pub(crate) mod host;
pub(crate) mod tiles;
pub(crate) mod context;

use crate::{LoomBridgeAnswer, find, keep};
use loom_render::{
    Frame,
    geometry::Affine,
    picture_layer::{Cap, CornerClip, Element, Gradient, Join, Pen, PictureLayer, Spread},
};
use std::sync::Mutex;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
impl From<Rect> for Frame {
    fn from(r: Rect) -> Self {
        Self {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Transform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}
impl From<Transform> for Affine {
    fn from(t: Transform) -> Self {
        Self {
            a: t.a,
            b: t.b,
            c: t.c,
            d: t.d,
            tx: t.tx,
            ty: t.ty,
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Corners {
    pub frame: Rect,
    pub radius: f64,
    pub bits: u32,
}
impl Corners {
    fn clip(self) -> Option<CornerClip> {
        (self.bits < 16).then(|| CornerClip {
            frame: self.frame.into(),
            radius: self.radius,
            corners: std::array::from_fn(|i| self.bits & (1 << i) != 0),
            smooth: false,
        })
    }
}

struct Layers(Mutex<Vec<PictureLayer>>);

pub(crate) fn open(frame: Rect) -> LoomBridgeAnswer {
    keep(
        |_: &Layers| 0,
        || {
            Some(Layers(Mutex::new(vec![
                PictureLayer::covering(frame.into()).ok()?,
            ])))
        },
    )
}

fn change(id: u64, work: impl FnOnce(&mut Vec<PictureLayer>) -> Option<()>) -> bool {
    find::<Layers>(id).is_some_and(|handle| {
        handle
            .0
            .lock()
            .ok()
            .and_then(|mut stack| work(&mut stack))
            .is_some()
    })
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Pixel {
    pub blue: f32,
    pub green: f32,
    pub red: f32,
    pub alpha: f32,
}
impl Pixel {
    fn channels(self) -> [f32; 4] {
        [self.blue, self.green, self.red, self.alpha]
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GradientLine {
    kind: u32,
    start_x: f64,
    start_y: f64,
    end_x: f64,
    end_y: f64,
}

pub(crate) fn gradient(
    id: u64,
    transform: Transform,
    clip: Corners,
    line: GradientLine,
    colors: &[f32],
    places: &[f64],
) -> bool {
    let (colors, rest) = colors.as_chunks::<4>();
    if !rest.is_empty() {
        return false;
    }
    change(id, |stack| {
        let gradient = Gradient {
            spread: match line.kind {
                0 => Spread::Axial,
                1 => Spread::Radial,
                2 => Spread::Conic,
                _ => return None,
            },
            size: [clip.frame.width, clip.frame.height],
            start: [line.start_x, line.start_y],
            end: [line.end_x, line.end_y],
            colors,
            places: Some(places),
        };
        stack
            .last_mut()?
            .draw_gradient(&gradient, clip.clip()?, transform.into())
            .ok()
    })
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PathStyle {
    fill: Pixel,
    stroke: Pixel,
    width: f64,
    miter: f64,
    start: f64,
    end: f64,
    cap: u32,
    join: u32,
    even_odd: bool,
}

fn elements(mut numbers: &[f64]) -> Option<Vec<Element>> {
    fn point(numbers: &mut &[f64]) -> Option<[f64; 2]> {
        let (pair, tail) = numbers.split_first_chunk::<2>()?;
        *numbers = tail;
        pair.iter().all(|n| n.is_finite()).then_some(*pair)
    }
    let mut path = Vec::new();
    while let Some((&tag, rest)) = numbers.split_first() {
        numbers = rest;
        path.push(match tag {
            0. => Element::Move(point(&mut numbers)?),
            1. => Element::Line(point(&mut numbers)?),
            2. => Element::Curve(
                point(&mut numbers)?,
                point(&mut numbers)?,
                point(&mut numbers)?,
            ),
            3. => Element::Close,
            _ => return None,
        });
    }
    Some(path)
}

fn pen(style: PathStyle) -> Option<Pen> {
    Some(Pen {
        width: style.width,
        miter_limit: style.miter,
        cap: match style.cap {
            0 => Cap::Butt,
            1 => Cap::Round,
            2 => Cap::Square,
            _ => return None,
        },
        join: match style.join {
            0 => Join::Miter,
            1 => Join::Round,
            2 => Join::Bevel,
            _ => return None,
        },
    })
}

pub(crate) fn path(id: u64, transform: Transform, style: PathStyle, numbers: &[f64]) -> bool {
    change(id, |stack| {
        let pen = pen(style)?;
        stack
            .last_mut()?
            .draw_path(
                &elements(numbers)?,
                transform.into(),
                style.fill.channels(),
                style.even_odd,
                style.stroke.channels(),
                &pen,
                style.start..style.end,
                &[],
            )
            .ok()
    })
}

pub(crate) fn border(
    id: u64,
    transform: Transform,
    outer: Corners,
    width: f64,
    color: Pixel,
) -> bool {
    change(id, |stack| {
        stack
            .last_mut()?
            .fill_round(
                outer.clip()?,
                loom_render::picture_layer::host::inside(outer.clip()?, width),
                transform.into(),
                color.channels(),
            )
            .ok()
    })
}

pub(crate) fn image_pixels(
    id: u64,
    image: loom_pixels::Image<'_>,
    frame: Rect,
    transform: Transform,
    flags: u32,
    tint: Pixel,
    clip: Corners,
) -> bool {
    change(id, |stack| {
        if flags & !7 != 0 {
            return None;
        }
        stack
            .last_mut()?
            .draw_pixels(
                image,
                frame.into(),
                transform.into(),
                flags & 1 != 0,
                (flags & 2 != 0).then(|| tint.channels()),
                if flags & 4 != 0 {
                    Some(clip.clip()?)
                } else {
                    None
                },
            )
            .ok()
    })
}

pub(crate) fn group(id: u64, operation: u32, opacity: f32) -> bool {
    change(id, |stack| {
        if operation == 0 {
            if stack.len() >= 32 {
                return None;
            }
            let next = stack.last()?.empty();
            stack.push(next);
        } else {
            let (top, others) = stack.split_last_mut()?;
            let parent = others.last_mut()?;
            match operation {
                1 => parent.composite(top, opacity).ok()?,
                2 => parent.keep_alpha(top).ok()?,
                3 => parent.cross(top, opacity).ok()?,
                _ => return None,
            }
            stack.pop();
        }
        Some(())
    })
}

pub(crate) fn keep_round(id: u64, inverse: Transform, unit: f64, clip: Corners) -> bool {
    change(id, |stack| {
        let canvas = stack.last_mut()?.ink().canvas_mut();
        let round = clip.clip()?.coverage(unit);
        let mask = loom_pixels::round_coverage(canvas.whole(), &inverse.place(), &round, None);
        canvas.keep(&mask);
        Some(())
    })
}

pub(crate) fn read(id: u64, out: &mut [u8]) -> bool {
    change(id, |stack| {
        let bytes = stack.last()?.bgra();
        if bytes.len() != out.len() {
            return None;
        }
        out.copy_from_slice(bytes);
        Some(())
    })
}

pub(crate) fn clear(id: u64) -> bool {
    change(id, |stack| {
        stack.last_mut()?.ink().canvas().is_clear().then_some(())
    })
}

impl Transform {
    fn place(self) -> loom_pixels::Place {
        loom_pixels::Place {
            a: self.a,
            b: self.b,
            c: self.c,
            d: self.d,
            tx: self.tx,
            ty: self.ty,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DONE, free};
    #[test]
    fn a_closed_group_keeps_the_layer_under_its_stencil() {
        let r = Rect {
            x: -4.,
            y: 3.,
            width: 1.,
            height: 1.,
        };
        let t = Transform {
            a: 1.,
            b: 0.,
            c: 0.,
            d: 1.,
            tx: 0.,
            ty: 0.,
        };
        let clip = Corners {
            frame: r,
            radius: 0.5,
            bits: 15,
        };
        let tint = Pixel {
            blue: 1.,
            green: 1.,
            red: 1.,
            alpha: 1.,
        };
        let layer = open(r);
        assert_eq!(layer.state, DONE);
        let draw = |bytes: &[u8]| image_pixels(layer.id, loom_pixels::Image::new(bytes, 1, 1, 4).unwrap(), r, t, 0, tint, clip);
        assert!(draw(&[40, 80, 120, 200]));
        assert!(group(layer.id, 0, 1.));
        assert!(draw(&[0, 0, 0, 128]));
        assert!(!group(layer.id, 99, 1.));
        assert!(group(layer.id, 2, 1.));
        assert!(!group(layer.id, 2, 1.));
        let mut result = [0; 4];
        assert!(read(layer.id, &mut result));
        assert_eq!(result, [20, 40, 60, 100]);
        assert!(free(layer.id));
    }
}
