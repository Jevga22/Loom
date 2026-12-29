#[cfg(all(target_vendor = "apple", target_arch = "aarch64"))]
use super::apple_math::inverse;
use super::*;
use loom_raster_3d::ShadowProjection;

#[inline(always)]
pub fn look_at(eye: V, target: V, up: V) -> Matrix {
    let delta = sub(target, eye);
    let l = length(delta);
    let f = if l > 1e-6 {
        delta.map(|x| x / l)
    } else {
        [0., 0., -1.]
    };
    let u = if dot(f, up).abs() > 0.999 {
        [0., 0., -1.]
    } else {
        up
    };
    let s = normalized(cross(f, u));
    let t = cross(s, f);
    [
        [s[0], t[0], -f[0], 0.],
        [s[1], t[1], -f[1], 0.],
        [s[2], t[2], -f[2], 0.],
        [-dot(s, eye), -dot(t, eye), dot(f, eye), 1.],
    ]
}
#[inline(always)]
pub fn perspective(fov_y: f32, aspect: f32, near: f32, far: f32) -> Matrix {
    let y = 1. / (fov_y * 0.5).tan();
    let z = far / (near - far);
    [
        [y / aspect, 0., 0., 0.],
        [0., y, 0., 0.],
        [0., 0., z, -1.],
        [0., 0., z * near, 0.],
    ]
}
#[inline(always)]
pub fn ortho(w: f32, h: f32, near: f32, far: f32) -> Matrix {
    let z = 1. / (near - far);
    [
        [1. / w, 0., 0., 0.],
        [0., 1. / h, 0., 0.],
        [0., 0., z, 0.],
        [0., 0., near * z, 1.],
    ]
}
#[inline(always)]
pub fn planes(m: Matrix) -> [V4; 6] {
    let row = |i| [m[0][i], m[1][i], m[2][i], m[3][i]];
    let (x, y, z, w) = (row(0), row(1), row(2), row(3));
    let normalize = |p: V4| {
        let l = length(xyz(p));
        if l > 0. { [p[0] / l, p[1] / l, p[2] / l, p[3] / l] } else { p }
    };
    [
        normalize(add(w, x)), normalize(sub(w, x)),
        normalize(add(w, y)), normalize(sub(w, y)),
        normalize(z), normalize(sub(w, z)),
    ]
}
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub position: V,
    pub target: V,
    pub up: V,
    pub ortho_size: Option<f32>,
    pub shift: [f32; 2],
    pub fov: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            position: [0., 6., 10.],
            target: [0.; 3],
            up: [0., 1., 0.],
            ortho_size: None,
            shift: [0.; 2],
            fov: 50.,
        }
    }
}
impl Camera {
    #[inline(always)]
    pub fn lens(self, distance: f32, aspect: f32) -> Matrix {
        let mut m = if let Some(size) = self.ortho_size {
            let h = size.max(0.01) / 2.;
            ortho(h * aspect, h, 0.1, distance * 4. + 100.)
        } else {
            let near = (distance * 0.02).max(0.05);
            let far = distance * 6. + 120.;
            perspective(self.fov.clamp(1., 170.) * PI / 180., aspect, near, far)
        };
        if self.shift != [0.; 2] {
            for col in &mut m {
                for (i, s) in self.shift.into_iter().enumerate() {
                    col[i] += s.clamp(-4., 4.) * col[3]
                }
            }
        }
        m
    }
    #[inline(always)]
    pub fn project(self, [w, h]: [f32; 2]) -> Projection {
        let turn = look_at(self.position, self.target, self.up);
        let distance = length(sub(self.position, self.target)).max(0.1);
        let matrix = multiply(self.lens(distance, w.max(1.) / h.max(1.)), turn);
        Projection {
            matrix,
            planes: planes(matrix),
            right: std::array::from_fn(|i| turn[i][0]),
            up: std::array::from_fn(|i| turn[i][1]),
            distance,
            ortho: self.ortho_size.is_some(),
        }
    }
}
#[derive(Clone, Copy)]
pub struct Projection {
    pub matrix: Matrix,
    pub planes: [V4; 6],
    pub right: V,
    pub up: V,
    pub distance: f32,
    pub ortho: bool,
}
#[inline(always)]
fn line(inv: Matrix, x: f32, y: f32, epsilon: f32) -> Option<(V, V, f32)> {
    let near = transform(inv, [x, y, 0., 1.]);
    let far = transform(inv, [x, y, 1., 1.]);
    if !(near[3].abs() > epsilon && far[3].abs() > epsilon) {
        return None;
    }
    let divide = |[x, y, z, w]: V4| [x / w, y / w, z / w];
    let a = divide(near);
    let d = sub(divide(far), a);
    let l = length(d);
    (l > 0. && l.is_finite()).then(|| (a, d.map(|v| v / l), l))
}
impl Projection {
    pub fn ray(&self, [x, y]: [f64; 2], [w, h]: [f64; 2]) -> Option<(V, V)> {
        if !(w > 0. && h > 0.) {
            return None;
        }
        let (o, d, _) = line(
            inverse(self.matrix)?,
            (x / w) as f32 * 2. - 1.,
            1. - (y / h) as f32 * 2.,
            0.,
        )?;
        Some((o, d))
    }
    pub fn shadow(&self, direction: V, fog_far: Option<f32>) -> ShadowProjection {
        let fallback = ShadowProjection {
            matrix: IDENTITY,
            texel: 0.,
            bias: 0.0015,
        };
        let Some(inv) = inverse(self.matrix) else {
            return fallback;
        };
        let reach = fog_far
            .unwrap_or(if self.ortho {
                self.distance * 4. + 100.
            } else {
                self.distance * 3. + 20.
            })
            .min(self.distance * 3. + 40.);
        let mut view = look_at(direction.map(|x| -x), [0.; 3], [0., 1., 0.]);
        let mut lo = [f32::MAX; 3];
        let mut hi = [-f32::MAX; 3];
        for (x, y) in [
            (-1., -1.),
            (1., -1.),
            (-1., 1.),
            (1., 1.),
            (0., 0.),
            (0., -1.),
            (0., 1.),
        ] {
            let Some((o, d, span)) = line(inv, x, y, 1e-9) else {
                continue;
            };
            if span <= 1e-6 {
                continue;
            }
            let mut t = reach.min(span);
            if d[1] < -1e-4 && o[1] > 0. {
                t = t.min(-o[1] / d[1])
            }
            for lift in [-0.5, 4.] {
                let p = transform(
                    view,
                    point(add(add(o, scale(d, t.max(0.))), [0., lift, 0.])),
                );
                for i in 0..3 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i])
                }
            }
        }
        if lo[0] > hi[0] || lo[1] > hi[1] {
            return fallback;
        }
        let raw = (hi[0] - lo[0]).max(hi[1] - lo[1]) * 0.5 + 1.;
        let extent = 1.15f32
            .powf((raw.max(1.).ln() / 1.15f32.ln()).ceil())
            .min(4096.);
        let texel = extent * 2. / 1024.;
        for i in 0..2 {
            view[3][i] -= ((lo[i] + hi[i]) / 2. / texel).round() * texel
        }
        let near = -(hi[2] + 80.);
        let far = -(lo[2] - 2.);
        ShadowProjection {
            matrix: multiply(ortho(extent, extent, near, far), view),
            texel,
            bias: texel * 0.6 / (far - near).max(1.),
        }
    }
}
