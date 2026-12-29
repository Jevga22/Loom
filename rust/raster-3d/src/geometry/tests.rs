use super::*;
use crate::views::Random;

const LEFT: u8 = 1;
const RIGHT: u8 = 2;
const ABOVE: u8 = 8;
const FAR: u8 = 32;

fn frame(width: usize, height: usize) -> Frame {
    let bands = vec![Vec::new(); height.div_ceil(BAND)];
    Frame { width, height, half: [width as f32 * 0.5, height as f32 * 0.5], bands, ..Frame::default() }
}

fn place(frame: &Frame, id: usize) -> [f64; 2] {
    let [x, y, ..] = frame.vertices[id].screen;
    [f64::from(x), f64::from(y)]
}

fn size([p, q, r]: [[f64; 2]; 3]) -> f64 {
    (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
}

fn bounds(corners: [[f64; 2]; 3], frame: &Frame) -> Option<[f64; 4]> {
    let [x, y] = [(0, frame.width), (1, frame.height)].map(|(axis, side)| {
        let [p, q, r] = corners.map(|corner| corner[axis]);
        let low = (p.min(q).min(r) - 0.875).ceil().max(0.);
        [low, (p.max(q).max(r) - 0.125).floor().min((side - 1) as f64)]
    });
    (x[0] <= x[1] && y[0] <= y[1]).then_some([x[0], x[1], y[0], y[1]])
}

fn edge(a: [f64; 2], b: [f64; 2]) -> [f64; 3] {
    [a[1] - b[1], b[0] - a[0], b[1] * a[0] - b[0] * a[1]]
}

fn matches([across, down, offset]: [f64; 3], edge: &Edge) -> bool {
    match edge.side {
        Side::Closed => across == 0. && down > 0. && edge.start == offset && edge.slope == down,
        Side::Open => across == 0. && down <= 0. && edge.start == offset && edge.slope == down,
        side => {
            let is_left = matches!(side, Side::Left);
            across != 0. && (across > 0.) == is_left && edge.start == -offset / across && edge.slope == -down / across
        }
    }
}

fn check(made: &Triangle, frame: &Frame) {
    let corners = made.vertices.map(|id| place(frame, id as usize));
    let [p, q, r] = corners;
    let area = size(corners);
    assert!(area > 0.);
    let found = [made.min_x, made.max_x, made.min_y, made.max_y].map(|v| v as f64);
    assert_eq!(bounds(corners, frame), Some(found));
    let edges = [edge(q, r), edge(r, p), edge(p, q)];
    for plain in edges {
        assert_eq!(made.edges.iter().filter(|made| matches(plain, made)).count(), 1, "{plain:?}");
    }
    let across = edges.map(|edge| edge[0] / area);
    let down = edges.map(|edge| edge[1] / area);
    let offset = [q[0] * r[1] - r[0] * q[1], r[0] * p[1] - p[0] * r[1], p[0] * q[1] - q[0] * p[1]].map(|v| v / area);
    let start: [f64; 3] = std::array::from_fn(|i| across[i] * found[0] + down[i] * found[2] + offset[i]);
    let screens = made.vertices.map(|id| frame.vertices[id as usize].screen);
    let z = |v: [f64; 3]| {
        let [a, b, c]: [f64; 3] = std::array::from_fn(|i| v[i] * f64::from(screens[i][2]));
        (a + b + c) as f32
    };
    assert_eq!(made.depth, [z(start), z(across), z(down)]);
    let inverse = |v: [f64; 3]| std::array::from_fn(|i| (v[i] * f64::from(screens[i][3])) as f32);
    assert_eq!(made.weight, inverse(std::array::from_fn(|i| start[i] + (across[i] + down[i]) * 0.5)));
    assert_eq!(made.weight_x, inverse(across));
    assert_eq!(made.weight_y, inverse(down));
}

#[test]
fn triangles_equal_the_plain_setup() {
    let mut random = Random(21);
    let mut kept = 0;
    for (width, height) in [(1, 1), (17, 5), (400, 300), (1920, 1080)] {
        for culls in [false, true] {
            let mut frame = frame(width, height);
            let half = height as f32 / 2.;
            for i in 0..1500 {
                let reach = [0.004, 0.05, 0.6, 4.][i & 3];
                let place = random.point(1.1);
                for _ in 0..3 {
                    let [x, mut y, _] = add(place, random.point::<3>(reach));
                    if i % 7 == 0 {
                        y = (y * half).round() / half;
                    }
                    let clip = scale([x, y, random.part(), 1.], if i % 5 == 0 { 3. } else { 1. });
                    let world = random.point(1.);
                    frame.push_vertex(Projected { clip, world, normal: [0., 0., 1.], ..Projected::default() }).unwrap();
                }
            }
            let count = frame.vertices.len();
            let surface = Surface { culls, ..Surface::new(1, 128, 0) };
            for i in (0..count as u32).step_by(3) {
                frame.submit([i, i + 1, i + 2], 0, &surface).unwrap();
            }
            let mut bands = vec![Vec::new(); frame.bands.len()];
            for (i, triangle) in frame.triangles.iter().enumerate() {
                check(triangle, &frame);
                bands[triangle.min_y / BAND..=triangle.max_y / BAND].iter_mut().for_each(|band| band.push(i as u32));
            }
            assert_eq!(frame.bands, bands);
            let expected = (0..count).step_by(3).filter(|&i| {
                let [a, b, c] = [i, i + 1, i + 2].map(|id| frame.vertices[id].code);
                let corners = [i, i + 1, i + 2].map(|id| place(&frame, id));
                (a | b | c) & (NEAR | WIDE | INVALID) == 0
                    && a & b & c & OUTSIDE == 0
                    && (size(corners) < 0. || size(corners) > 0. && !culls)
                    && bounds(corners, &frame).is_some()
            });
            let whole = frame.triangles.iter().filter(|t| t.vertices.iter().all(|&id| (id as usize) < count));
            assert_eq!(whole.count(), expected.count(), "{width}x{height}");
            kept += frame.triangles.len();
        }
    }
    assert!(kept > 5000, "{kept}");
}

#[test]
fn vertices_of_a_mesh_get_the_normal_and_color_of_a_single_one() {
    use crate::{Instance, Mesh, Vertex};
    let mut random = Random(9);
    let normals = [[0., 0., 1.], [0., 1., 0.], unit([1., 2., 3.])];
    let colors = [0xff00_00ff, 0x8000_ff00, 0];
    let vertices = (0..300).map(|_| Vertex {
        position: random.point(0.5),
        normal: normals[random.below(3)],
        color: colors[random.below(3)],
        uv: [0.; 2],
    });
    let vertices: Vec<_> = vertices.collect();
    let transform = [[0.6, 0.3, -0.2, 0.], [-0.5, 1.7, 0.9, 0.], [0.2, -0.1, 0.4, 0.], [0.1, 0.2, 0.5, 1.]];
    let object = |vertices: &[Vertex]| Instance {
        mesh: Mesh::new(vertices.to_vec(), vec![0; 3]).unwrap(),
        transform,
        color: 0xff80_c0ff,
        surface: Surface::new(1, 128, 0),
    };
    let (mut whole, mut single) = (frame(90, 70), frame(90, 70));
    whole.place(&object(&vertices), crate::IDENTITY).unwrap();
    for vertex in &vertices {
        single.place(&object(&[*vertex]), crate::IDENTITY).unwrap();
    }
    let parts = |frame: &Frame| frame.vertices.iter().map(|v| (v.normal, v.color, v.screen)).collect::<Vec<_>>();
    assert_eq!(parts(&whole), parts(&single));
    let kinds = single.vertices.iter().map(|v| (v.normal.map(f32::to_bits), v.color.map(f32::to_bits)));
    assert_eq!(kinds.collect::<std::collections::HashSet<_>>().len(), 9);
}

#[test]
fn vertices_that_are_not_numbers_are_invalid() {
    let code = |clip, world, normal| {
        let mut vertex = Projected { clip, world, normal, ..Projected::default() };
        vertex.classify([8.; 2]);
        vertex.code
    };
    let (good, zero) = ([0., 0., 0.5, 1.], [0.; 3]);
    assert_eq!(code(good, zero, zero), 0);
    assert_eq!(code([0.; 4], zero, zero), INVALID);
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for i in 0..4 {
            let mut clip = good;
            clip[i] = bad;
            assert_eq!(code(clip, zero, zero), INVALID);
            if i < 3 {
                let mut part = zero;
                part[i] = bad;
                assert_eq!([code(good, part, zero), code(good, zero, part)], [INVALID; 2]);
            }
        }
    }
    assert_eq!(code([-1.1, 0., 0.5, 1.], zero, zero), LEFT);
    assert_eq!(code([0., 0., 1.5, 1.], zero, zero), FAR);
    assert_eq!(code([0., 0., -0.5, 1.], zero, zero), NEAR);
    assert_eq!(code([0., 1.1, 1.5, 1.], zero, zero), ABOVE | FAR);
    assert_eq!(code([9., 0., -0.1, 1.], zero, zero), RIGHT | WIDE | NEAR);
}
