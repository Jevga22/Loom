use loom_physics::math::V3;
use super::*;
use crate::binary::Constants;
use crate::session::Input::{self, Bool, Double, Int, List, Null, Record, Text};
use crate::values::{Arena, Values};

fn read<T>(pairs: &[(&str, Input<'_>)], parse: impl FnOnce(&Fields<'_>) -> Result<T>) -> T {
    let mut arena = Arena::default();
    let constants = Constants::default();
    let record = Record(pairs).value(&constants, &mut arena).unwrap();
    parse(&Fields {
        values: Values {
            constants: &constants,
            arena: &arena,
        },
        record,
    })
    .unwrap()
}

#[test]
fn container_arguments_stay_in_their_ranges() {
    let nan = Double(f64::NAN);
    let c = read(
        &[
            ("scale", Double(0.)),
            ("gravity", List(&[nan, Double(1e30)])),
            ("substeps", Double(1e30)),
            ("hz", Double(-4.)),
            ("seed", Double(-1e300)),
            ("maxBodies", Double(1e18)),
            ("inertia", Double(7.)),
            ("bounds", Bool(false)),
            ("paused", Bool(true)),
        ],
        Config::read,
    );
    assert_eq!(c.scale, 50.);
    assert_eq!(c.gravity, V2::new(0., 1e6));
    assert_eq!(
        (c.substeps, c.hz, c.seed, c.limit),
        (8, 30, 9_007_199_254_740_991, 4000)
    );
    assert_eq!((c.inertia, c.bounds, c.paused), (1., false, true));
    let bad = read(
        &[
            ("scale", nan),
            ("substeps", Double(f64::INFINITY)),
            ("hz", nan),
            ("seed", nan),
            ("maxBodies", nan),
            ("gravity", Text("down")),
        ],
        Config::read,
    );
    assert_eq!(bad, read(&[], Config::read));
}

#[test]
fn trust_and_budget_limit_the_container() {
    let config = read(
        &[
            ("maxBodies", Int(4000)),
            ("hz", Int(240)),
            ("substeps", Int(8)),
            ("continuous", Bool(true)),
        ],
        Config::read,
    );
    let requested = |trust, budget: Option<bool>| {
        let mut scene = crate::display::Scene::default();
        scene.set_physics_budget(
            budget.map(|games| budget::Budget {
                bodies: if games { 320 } else { 300 },
                containers: 4,
                joints: 100,
                particles: 300,
                steps: 4,
                hz: 120.,
                fps: 60.,
                moving: 64,
                fixed: 256,
                game_steps: 2,
                game_fps: 60.,
                game_hz: 60.,
                games,
                ..Default::default()
            }),
            budget::Input {
                visible: true,
                focused: true,
                actions: 0,
            },
        );
        let mut worlds = scene.simulations.lock().unwrap();
        let id = InstanceId(1);
        worlds.begin(
            id,
            Frame {
                x: 0.,
                y: 0.,
                width: 400.,
                height: 600.,
            },
            config.clone(),
            trust,
            0.,
        );
        let sim = &worlds.worlds[&id];
        (
            sim.limit.min(sim.config.limit),
            sim.room.as_ref().map_or(0., |room| 1. / room.interval),
            sim.clock.hz(),
            sim.config.substeps,
            sim.config.continuous,
        )
    };
    assert_eq!(requested(Trust::Untrusted, None).0, 200);
    assert_eq!(requested(Trust::User, None).0, 1000);
    assert!(!requested(Trust::App, None).4);
    assert_eq!(
        requested(Trust::Untrusted, Some(false)),
        (200, 60., 120, 4, false)
    );
    assert_eq!(requested(Trust::User, Some(true)), (320, 60., 60, 4, true));
}

#[test]
fn body_arguments_stay_in_their_ranges() {
    let wild = read(
        &[
            ("density", Double(1e30)),
            ("friction", Double(-1.)),
            ("restitution", Double(9.)),
            ("velocity", List(&[Double(1e30), Double(f64::NAN)])),
            ("spin", Double(1e9)),
            ("linearDamping", Double(f64::NAN)),
        ],
        Body::read,
    );
    let def = wild.definition(V2::new(100., 50.) / 50., 0., 50.);
    let shape = wild.shape((1, u32::MAX), true);
    assert_eq!(wild.kind, BodyType::Dynamic);
    assert_eq!(
        [shape.density, shape.friction, shape.restitution],
        [1000., 0., 1.5]
    );
    assert_eq!(def.linear_velocity, V2::new(400., 0.));
    assert!((def.angular_velocity - 7200. * PI / 180.).abs() <= 1e-3);
    assert_eq!(def.linear_damping, 0.);
    assert_eq!(def.position, V2::new(2., 1.));
    let ice = read(
        &[("material", Text("ice")), ("friction", Double(0.5))],
        Body::read,
    )
    .shape((1, u32::MAX), true);
    assert_eq!(
        [ice.density, ice.friction, ice.restitution],
        [0.92, 0.5, 0.08]
    );
    assert!(read(&[("type", Text("sensor"))], Body::read).sensor);
    assert_eq!(
        read(&[("type", Text("breakable"))], Body::read).break_impulse,
        1.
    );
    assert!(!read(&[("oneWay", Bool(true))], Body::read).one_way);
    assert!(
        read(
            &[("type", Text("static")), ("oneWay", Bool(true))],
            Body::read
        )
        .one_way
    );
    let no_collision = read(&[("collide", Bool(false))], Body::read);
    let mut sim = Simulation::new(read(&[], Config::read), [400., 600.], Trust::App, 0.);
    let key = InstanceId(10);
    sim.add(
        key,
        Item {
            body: no_collision,
            links: None,
            name: crate::layout::tree::NIL,
            label: None,
            circle: false,
            corner: 0.,
            size: [40., 20.],
            layout: [100., 50.],
        },
        V2::new(2., 1.),
        0.,
    )
    .unwrap();
    assert_eq!(sim.members[&key].sides.1, 0);
    assert!(
        read(&[("type", Text("platformer"))], Body::read)
            .definition(V2::ZERO, 0., 50.)
            .fixed_rotation
    );
}

#[test]
fn shapes_come_from_frames_and_corners() {
    let plain = read(&[], Body::read);
    assert_eq!(
        plain.geometry([40., 60.], 10., true, 0.),
        Geometry::Circle {
            center: V2::ZERO,
            radius: 2.
        }
    );
    for (corner, w, h, radius) in [(0., 2., 1., 0.), (5., 1.5, 0.5, 0.5)] {
        assert_eq!(
            plain.geometry([40., 20.], 10., false, corner),
            Geometry::Box {
                half_width: w,
                half_height: h,
                center: V2::ZERO,
                angle: 0.,
                radius
            }
        );
    }
    let capsule = read(&[("shape", Text("capsule"))], Body::read);
    assert_eq!(
        capsule.geometry([20., 60.], 10., false, 0.),
        Geometry::Capsule {
            a: V2::new(0., -2.),
            b: V2::new(0., 2.),
            radius: 1.
        }
    );
    let circle = read(
        &[("shape", Text("circle")), ("radius", Double(-5.))],
        Body::read,
    );
    assert_eq!(
        circle.geometry([20., 60.], 10., false, 0.),
        Geometry::Circle {
            center: V2::ZERO,
            radius: 0.001
        }
    );
}

#[test]
fn world_size_requires_a_pair_of_positive_numbers() {
    for world in [
        Null,
        List(&[Int(1)]),
        List(&[Int(0), Int(1)]),
        List(&[Double(f64::NAN), Int(1)]),
        List(&[Double(f64::INFINITY), Int(1)]),
    ] {
        assert_eq!(
            read(&[("world", world)], |f| Ok(f
                .point("world")?
                .and_then(loom_scene_2d::world_size))),
            None
        );
    }
    assert_eq!(
        read(&[("world", List(&[Double(5e9), Int(20)]))], |f| Ok(f
            .point("world")?
            .and_then(loom_scene_2d::world_size))),
        Some([1e6, 20.])
    );
}

#[test]
fn fields_respect_regions_and_categories() {
    let gravity = Record(&[("case", Text("gravity")), ("vector", List(&[Int(0), Int(17)])), ("mask", Int(2))]);
    let magnet = Record(&[("case", Text("magnet")), ("center", List(&[Int(0), Int(0)])), ("radius", Int(20)), ("strength", Int(-8))]);
    let config = read(&[("fields", List(&[gravity, magnet]))], Config::read);
    let fields = config.regions.unwrap();
    assert_eq!(fields.len(), 2);
    let at = V3::new(10., 0., 0.);
    let g = V3::new(0., 100., 0.);
    assert_eq!(fields[0].acceleration(at, V3::ZERO, g, 1), V3::ZERO);
    assert_eq!(fields[0].acceleration(at, V3::ZERO, g, 2), V3::new(0., -83., 0.));
    assert_eq!(fields[1].acceleration(at, V3::ZERO, g, 2), V3::new(4., 0., 0.));
    assert_eq!(fields[1].acceleration(at * 3., V3::ZERO, g, 2), V3::ZERO);
}

#[test]
fn a_vortex_circles_its_axis_with_falloff() {
    let swirl = Record(&[
        ("case", Text("vortex")), ("center", List(&[Int(0), Int(0)])), ("radius", Int(20)),
        ("strength", Int(10)), ("vector", List(&[Int(1), Int(0)])),
    ]);
    let config = read(&[("fields", List(&[swirl]))], Config::read);
    let fields = config.regions.unwrap();
    let at = |x, y| fields[0].acceleration(V3::new(x, y, 0.), V3::ZERO, V3::new(0., 100., 0.), 1);
    assert_eq!(at(10., 0.), V3::new(0., 5., 0.));
    assert_eq!(at(0., 10.), V3::new(-5., 0., 0.));
    assert_eq!(at(0., 0.), V3::ZERO);
    assert_eq!(at(30., 0.), V3::ZERO);
}

#[test]
fn field_counts_boxes_and_acceleration_are_bounded() {
    let wind = Record(&[
        ("case", Text("wind")), ("size", List(&[Int(-10), Int(4)])), ("vector", List(&[Int(1), Int(2)])),
        ("strength", Int(1000000)),
    ]);
    let values = vec![wind; 17];
    let config = read(&[("fields", List(&values))], Config::read);
    let fields = config.regions.unwrap();
    assert_eq!(fields.len(), 16);
    let at = |x, y| fields[0].acceleration(V3::new(x, y, 0.), V3::ZERO, V3::ZERO, 1);
    assert_eq!(at(5., -2.), V3::new(20_000., 40_000., 0.));
    assert_eq!(at(5., -2.1), V3::ZERO);
    let drag = Record(&[("case", Text("drag")), ("strength", Int(500))]);
    let buoyant = Record(&[("case", Text("buoyancy")), ("strength", Double(1.5))]);
    let config = read(&[("fields", List(&[drag, buoyant]))], Config::read);
    let fields = config.regions.unwrap();
    let at = |i: usize| fields[i].acceleration(V3::ZERO, V3::new(-4., 3., 0.), V3::new(0., 100., 0.), 1);
    assert_eq!(at(0), V3::new(240., -180., 0.));
    assert_eq!(at(1), V3::new(8., -156., 0.));
}

#[test]
fn either_order_of_categories_reports_a_pair() {
    let config = read(&[("eventPairs", List(&[List(&[Int(2), Int(1)])]))], Config::read);
    assert!(config.pairs.admit(1, 2));
    assert!(!config.pairs.admit(4, 1));
}
