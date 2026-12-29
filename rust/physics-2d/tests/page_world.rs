#![forbid(unsafe_code)]

use loom_physics_2d::{
    admission::WorldDef,
    geometry::Geometry,
    joints::{JointDef, JointType::*},
    math::{Transform, V2, length, length_squared},
    types::{
        BodyDef,
        BodyType::{self, Dynamic, Kinematic, Static},
        ContactEvent, ShapeDef,
    },
    world::World,
};

const DT: f32 = 1. / 60.;

fn at(x: f32, y: f32) -> V2 {
    V2::new(x, y)
}

fn body(w: &mut World, kind: BodyType, p: V2, shape: Geometry) -> i32 {
    let id = w.create_body(&BodyDef::new(kind, p));
    assert!(w.add_shape(id, &shape, &ShapeDef::default()) >= 0);
    id
}

fn block(center: V2, half_width: f32, half_height: f32) -> Geometry {
    Geometry::Box {
        half_width,
        half_height,
        center,
        angle: 0.,
        radius: 0.,
    }
}

fn ground(w: &mut World, y: f32, width: f32) -> i32 {
    body(w, Static, at(0., y), block(at(0., -0.5), width / 2., 0.5))
}

fn floor() -> World {
    let mut w = World::new(WorldDef::default());
    ground(&mut w, 0., 40.);
    w
}

fn free() -> World {
    World::new(WorldDef {
        gravity: V2::ZERO,
        ..Default::default()
    })
}

fn step(w: &mut World, n: usize) {
    for _ in 0..n {
        w.step(DT, 4);
    }
}

fn pyramid(w: &mut World, rows: usize) -> Vec<i32> {
    let mut ids = Vec::new();
    for row in 0..rows {
        let count = rows - row;
        for i in 0..count {
            let x = (i as f32 - (count - 1) as f32 / 2.) * 1.05;
            ids.push(body(
                w,
                Dynamic,
                at(x, 0.5 + row as f32),
                Geometry::rectangle(1., 1.),
            ));
        }
    }
    ids
}

#[test]
fn static_compound_shapes_keep_the_body_origin_and_support_dynamic_bodies() {
    let mut w = World::new(WorldDef::default());
    let base = at(0., -0.5);
    let floor = w.create_body(&BodyDef::new(Static, base));
    let shape = ShapeDef {
        density: 10.,
        ..Default::default()
    };
    for i in -12..=12 {
        assert!(w.add_shape(floor, &block(at(i as f32, 0.), 0.5, 0.5), &shape) >= 0);
    }
    assert_eq!(w.position(floor), base);
    assert_eq!(w.center(floor), base);
    assert_eq!(w.mass(floor), 0.);
    assert_eq!(w.inertia(floor), 0.);
    assert!(!w.is_awake(floor));
    w.set_transform(floor, at(0., 0.5), 0.);
    assert_eq!(w.query_point(at(12., 0.5), u32::MAX), Some(floor));
    assert_eq!(w.query_point(at(12., -0.5), u32::MAX), None);
    let ball = body(&mut w, Dynamic, at(8., 3.), Geometry::circle(0.5));
    step(&mut w, 120);
    assert!((w.position(ball).y - 1.5).abs() <= 0.02);
    assert!(w.mass(ball) > 0.);
}

#[test]
fn a_point_inside_a_box_is_found_on_its_diagonals() {
    let mut w = World::new(WorldDef::default());
    let b = body(&mut w, Static, at(1.6, 1.), Geometry::rectangle(2.4, 1.2));
    for k in -9..=9 {
        let t = k as f32 / 10.;
        for dy in [-0.6, 0.6] {
            assert_eq!(
                w.query_point(at(1.6 + 1.2 * t, 1. + dy * t), u32::MAX),
                Some(b)
            );
        }
    }
    for p in [at(1.6, 1.7), at(2.9, 1.)] {
        assert_eq!(w.query_point(p, u32::MAX), None);
    }
}

#[test]
fn falling_circle_rests_on_ground() {
    let mut w = floor();
    let b = body(&mut w, Dynamic, at(0., 5.), Geometry::circle(0.5));
    step(&mut w, 240);
    assert!((w.position(b).y - 0.5).abs() <= 0.02);
    assert!(length(w.linear_velocity(b)) < 0.05);
}

#[test]
fn box_stack_is_stable_and_sleeps() {
    let mut w = floor();
    let boxes: Vec<_> = (0..10)
        .map(|i| {
            body(
                &mut w,
                Dynamic,
                at(0., 0.5 + i as f32),
                Geometry::rectangle(1., 1.),
            )
        })
        .collect();
    step(&mut w, 600);
    for (i, b) in boxes.into_iter().enumerate() {
        let p = w.position(b);
        assert!(p.x.abs() <= 0.05);
        assert!((p.y - (0.5 + i as f32)).abs() <= 0.08);
        assert!(w.angle(b).abs() <= 0.02);
    }
    assert_eq!(w.awake_body_count(), 0);
    let before = w.step_count();
    w.step(DT, 4);
    assert_eq!(w.step_count(), before + 1);
    assert!(w.is_sleeping());
}

#[test]
fn pyramid_stands() {
    let mut w = World::new(WorldDef::default());
    ground(&mut w, 0., 80.);
    let ids = pyramid(&mut w, 20);
    let start: Vec<_> = ids.iter().map(|&id| w.position(id)).collect();
    step(&mut w, 600);
    for (id, p) in ids.into_iter().zip(start) {
        assert!(length(w.position(id) - p) < 0.2);
    }
}

fn poses(w: World, ids: Vec<i32>) -> Vec<(V2, f32)> {
    ids.into_iter()
        .map(|b| (w.position(b), w.angle(b)))
        .collect()
}

#[test]
fn determinism() {
    let run = || {
        let mut w = floor();
        let mut ids = Vec::new();
        for i in 0..60 {
            let position = at((i % 7) as f32 * 0.9 - 3., 2. + (i / 7) as f32 * 1.1);
            let b = w.create_body(&BodyDef {
                angle: i as f32 * 0.3,
                ..BodyDef::new(Dynamic, position)
            });
            let shape = match i % 3 {
                0 => Geometry::circle(0.4),
                1 => Geometry::rectangle(0.8, 0.6),
                _ => Geometry::Capsule {
                    a: at(-0.3, 0.),
                    b: at(0.3, 0.),
                    radius: 0.2,
                },
            };
            assert!(w.add_shape(b, &shape, &ShapeDef::default()) >= 0);
            ids.push(b);
        }
        for _ in 0..300 {
            w.step(1. / 120., 4);
        }
        poses(w, ids)
    };
    assert_eq!(run(), run());
}

#[test]
fn same_result_for_any_thread_count() {
    let run = |workers| {
        let mut w = World::new(WorldDef {
            workers,
            ..Default::default()
        });
        ground(&mut w, 0., 120.);
        let mut ids = pyramid(&mut w, 50);
        for i in 0..300 {
            let p = at((i % 30) as f32 * 0.7 - 10., 60. + (i / 30) as f32 * 0.7);
            let b = w.create_body(&BodyDef {
                linear_velocity: at(0., -40.),
                ..BodyDef::new(Dynamic, p)
            });
            let shape = if i % 2 == 0 {
                Geometry::circle(0.2)
            } else {
                Geometry::rectangle(0.4, 0.3)
            };
            assert!(w.add_shape(b, &shape, &ShapeDef::default()) >= 0);
            ids.push(b);
        }
        step(&mut w, 40);
        poses(w, ids)
    };
    let one = run(1);
    for n in [2, 4, 6] {
        assert_eq!(one, run(n));
    }
}

#[test]
fn restitution_bounces() {
    let mut w = floor();
    let b = w.create_body(&BodyDef::new(Dynamic, at(0., 4.)));
    w.add_shape(
        b,
        &Geometry::circle(0.25),
        &ShapeDef {
            restitution: 0.8,
            ..Default::default()
        },
    );
    let (mut bounced, mut ground, mut height) = (false, false, 0_f32);
    for _ in 0..300 {
        w.step(1. / 120., 4);
        let y = w.position(b).y;
        ground |= y < 0.3;
        if ground {
            height = height.max(y);
            bounced |= w.linear_velocity(b).y > 1.;
        }
    }
    assert!(bounced);
    assert!(height > 2. && height < 4.);
}

#[test]
fn energy_does_not_grow_on_flat_ground() {
    let mut w = floor();
    let b = body(&mut w, Dynamic, at(0., 0.5), Geometry::rectangle(1., 1.));
    w.set_linear_velocity(b, at(5., 0.));
    let mut last = f32::INFINITY;
    for _ in 0..120 {
        w.step(DT, 4);
        let e = length_squared(w.linear_velocity(b));
        assert!(e <= last + 1e-3);
        last = e;
    }
    assert!(last < 0.01);
}

#[test]
fn contact_events() {
    let mut w = World::new(WorldDef::default());
    let g = ground(&mut w, 0., 40.);
    let b = body(&mut w, Dynamic, at(0., 2.), Geometry::circle(0.5));
    let mut speeds = Vec::new();
    for _ in 0..120 {
        w.step(DT, 4);
        for e in w.contact_begin_events() {
            if [(b, g), (g, b)].contains(&(e.body_a, e.body_b)) {
                speeds.push(e.speed);
            }
        }
    }
    assert_eq!(speeds.len(), 1);
    assert!(speeds[0] > 1.);
    w.set_transform(b, at(0., 10.), 0.);
    let mut ends = 0;
    for _ in 0..2 {
        w.step(DT, 4);
        ends += w.contact_end_events().len();
    }
    assert_eq!(ends, 1);
}

fn area(w: &mut World, p: V2, geometry: Geometry, sensor: bool) -> i32 {
    let id = w.create_body(&BodyDef::new(Static, p));
    assert!(
        w.add_shape(
            id,
            &geometry,
            &ShapeDef {
                sensor,
                events: true,
                ..Default::default()
            }
        ) >= 0
    );
    id
}

#[test]
fn static_shape_added_over_a_sleeping_body_touches_it() {
    for sensor in [false, true] {
        let mut w = floor();
        let p = at(0., 0.5);
        let b = body(&mut w, Dynamic, p, Geometry::circle(0.5));
        step(&mut w, 240);
        assert!(!w.is_awake(b));
        area(&mut w, p, Geometry::rectangle(0.5, 0.5), sensor);
        w.step(DT, 4);
        assert_eq!(
            if sensor {
                w.sensor_begin_events()
            } else {
                w.contact_begin_events()
            }
            .len(),
            1
        );
    }
}

#[test]
fn static_sensor_moved_over_a_sleeping_body_reports_its_arrival_and_departure() {
    let mut w = free();
    let ball = body(&mut w, Dynamic, V2::ZERO, Geometry::circle(0.5));
    let zone = area(&mut w, at(10., 0.), Geometry::circle(1.), true);
    w.step(DT, 4);
    w.sleep(ball);
    w.set_transform(zone, V2::ZERO, 0.);
    w.step(DT, 4);
    assert_eq!(w.sensor_begin_events().len(), 1);
    w.sleep(ball);
    w.set_transform(zone, at(10., 0.), 0.);
    w.step(DT, 4);
    assert_eq!(w.sensor_end_events().len(), 1);
}

#[test]
fn sensor_events() {
    let mut w = World::new(WorldDef::default());
    area(&mut w, at(0., 1.), Geometry::rectangle(4., 0.5), true);
    ground(&mut w, -3., 40.);
    let b = body(&mut w, Dynamic, at(0., 4.), Geometry::circle(0.25));
    body(&mut w, Dynamic, at(1.5, 4.), Geometry::rectangle(0.5, 0.5));
    let (mut begin, mut end) = (0, 0);
    for _ in 0..240 {
        w.step(DT, 4);
        begin += w.sensor_begin_events().len();
        end += w.sensor_end_events().len();
    }
    assert_eq!((begin, end), (2, 2));
    assert!(w.position(b).y < -2.);
}

#[test]
fn bullet_does_not_tunnel() {
    let mut w = free();
    body(&mut w, Static, at(10., 0.), Geometry::rectangle(0.05, 4.));
    let b = body(&mut w, Dynamic, V2::ZERO, Geometry::circle(0.1));
    w.set_linear_velocity(b, at(300., 0.));
    step(&mut w, 30);
    assert!(w.position(b).x < 10.);
}

fn anchor(w: &mut World) -> i32 {
    w.create_body(&BodyDef::new(Static, V2::ZERO))
}

#[test]
fn revolute_pendulum_keeps_length() {
    let mut w = World::new(WorldDef::default());
    let g = anchor(&mut w);
    let b = body(&mut w, Dynamic, at(2., 0.), Geometry::circle(0.2));
    w.create_joint(&JointDef {
        local_anchor_b: at(-2., 0.),
        ..JointDef::new(Revolute, g, b)
    });
    for _ in 0..240 {
        w.step(DT, 4);
        assert!((length(w.position(b)) - 2.).abs() < 0.02);
    }
    assert!(w.position(b).y < 0.5);
}

#[test]
fn revolute_limit_and_motor() {
    let mut w = free();
    let g = anchor(&mut w);
    let b = body(&mut w, Dynamic, V2::ZERO, Geometry::rectangle(2., 0.2));
    w.create_joint(&JointDef {
        enable_motor: true,
        motor_speed: 2.,
        max_motor_torque: 10.,
        enable_limit: true,
        lower: -0.5,
        upper: 0.5,
        ..JointDef::new(Revolute, g, b)
    });
    step(&mut w, 120);
    assert!((w.angle(b) - 0.5).abs() <= 0.03);
}

#[test]
fn distance_spring_oscillates_around_rest_length() {
    let mut w = free();
    let g = anchor(&mut w);
    let b = body(&mut w, Dynamic, at(3., 0.), Geometry::circle(0.2));
    w.create_joint(&JointDef {
        length: 2.,
        enable_spring: true,
        hertz: 2.,
        damping_ratio: 0.5,
        ..JointDef::new(Distance, g, b)
    });
    step(&mut w, 600);
    assert!((length(w.position(b)) - 2.).abs() <= 0.05);
}

#[test]
fn weld_holds_bodies_together() {
    let mut w = World::new(WorldDef::default());
    ground(&mut w, -10., 40.);
    let a = body(&mut w, Static, V2::ZERO, Geometry::rectangle(0.2, 0.2));
    let b = body(&mut w, Dynamic, at(1., 0.), Geometry::rectangle(1.6, 0.2));
    w.create_joint(&JointDef {
        local_anchor_a: at(0.1, 0.),
        local_anchor_b: at(-0.9, 0.),
        ..JointDef::new(Weld, a, b)
    });
    step(&mut w, 120);
    assert!(w.position(b).y.abs() <= 0.05);
    assert!(w.angle(b).abs() <= 0.05);
}

#[test]
fn mouse_joint_drags_to_target() {
    let mut w = free();
    let b = body(&mut w, Dynamic, V2::ZERO, Geometry::rectangle(1., 1.));
    let joint = JointDef {
        target: at(3., 2.),
        max_force: 1000. * w.mass(b),
        hertz: 5.,
        damping_ratio: 0.7,
        ..JointDef::new(Mouse, -1, b)
    };
    assert!(w.create_joint(&joint) >= 0);
    step(&mut w, 180);
    assert!((w.position(b).x - 3.).abs() <= 0.05);
    assert!((w.position(b).y - 2.).abs() <= 0.05);
}

#[test]
fn prismatic_limits_along_axis() {
    let mut w = World::new(WorldDef::default());
    let g = anchor(&mut w);
    let b = body(&mut w, Dynamic, V2::ZERO, Geometry::rectangle(0.5, 0.5));
    w.create_joint(&JointDef {
        local_axis_a: at(0., 1.),
        enable_limit: true,
        lower: -1.,
        upper: 1.,
        ..JointDef::new(Prismatic, g, b)
    });
    step(&mut w, 240);
    assert!(w.position(b).x.abs() <= 0.01);
    assert!((w.position(b).y + 1.).abs() <= 0.03);
}

fn capsule() -> Geometry {
    Geometry::Capsule {
        a: at(0., 1.),
        b: at(0., 3.),
        radius: 0.5,
    }
}

fn rounded(half: f32, radius: f32) -> Geometry {
    Geometry::Box {
        half_width: half,
        half_height: half,
        center: V2::ZERO,
        angle: 0.,
        radius,
    }
}

#[test]
fn ray_cast_hits_closest() {
    let mut w = floor();
    let b = body(&mut w, Static, at(0., 3.), Geometry::circle(0.5));
    let hit = w
        .ray_cast_closest(at(0., 10.), at(0., -10.), u32::MAX)
        .unwrap();
    assert_eq!(hit.body, b);
    assert!((hit.point.y - 3.5).abs() <= 1e-3);
    assert!((hit.normal.y - 1.).abs() <= 1e-3);
    assert!(
        w.ray_cast_closest(at(5., 10.), at(5., 0.5), u32::MAX)
            .is_none()
    );
    body(&mut w, Static, at(10., 0.), capsule());
    let side = w
        .ray_cast_closest(at(5., 2.), at(15., 2.), u32::MAX)
        .unwrap();
    assert!((side.point.x - 9.5).abs() <= 1e-3);
    assert_eq!(w.query_point(at(0., 3.2), u32::MAX), Some(b));
}

#[test]
fn ray_starting_inside_a_rounded_shape_skips_it() {
    let mut w = World::new(WorldDef::default());
    body(&mut w, Static, V2::ZERO, capsule());
    assert!(
        w.ray_cast_closest(at(0., 2.), at(0., 10.), u32::MAX)
            .is_none()
    );
    let b = body(&mut w, Static, at(10., 0.), rounded(1., 0.2));
    assert!(
        w.ray_cast_closest(at(10., 0.), at(15., 5.), u32::MAX)
            .is_none()
    );
    assert_eq!(
        w.ray_cast_closest(at(10., 5.), at(10., 0.), u32::MAX)
            .unwrap()
            .body,
        b
    );
}

#[test]
fn ray_starting_on_the_side_of_a_box_hits_it() {
    for radius in [0.5, 0.] {
        let mut w = World::new(WorldDef::default());
        let b = body(&mut w, Static, V2::ZERO, rounded(1. - radius, radius));
        let behind = body(&mut w, Static, at(4., 0.), Geometry::circle(0.5));
        let hit = w
            .ray_cast_closest(at(-1., 0.), at(5., 0.), u32::MAX)
            .unwrap();
        assert_eq!(hit.body, b);
        assert_eq!(hit.fraction, 0.);
        assert_eq!(hit.normal, at(-1., 0.));
        assert_eq!(
            w.ray_cast_closest(V2::ZERO, at(5., 0.), u32::MAX)
                .unwrap()
                .body,
            behind
        );
        assert!(
            w.ray_cast_closest(at(-1., 0.), at(-5., 0.), u32::MAX)
                .is_none()
        );
        assert!(
            w.ray_cast_closest(at(-1., 1.), at(1., 3.), u32::MAX)
                .is_none()
        );
    }
}

#[test]
fn shape_cast() {
    let mut w = floor();
    let xf = Transform {
        p: at(0., 5.),
        ..Default::default()
    };
    let (_, fraction) = w
        .shape_cast(&Geometry::circle(0.5), xf, at(0., -10.), u32::MAX)
        .unwrap();
    assert!((fraction - 0.45).abs() <= 0.01);
}

#[test]
fn capsules_and_rounded_boxes_settle() {
    let mut w = floor();
    let mut ids = Vec::new();
    for i in 0..10 {
        let p = at(i as f32 * 1.5 - 7., 2.);
        let b = w.create_body(&BodyDef {
            angle: 0.3 * i as f32,
            ..BodyDef::new(Dynamic, p)
        });
        let shape = if i % 2 == 0 {
            Geometry::Capsule {
                a: at(-0.4, 0.),
                b: at(0.4, 0.),
                radius: 0.25,
            }
        } else {
            rounded(0.4, 0.1)
        };
        w.add_shape(b, &shape, &ShapeDef::default());
        ids.push(b);
    }
    step(&mut w, 600);
    for b in ids {
        let y = w.position(b).y;
        assert!(y > 0.2 && y < 0.8);
    }
}

#[test]
fn destroy_body_wakes_neighbours_and_keeps_pairs_consistent() {
    let mut w = floor();
    let ids: Vec<_> = (0..5)
        .map(|i| {
            body(
                &mut w,
                Dynamic,
                at(0., 0.5 + i as f32),
                Geometry::rectangle(1., 1.),
            )
        })
        .collect();
    step(&mut w, 300);
    assert_eq!(w.awake_body_count(), 0);
    w.destroy_body(ids[0]);
    step(&mut w, 240);
    assert!((w.position(ids[1]).y - 0.5).abs() <= 0.08);
    assert!((w.position(ids[4]).y - 3.5).abs() <= 0.15);
    assert_eq!(w.create_body(&BodyDef::new(Dynamic, at(5., 1.))), ids[0]);
}

#[test]
fn moving_platform_wakes_its_sleeping_rider() {
    let mut w = World::new(WorldDef::default());
    let platform = body(&mut w, Kinematic, V2::ZERO, Geometry::rectangle(4., 1.));
    let rider = body(&mut w, Dynamic, at(0., 1.), Geometry::rectangle(1., 1.));
    step(&mut w, 120);
    assert!(!w.is_awake(rider));
    w.set_linear_velocity(platform, V2::ZERO);
    assert!(!w.is_awake(rider));
    w.set_linear_velocity(platform, at(0., 1.));
    step(&mut w, 30);
    assert!(w.is_awake(rider));
    assert!((w.position(rider).y - (w.position(platform).y + 1.)).abs() <= 0.03);
}

#[test]
fn rotating_support_wakes_its_joint_partner_but_not_sensors() {
    let mut w = World::new(WorldDef::default());
    let support = body(&mut w, Kinematic, V2::ZERO, Geometry::rectangle(2., 2.));
    let partner = body(&mut w, Dynamic, at(3., 0.), Geometry::circle(0.5));
    w.create_joint(&JointDef::new(Revolute, support, partner));
    let sensor = w.create_body(&BodyDef::new(Dynamic, V2::ZERO));
    w.add_shape(
        sensor,
        &Geometry::circle(0.5),
        &ShapeDef {
            sensor: true,
            ..Default::default()
        },
    );
    w.sleep(partner);
    w.sleep(sensor);
    w.set_angular_velocity(support, 1.);
    assert!(w.is_awake(partner));
    assert!(!w.is_awake(sensor));
}

#[test]
fn moved_floor_wakes_old_and_new_contacts_but_not_bodies_in_between() {
    let mut w = World::new(WorldDef::default());
    let floor = body(&mut w, Static, V2::ZERO, Geometry::rectangle(2., 1.));
    let balls = [0., 5., 10.].map(|x| {
        let ball = body(&mut w, Dynamic, at(x, 1.), Geometry::circle(0.5));
        w.sleep(ball);
        ball
    });
    w.set_transform(floor, at(10., 0.), 0.);
    assert_eq!(balls.map(|b| w.is_awake(b)), [true, false, true]);
}

#[test]
fn moving_hook_pulls_a_resting_crate_when_its_slack_rope_tightens() {
    let mut w = floor();
    let load = body(&mut w, Dynamic, at(0., 0.5), Geometry::rectangle(1., 1.));
    let hook = w.create_body(&BodyDef::new(Kinematic, at(2., 0.5)));
    w.create_joint(&JointDef {
        enable_spring: true,
        max_length: 4.,
        ..JointDef::new(Distance, hook, load)
    });
    w.set_linear_velocity(hook, at(1., 0.));
    step(&mut w, 180);
    assert!((w.position(load).x - (w.position(hook).x - 4.)).abs() <= 0.05);
}

fn force(w: &mut World, joint: JointDef) {
    let j = w.create_joint(&joint);
    step(w, 60);
    let f = w.joint_reaction_force(j);
    assert!(f.x.abs() <= 0.1);
    assert!((f.y + 10. * w.mass(joint.body_b)).abs() <= 0.5);
}

#[test]
fn joint_reaction_force_carries_the_weight_of_the_hanging_body() {
    for kind in [Distance, Prismatic, Revolute] {
        let mut w = World::new(WorldDef {
            gravity: at(0., 10.),
            ..Default::default()
        });
        let hook = anchor(&mut w);
        let p = at(0., if kind == Revolute { 0. } else { 2. });
        let load = body(&mut w, Dynamic, p, Geometry::rectangle(0.5, 0.5));
        force(
            &mut w,
            JointDef {
                length: 2.,
                local_axis_a: at(0., 1.),
                enable_limit: kind != Revolute,
                lower: 2.,
                upper: 2.,
                ..JointDef::new(kind, hook, load)
            },
        );
    }
}

#[test]
fn prismatic_reaction_force_pushes_across_the_axis() {
    let mut w = World::new(WorldDef {
        gravity: at(0., 10.),
        ..Default::default()
    });
    let rail = anchor(&mut w);
    let load = body(&mut w, Dynamic, at(1., 0.), Geometry::rectangle(0.5, 0.5));
    force(
        &mut w,
        JointDef {
            local_axis_a: at(1., 0.),
            ..JointDef::new(Prismatic, rail, load)
        },
    );
}

#[test]
fn rejects_non_finite_input() {
    let mut w = World::new(WorldDef::default());
    let b = w.create_body(&BodyDef::new(Dynamic, at(f32::NAN, f32::INFINITY)));
    let shape = ShapeDef::default();
    assert_eq!(w.add_shape(b, &Geometry::circle(f32::NAN), &shape), -1);
    assert_eq!(w.add_shape(b, &block(V2::ZERO, -1., 1.), &shape), -1);
    w.add_shape(b, &Geometry::circle(0.5), &shape);
    w.apply_linear_impulse(b, at(f32::NAN, 1.), None);
    w.step(DT, 4);
    assert!(w.position(b).x.is_finite());
}

#[test]
fn awake_body_count_tracks_create_sleep_wake_and_destroy() {
    let mut w = World::new(WorldDef::default());
    let b = w.create_body(&BodyDef::new(Dynamic, V2::ZERO));
    assert_eq!(w.awake_body_count(), 1);
    assert!(!w.is_sleeping());
    anchor(&mut w);
    assert_eq!(w.awake_body_count(), 1);
    w.sleep(b);
    assert_eq!(w.awake_body_count(), 0);
    assert!(w.is_sleeping());
    w.sleep(b);
    assert_eq!(w.awake_body_count(), 0);
    w.wake(b);
    assert_eq!(w.awake_body_count(), 1);
    assert!(!w.is_sleeping());
    w.destroy_body(b);
    assert_eq!(w.awake_body_count(), 0);
    assert!(w.is_sleeping());
}

#[test]
fn a_small_pyramid_takes_no_memory_after_its_first_steps() {
    let mut w = World::new(WorldDef::default());
    ground(&mut w, 0., 80.);
    pyramid(&mut w, 10);
    step(&mut w, 5);
    let held = w.memory_report();
    step(&mut w, 60);
    assert_eq!(w.memory_report(), held);
}

#[test]
fn joints_and_contacts_of_a_chain_report_their_impulses() {
    let mut w = World::new(WorldDef::default());
    body(&mut w, Static, V2::ZERO, Geometry::rectangle(20., 1.));
    let place = |i| at(i as f32 * 1.5, 2.);
    let balls: Vec<_> = (0..6)
        .map(|i| w.create_body(&BodyDef::new(Dynamic, place(i))))
        .collect();
    for &ball in &balls {
        assert!(w.add_shape(ball, &Geometry::circle(0.5), &ShapeDef::default()) >= 0);
    }
    let joints: Vec<_> = balls
        .windows(2)
        .map(|pair| w.create_joint(&JointDef::new(Distance, pair[0], pair[1])))
        .collect();
    while w.contact_begin_events().is_empty() && w.step_count() < 120 {
        step(&mut w, 1);
    }
    w.destroy_joint(joints[2]);
    for gone in [joints[2], -1, 99] {
        assert_eq!(w.joint_impulse(gone), 0.);
    }
    assert!(joints.iter().any(|&joint| w.joint_impulse(joint) > 0.));
    let push = |event: &ContactEvent| w.contact_impulse(event.shape_a, event.shape_b);
    assert!(
        w.contact_begin_events()
            .iter()
            .any(|event| push(event) > 0.)
    );
}
