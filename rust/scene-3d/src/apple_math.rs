use super::{Matrix, V4};

#[inline(always)]
pub(super) fn transform(matrix: Matrix, column: V4) -> V4 {
    std::array::from_fn(|i| {
        let xy = matrix[1][i].mul_add(column[1], matrix[0][i] * column[0]);
        let xyz = matrix[2][i].mul_add(column[2], xy);
        matrix[3][i].mul_add(column[3], xyz)
    })
}

#[inline(always)]
pub(super) fn multiply(left: Matrix, right: Matrix) -> Matrix {
    let [a, b, c, d] = right;
    [transform(left, a), transform(left, b), transform(left, c), transform(left, d)]
}

const fn root_estimates() -> [f32; 256] {
    let mut table = [0.; 256];
    let mut i = 0;
    while i < table.len() {
        let denominator = (2 * (128 + i % 128) + 1) * (1 + i / 128);
        let mut n = 256;
        while (2 * n + 1) * (2 * n + 1) * denominator <= 1 << 28 {
            n += 1;
        }
        table[i] = n as f32;
        i += 1;
    }
    table
}

const fn reciprocal_estimates() -> [f64; 256] {
    let mut table = [0.; 256];
    let mut i = 0;
    while i < table.len() {
        table[i] = ((262144 + 256 + i) / (513 + 2 * i)) as f64;
        i += 1;
    }
    table
}

#[test]
fn estimates_preserve_the_midpoint_rounding_for_all_mantissa_buckets() {
    for (i, seed) in root_estimates().into_iter().enumerate() {
        let midpoint = (128.5 + (i % 128) as f64) / 128. * (1 + i / 128) as f64;
        assert_eq!(seed, (512. / midpoint.sqrt()).round() as f32);
    }
    for (i, seed) in reciprocal_estimates().into_iter().enumerate() {
        assert_eq!(seed, (131072. / (256.5 + i as f64)).round());
    }
}

#[inline(always)]
pub(super) fn reciprocal_root(x: f32) -> f32 {
    if !x.is_normal() {
        if x.is_subnormal() && x > 0. {
            return root_normal(x * 16777216.) * 4096.;
        }
        return 1. / x.sqrt();
    }
    root_normal(x)
}

#[inline(always)]
fn root_normal(x: f32) -> f32 {
    let bits = x.to_bits();
    let exponent = (bits >> 23) as i32 - 127;
    const ESTIMATES: [f32; 256] = root_estimates();
    let index = (bits >> 16 & 127) | ((exponent & 1) as u32) << 7;
    let estimate = ESTIMATES[index as usize];
    let power = f32::from_bits(((127 - exponent.div_euclid(2) - 9) as u32) << 23);
    let mut r = estimate * power;
    for _ in 0..2 {
        r *= (-x).mul_add(r * r, 3.) * 0.5;
    }
    r
}

#[inline(always)]
pub(super) fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| {
        let j = (i + 1) % 3;
        let k = (i + 2) % 3;
        a[j].mul_add(b[k], -a[k] * b[j])
    })
}

fn reciprocal(x: f32) -> f32 {
    if !x.is_normal() || x.abs() >= f32::MAX / 4. {
        return 1. / x;
    }
    let exponent = ((x.to_bits() >> 23) & 255) as i32 - 127;
    const ESTIMATES: [f64; 256] = reciprocal_estimates();
    let estimate = ESTIMATES[(x.to_bits() >> 15 & 255) as usize];
    let power = f64::from_bits(((1023 - 9 - exponent) as u64) << 52);
    let mut r = ((estimate * power) as f32).copysign(x);
    for _ in 0..2 {
        r *= (-x).mul_add(r, 2.);
    }
    r
}

pub(super) fn inverse(m: Matrix) -> Option<Matrix> {
    let adjugate: Matrix = std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let [a, b, c] = [1, 2, 3].map(|offset| m[j ^ offset]);
            let [x, y, z] = [1, 2, 3].map(|offset| i ^ offset);
            let xyz = (b[y], a[x] * c[z]);
            let zyx = (-b[y], a[z] * c[x]);
            let yxz = (-b[x], a[y] * c[z]);
            let zxy = (b[x], a[z] * c[y]);
            let yzx = (b[z], a[y] * c[x]);
            let xzy = (-b[z], a[x] * c[y]);
            let terms = match i {
                0 => [yxz, zxy, yzx, xzy, xyz, zyx],
                1 => [yxz, zxy, xzy, yzx, xyz, zyx],
                2 => [xyz, zyx, yxz, zxy, yzx, xzy],
                _ => [yzx, xzy, zxy, yxz, zyx, xyz],
            };
            terms.into_iter().fold(0., |sum, (a, b)| a.mul_add(b, sum))
        })
    });
    let terms: V4 = std::array::from_fn(|i| m[i][0] * adjugate[0][i]);
    let det = (terms[0] + terms[2]) + (terms[1] + terms[3]);
    if det == 0. || !det.is_finite() {
        return None;
    }
    let scale = reciprocal(det);
    Some(adjugate.map(|col| col.map(|x| x * scale)))
}

#[test]
fn unprojection_preserves_the_simd_depth_of_a_perspective_camera() {
    let camera = [
        [1.3795819, -0.613453, -0.560636, -0.55994964],
        [0., 2.40138, -0.3881326, -0.38765743],
        [-1.0549744, -0.80220777, -0.7331394, -0.73224187],
        [8.2813557e-07, 0., 11.389966, 11.608187],
    ];
    assert_eq!(
        inverse(camera).unwrap().map(|v| v.map(f32::to_bits)),
        [
            [1055534788, 881938092, 3199407292, 847391139],
            [3183026230, 1052060550, 3186759277, 835369752],
            [3252663420, 3248152427, 3255977160, 3230247462],
            [1104904167, 1100477975, 1108313309, 1082774872],
        ]
    );
    assert_eq!(inverse([[0.; 4]; 4]), None);
}

#[inline(always)]
fn dot4(a: V4, b: V4) -> f32 {
    (a[0] * b[0] + a[2] * b[2]) + (a[1] * b[1] + a[3] * b[3])
}

fn sinc(x: f32) -> f32 {
    if x == 0. { 1. } else { x.sin() / x }
}

pub(super) fn interpolate_rotation(start: V4, end: V4, alpha: f32) -> V4 {
    let end = if dot4(start, end) < 0. {
        end.map(|x| -x)
    } else {
        end
    };
    let delta = std::array::from_fn(|i| start[i] - end[i]);
    let sum = std::array::from_fn(|i| start[i] + end[i]);
    let angle = 2. * dot4(delta, delta).sqrt().atan2(dot4(sum, sum).sqrt());
    let scale = reciprocal(sinc(angle));
    let weight = |x| sinc(x * angle) * scale * x;
    let (a, b) = (weight(1. - alpha), weight(alpha));
    let q = std::array::from_fn(|i| a.mul_add(start[i], b * end[i]));
    let r = reciprocal_root(dot4(q, q));
    q.map(|x| x * r)
}

#[test]
fn interpolated_rotation_keeps_simd_rounding_at_the_start_of_a_step() {
    let q = interpolate_rotation(
        [0., 0., 0., 1.],
        [0.0021750734, -0.000000010339604, -0.0014852812, 0.99999654],
        0.,
    );
    assert_eq!(q, [0., 0., 0., 0.99999994]);
}

pub(super) fn rotation_axes(q: V4) -> [[f32; 3]; 3] {
    let [x, y, z, w] = q;
    let xx = x.mul_add(x, -y * y);
    let yy = y.mul_add(y, -z * z);
    let zz = z.mul_add(z, w * w);
    let diagonal = [
        w.mul_add(w, (-z).mul_add(z, xx)),
        (-x).mul_add(x, w.mul_add(w, yy)),
        (-y).mul_add(y, (-x).mul_add(x, zz)),
    ];
    std::array::from_fn(|i| {
        let j = (i + 1) % 3;
        let k = (i + 2) % 3;
        let mut column = [0.; 3];
        column[i] = diagonal[i];
        column[j] = 2. * q[i].mul_add(q[j], q[k] * w);
        column[k] = 2. * q[i].mul_add(q[k], -q[j] * w);
        column
    })
}

#[test]
fn moving_body_axes_match_the_interpolated_simd_matrix() {
    let q = interpolate_rotation([0., 0., 0., 1.], [0.3, -0.4, 0., 0.8660254], 0.375);
    assert_eq!(
        rotation_axes(q).map(|column| column.map(f32::to_bits)),
        [
            [1064535880, 3172313264, 1050459973],
            [3172313264, 1064893465, 1047207656],
            [3197943621, 3194691304, 1064076127],
        ]
    );
}


#[inline]
fn product_terms([x, y, z, w]: V4) -> [V4; 3] {
    [[w, -z, y, -x], [z, w, -x, -y], [-y, x, w, -z]]
}

#[inline]
pub(super) fn quaternion_product(p: V4, q: V4) -> V4 {
    let [x, y, z] = product_terms(q);
    std::array::from_fn(|i| {
        p[0].mul_add(x[i], p[1] * y[i]) + p[2].mul_add(z[i], p[3] * q[i])
    })
}

#[inline]
pub(super) fn action(q: V4, v: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = product_terms([-q[0], -q[1], -q[2], q[3]]);
    let rhs = std::array::from_fn(|i| {
        v[2].mul_add(z[i], v[0].mul_add(x[i], v[1] * y[i]))
    });
    let [a, b, c, _] = quaternion_product(q, rhs);
    [a, b, c]
}

pub(super) fn local_rotation(matrix: Matrix, lengths: [f32; 3]) -> V4 {
    let m = [0, 1, 2].map(|i| matrix[i].map(|x| x / lengths[i]));
    let [a, b, c] = [0, 1, 2].map(|i| m[i][i]);
    let trace = a + b + c;
    let q = if trace >= 0. {
        let r = 2. * (1. + trace).sqrt();
        let scale = reciprocal(r);
        [
            (m[1][2] - m[2][1]) * scale,
            (m[2][0] - m[0][2]) * scale,
            (m[0][1] - m[1][0]) * scale,
            r * 0.25,
        ]
    } else {
        let (i, d) = if a >= b && a >= c {
            (0, 1. - b - c + a)
        } else if b >= c {
            (1, 1. - a - c + b)
        } else {
            (2, 1. - a - b + c)
        };
        let r = 2. * d.sqrt();
        let scale = reciprocal(r);
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let mut q = [0.; 4];
        q[i] = r * 0.25;
        q[j] = (m[i][j] + m[j][i]) * scale;
        q[k] = (m[i][k] + m[k][i]) * scale;
        q[3] = (m[j][k] - m[k][j]) * scale;
        q
    };
    unit_rotation(q)
}

#[inline]
pub(super) fn unit_rotation(q: V4) -> V4 {
    let length = dot4(q, q);
    if length == 0. {
        return [0., 0., 0., 1.];
    }
    let factor = reciprocal_root(length);
    q.map(|v| v * factor)
}

#[test]
fn wheel_quarter_turn_preserves_the_axis_under_normalization() {
    let x = 0.70710677;
    let q = [0., 0., x, x];
    let identity = [0., 0., 0., 1.];
    assert_eq!(unit_rotation(quaternion_product(identity, q)), q);
    assert_eq!(action(q, [1., 0., 0.]), [-1.26880515e-8, 0.99999994, 0.]);
}
