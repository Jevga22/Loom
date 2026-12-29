#![forbid(unsafe_code)]

use loom_physics_2d::{
    admission::WorldDef,
    geometry::Geometry,
    math::V2,
    types::{BodyDef, BodyType, ShapeDef},
    world::World,
};

const DT: f32 = 1.0 / 60.0;
const GAPS: [f32; 5] = [0.099, 0.101, 0.103, 0.105, 0.11];

struct Numbers(u64);

impl Numbers {
    fn coordinate(&mut self, size: f32) -> f32 {
        let upper = (1u32 << 24) + 1;
        loop {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let sample = (self.0 ^ (self.0 >> 31)) as u32;
            let product = u64::from(sample) * u64::from(upper);
            if product as u32 >= upper.wrapping_neg() % upper {
                let bits = (product >> 32) as u32;
                return if bits == upper - 1 {
                    size
                } else {
                    2.0 * size * (bits as f32 / (1 << 24) as f32) - size
                };
            }
        }
    }

    fn point(&mut self, size: f32) -> V2 {
        V2::new(self.coordinate(size), self.coordinate(size))
    }
}

fn world(workers: isize) -> World {
    World::new(WorldDef {
        gravity: V2::ZERO,
        workers,
        ..WorldDef::default()
    })
}

fn add(w: &mut World, def: BodyDef, geometry: &Geometry) -> i32 {
    let body = w.create_body(&def);
    assert!(w.add_shape(body, geometry, &ShapeDef::default()) >= 0);
    body
}

fn wall(w: &mut World, position: V2, width: f32, height: f32) {
    add(
        w,
        BodyDef::new(BodyType::Static, position),
        &Geometry::rectangle(width, height),
    );
}

fn capsule(radius: f32) -> Geometry {
    Geometry::Capsule {
        a: V2::new(-0.2, 0.),
        b: V2::new(0.2, 0.),
        radius,
    }
}

#[test]
fn ray_finds_the_nearest_of_many_shapes() {
    let mut numbers = Numbers(7);
    let mut all = world(1);
    let mut alone = Vec::new();
    for i in 0..120 {
        let kind = if i % 3 == 0 {
            BodyType::Dynamic
        } else {
            BodyType::Static
        };
        let place = BodyDef::new(kind, numbers.point(8.));
        let shape = match i % 4 {
            1 => Geometry::rectangle(0.5, 0.3),
            3 => capsule(0.15),
            _ => Geometry::circle(0.2),
        };
        let mut single = world(1);
        add(&mut single, place, &shape);
        add(&mut all, place, &shape);
        alone.push(single);
    }
    let mut hits = 0;
    for _ in 0..800 {
        let start = numbers.point(10.);
        let end = numbers.point(10.);
        let ray = |w: &World| {
            w.ray_cast_closest(start, end, u32::MAX)
                .map(|h| (h.fraction, h.point, h.normal))
        };
        let expected = alone.iter().filter_map(ray).min_by(|a, b| a.0.total_cmp(&b.0));
        let found = ray(&all);
        assert_eq!(found, expected);
        hits += usize::from(found.is_some());
    }
    assert!(hits > 100);
}

#[test]
fn fast_body_with_a_sensor_stops_at_a_thin_plate() {
    let mut w = world(1);
    wall(&mut w, V2::ZERO, 0.1, 6.);
    let body = add(
        &mut w,
        BodyDef::new(BodyType::Dynamic, V2::new(-2., 0.)),
        &Geometry::circle(0.1),
    );
    assert!(
        w.add_shape(
            body,
            &Geometry::circle(1.),
            &ShapeDef {
                density: 0.,
                sensor: true,
                ..ShapeDef::default()
            }
        ) >= 0
    );
    w.set_linear_velocity(body, V2::new(300., 0.));
    w.step(DT, 4);
    assert!((w.position(body).x + 0.15).abs() <= 0.02);
}

fn wall_and_body(gap: f32, speed: f32, bullet: bool) -> (World, i32) {
    let mut w = world(1);
    wall(&mut w, V2::ZERO, 0.1, 6.);
    let body = add(
        &mut w,
        BodyDef {
            position: V2::new(-0.15 - gap, 0.),
            linear_velocity: V2::new(speed, 0.),
            bullet,
            ..BodyDef::default()
        },
        &Geometry::circle(0.1),
    );
    (w, body)
}

#[test]
fn fast_bodies_stop_at_a_thin_wall() {
    for (speed, bullet) in [(30., true), (30., false), (7., false)] {
        for gap in GAPS {
            let (mut w, body) = wall_and_body(gap, speed, bullet);
            for _ in 0..4 {
                w.step(DT, 4);
                assert!(w.position(body).x < -0.148, "{gap} {speed} {bullet}");
            }
        }
    }
}

#[test]
fn kicked_body_stops_at_a_thin_wall_after_rolling_up_to_it() {
    for gap in GAPS {
        let (mut w, body) = wall_and_body(gap, 0.3, false);
        for _ in 0..30 {
            if w.position(body).x < -0.156 {
                w.step(DT, 4);
            }
        }
        w.set_linear_velocity(body, V2::new(30., 0.));
        for _ in 0..2 {
            w.step(DT, 4);
        }
        assert!(w.position(body).x < -0.148, "{gap}");
    }
}

#[test]
fn slow_body_does_not_sink_into_a_wall() {
    for gap in GAPS {
        let (mut w, body) = wall_and_body(gap, 1., false);
        for _ in 0..12 {
            w.step(DT, 4);
            assert!(w.position(body).x < -0.148, "{gap}");
        }
    }
}

fn stays_on_left(shape: &Geometry, velocity: V2, spin: f32) {
    let mut numbers = Numbers(5);
    for _ in 0..200 {
        let mut w = world(1);
        wall(&mut w, V2::ZERO, 0.1, 60.);
        let def = BodyDef {
            position: V2::new(-0.6 + numbers.point(0.3).x, 0.),
            angle: numbers.point(std::f32::consts::PI).x,
            linear_velocity: velocity,
            angular_velocity: spin,
            ..BodyDef::default()
        };
        let body = add(&mut w, def, shape);
        for _ in 0..30 {
            w.step(DT, 4);
        }
        assert!(w.center(body).x <= 0.);
    }
}

#[test]
fn turned_bodies_do_not_swing_through_a_thin_wall() {
    let triangle = Geometry::Polygon {
        points: vec![V2::new(-0.15, -0.1), V2::new(0.2, -0.05), V2::new(0., 0.2)],
        radius: 0.,
    };
    for shape in [Geometry::rectangle(0.2, 0.2), capsule(0.05), triangle] {
        stays_on_left(&shape, V2::new(60., 0.), 0.);
    }
}

#[test]
fn spinning_capsule_does_not_turn_through_a_thin_wall() {
    stays_on_left(&capsule(0.05), V2::new(60., 24.), 20.);
    stays_on_left(&capsule(0.05), V2::new(90., 0.), 20.);
}

fn bullets(workers: isize) -> Vec<V2> {
    let mut w = world(workers);
    let mut numbers = Numbers(3);
    for x in [-10.5, 10.5] {
        wall(&mut w, V2::new(x, 0.), 1., 22.);
    }
    for y in [-10.5, 10.5] {
        wall(&mut w, V2::new(0., y), 22., 1.);
    }
    for _ in 0..20 {
        wall(&mut w, numbers.point(8.), 0.8, 0.8);
    }
    let shape = ShapeDef {
        friction: 0.,
        restitution: 1.,
        ..ShapeDef::default()
    };
    let mut ids = Vec::new();
    for _ in 0..160 {
        let id = w.create_body(&BodyDef {
            position: numbers.point(9.),
            bullet: true,
            linear_velocity: numbers.point(40.),
            ..BodyDef::default()
        });
        assert!(w.add_shape(id, &Geometry::circle(0.1), &shape) >= 0);
        ids.push(id);
    }
    let mut fastest = 0;
    for _ in 0..240 {
        w.step(DT, 4);
        fastest = fastest.max(w.fast_bodies().len());
    }
    assert!(fastest > 64);
    ids.into_iter().map(|id| w.position(id)).collect()
}

#[test]
fn bullets_stop_at_walls_the_same_with_any_number_of_workers() {
    let positions = bullets(1);
    assert_eq!(positions.iter().filter(|p| p.x.abs().max(p.y.abs()) < 10.).count(), 160);
    assert_eq!(positions, bullets(4));
}

#[test]
fn destroying_bodies_releases_geometry_rows() {
    let mut w = World::new(WorldDef::default());
    for _ in 0..3 {
        let id = add(&mut w, BodyDef::default(), &Geometry::rectangle(2., 2.));
        w.destroy_body(id);
    }
    assert_eq!(w.geometry_rows(), 0);
}

fn platform() -> (World, i32) {
    let mut w = World::new(WorldDef::default());
    let id = add(
        &mut w,
        BodyDef::new(BodyType::Kinematic, V2::ZERO),
        &Geometry::rectangle(2., 1.),
    );
    (w, id)
}

fn run(w: &mut World, seconds: usize) {
    for _ in 0..seconds * 60 {
        w.step(DT, 4);
    }
}

#[test]
fn slow_platform_keeps_moving_with_its_rider() {
    let (mut w, lift) = platform();
    let rider = add(
        &mut w,
        BodyDef::new(BodyType::Dynamic, V2::new(0., 1.)),
        &Geometry::rectangle(1., 1.),
    );
    w.set_linear_velocity(lift, V2::new(0., 0.04));
    run(&mut w, 5);
    assert!((w.position(lift).y - 0.2).abs() <= 0.005);
    assert!((w.position(rider).y - (w.position(lift).y + 1.)).abs() <= 0.03);
}

#[test]
fn slow_turntable_keeps_turning() {
    let (mut w, table) = platform();
    w.set_angular_velocity(table, 0.01);
    run(&mut w, 10);
    assert!((w.angle(table) - 0.1).abs() <= 0.002);
    assert!(w.is_awake(table));
}

#[test]
fn motion_too_small_to_move_the_platform_falls_asleep() {
    let mut w = World::new(WorldDef::default());
    let table = add(
        &mut w,
        BodyDef {
            kind: BodyType::Kinematic,
            position: V2::new(1., 1.),
            angle: 1.,
            ..BodyDef::default()
        },
        &Geometry::rectangle(2., 1.),
    );
    w.set_linear_velocity(table, V2::new(1e-8, 0.));
    w.set_angular_velocity(table, 1e-8);
    run(&mut w, 2);
    assert!(!w.is_awake(table));
    assert!(w.is_sleeping());
}

#[test]
fn stopped_platform_falls_asleep() {
    let (mut w, lift) = platform();
    w.set_linear_velocity(lift, V2::new(0., 0.04));
    run(&mut w, 2);
    w.set_linear_velocity(lift, V2::ZERO);
    run(&mut w, 2);
    assert!(!w.is_awake(lift));
    assert!(w.is_sleeping());
}
