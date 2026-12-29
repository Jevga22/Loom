use crate::block::{Block, at, put};
use crate::geometry::Edge;
use crate::math::{add, at_most, cross, dot, floor, scale, unit};
use crate::{Error, Matrix};

const SIDE: usize = 1024;
const OVERDRAW: isize = 16;
const OUTSIDE: u32 = u32::MAX;
const BORDER: u32 = OUTSIDE - 1;

#[derive(Debug, Clone, Copy)]
pub struct ShadowProjection {
    pub matrix: Matrix,
    pub texel: f32,
    pub bias: f32,
}

#[derive(Debug, Default)]
pub struct ShadowMap {
    columns: [[f32; 3]; 4],
    offset: f32,
    bias: f32,
    depth: Vec<f32>,
    remaining: isize,
}

type Coverage<'a> = &'a dyn Fn([f32; 3], [f32; 3], [f32; 3]) -> bool;

impl ShadowMap {
    pub fn begin(&mut self, projection: ShadowProjection) -> Result<(), Error> {
        let half = SIDE as f32 * 0.5;
        self.columns = projection.matrix.map(|[x, y, z, _]| [x * half, y * -half, z]);
        self.columns[3] = add(self.columns[3], [half, half, 0.]);
        self.offset = projection.texel * 1.5;
        self.bias = projection.bias;
        self.remaining = (SIDE * SIDE) as isize * OVERDRAW;
        if self.depth.is_empty() {
            self.depth.try_reserve_exact(SIDE * SIDE).map_err(|_| Error::Limit)?;
            self.depth.resize(SIDE * SIDE, 1.);
        } else {
            self.depth.fill(1.);
        }
        Ok(())
    }

    pub fn bytes(&self) -> usize {
        self.depth.capacity() * size_of::<f32>()
    }

    #[inline(always)]
    fn project(&self, point: [f32; 3]) -> [f32; 3] {
        let [x, y, z, origin] = self.columns;
        std::array::from_fn(|i| x[i] * point[0] + y[i] * point[1] + z[i] * point[2] + origin[i])
    }

    pub fn card_axes(direction: [f32; 3]) -> ([f32; 3], [f32; 3]) {
        let across = cross([0., 1., 0.], direction);
        let right = if dot(across, across).sqrt() > 1e-3 { unit(across) } else { [1., 0., 0.] };
        (right, cross(direction, right))
    }

    pub fn cast(&mut self, world: [[f32; 3]; 3], culls: bool, coverage: Option<Coverage<'_>>) {
        if self.remaining < 0 || self.depth.is_empty() {
            return;
        }
        let [first, second, third] = world.map(|v| self.project(v));
        let xy = |v: [f32; 3]| [v[0] as f64, v[1] as f64];
        let p = xy(first);
        let mut q = xy(second);
        let mut r = xy(third);
        let turn = (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
        let flipped = turn < 0.;
        if !turn.is_finite() || turn == 0. || (culls && !flipped) {
            return;
        }
        let area = turn.abs();
        let low = p[1].min(q[1]).min(r[1]) - 0.5;
        let high = p[1].max(q[1]).max(r[1]) - 0.5;
        if low > (SIDE - 1) as f64
            || high < 0.
            || p[0].min(q[0]).min(r[0]) >= SIDE as f64
            || p[0].max(q[0]).max(r[0]) < 0.
        {
            return;
        }
        let top = low.max(0.).ceil() as usize;
        let bottom = high.min((SIDE - 1) as f64) as usize;
        if top > bottom {
            return;
        }
        let mut dz1 = second[2] as f64 - first[2] as f64;
        let mut dz2 = third[2] as f64 - first[2] as f64;
        if flipped {
            std::mem::swap(&mut q, &mut r);
            std::mem::swap(&mut dz1, &mut dz2);
        }
        let across = (dz1 * (r[1] - p[1]) - dz2 * (q[1] - p[1])) / area;
        let down = (dz2 * (q[0] - p[0]) - dz1 * (r[0] - p[0])) / area;
        let slope_bias = (2.5 * across.abs().max(down.abs()) + f32::EPSILON as f64 * 2.).min(0.02);
        let edges = [Edge::new(p, q), Edge::new(q, r), Edge::new(r, p)];
        let gradient = |parts: [f64; 3]| {
            let mut v = parts.map(|n| (n / area) as f32);
            if flipped {
                v.swap(1, 2);
            }
            v
        };
        let dx = gradient([q[1] - r[1], r[1] - p[1], p[1] - q[1]]);
        let dy = gradient([r[0] - q[0], p[0] - r[0], q[0] - p[0]]);
        self.remaining -= (bottom - top + 1) as isize;
        for row in top..=bottom {
            let line = row as f64 + 0.5;
            let mut left = 0.;
            let mut right = SIDE as f64;
            for edge in edges {
                edge.clip(line, 0.5, &mut left, &mut right);
            }
            if left >= right {
                continue;
            }
            let start = left.ceil() as usize;
            let end = right.ceil() as usize;
            self.remaining -= (end - start) as isize;
            if self.remaining < 0 {
                return;
            }
            let initial = first[2] as f64 + down * (line - p[1]) + across * (start as f64 + 0.5 - p[0]);
            let pixels = &mut self.depth[row * SIDE + start..row * SIDE + end];
            if let Some(covers) = coverage {
                let origin = add([1., 0., 0.], scale(dy, (line - p[1]) as f32));
                for (i, depth) in pixels.iter_mut().enumerate() {
                    let z = initial + i as f64 * across;
                    let value = (z + slope_bias) as f32;
                    if z >= 0. && value < *depth {
                        let step = ((start + i) as f64 + 0.5 - p[0]) as f32;
                        if covers(add(origin, scale(dx, step)), dx, dy) {
                            *depth = value;
                        }
                    }
                }
            } else {
                for (i, depth) in pixels.iter_mut().enumerate() {
                    let z = initial + i as i32 as f64 * across;
                    let value = (z + slope_bias) as f32;
                    *depth = if (z >= 0.) & (value < *depth) { value } else { *depth };
                }
            }
        }
    }

    pub fn visibility(&self, world: [f32; 3], normal: [f32; 3]) -> f32 {
        if self.is_empty() {
            return 1.;
        }
        let spot = self.spot(world, normal);
        let texel = texel(spot);
        if texel == OUTSIDE { 1. } else { faded(spot, self.share(texel, spot)) }
    }

    pub(crate) fn show_rows(&self, block: &mut Block) {
        let count = block.length();
        block.shown[..count].fill(1.);
        if self.is_empty() {
            return;
        }
        for i in 0..count {
            let spot = self.spot(at(&block.world, i), at(&block.normal, i));
            put(spot, i, &mut block.spot);
            block.texels[i] = if block.sun[i] > 0. { texel(spot) } else { OUTSIDE };
        }
        for i in 0..count {
            if block.texels[i] != OUTSIDE {
                block.shown[i] = self.share(block.texels[i], at(&block.spot, i));
            }
        }
        for i in 0..count {
            let shown = faded(at(&block.spot, i), block.shown[i]);
            block.shown[i] = if block.texels[i] == OUTSIDE { 1. } else { shown };
        }
    }

    #[cfg(test)]
    pub(crate) fn plain_visibility(&self, world: [f32; 3]) -> f32 {
        let [x, y, z] = self.project(world);
        let side = SIDE as f32;
        if !(x > 0. && x < side && y > 0. && y < side && z < 1.) {
            return 1.;
        }
        let texel = |v: f32| (v as isize).clamp(0, SIDE as isize - 1) as usize;
        let [a, b, c, d] = [(-1.25, -1.25), (0.25, -1.25), (-1.25, 0.25), (0.25, 0.25)].map(|(dx, dy)| {
            let (left, top) = ((x + dx).floor(), (y + dy).floor());
            let line = |row: f32| {
                let lit = [left, left + 1.].map(|x| z - self.bias < self.depth[texel(row) * SIDE + texel(x)]);
                let [a, b] = lit.map(|lit| if lit { 1. } else { 0. });
                a + (b - a) * (x + dx - left)
            };
            let (upper, lower) = (line(top), line(top + 1.));
            upper + (lower - upper) * (y + dy - top)
        });
        let fade = (x.min(side - x).min(y.min(side - y)) * (24. / side)).min(1.);
        1. + (((a + b) + (c + d)) * 0.25 - 1.) * fade
    }

    fn is_empty(&self) -> bool {
        self.remaining < 0 || self.depth.is_empty()
    }

    #[inline(always)]
    fn spot(&self, world: [f32; 3], normal: [f32; 3]) -> [f32; 3] {
        self.project(add(world, scale(normal, self.offset)))
    }

    #[inline(always)]
    fn share(&self, texel: u32, spot: [f32; 3]) -> f32 {
        let reference = spot[2] - self.bias;
        let even = self.depth.get(texel as usize..).and_then(|depths| even_share(depths, reference));
        even.unwrap_or_else(|| self.mixed_share(spot, reference))
    }

    fn mixed_share(&self, [x, y, _]: [f32; 3], reference: f32) -> f32 {
        let bound = |v: f32| (v as isize).clamp(0, SIDE as isize - 1) as usize;
        let lit = |x: f32, y: f32| f32::from(u8::from(reference < self.depth[bound(y) * SIDE + bound(x)]));
        let mix = |x: f32, y: f32| {
            let (i, j) = (floor(x), floor(y));
            let [upper, lower] = [j, j + 1.].map(|j| {
                let first = lit(i, j);
                first + (lit(i + 1., j) - first) * (x - i)
            });
            upper + (lower - upper) * (y - j)
        };
        let (left, right) = (x - 1.25, x + 0.25);
        let (top, bottom) = (y - 1.25, y + 0.25);
        ((mix(left, top) + mix(right, top)) + (mix(left, bottom) + mix(right, bottom))) * 0.25
    }
}

#[inline(always)]
fn texel([x, y, z]: [f32; 3]) -> u32 {
    let side = SIDE as f32;
    let cell = |v: f32| (floor(v) + 12_582_912.).to_bits().wrapping_sub(0x4b40_0000);
    let (column, row) = (cell(x - 1.25), cell(y - 1.25));
    let last = SIDE as u32 - 3;
    let texel = if (column < last) & (row < last) { row.wrapping_mul(SIDE as u32) + column } else { BORDER };
    if (x > 0.) & (x < side) & (y > 0.) & (y < side) & (z < 1.) { texel } else { OUTSIDE }
}

#[inline(always)]
fn even_share(depths: &[f32], reference: f32) -> Option<f32> {
    let depths = depths.first_chunk::<{ 3 * SIDE + 4 }>()?;
    let mut nearest = [f32::INFINITY; 4];
    let mut farthest = [f32::NEG_INFINITY; 4];
    for j in 0..4 {
        for i in 0..4 {
            let depth = depths[j * SIDE + i];
            nearest[i] = if depth < nearest[i] { depth } else { nearest[i] };
            farthest[i] = if depth > farthest[i] { depth } else { farthest[i] };
        }
    }
    if nearest.map(|depth| reference < depth) == [true; 4] {
        Some(1.)
    } else if farthest.map(|depth| reference < depth) == [false; 4] {
        Some(0.)
    } else {
        None
    }
}

#[inline(always)]
fn faded([x, y, _]: [f32; 3], share: f32) -> f32 {
    let side = SIDE as f32;
    let border = at_most(at_most(x, side - x), at_most(y, side - y));
    1. + (share - 1.) * at_most(border * (24. / side), 1.)
}

#[cfg(test)]
mod tests;
