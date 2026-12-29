use super::*;
use crate::views::{Random, ortho};

struct PlainEdge {
    across: f64,
    down: f64,
    offset: f64,
}

impl PlainEdge {
    fn new(a: [f64; 2], b: [f64; 2]) -> Self {
        Self { across: a[1] - b[1], down: b[0] - a[0], offset: b[1] * a[0] - b[0] * a[1] }
    }

    fn clip(&self, line: f64, left: &mut f64, right: &mut f64) {
        if self.across == 0. {
            let at = self.offset + self.down * line;
            if if self.down > 0. { at < 0. } else { at <= 0. } {
                *right = 0.;
            }
            return;
        }
        let at = -self.offset / self.across + -self.down / self.across * line - 0.5;
        if self.across > 0. { *left = left.max(at) } else { *right = right.min(at) }
    }
}

struct Plain {
    depth: Vec<f32>,
    remaining: isize,
    matrix: Matrix,
}

impl Plain {
    fn project(&self, point: [f32; 3]) -> [f32; 3] {
        let half = SIDE as f32 * 0.5;
        let [x, y, z, origin] = self.matrix.map(|[x, y, z, _]| [x * half, y * -half, z]);
        let origin = add(origin, [half, half, 0.]);
        std::array::from_fn(|i| x[i] * point[0] + y[i] * point[1] + z[i] * point[2] + origin[i])
    }

    fn cast(&mut self, world: [[f32; 3]; 3], culls: bool) {
        if self.remaining < 0 {
            return;
        }
        let corners = world.map(|v| self.project(v));
        let [p, mut q, mut r] = corners.map(|[x, y, _]| [f64::from(x), f64::from(y)]);
        let mut area = (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
        if !area.is_finite() || area == 0. || area > 0. && culls {
            return;
        }
        let least = |i: usize| p[i].min(q[i]).min(r[i]);
        let most = |i: usize| p[i].max(q[i]).max(r[i]);
        let top = (least(1) - 0.5).ceil().max(0.);
        let bottom = (most(1) - 0.5).floor().min((SIDE - 1) as f64);
        if top > bottom || least(0) >= SIDE as f64 || most(0) < 0. {
            return;
        }
        let [first, second, third] = corners.map(|corner| f64::from(corner[2]));
        let (mut dz1, mut dz2) = (second - first, third - first);
        if area < 0. {
            (q, r, dz1, dz2, area) = (r, q, dz2, dz1, -area);
        }
        let across = (dz1 * (r[1] - p[1]) - dz2 * (q[1] - p[1])) / area;
        let down = (dz2 * (q[0] - p[0]) - dz1 * (r[0] - p[0])) / area;
        let lift = (2.5 * across.abs().max(down.abs()) + f64::from(f32::EPSILON) * 2.).min(0.02);
        let edges = [PlainEdge::new(p, q), PlainEdge::new(q, r), PlainEdge::new(r, p)];
        self.remaining -= (bottom - top) as isize + 1;
        for row in top as usize..=bottom as usize {
            let line = row as f64 + 0.5;
            let (mut left, mut right) = (0., SIDE as f64);
            edges.iter().for_each(|edge| edge.clip(line, &mut left, &mut right));
            if left >= right {
                continue;
            }
            let (start, end) = (left.ceil() as usize, right.ceil() as usize);
            self.remaining -= end as isize - start as isize;
            if self.remaining < 0 {
                return;
            }
            let initial = first + down * (line - p[1]) + across * (start as f64 + 0.5 - p[0]);
            for x in start..end {
                let z = initial + (x - start) as f64 * across;
                let depth = &mut self.depth[row * SIDE + x];
                if z >= 0. && ((z + lift) as f32) < *depth {
                    *depth = (z + lift) as f32;
                }
            }
        }
    }
}

fn compare(triangles: &[[[f32; 3]; 3]]) -> isize {
    let matrix = ortho(4., 4., -4., 4.);
    let mut map = ShadowMap::default();
    let mut left = 0;
    for culls in [false, true] {
        map.begin(ShadowProjection { matrix, texel: 8. / 1024., bias: 0.001 }).unwrap();
        let mut plain = Plain { depth: vec![1.; SIDE * SIDE], remaining: (SIDE * SIDE * 16) as isize, matrix };
        for &triangle in triangles {
            map.cast(triangle, culls, None);
            plain.cast(triangle, culls);
        }
        assert_eq!(map.remaining, plain.remaining, "culls {culls}");
        assert!(map.depth == plain.depth, "culls {culls}");
        left = left.min(map.remaining);
    }
    left
}

#[test]
fn depths_equal_the_plain_loop() {
    let mut random = Random(11);
    for (count, reach, size) in [(400, 5., 0.02), (300, 4., 0.3), (60, 6., 3.), (12, 3., 40.), (8, 1., 3e4)] {
        let triangles: Vec<_> = (0..count)
            .map(|_| {
                let place = random.point(reach);
                std::array::from_fn(|_| add(place, random.point(size)))
            })
            .collect();
        compare(&triangles);
    }
}

#[test]
fn depths_on_pixel_lines_and_of_odd_numbers_equal_the_plain_loop() {
    let mut random = Random(5);
    let mut points = vec![[f32::NAN, 0., 0.], [f32::INFINITY, 0., 0.], [0., 0., f32::NAN], [0., 0., f32::INFINITY]];
    points.extend([[1e30, 1., 0.], [-1e30, -1., 0.], [1., 1e38, 0.], [0., 0., 1e38]]);
    for _ in 0..60 {
        let (row, column) = (random.signed(512.).round(), random.signed(512.).round());
        let half = if random.part() < 0.5 { 0.5 } else { 0. };
        points.push([(column + half) / 128., (row + half) / 128., random.signed(4.5)]);
    }
    let mut triangles = vec![[points[0]; 3], [points[8], points[8], points[9]]];
    triangles.extend((0..150).map(|_| std::array::from_fn(|_| points[random.below(points.len())])));
    compare(&triangles);
    let halves: Vec<_> = triangles.iter().map(|corners| corners.map(|corner| scale(corner, 0.5))).collect();
    compare(&halves);
    compare(&[]);
}

#[test]
fn a_spent_map_takes_no_more_triangles() {
    let mut triangles = vec![[[-9., -9., 0.], [9., -9., 1.], [0., 12., -1.]]; 40];
    triangles.push([[-1., -1., 3.], [1., -1., 3.], [0., 1., 3.]]);
    assert!(compare(&triangles) < 0);
}

#[test]
fn block_lookups_give_the_filtered_visibility_bit_for_bit() {
    let mut map = ShadowMap { columns: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0.; 3]], ..ShadowMap::default() };
    map.depth = (0..SIDE * SIDE)
        .map(|i| {
            let block = i / SIDE / 5 * 31 + i % SIDE / 7 * 17;
            (block % 4) as f32 / 4. + if block.is_multiple_of(3) { (i % 8) as f32 / 64. } else { 0. }
        })
        .collect();
    let lines = [-1., 0., 1.25, 1.75, 2., 3.75, 20., 24., 255.75, 511.75, 1020., 1021.25, 1022.25, 1023., 1024.];
    let lines = lines.into_iter().chain([f32::NAN, f32::INFINITY]);
    let places: Vec<f32> = lines.flat_map(|line| [line, line.next_up(), line.next_down()]).collect();
    let depths = [f32::NAN, f32::NEG_INFINITY, -1., -0., 0., 0.125, 0.25, 0.5, 0.75, 0.875];
    let depths = [depths.as_slice(), &[1f32.next_down(), 1., 2., f32::INFINITY]].concat();
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let coordinate = |random: &mut Random| match random.below(8) {
        0 => places[random.below(places.len())],
        1 => random.below(1 << 9) as f32 / 16.,
        2 => SIDE as f32 - random.below(1 << 9) as f32 / 16.,
        _ => random.below(1 << 30) as f32 / (1 << 20) as f32,
    };
    let mut seen = [0; 6];
    for step in 0..200_000 {
        let (x, y) = (coordinate(&mut random), coordinate(&mut random));
        let z = if step % 5 == 0 { depths[random.below(depths.len())] } else { random.part() };
        map.bias = if step % 2 == 0 { 0. } else { 0.001 };
        let (found, expected) = (map.visibility([x, y, z], [0.; 3]), map.plain_visibility([x, y, z]));
        assert_eq!(found.to_bits(), expected.to_bits(), "{x} {y} {z}");
        let side = SIDE as f32;
        if !(x > 0. && x < side && y > 0. && y < side && z < 1.) {
            seen[0] += 1;
            continue;
        }
        seen[1] += usize::from(x.min(y).min(side - x).min(side - y) * 24. < side);
        seen[match (texel([x, y, z]), found) {
            (BORDER, _) => 2,
            (_, 1.) => 3,
            (_, 0.) => 4,
            _ => 5,
        }] += 1;
    }
    assert!(seen.iter().all(|&count| count > 5000), "{seen:?}");
}

#[test]
fn block_lookups_read_only_whole_blocks_inside_the_map() {
    let last = SIDE as f32 - 4.;
    let mut depth = vec![0.5; SIDE * SIDE];
    let place = |x: f32, y: f32| texel([x + 1.25, y + 1.25, 0.]);
    let block = |depth: &[f32], x: f32, y: f32, z: f32| {
        let texel = place(x, y);
        if texel == BORDER { None } else { even_share(depth.get(texel as usize..)?, z) }
    };
    assert_eq!(block(&depth, 0., 0., 0.25), Some(1.));
    assert_eq!(block(&depth, last, last, 0.25), Some(1.));
    assert_eq!(block(&depth, last + 0.5, 0.75, 0.25), Some(1.));
    assert_eq!(block(&depth, last, last, 0.5), Some(0.));
    assert_eq!(block(&depth, 4., 4., f32::NAN), Some(0.));
    for (x, y) in [(last + 1., 4.), (4., last + 1.), (-0.5, 4.), (4., -0.5)] {
        assert_eq!(place(x, y), BORDER, "{x} {y}");
    }
    assert_eq!(block(&depth[..SIDE * SIDE - 1], last, last, 0.25), None);
    assert_eq!(block(&[], 0., 0., 0.25), None);
    for i in 0..16 {
        depth[(SIDE - 4 + i / 4) * SIDE + SIDE - 4 + i % 4] = 0.;
        assert_eq!(block(&depth, last, last, 0.25), if i < 15 { None } else { Some(0.) }, "{i}");
    }
}
