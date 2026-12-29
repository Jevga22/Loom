#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use loom_game::{NavMesh, Point3};
use std::{f64::consts::PI, fmt::Write};

thread_local!(static SAID: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) });

macro_rules! say {
    ($($part:tt)*) => {
        SAID.with_borrow_mut(|said| {
            said.push_str(&format!($($part)*));
            said.push('\n');
        })
    };
}

type Polygons = Vec<Vec<Point3>>;

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * (self.below(1_000_000) as f32 / 1_000_000.0)
    }

    fn point(&mut self, side: f32, height: f32) -> Point3 {
        [self.between(-2.0, side + 2.0), self.between(-height, height), self.between(-2.0, side + 2.0)]
    }
}

fn plate(x: f32, y: f32, z: f32, width: f32, depth: f32) -> Vec<Point3> {
    vec![[x, y, z], [x, y, z + depth], [x + width, y, z + depth], [x + width, y, z]]
}

fn tiles(side: usize, random: &mut Random, missing: usize, step: f32) -> Polygons {
    let mut polygons = Vec::new();
    for place in 0..side * side {
        if random.below(100) >= missing {
            let y = random.between(0.0, step);
            polygons.push(plate((place % side) as f32, y, (place / side) as f32, 1.0, 1.0));
        }
    }
    polygons
}

fn terrain(side: usize, random: &mut Random, missing: usize, height: f32, cell: f32) -> Polygons {
    let heights: Vec<f32> = (0..(side + 1) * (side + 1)).map(|_| random.between(0.0, height)).collect();
    let corner = |x: usize, z: usize| [x as f32 * cell, heights[z * (side + 1) + x], z as f32 * cell];
    let mut polygons = Vec::new();
    for (x, z) in (0..side * side).map(|place| (place % side, place / side)) {
        let (a, c) = (corner(x, z), corner(x + 1, z + 1));
        for triangle in [[a, corner(x, z + 1), c], [a, c, corner(x + 1, z)]] {
            if random.below(100) >= missing {
                polygons.push(triangle.to_vec());
            }
        }
    }
    polygons
}

fn rounds(count: usize, random: &mut Random, side: f32, size: f32, height: f32, most: usize) -> Polygons {
    let mut round = || {
        let [x, y, z] = random.point(side, height);
        let (radius, corners) = (random.between(size * 0.2, size), 3 + random.below(most - 2));
        let (turn, slope) = (random.between(0.0, 6.0), random.between(-0.3, 0.3));
        let corner = |index: usize| {
            let angle = f64::from(turn) + index as f64 * 2.0 * PI / corners as f64;
            let side = angle.cos() as f32 * radius;
            [x + side, y + side * slope, z + angle.sin() as f32 * radius]
        };
        (0..corners).map(corner).collect()
    };
    (0..count).map(|_| round()).collect()
}

fn odd(random: &mut Random) -> Polygons {
    let broken = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e7, 1.1e7, -1e7, 1e30, 0.0];
    let corner = |random: &mut Random| {
        let x = if random.below(30) == 0 { broken[random.below(8)] } else { random.below(12) as f32 };
        let y = if random.below(3) == 0 { random.between(-1.0, 1.0) } else { 0.0 };
        [x, y, if random.below(60) == 0 { broken[random.below(8)] } else { random.below(12) as f32 }]
    };
    (0..random.below(14)).map(|_| (0..random.below(20)).map(|_| corner(random)).collect()).collect()
}

fn text(points: &[Point3]) -> String {
    points.iter().fold(String::new(), |mut text, point| {
        let [x, y, z] = point.map(f32::to_bits);
        write!(text, " {x},{y},{z}").unwrap();
        text
    })
}

fn hash_of(mesh: &NavMesh, shift: Point3) -> u64 {
    let mut hash = 0xCBF2_9CE4_8422_2325u64;
    let mut add = |word: u32| hash = (hash ^ u64::from(word)).wrapping_mul(0x100_0000_01B3);
    for polygon in 0..mesh.polygon_count() {
        mesh.centroid(polygon).iter().for_each(|axis| add(axis.to_bits()));
        add(mesh.height(polygon, shift[0] + 1.0, shift[2] + 2.0).to_bits());
        for link in mesh.neighbours(polygon) {
            add(link as u32);
            mesh.portal(link).unwrap().iter().flatten().for_each(|axis| add(axis.to_bits()));
        }
    }
    hash
}

fn answers(count: usize, seed: u64) {
    let mut random = Random(seed);
    let values = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -1.0,
        0.0,
        0.0,
        0.001,
        0.01,
        0.05,
        0.05,
        0.05,
        0.2,
        0.35,
        0.35,
        0.5,
        1.0,
    ];
    let mut path = Vec::new();
    for index in 0..count {
        let is_large = index % 200 == 0;
        let mut side = if is_large { 40 } else { 1 + random.below(9) };
        let (missing, step) = (random.below(30), random.between(0.0, 0.8));
        let mut polygons = match if index % 1000 == 7 { 6 } else { random.below(6) } {
            0 => {
                let step = if random.below(2) == 0 { 0.0 } else { step };
                tiles(side, &mut random, missing, step)
            }
            1 => terrain(side, &mut random, missing, step, 1.0),
            2 => terrain(side, &mut random, missing, step, 0.3),
            3 => {
                let count = if is_large { 800 } else { random.below(60) };
                rounds(count, &mut random, side as f32, 2.0, 0.3, 16)
            }
            4 => {
                let mut polygons = tiles(side, &mut random, missing, 0.0);
                polygons.extend(rounds(6, &mut random, side as f32, 1.0, 1.0, 8));
                for _ in 0..random.below(5) {
                    let (x, z) = (random.below(8) as f32, random.below(8) as f32);
                    let width = (1 + random.below(4)) as f32;
                    polygons.push(plate(x, random.between(0.0, 0.4), z, width, 1.0));
                }
                polygons
            }
            5 => {
                side = 12;
                odd(&mut random)
            }
            _ => {
                let one = rounds(1, &mut random, 4.0, 3.0, 1.0, 16).swap_remove(0);
                let mut polygons = vec![one; 1500];
                polygons.extend(tiles(4, &mut random, 0, 0.0));
                polygons
            }
        };
        let is_shifted = random.below(5) == 0;
        let shift = if is_shifted { [[1e3, 1e5, 4e6][random.below(3)], 3.0, -777.0] } else { [0.0; 3] };
        let moved = |point: Point3| [0, 1, 2].map(|axis| point[axis] + shift[axis]);
        for polygon in &mut polygons {
            if random.below(3) == 0 {
                polygon.reverse();
            }
            if is_shifted {
                polygon.iter_mut().for_each(|point| *point = moved(*point));
            }
        }
        let climb = values[random.below(16)];
        let weld = if random.below(3) == 0 { values[random.below(16)] } else { 0.01 };
        let mut mesh = NavMesh::new(&polygons, climb, weld);
        let (climb, weld, hash) = (mesh.climb().to_bits(), mesh.weld().to_bits(), hash_of(&mesh, shift));
        let (accepted, portals) = (mesh.polygon_count(), mesh.portal_count());
        say!("{index} {} {accepted} {portals} {climb} {weld} {hash}", polygons.len());
        for _ in 0..24 {
            let mut a = moved(random.point(side as f32, 1.0));
            let mut b = moved(random.point(side as f32, 1.0));
            if random.below(4) == 0 {
                a = [a[0].round(), 0.0, a[2].round()];
            }
            if random.below(100) == 0 {
                let axis = random.below(3);
                a[axis] = [f32::NAN, f32::INFINITY, -1e30, 1e19][random.below(4)];
            }
            if random.below(50) == 0 {
                b = b.map(|axis| axis * 50.0);
            }
            let far = if random.below(3) == 0 { values[random.below(16)] } else { f32::INFINITY };
            match random.below(4) {
                0 => say!("at {}", mesh.polygon_at(a, far).map_or(-1, |polygon| polygon as i64)),
                1 => match mesh.nearest(a, far) {
                    Some((polygon, point)) => say!("nearest {polygon}{}", text(&[point])),
                    None => say!("nearest none"),
                },
                _ => say!("path {}{}", mesh.find_path(a, b, &mut path), text(&path)),
            }
        }
    }
}

#[test]
fn navigation_meshes_answer_as_swift_did() {
    answers(200, 1);
    let said = SAID.take();
    let recorded = include_str!("recorded/mesh.txt");
    for (number, (swift, rust)) in recorded.lines().zip(said.lines()).enumerate() {
        assert_eq!(rust, swift, "line {}", number + 1);
    }
    assert_eq!(said.lines().count(), recorded.lines().count());
}
