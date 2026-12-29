#![forbid(unsafe_code)]

use loom_physics_2d::{
    admission::WorldDef,
    box_cast::{BoxCast, CastHit},
    geometry::Geometry,
    joints::{JointDef, JointType},
    math::{Transform, V2, length},
    types::{
        BodyDef,
        BodyType::{self, Dynamic, Kinematic, Static},
        ShapeDef,
    },
    world::World,
};

const DT: f32 = 1. / 60.;

fn at(x: f32, y: f32) -> V2 {
    V2::new(x, y)
}

fn add(w: &mut World, kind: BodyType, p: V2, shape: Geometry) -> i32 {
    let id = w.create_body(&BodyDef::new(kind, p));
    assert!(w.add_shape(id, &shape, &ShapeDef::default()) >= 0);
    id
}

fn world() -> World {
    World::new(WorldDef {
        workers: 1,
        ..Default::default()
    })
}

fn distance_after_one_step(collide: Option<bool>) -> f32 {
    let mut w = World::new(WorldDef {
        gravity: V2::ZERO,
        ..Default::default()
    });
    let wall = add(&mut w, Static, V2::ZERO, Geometry::rectangle(0.2, 2.));
    let bead = add(&mut w, Dynamic, at(-0.6, 0.), Geometry::circle(0.1));
    if let Some(collide_connected) = collide {
        let rail = JointDef {
            collide_connected,
            ..JointDef::new(JointType::Prismatic, wall, bead)
        };
        assert!(w.create_joint(&rail) >= 0);
    }
    w.set_linear_velocity(bead, at(60., 0.));
    w.step(DT, 4);
    w.position(bead).x
}

#[test]
fn fast_body_passes_the_body_its_joint_keeps_it_from_touching() {
    assert!((distance_after_one_step(Some(false)) - 0.4).abs() <= 0.01);
}

#[test]
fn fast_body_still_stops_at_bodies_it_collides_with() {
    for collide in [None, Some(true)] {
        assert!((distance_after_one_step(collide) + 0.2).abs() <= 0.02);
    }
}

fn roll(radius: f32, speed: f32, hz: f32, steps: usize, reverse: bool) -> (f32, f32, f32) {
    let mut w = world();
    let rolling = BodyDef {
        linear_velocity: at(speed, 0.),
        angular_velocity: -speed / radius,
        ..BodyDef::new(Dynamic, at(0., radius))
    };
    let base = BodyDef::new(Static, at(0., -0.5));
    let circle = Geometry::circle(radius);
    let ground = Geometry::rectangle(1000., 1.);
    let mut bodies = [(base, ground), (rolling, circle)];
    if reverse {
        bodies.reverse();
    }
    let ids = bodies.each_ref().map(|(def, _)| w.create_body(def));
    for (id, (_, geometry)) in ids.into_iter().zip(bodies) {
        assert!(w.add_shape(id, &geometry, &ShapeDef::default()) >= 0);
    }
    let ball = ids[usize::from(!reverse)];
    let mut height = radius;
    for _ in 0..steps {
        w.step(1. / hz, 4);
        height = height.min(w.position(ball).y);
    }
    (height, w.position(ball).x, w.linear_velocity(ball).x)
}

#[test]
fn fast_rolling_circle_stays_on_the_floor() {
    assert!(roll(0.1, 20., 60., 60, false).0 >= 0.099);
}

#[test]
fn rolling_circles_in_both_directions_and_contact_orders_keep_height() {
    for (radius, speed) in [(0.06, 10.), (0.1, 10.), (0.1, 20.), (0.16, 20.), (0.4, 20.)] {
        for direction in [-1., 1.] {
            for reversed in [false, true] {
                let (y, x, v) = roll(radius, speed * direction, 60., 300, reversed);
                assert!(y >= radius - 0.001);
                assert!(v.abs() <= speed + 0.001);
                if speed / radius < 180. {
                    assert!((x - speed * direction * 5.).abs() <= 0.05);
                    assert!((v - speed * direction).abs() <= 0.01);
                }
            }
        }
    }
}

#[test]
fn resting_circle_and_higher_rate_rolling_circle_keep_height() {
    for speed in [0., 1., 10., 20.] {
        assert!(roll(0.1, speed, 120., 600, false).0 >= 0.099);
    }
}

#[test]
fn off_centre_compound_circles_still_support_the_body() {
    let mut w = world();
    add(&mut w, Static, at(0., -0.5), Geometry::rectangle(10., 1.));
    let body = w.create_body(&BodyDef {
        angle: 0.2,
        ..BodyDef::new(Dynamic, at(0., 1.))
    });
    for x in [-0.3, 0.3] {
        let circle = Geometry::Circle {
            center: at(x, 0.),
            radius: 0.1,
        };
        assert!(w.add_shape(body, &circle, &ShapeDef::default()) >= 0);
    }
    for _ in 0..300 {
        w.step(DT, 4);
    }
    assert!((w.position(body).y - 0.1).abs() <= 0.01);
    assert!(w.angle(body).abs() <= 0.01);
    assert!(length(w.linear_velocity(body)) < 0.01);
    assert!(!w.is_awake(body));
}

fn wall() -> World {
    let mut w = World::new(WorldDef::default());
    add(&mut w, Static, V2::ZERO, Geometry::rectangle(1., 1.));
    w
}

fn cast(w: &mut World, gap: f32, translation: V2, skips_separating: bool) -> Option<CastHit> {
    w.cast_box(&BoxCast {
        half_size: at(0.075, 0.075),
        radius: 0.,
        from: at(-0.575 - gap, 0.),
        translation,
        ignore: -1,
        category: 1,
        mask: 1,
        one_way: false,
        skips_separating,
    })
}

#[test]
fn touching_wall_stops_only_motion_into_it() {
    let mut w = wall();
    for motion in [at(0., -0.1), at(0., 0.1), at(-0.1, 0.), at(-0.1, -0.1)] {
        for gap in [-0.001, 0., 0.001, 0.004, 0.006, 0.01] {
            assert!(cast(&mut w, gap, motion, true).is_none());
        }
        assert_eq!(cast(&mut w, -0.001, motion, false).unwrap().fraction, 0.);
    }
    for gap in [-0.001, 0., 0.004] {
        let blocked = cast(&mut w, gap, at(0.1, -0.1), true).unwrap();
        assert_eq!(blocked.fraction, 0.);
        assert!((blocked.normal.x + 1.).abs() <= 1e-5);
    }
}

#[test]
fn overlap_still_blocks_every_direction() {
    let mut w = wall();
    for motion in [at(0., -0.1), at(0.1, 0.), at(-0.1, 0.)] {
        assert_eq!(cast(&mut w, -0.1, motion, true).unwrap().fraction, 0.);
    }
}

fn shapes() -> [(Geometry, f32); 4] {
    [
        (Geometry::rectangle(0.2, 0.2), 0.1),
        (
            Geometry::Capsule {
                a: at(-0.2, 0.),
                b: at(0.2, 0.),
                radius: 0.05,
            },
            0.05,
        ),
        (
            Geometry::Polygon {
                points: vec![at(-0.15, -0.1), at(0.2, -0.1), at(0., 0.2)],
                radius: 0.,
            },
            0.1,
        ),
        (Geometry::rectangle(1., 0.02), 0.01),
    ]
}

fn block(w: &mut World, lo: V2, hi: V2) {
    add(
        w,
        Static,
        (lo + hi) / 2.,
        Geometry::rectangle(hi.x - lo.x, hi.y - lo.y),
    );
}

fn slide(shape: &Geometry, height: f32, speed: f32, floor: impl FnOnce(&mut World)) -> V2 {
    let mut w = World::new(WorldDef::default());
    floor(&mut w);
    let body = add(&mut w, Dynamic, at(0., height), shape.clone());
    for _ in 0..30 {
        w.step(DT, 4);
    }
    w.set_linear_velocity(body, at(speed, 0.));
    for _ in 0..60 {
        w.step(DT, 4);
    }
    w.position(body)
}

#[test]
fn bodies_slide_over_joints_as_on_one_floor() {
    for (shape, height) in shapes() {
        for speed in [3., 10.] {
            let one = slide(&shape, height, speed, |w| {
                block(w, at(-5., -1.), at(20., 0.))
            });
            let many = slide(&shape, height, speed, |w| {
                for i in -5..20 {
                    block(w, at(i as f32, -1.), at((i + 1) as f32, 0.));
                }
            });
            assert!((many.x - one.x).abs() <= 0.02 * one.x);
            assert!((many.y - one.y).abs() <= 0.002);
        }
    }
}

#[test]
fn a_step_of_one_centimetre_still_stops_a_box() {
    let end = slide(&Geometry::rectangle(0.2, 0.2), 0.1, 2., |w| {
        block(w, at(-5., -1.), at(0.3, 0.));
        block(w, at(0.3, -1.), at(5., 0.01));
    });
    assert!(end.x < 0.21);
}

#[test]
fn a_wall_behind_a_joint_still_stops_every_shape() {
    for (shape, height) in shapes() {
        for gap in [0., 0.001, 0.01] {
            let end = slide(&shape, height, 10., |w| {
                block(w, at(-5., -1.), at(1., 0.));
                block(w, at(1., -1.), at(5., 0.));
                block(w, at(1. + gap, 0.), at(1.1 + gap, 5.));
            });
            assert!(end.x < 1. + gap);
        }
    }
}

struct Pile {
    world: World,
    floor: Vec<i32>,
    planks: Vec<i32>,
    reported: std::collections::BTreeMap<(i32, i32), i32>,
}

impl Pile {
    fn new(start: i32) -> Self {
        let mut world = World::new(WorldDef::default());
        let floor: Vec<_> = (-10..10)
            .map(|i| world.create_body(&BodyDef::new(Static, at((i as f32 + 0.5) * 0.32, -0.5))))
            .collect();
        for &tile in &floor {
            world.add_shape(tile, &Geometry::rectangle(0.32, 1.), &ShapeDef::default());
        }
        let mut planks = Vec::new();
        for i in 0..4 {
            let p = at(
                ((start * 7 + i * 5) % 13) as f32 * 0.05 - 0.3,
                0.4 + i as f32 * 0.5,
            );
            let angle = ((start * 5 + i * 3) % 11) as f32 * 0.28;
            let id = world.create_body(&BodyDef {
                angle,
                ..BodyDef::new(Dynamic, p)
            });
            world.add_shape(id, &Geometry::rectangle(0.6, 0.06), &ShapeDef::default());
            planks.push(id);
        }
        let mut reported = std::collections::BTreeMap::new();
        for _ in 0..900 {
            world.step(DT, 4);
            for e in world.contact_begin_events() {
                *reported.entry((e.body_a, e.body_b)).or_default() += 1;
            }
            for e in world.contact_end_events() {
                *reported.entry((e.body_a, e.body_b)).or_default() -= 1;
            }
        }
        Self {
            world,
            floor,
            planks,
            reported,
        }
    }

    fn lies_on(&self, tile: i32) -> Vec<i32> {
        let middle = self.world.position(tile).x;
        let corners = [
            at(-0.3, -0.03),
            at(0.3, -0.03),
            at(0.3, 0.03),
            at(-0.3, 0.03),
        ];
        self.planks
            .iter()
            .copied()
            .filter(|&id| {
                let pose = self.world.transform(id);
                let down: Vec<_> = corners
                    .map(|p| pose.apply(p))
                    .into_iter()
                    .filter(|p| p.y < 0.001)
                    .map(|p| p.x)
                    .collect();
                down.len() == 2
                    && down[0].max(down[1]).min(middle + 0.16)
                        - down[0].min(down[1]).max(middle - 0.16)
                        > 0.01
            })
            .collect()
    }
}

#[test]
fn a_plank_at_rest_has_reported_every_floor_box_it_lies_on() {
    for start in 0..10 {
        let pile = Pile::new(start);
        for &tile in &pile.floor {
            for plank in pile.lies_on(tile) {
                let count = |pair| pile.reported.get(&pair).copied().unwrap_or(0);
                assert_eq!(count((tile, plank)) + count((plank, tile)), 1);
            }
        }
    }
}

#[test]
fn a_plank_wakes_when_a_floor_box_it_lies_on_is_removed() {
    for start in 0..10 {
        let mut pile = Pile::new(start);
        for &tile in &pile.floor {
            let planks = pile.lies_on(tile);
            pile.world.destroy_body(tile);
            for id in planks {
                assert!(pile.world.is_awake(id));
            }
        }
    }
}

#[test]
fn only_a_landing_reports_a_speed_at_the_joints() {
    for (shape, _) in shapes().into_iter().chain([(Geometry::circle(0.1), 0.1)]) {
        let mut w = World::new(WorldDef::default());
        for i in -10..30 {
            block(
                &mut w,
                at(i as f32 * 0.32, -1.),
                at((i + 1) as f32 * 0.32, 0.),
            );
        }
        let body = add(&mut w, Dynamic, at(0., 0.7), shape);
        let fastest = |w: &mut World, n| {
            let mut speed = 0_f32;
            for _ in 0..n {
                w.step(DT, 4);
                for e in w.contact_begin_events() {
                    speed = speed.max(e.speed);
                }
            }
            speed
        };
        assert!(fastest(&mut w, 60) > 3.);
        w.set_linear_velocity(body, at(3., 0.));
        assert!(fastest(&mut w, 90) < 0.5);
    }
}

#[test]
fn a_rod_thrown_up_from_below_does_not_pass_through_the_next_floor_box() {
    for start in 0..40 {
        let mut w = World::new(WorldDef::default());
        let gap = 0.1 + (start % 5) as f32 * 0.05;
        let turn = 0.35 + (start / 5) as f32 * 0.05;
        block(&mut w, at(-2., -0.05), V2::ZERO);
        block(&mut w, at(gap, -0.05), at(gap + 2., 0.));
        let along = at(turn.cos(), -turn.sin());
        let up = at(turn.sin(), turn.cos());
        let p = along * 0.1 + up * 0.012;
        let id = w.create_body(&BodyDef {
            angle: -turn,
            ..BodyDef::new(Dynamic, p)
        });
        w.add_shape(id, &Geometry::rectangle(1., 0.02), &ShapeDef::default());
        w.set_linear_velocity(id, at(0., 20.));
        for _ in 0..3 {
            w.step(DT, 4);
        }
        let pose = w.transform(id);
        let right = pose.p + pose.q * 0.5;
        let left = pose.p - pose.q * 0.5;
        assert!(!(left.y.min(right.y) > 0. && left.x.max(right.x) > gap + 0.05));
    }
}

#[test]
fn a_box_that_lands_on_the_joint_of_two_one_way_platforms_stays_on_top() {
    for start in 0..100 {
        let mut w = World::new(WorldDef {
            gravity: at(0., 10.),
            ..Default::default()
        });
        for i in -2..2 {
            let body = w.create_body(&BodyDef::new(Static, at(i as f32 + 0.5, 0.05)));
            w.add_shape(
                body,
                &Geometry::rectangle(1., 0.1),
                &ShapeDef {
                    one_way: true,
                    ..Default::default()
                },
            );
        }
        let p = at((start % 10) as f32 * 0.02 - 0.1, -0.5);
        let id = w.create_body(&BodyDef {
            angle: (start / 10) as f32 * 0.15,
            ..BodyDef::new(Dynamic, p)
        });
        w.add_shape(id, &Geometry::rectangle(0.2, 0.2), &ShapeDef::default());
        for _ in 0..120 {
            w.step(DT, 4);
        }
        assert!((w.position(id).y + 0.1).abs() <= 0.01);
    }
}

fn sweep(w: &mut World, shape: &Geometry, p: V2, translation: V2) -> Option<(i32, f32)> {
    w.shape_cast(
        shape,
        Transform {
            p,
            ..Default::default()
        },
        translation,
        u32::MAX,
    )
}

fn moving_box(half_size: V2, from: V2, translation: V2) -> BoxCast {
    BoxCast {
        half_size,
        radius: 0.,
        from,
        translation,
        ignore: -1,
        category: 1,
        mask: 1,
        one_way: false,
        skips_separating: false,
    }
}

#[test]
fn shallow_sweep_chooses_floor_before_later_wall() {
    let mut w = World::new(WorldDef::default());
    let floor = add(&mut w, Static, at(0., 0.5), Geometry::rectangle(200., 1.));
    let wall = add(&mut w, Dynamic, at(30., 0.), Geometry::rectangle(1., 10.));
    let start = at(-50., -1.5);
    let motion = at(100., 2.);
    let (body, fraction) = sweep(&mut w, &Geometry::circle(0.5), start, motion).unwrap();
    assert_eq!(body, floor);
    assert!((fraction - 0.5).abs() <= 1e-6);
    let hit = w
        .cast_box(&BoxCast {
            ignore: wall,
            ..moving_box(at(1., 0.5), start, motion)
        })
        .unwrap();
    assert_eq!(hit.body, floor);
    assert!((hit.fraction - fraction).abs() <= 1e-6);
    assert_eq!(hit.normal, at(0., -1.));
}

#[test]
fn tangent_and_near_miss_at_rounded_corner() {
    let mut w = World::new(WorldDef::default());
    add(&mut w, Static, V2::ZERO, Geometry::circle(0.75));
    let mut hit = |y| {
        sweep(
            &mut w,
            &Geometry::circle(0.25),
            at(-2000., y),
            at(4000., 0.),
        )
    };
    assert!(hit(1.001).is_none());
    assert!((hit(1.).unwrap().1 - 0.5).abs() <= 1e-7);
    assert!((hit(0.8).unwrap().1 - 1999.4 / 4000.).abs() <= 1e-7);
}

#[test]
fn rounded_box_hits_capsule_end_with_radial_normal() {
    let mut w = World::new(WorldDef::default());
    add(
        &mut w,
        Static,
        V2::ZERO,
        Geometry::Capsule {
            a: V2::ZERO,
            b: at(3., 0.),
            radius: 0.75,
        },
    );
    let hit = w
        .cast_box(&BoxCast {
            radius: 0.25,
            ..moving_box(at(1., 1.), at(-5., -1.8), at(10., 0.))
        })
        .unwrap();
    assert!((hit.fraction - 0.34).abs() <= 1e-6);
    assert!((hit.normal.x + 0.6).abs() <= 1e-6);
    assert!((hit.normal.y + 0.8).abs() <= 1e-6);
}

#[test]
fn one_way_uses_face_normal_not_opposite_travel() {
    let mut w = World::new(WorldDef::default());
    let b = w.create_body(&BodyDef::new(Static, V2::ZERO));
    let shape = Geometry::Segment {
        a: at(-100., 0.),
        b: at(100., 0.),
    };
    assert!(
        w.add_shape(
            b,
            &shape,
            &ShapeDef {
                one_way: true,
                ..Default::default()
            }
        ) >= 0
    );
    let mut hit = |y, dy, one_way| {
        w.cast_box(&BoxCast {
            one_way,
            ..moving_box(at(0.5, 0.5), at(-50., y), at(100., dy))
        })
        .map(|hit| hit.normal)
    };
    assert_eq!(hit(-1.5, 2., true), Some(at(0., -1.)));
    assert_eq!(hit(1.5, -2., true), None);
    assert_eq!(hit(-1.5, 2., false), None);
    assert_eq!(hit(-0.4, 2., true), None);
}

#[test]
fn parallel_segments_and_initial_overlap() {
    let mut w = World::new(WorldDef::default());
    add(
        &mut w,
        Static,
        V2::ZERO,
        Geometry::Segment {
            a: at(2., 0.),
            b: at(-2., 0.),
        },
    );
    let segment = Geometry::Segment {
        a: at(-1., 0.),
        b: at(1., 0.),
    };
    let mut hit = |p, d| sweep(&mut w, &segment, p, d).map(|(_, t)| t);
    assert_eq!(hit(at(-5., 0.), at(8., 0.)), Some(0.25));
    assert_eq!(hit(V2::ZERO, at(0., 1.)), Some(0.));
    assert_eq!(hit(at(-5., 0.001), at(8., 0.)), None);
    assert_eq!(hit(V2::ZERO, V2::ZERO), None);
    assert_eq!(hit(at(-5., 0.), at(2., 0.)), None);
}

#[test]
fn box_sweeps_against_independent_slab_intervals() {
    let mut w = World::new(WorldDef::default());
    add(&mut w, Static, V2::ZERO, Geometry::rectangle(4., 2.));
    for x in -5..=5 {
        for y in -4..=4 {
            let p = at(x as f32, y as f32);
            for dx in -3..=3 {
                for dy in -3..=3 {
                    if (dx, dy) == (0, 0) {
                        continue;
                    }
                    let d = at(dx as f32, dy as f32);
                    let (mut enter, mut exit) = (0_f32, 1_f32);
                    for (start, delta, extent) in [(p.x, d.x, 2.5), (p.y, d.y, 1.25)] {
                        if delta == 0. {
                            if start.abs() > extent {
                                exit = -1.;
                            }
                        } else {
                            let a = (-extent - start) / delta;
                            let b = (extent - start) / delta;
                            enter = enter.max(a.min(b));
                            exit = exit.min(a.max(b));
                        }
                    }
                    let hit = sweep(&mut w, &Geometry::rectangle(1., 0.5), p, d);
                    if enter <= exit && enter < 1. {
                        assert!((hit.unwrap().1 - enter).abs() <= 1e-6, "{p:?} + {d:?}");
                    } else {
                        assert!(hit.is_none(), "{p:?} + {d:?}");
                    }
                }
            }
        }
    }
}

fn platform(w: &mut World, def: BodyDef, shape: Geometry) -> i32 {
    let id = w.create_body(&def);
    assert!(
        w.add_shape(
            id,
            &shape,
            &ShapeDef {
                one_way: true,
                ..Default::default()
            }
        ) >= 0
    );
    id
}

fn platform_cast(half: V2, p: V2, motion: V2) -> BoxCast {
    BoxCast {
        one_way: true,
        mask: u32::MAX,
        ..moving_box(half, p, motion)
    }
}

fn flat() -> World {
    let mut w = World::new(WorldDef::default());
    let shape = Geometry::Box {
        half_width: 20.,
        half_height: 0.1,
        center: at(21., 1.1),
        angle: 0.,
        radius: 0.,
    };
    platform(&mut w, BodyDef::new(Kinematic, V2::ZERO), shape);
    w
}

#[test]
fn a_box_just_above_a_one_way_platform_touches_it_and_an_overlapping_one_passes() {
    let mut w = flat();
    let half = at(0.3, 0.4);
    let mut hit =
        |gap: f32, motion| w.cast_box(&platform_cast(half, at(5., 1. - half.y - gap), motion));
    let touching = hit(0.003, at(0., 0.25)).unwrap();
    assert_eq!(touching.fraction, 0.);
    assert!((touching.normal.y + 1.).abs() <= 0.001);
    assert!(hit(0.003, at(0., -0.25)).is_none());
    assert!(hit(0.003, at(1., 0.)).is_none());
    for gap in [-0.003, -0.1, -0.5] {
        assert!(hit(gap, at(0., 0.25)).is_none());
    }
}

#[test]
fn a_box_beside_the_corner_of_a_one_way_platform_passes() {
    let mut w = flat();
    let half = at(0.3, 0.4);
    let tall = at(0.25, 0.5);
    let mut hit = |half, p, motion| w.cast_box(&platform_cast(half, p, motion));
    for d in [at(-0.1, 0.014), at(0.01, 0.25)] {
        assert!(hit(half, at(0.698, 0.597), d).is_none());
    }
    assert!(hit(tall, at(0.75, 0.5), at(-0.05, 0.1)).is_none());
    assert!(hit(half, at(0.6968, 0.5976), at(0.1, 0.05)).is_none());
    for dx in [-0.1, 0.1] {
        assert_eq!(
            hit(tall, at(0.8125, 0.5), at(dx, 0.075)).unwrap().normal,
            at(0., -1.)
        );
    }
    for x in [0.7001, 0.71, 41.29, 41.2999] {
        for side in [-0.1, 0., 0.1] {
            let normal = hit(half, at(x, 0.5976), at(side, 0.05)).unwrap().normal;
            assert!((normal.y + 1.).abs() <= 0.001);
        }
    }
}

#[test]
fn a_box_beside_the_rounded_end_of_a_one_way_platform_passes() {
    let mut w = World::new(WorldDef::default());
    let shape = Geometry::Capsule {
        a: at(1.1, 1.1),
        b: at(4.9, 1.1),
        radius: 0.1,
    };
    platform(&mut w, BodyDef::new(Static, V2::ZERO), shape);
    let mut hit = |x, dx| w.cast_box(&platform_cast(at(0.3, 0.4), at(x, 0.599), at(dx, 0.014)));
    assert!(hit(0.78, -0.1).is_none());
    assert!(hit(5.22, 0.1).is_none());
    assert_eq!(hit(0.82, 0.).unwrap().normal, at(0., -1.));
    assert_eq!(hit(3., 0.1).unwrap().normal, at(0., -1.));
}

fn tilted(direction: f32, kind: BodyType) -> (World, i32, V2) {
    let mut w = World::new(WorldDef::default());
    let angle = std::f32::consts::PI / 9.;
    let (s, c) = angle.sin_cos();
    let center = at(direction * (2. + s), c + 0.1);
    let shape = Geometry::Box {
        half_width: 2.,
        half_height: 0.1,
        center,
        angle: 0.,
        radius: 0.,
    };
    let id = platform(
        &mut w,
        BodyDef {
            angle: direction * angle,
            ..BodyDef::new(kind, V2::ZERO)
        },
        shape,
    );
    (w, id, at(direction * s, -c))
}

#[test]
fn a_box_just_above_a_tilted_one_way_platform_keeps_its_normal() {
    for direction in [-1., 1.] {
        for kind in [Static, Kinematic, Dynamic] {
            let (mut w, b, n) = tilted(direction, kind);
            let velocity = if kind == Static {
                V2::ZERO
            } else {
                at(2., 0.5)
            };
            if kind != Static {
                w.set_gravity(V2::ZERO);
                w.set_linear_velocity(b, velocity);
                w.step(0.1, 4);
                assert!(w.position(b).x > 0.1);
            }
            let p = w.position(b) + at(2. * direction, 1.216);
            let d = at(0., 0.1);
            let mut hit = |p, d, one_way| {
                w.cast_box(&BoxCast {
                    one_way,
                    ..platform_cast(at(0.3, 0.4), p, d)
                })
            };
            let touch = hit(p, d, true).unwrap();
            assert_eq!(touch.fraction, 0.);
            assert!((touch.normal.x - n.x).abs() <= 0.0001);
            assert!((touch.normal.y - n.y).abs() <= 0.0001);
            assert_eq!(touch.body, b);
            assert_eq!(touch.velocity, velocity);
            assert!(touch.one_way);
            assert!(hit(p + at(0., 0.006), d, true).is_none());
            assert!(hit(p + at(0., 0.1), d, true).is_none());
            assert!(hit(p, at(0., -0.1), true).is_none());
            assert!(hit(p, at(0.1 * direction, 0.01), true).is_none());
            assert!(hit(p, d, false).is_none());
            let swept = hit(p - at(0., 0.05), d, true).unwrap();
            assert!(swept.fraction > 0.);
            assert!((swept.normal.x - n.x).abs() <= 0.0001);
            assert!((swept.normal.y - n.y).abs() <= 0.0001);
        }
    }
}

#[test]
fn exact_contact_with_a_tilted_one_way_platform_is_distinct_from_overlap() {
    for direction in [1., -1.] {
        let mut w = World::new(WorldDef::default());
        let x = 7. * direction;
        let points = vec![V2::ZERO, at(x, 2.), at(x, 3.), at(0., 1.)];
        platform(
            &mut w,
            BodyDef::new(Static, V2::ZERO),
            Geometry::Polygon { points, radius: 0. },
        );
        let y = 0.125_f32;
        let mut cast = |y| {
            w.cast_box(&platform_cast(
                at(0.25, 0.375),
                at(2. * direction, y),
                at(0., 0.1),
            ))
        };
        for overlap in [y.next_up(), y + 0.00001, y + 0.001] {
            assert!(cast(overlap).is_none());
        }
        assert_eq!(cast(y.next_down()).unwrap().fraction, 0.);
        let hit = cast(y).unwrap();
        let raw = at(2. * direction, -7.);
        let normal = raw / length(raw);
        assert_eq!(hit.fraction, 0.);
        assert!((hit.normal.x - normal.x).abs() <= 1e-6);
        assert!((hit.normal.y - normal.y).abs() <= 1e-6);
    }
}

#[test]
fn a_box_beside_either_end_of_a_tilted_one_way_platform_passes() {
    for direction in [-1., 1.] {
        let (mut w, _, normal) = tilted(direction, Static);
        let low = at(-4. * normal.y * direction, 1. + 4. * normal.x.abs());
        for (p, d) in [
            (at(-0.304 * direction, 0.599), at(0., 0.1)),
            (at(-0.302 * direction, 0.597), at(-0.1 * direction, 0.05)),
            (low + at(0.304 * direction, -0.401), at(0., 0.1)),
        ] {
            assert!(w.cast_box(&platform_cast(at(0.3, 0.4), p, d)).is_none());
        }
    }
}

fn moving_platform(w: &mut World, kind: BodyType, velocity: V2) -> i32 {
    platform(
        w,
        BodyDef {
            linear_velocity: velocity,
            ..BodyDef::new(kind, at(0., 0.05))
        },
        Geometry::rectangle(20., 0.1),
    )
}

#[test]
fn a_box_rides_on_a_rising_one_way_platform() {
    for speed in [0.5, 1., 2., 5.] {
        let mut w = World::new(WorldDef {
            gravity: at(0., 10.),
            ..Default::default()
        });
        let velocity = at(0., -speed);
        let lift = moving_platform(&mut w, Kinematic, velocity);
        let b = w.create_body(&BodyDef {
            linear_velocity: velocity,
            ..BodyDef::new(Dynamic, at(0., -0.101))
        });
        assert!(w.add_shape(b, &Geometry::rectangle(0.2, 0.2), &ShapeDef::default()) >= 0);
        for _ in 0..120 {
            w.step(DT, 4);
        }
        assert!(
            (w.position(b).y - (w.position(lift).y - 0.15)).abs() <= 0.01,
            "{speed} m/s"
        );
    }
}

#[test]
fn bodies_jump_through_a_one_way_platform_from_below_and_land_on_it() {
    for (name, shape) in [
        ("box", Geometry::rectangle(0.2, 0.2)),
        (
            "capsule",
            Geometry::Capsule {
                a: at(-0.2, 0.),
                b: at(0.2, 0.),
                radius: 0.05,
            },
        ),
        ("rod", Geometry::rectangle(1., 0.02)),
    ] {
        for start in 0..20 {
            let mut worlds = [true, false].map(|has_platform| {
                let mut w = World::new(WorldDef {
                    gravity: at(0., 10.),
                    ..Default::default()
                });
                if has_platform {
                    moving_platform(&mut w, Static, V2::ZERO);
                }
                let b = w.create_body(&BodyDef {
                    angle: start as f32 * 0.15,
                    linear_velocity: at(0.5, -7.),
                    ..BodyDef::new(Dynamic, at(0., 0.8))
                });
                assert!(w.add_shape(b, &shape, &ShapeDef::default()) >= 0);
                (w, b)
            });
            let mut highest = [1_f32; 2];
            for _ in 0..180 {
                for (i, (w, b)) in worlds.iter_mut().enumerate() {
                    w.step(DT, 4);
                    highest[i] = highest[i].min(w.position(*b).y);
                }
            }
            assert!(
                (highest[0] - highest[1]).abs() <= 0.001,
                "{name}, start {start}"
            );
            assert!(
                worlds[0].0.position(worlds[0].1).y < 0.,
                "{name}, start {start}"
            );
        }
    }
}
