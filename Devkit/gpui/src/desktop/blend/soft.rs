use super::{Blend, Pattern};
use crate::desktop::stage::soft::{Look, Place, Texels};
use gpui::{Bounds, Corners, EffectContents, EffectImage, Pixels, RenderImage};
use std::{rc::Rc, sync::Arc};

type Color = [f32; 3];

pub struct Painted {
    pub blend: Blend,
    pub bounds: Bounds<Pixels>,
    pub radii: Corners<Pixels>,
    pub angle: f32,
    pub stops: Vec<(f32, [f32; 4])>,
}

pub struct Mixed {
    pub blend: Blend,
    pub bounds: Bounds<Pixels>,
    pub opacity: f32,
    pub drawn: Arc<RenderImage>,
}

fn each(b: Color, s: Color, mix: impl Fn(f32, f32) -> f32) -> Color {
    [0, 1, 2].map(|i| mix(b[i], s[i]))
}

fn decode(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn encode(c: f32) -> f32 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.max(0.).powf(1. / 2.4) - 0.055 }
}

fn luminance([r, g, b]: Color) -> f32 {
    r * 0.3 + g * 0.59 + b * 0.11
}

fn ends(c: Color) -> [f32; 2] {
    [c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2])]
}

fn range(c: Color) -> f32 {
    let [low, high] = ends(c);
    high - low
}

fn with_luminance(c: Color, to: f32) -> Color {
    let by = to - luminance(c);
    let mut out = c.map(|v| v + by);
    let (l, [low, high]) = (luminance(out), ends(out));
    if low < 0. {
        out = out.map(|v| l + (v - l) * l / (l - low).max(1e-6));
    }
    if high > 1. {
        out = out.map(|v| l + (v - l) * (1. - l) / (high - l).max(1e-6));
    }
    out
}

fn with_saturation(c: Color, to: f32) -> Color {
    let [low, high] = ends(c);
    c.map(|v| (v - low) * to / (high - low).max(1e-6))
}

fn hard(b: f32, s: f32) -> f32 {
    if s <= 0.5 { 2. * b * s } else { 1. - 2. * (1. - b) * (1. - s) }
}

fn soft(b: f32, s: f32, image: bool) -> f32 {
    if !image {
        return (1. - 2. * s) * b * b + 2. * b * s;
    }
    if s <= 0.5 {
        return b - (1. - 2. * s) * b * (1. - b);
    }
    let curve = if b <= 0.25 { ((16. * b - 12.) * b + 4.) * b } else { b.sqrt() };
    b + (2. * s - 1.) * (curve - b)
}

fn mixed(mode: u32, b: Color, s: Color, image: bool) -> Color {
    match mode {
        1 => each(b, s, |b, s| b * s),
        2 => each(b, s, |b, s| b + s - b * s),
        3 => each(b, s, |b, s| hard(s, b)),
        4 => each(b, s, f32::min),
        5 => each(b, s, f32::max),
        6 => each(b, s, |b, s| if b <= 0. { 0. } else { (b / (1. - s).max(1e-6)).min(1.) }),
        7 => each(b, s, |b, s| if b >= 1. { 1. } else { 1. - (1. - b) / s.max(1e-6) }),
        8 => each(b, s, |b, s| soft(b, s, image)),
        9 => each(b, s, hard),
        10 => each(b, s, |b, s| (b - s).abs()),
        11 => each(b, s, |b, s| b + s - 2. * b * s),
        12 => with_luminance(with_saturation(s, range(b)), luminance(b)),
        13 => with_luminance(with_saturation(b, range(s)), luminance(b)),
        14 => with_luminance(s, luminance(b)),
        15 => with_luminance(b, luminance(s)),
        16 => each(b, s, |b, s| b + s - 1.),
        17 => each(b, s, |b, s| b + s),
        18 => each(b, s, |b, s| if image { b - s } else { s - b }.max(0.)),
        19 => each(b, s, |b, s| if image { b / s.max(1e-6) } else { s / b.max(1e-6) }),
        _ => s,
    }
}

impl Blend {
    fn sign(self, key: &mut Vec<u32>) {
        key.extend([self.mode, u32::from(self.linear)]);
    }

    fn over_texel(self, below: [f32; 4], [r, g, b, alpha]: [f32; 4]) -> [f32; 4] {
        let (mode, image, is_opaque) = (self.mode, self.linear, below[3] > 0.999);
        let mut base = [0, 1, 2].map(|i| (below[i] / below[3].max(1e-6)).clamp(0., 1.));
        let mut top = [r, g, b].map(|v| v.clamp(0., 1.));
        if image {
            (base, top) = (base.map(decode), top.map(decode));
        }
        let mut out = mixed(mode, base, top, image);
        if image {
            let least = if matches!(mode, 7 | 16) { 0. } else { -1e6 };
            out = out.map(|v| v.clamp(least, 1.));
        }
        out = match mode {
            16 if !image => each(base, top, |b, s| b + alpha * (s - 1.)),
            17 if !image => each(base, top, |b, s| b + alpha * s),
            _ if is_opaque => each(base, out, |b, s| b + (s - b) * alpha),
            _ => out,
        };
        if image {
            (out, top) = (out.map(|v| encode(v.clamp(0., 1.))), top.map(encode));
        }
        let out = out.map(|v| v.clamp(0., 1.));
        if is_opaque {
            return [out[0], out[1], out[2], 1.];
        }
        let [r, g, b] = each(top, out, |top, out| (top * (1. - below[3]) + out * below[3]) * alpha);
        [r, g, b, alpha]
    }

    fn over_each(self, mut below: Texels, width: usize, color: impl Fn(usize, usize) -> [f32; 4]) -> Texels {
        let mut last = [[0.; 4]; 3];
        for (y, row) in below.chunks_exact_mut(width).enumerate() {
            for (x, texel) in row.iter_mut().enumerate() {
                let color = color(x, y);
                if color[3] <= 0. {
                    *texel = [0.; 4];
                    continue;
                }
                if last[0] != *texel || last[1] != color {
                    last = [*texel, color, self.over_texel(*texel, color)];
                }
                *texel = last[2];
            }
        }
        below
    }
}

impl Look for Painted {
    fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    fn radii(&self) -> Corners<Pixels> {
        self.radii
    }

    fn sign(&self, key: &mut Vec<u32>) {
        self.blend.sign(key);
        key.extend([f32::from(self.bounds.size.width), f32::from(self.bounds.size.height), self.angle].map(f32::to_bits));
        key.extend(self.stops.iter().flat_map(|(at, [r, g, b, a])| [*at, *r, *g, *b, *a]).map(f32::to_bits));
    }

    fn change(&self, below: Texels, place: &Place) -> Texels {
        let [width, height] = [self.bounds.size.width, self.bounds.size.height].map(f32::from);
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let length = ((sin * width).abs() + (cos * height).abs()).max(1e-6);
        self.blend.over_each(below, place.size[0], |x, y| {
            let Some((first, last)) = self.stops.first().zip(self.stops.last()).filter(|_| self.stops.len() > 1) else {
                return self.stops.first().map_or([0.; 4], |stop| stop.1);
            };
            let [across, down] = [(x, 0, width), (y, 1, height)].map(|(at, axis, side)| place.start[axis] + (at as f32 + 0.5) * place.texel[axis] - side / 2.);
            let t = 0.5 + (across * sin - down * cos) / length;
            if t <= first.0 {
                return first.1;
            }
            let Some(next) = self.stops.iter().position(|stop| t <= stop.0) else { return last.1 };
            let [(low, from), (high, to)] = [self.stops[next - 1], self.stops[next]];
            let along = if high > low { (t - low) / (high - low) } else { 1. };
            std::array::from_fn(|i| from[i] + (to[i] - from[i]) * along)
        })
    }
}

impl Look for Pattern {
    fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    fn radii(&self) -> Corners<Pixels> {
        self.radii
    }

    fn sign(&self, key: &mut Vec<u32>) {
        self.blend.sign(key);
        let tile = [self.tile.origin.x - self.bounds.origin.x, self.tile.origin.y - self.bounds.origin.y, self.tile.size.width, self.tile.size.height];
        let address = Rc::as_ptr(&self.picture) as usize as u64;
        key.extend(tile.map(|side| f32::from(side).to_bits()));
        key.extend([self.columns, self.opacity.to_bits(), address as u32, (address >> 32) as u32]);
    }

    fn texture(&self) -> Option<Rc<EffectImage>> {
        Some(Rc::clone(&self.picture))
    }

    fn change(&self, below: Texels, place: &Place) -> Texels {
        let EffectContents::Pixels(bytes) = &self.picture.contents else { return vec![[0.; 4]; below.len()] };
        let (pixels, [width, height]) = (bytes.as_chunks::<4>().0, self.picture.texture.size);
        let [left, top] = [self.tile.origin.x - self.bounds.origin.x, self.tile.origin.y - self.bounds.origin.y].map(f32::from);
        let [across, down] = [self.tile.size.width, self.tile.size.height].map(f32::from);
        let texel = |x: f32, y: f32| {
            let near = |at: f32, side: u32| at.clamp(0., side as f32 - 1.) as usize;
            pixels[near(y, height) * width as usize + near(x, width)].map(|v| f32::from(v) / 255.)
        };
        self.blend.over_each(below, place.size[0], |x, y| {
            let u = (place.start[0] + (x as f32 + 0.5) * place.texel[0] - left) / across;
            let v = (place.start[1] + (y as f32 + 0.5) * place.texel[1] - top) / down;
            if u < 0. || u >= self.columns as f32 || !(0. ..1.).contains(&v) {
                return [0.; 4];
            }
            let (px, py) = (u.fract() * width as f32 - 0.5, v * height as f32 - 0.5);
            let (x, y) = (px.floor(), py.floor());
            let (fx, fy) = (px - x, py - y);
            let [a, b, c, d] = [texel(x, y), texel(x + 1., y), texel(x, y + 1.), texel(x + 1., y + 1.)];
            let [r, g, b, a]: [f32; 4] = std::array::from_fn(|i| (a[i] * (1. - fx) + b[i] * fx) * (1. - fy) + (c[i] * (1. - fx) + d[i] * fx) * fy);
            let solid = a.max(1e-6);
            [r / solid, g / solid, b / solid, a * self.opacity]
        })
    }
}

impl Look for Mixed {
    fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    fn radii(&self) -> Corners<Pixels> {
        Corners::default()
    }

    fn sign(&self, key: &mut Vec<u32>) {
        self.blend.sign(key);
        let address = Arc::as_ptr(&self.drawn) as usize as u64;
        key.extend([self.opacity.to_bits(), address as u32, (address >> 32) as u32]);
    }

    fn picture(&self) -> Option<Arc<RenderImage>> {
        Some(Arc::clone(&self.drawn))
    }

    fn change(&self, below: Texels, place: &Place) -> Texels {
        let Some(bytes) = self.drawn.as_bytes(0).filter(|bytes| bytes.len() == below.len() * 4) else { return vec![[0.; 4]; below.len()] };
        let drawn = bytes.as_chunks::<4>().0;
        self.blend.over_each(below, place.size[0], |x, y| {
            let [b, g, r, a] = drawn[y * place.size[0] + x].map(|v| f32::from(v) / 255.);
            let solid = a.max(1e-6);
            [r / solid, g / solid, b / solid, a * self.opacity]
        })
    }
}
