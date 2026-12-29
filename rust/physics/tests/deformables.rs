use std::collections::BTreeMap;

use loom_physics::deformables::{
    ParticleBody, ParticleBodySpec, ParticleCollider, ParticleKind, ParticleObstacles,
    ParticleReach, ParticleSensor, ParticleSensorTracker, ParticleSurface, ParticleSurfaces,
    SoftStep,
};
use loom_physics::math::{F4, Quat, V3};

struct Generator {
    state: u64,
}

impl Generator {
    fn new(state: u64) -> Self {
        Self { state }
    }

    fn unit(&mut self) -> f32 {
        self.state = self
            .state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.state >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn between(&mut self, lower: f32, upper: f32) -> f32 {
        lower + (upper - lower) * self.unit()
    }

    fn vector(&mut self, size: f32, flat: bool) -> V3 {
        let x = self.between(-size, size);
        let y = self.between(-size, size);
        let z = if flat { 0.0 } else { self.between(-size, size) };
        V3::new(x, y, z)
    }
}

fn identity_quat() -> Quat {
    Quat::from_axis_angle(0.0, V3::new(0.0, 0.0, 1.0))
}

fn assert_approx(actual: f32, expected: f32, accuracy: f32, context: &str) {
    assert!(
        (actual - expected).abs() <= accuracy,
        "{context}: actual={actual} expected={expected} diff={} tol={accuracy}",
        (actual - expected).abs()
    );
}

#[test]
fn particles_push_only_their_neighbours() {
    let mut body = ParticleBody::new(ParticleKind::Particles, V3::ZERO, V3::new(4.0, 4.0, 0.0), 16);
    for _ in 0..240 {
        body.step(V3::ZERO);
    }
    for i in 0..body.positions.len() {
        for j in (i + 1)..body.positions.len() {
            assert!(body.positions[i].dist(body.positions[j]) > body.radius * 1.98);
        }
    }
}

#[test]
fn fluid_keeps_its_center_without_gravity() {
    let mut body = ParticleBody::new(
        ParticleKind::Fluid,
        V3::new(1.0, 2.0, 0.0),
        V3::new(1.0, 1.0, 0.0),
        96,
    );
    let start = body.positions.clone();
    let center = body.center();
    for _ in 0..240 {
        body.step(V3::ZERO);
    }
    assert_ne!(body.positions, start);
    assert!(body.center().dist(center) < 1e-3);
}

#[test]
fn thin_wall_stops_through_and_far_side_endpoints_without_removing_slide() {
    let wall = ParticleCollider::new(V3::ZERO, V3::new(0.125, 2.0, 0.0), identity_quat());
    for x in [0.1_f32, 20.0_f32] {
        let result = wall.project(V3::new(x, 1.0, 0.0), V3::new(-3.0, -1.0, 0.0), 0.125);
        assert_eq!(result, V3::new(-0.25, 1.0, 0.0));
    }
    assert_eq!(
        wall.project(V3::new(-20.0, 1.0, 0.0), V3::new(0.25, 0.0, 0.0), 0.125),
        V3::new(0.25, 1.0, 0.0)
    );
}

#[test]
fn rounded_corner_removes_only_inward_remainder_at_first_contact() {
    let box_collider = ParticleCollider {
        rounded: 0.25,
        ..ParticleCollider::new(V3::ZERO, V3::new(1.0, 1.0, 0.0), identity_quat())
    };
    let result = box_collider.project(V3::new(3.0, 1.3, 0.0), V3::new(-3.0, 1.3, 0.0), 0.25);
    let hit = V3::new(-1.4, 1.3, 0.0);
    let normal = V3::new(-0.8, 0.6, 0.0);
    let expected = V3::new(3.0, 1.3, 0.0) + normal * (4.4 * 0.8);
    assert!(result.dist(expected) < 1e-5);
    assert_approx((result - hit).dot(normal), 0.0, 1e-5, "tangent plane");
}

#[test]
fn rotated_3d_box_edge_and_vertex() {
    let rotation = Quat::from_axis_angle(0.7, V3::new(1.0, 2.0, 3.0).normalize());
    let center = V3::new(3.0, -1.0, 2.0);
    let box_collider = ParticleCollider {
        rounded: 0.2,
        is_3d: true,
        ..ParticleCollider::new(center, V3::new(1.0, 2.0, 3.0), rotation)
    };
    for feature in [V3::new(1.0, 0.0, 3.0), V3::new(1.0, 2.0, 3.0)] {
        let normal = feature.normalize();
        let from = center + rotation.act(feature + normal * 5.0);
        let to = center + rotation.act(feature - normal * 12.0);
        let expected = center + rotation.act(feature + normal * 0.5);
        assert!(box_collider.project(to, from, 0.3).dist(expected) < 0.0001);
    }
}

#[test]
fn sphere_capsule_and_corner_misses() {
    for extent in [0.0_f32, 1.0_f32] {
        let shape = ParticleCollider {
            rounded: 0.75,
            is_3d: true,
            ..ParticleCollider::new(V3::ZERO, V3::new(0.0, extent, 0.0), identity_quat())
        };
        let through = shape.project(V3::new(0.0, 0.0, 8.0), V3::new(0.0, 0.0, -8.0), 0.25);
        assert_eq!(through, V3::new(0.0, 0.0, -1.0));
        for offset in [1.0_f32, 1.01_f32] {
            let end = V3::new(0.0, extent + offset, 8.0);
            assert_eq!(
                shape.project(end, V3::new(0.0, extent + offset, -8.0), 0.25),
                end
            );
        }
        let miss = V3::new(0.8, extent + 0.8, 5.0);
        assert_eq!(
            shape.project(miss, V3::new(0.8, extent + 0.8, -5.0), 0.25),
            miss
        );
    }
}

#[test]
fn one_way_uses_span_at_crossing_not_at_endpoint() {
    let platform = ParticleCollider {
        one_way: true,
        ..ParticleCollider::new(V3::ZERO, V3::new(1.0, 0.25, 0.0), identity_quat())
    };
    let end = V3::new(4.0, 9.5, 0.0);
    assert_eq!(
        platform.project(end, V3::new(-4.0, -10.5, 0.0), 0.25),
        V3::new(4.0, -0.5, 0.0)
    );
    let beside = V3::new(0.0, 0.5, 0.0);
    assert_eq!(platform.project(beside, V3::new(4.0, -1.5, 0.0), 0.25), beside);
    let above = V3::new(0.0, -10.0, 0.0);
    assert_eq!(platform.project(above, V3::ZERO, 0.25), above);
}

#[test]
fn initial_overlap_and_separating_motion_keep_discrete_semantics() {
    let sphere = ParticleCollider {
        rounded: 0.75,
        ..ParticleCollider::new(V3::ZERO, V3::ZERO, identity_quat())
    };
    let inside = V3::new(0.5, 0.0, 0.0);
    let outside = V3::new(4.0, 0.0, 0.0);
    assert_eq!(sphere.project(inside, inside, 0.25), V3::new(1.0, 0.0, 0.0));
    assert_eq!(sphere.project(outside, inside, 0.25), outside);
    assert_eq!(sphere.project(outside, V3::new(1.0, 0.0, 0.0), 0.25), outside);
}

#[test]
fn grazing_face_and_entry_after_passing_corner() {
    let box_collider = ParticleCollider::new(V3::ZERO, V3::new(1.0, 1.0, 0.0), identity_quat());
    let tangent = V3::new(5.0, -1.5, 0.0);
    assert_eq!(
        box_collider.project(tangent, V3::new(-5.0, -1.5, 0.0), 0.5),
        tangent
    );
    let slide = box_collider.project(V3::new(4.0, 0.0, 0.0), V3::new(-4.0, -3.0, 0.0), 0.5);
    assert_eq!(slide, V3::new(4.0, -1.5, 0.0));
}

#[test]
fn translated_contact_survives_world_space_rounding_on_next_step() {
    let wall = ParticleCollider::new(
        V3::new(1000.0, 0.0, 0.0),
        V3::new(0.1, 2.0, 0.0),
        identity_quat(),
    );
    let target = V3::new(1010.0, 0.0, 0.0);
    let contact = wall.project(target, V3::new(990.0, 0.0, 0.0), 0.02);
    assert_eq!(contact.x, 999.88_f32);
    assert_eq!(wall.project(target, contact, 0.02), contact);
}

#[test]
fn rotated_one_way_platform_checks_local_crossing() {
    let rotation = Quat::from_axis_angle(0.6, V3::new(0.0, 0.0, 1.0));
    let center = V3::new(2.0, 3.0, 0.0);
    let platform = ParticleCollider {
        one_way: true,
        ..ParticleCollider::new(center, V3::new(1.0, 0.25, 0.0), rotation)
    };
    let start = center + rotation.act(V3::new(-4.0, -5.5, 0.0));
    let end = center + rotation.act(V3::new(4.0, 4.5, 0.0));
    let expected = center + rotation.act(V3::new(4.0, -0.5, 0.0));
    assert!(platform.project(end, start, 0.25).dist(expected) < 1e-5);
    assert_eq!(platform.project(start, end, 0.25), start);
}

#[test]
fn obstacles_project_like_each_collider_in_turn() {
    let turned = Quat::from_axis_angle(0.6, V3::new(0.0, 0.0, 1.0));
    let colliders = [
        ParticleCollider::new(V3::new(0.0, 2.0, 0.0), V3::new(3.0, 0.25, 0.0), turned),
        ParticleCollider {
            rounded: 0.5,
            ..ParticleCollider::new(
                V3::new(-1.0, 0.0, 0.0),
                V3::new(0.5, 0.5, 0.0),
                identity_quat(),
            )
        },
        ParticleCollider {
            one_way: true,
            ..ParticleCollider::new(
                V3::new(1.0, -1.0, 0.0),
                V3::new(1.0, 0.1, 0.0),
                identity_quat(),
            )
        },
    ];
    let obstacles = ParticleObstacles::new(&colliders, 0.25);
    let mut touched = 0;
    for x in -8..=8 {
        for y in -8..=8 {
            let point = V3::new(x as f32, y as f32, 0.0) * 0.5;
            for previous in [point, V3::new(-3.0, -3.0, 0.0), V3::new(2.0, 4.0, 0.0)] {
                let expected = colliders
                    .iter()
                    .fold(point, |acc, c| c.project(acc, previous, 0.25));
                assert_eq!(obstacles.project(point, previous), expected);
                if expected != point {
                    touched += 1;
                }
            }
        }
    }
    assert!(touched > 50);
    assert_eq!(
        ParticleObstacles::new(&[], 0.25).project(V3::ZERO, V3::new(1.0, 1.0, 0.0)),
        V3::ZERO
    );
}

#[test]
fn particle_body_does_not_cross_thin_floor_or_lose_horizontal_motion() {
    let floor = ParticleCollider::new(V3::ZERO, V3::new(2.0, 0.01, 0.0), identity_quat());
    let start = ParticleBody::from_spec(ParticleBodySpec {
        damping: 0.0,
        velocity: V3::new(24.0, 2400.0, 0.0),
        ..ParticleBodySpec::new(
            ParticleKind::Rope,
            V3::new(0.0, -1.0, 0.0),
            V3::new(1.0, 0.1, 0.0),
            4,
        )
    });
    let obstacles = ParticleObstacles::new(&[floor], start.radius);
    let alone = |point, previous, radius| floor.project(point, previous, radius);
    let listed = |point, previous, _| obstacles.project(point, previous);
    for project in [&alone as &dyn Fn(V3, V3, f32) -> V3, &listed] {
        let mut rope = start.clone();
        for step in 1..=3 {
            rope.step_with(V3::new(0.0, 10.0, 0.0), |_, _| V3::ZERO, project);
            assert_approx(rope.center().x, (step as f32) * 0.1, 1e-5, "center.x");
            for &p in &rope.positions {
                assert_approx(p.y, -0.01 - rope.radius, 1e-5, "p.y");
            }
        }
    }
}

fn check_reach(collider: ParticleCollider, point: V3, previous: V3, radius: f32) -> bool {
    let result = ParticleObstacles::new(&[collider], radius).project(point, previous);
    assert_eq!(
        result,
        collider.project(point, previous, radius),
        "{collider:?} {point:?} {previous:?} {radius}"
    );
    ParticleReach::new(collider, radius).is_passed(
        F4::from_v3(point, 0.0),
        F4::from_v3(previous, 0.0),
        point.dist_sq(previous),
    )
}

fn random_collider(random: &mut Generator, flat: bool, one_way: bool) -> ParticleCollider {
    let axis = if flat {
        V3::new(0.0, 0.0, 1.0)
    } else {
        (random.vector(1.0, false) + V3::new(0.0, 0.0, 2.0)).normalize()
    };
    let half_base = random.vector(2.0, flat).abs();
    let sx = if random.unit() < 0.3 { 20.0 } else { 1.0 };
    let sy = if random.unit() < 0.3 { 0.01 } else { 1.0 };
    let half = half_base * V3::new(sx, sy, 1.0);
    let center_scale = if random.unit() < 0.2 { 1000.0 } else { 3.0 };
    let center = random.vector(center_scale, flat);
    let angle = if random.unit() < 0.3 {
        0.0
    } else {
        random.between(-4.0, 4.0)
    };
    let rounded = if random.unit() < 0.5 {
        0.0
    } else {
        random.unit()
    };
    ParticleCollider {
        center,
        half,
        rotation: Quat::from_axis_angle(angle, axis),
        rounded,
        category: 1,
        mask: u32::MAX,
        one_way,
        is_3d: !flat,
    }
}

#[test]
fn points_near_the_surface_end_where_the_contact_leaves_them() {
    let mut random = Generator::new(1);
    let mut passed = 0usize;
    let mut moved = 0usize;
    for index in 0..400 {
        let flat = index % 2 == 0;
        let collider = random_collider(&mut random, flat, false);
        let radius = random.between(0.001, 0.3);
        let shell = radius + collider.rounded;
        for _ in 0..250 {
            let mut local = random.vector(1.2, flat) * (collider.half + V3::splat(shell));
            let axis = (random.unit() * if flat { 2.0 } else { 3.0 }) as usize;
            let sign_gap = random.between(-1.0, 1.0);
            let exp = -((random.unit() * 24.0) as i32);
            let gap = 1.0 + sign_gap * 2.0_f32.powi(exp);
            let side = if random.unit() < 0.5 { 1.0 } else { -1.0 };
            local.set_axis(axis, (collider.half.axis(axis) + shell * gap) * side);
            let point = collider.center + collider.rotation.act(local);
            let step_choices = [0.0, shell * 0.01, shell, 30.0];
            let step_scale = step_choices[(random.unit() * 4.0) as usize];
            let step = random.vector(step_scale, flat);
            if check_reach(collider, point, point + step, radius) {
                passed += 1;
            }
            if collider.project(point, point + step, radius) != point {
                moved += 1;
            }
        }
    }
    assert!(passed > 10_000);
    assert!(moved > 10_000);
}

#[test]
fn points_beside_a_long_turned_box_are_passed_inside_its_bounding_sphere() {
    for angle in [0.0_f32, 0.2_f32, -0.2_f32] {
        let floor = ParticleCollider::new(
            V3::new(100.0, 50.0, 0.0),
            V3::new(40.0, 0.5, 0.0),
            Quat::from_axis_angle(angle, V3::new(0.0, 0.0, 1.0)),
        );
        let above = floor.center + V3::new(0.0, -15.0, 0.0);
        assert!(check_reach(floor, above, above + V3::new(0.1, 0.2, 0.0), 0.5));
        assert!(!check_reach(floor, floor.center, floor.center, 0.5));
    }
}

#[test]
fn points_just_outside_the_shell_still_take_the_full_test() {
    let floor = ParticleCollider::new(V3::ZERO, V3::new(40.0, 0.5, 0.0), identity_quat());
    for (gap, passes) in [(0.001_f32, false), (0.005_f32, false), (0.02_f32, true)] {
        for side in [1.0_f32, -1.0_f32] {
            let point = V3::new(0.0, side * (1.0 + gap), 0.0);
            assert_eq!(check_reach(floor, point, point, 0.5), passes, "{gap}");
        }
    }
}

#[test]
fn long_moves_are_always_swept() {
    let wall = ParticleCollider::new(V3::ZERO, V3::new(0.1, 2.0, 0.0), identity_quat());
    assert!(!check_reach(
        wall,
        V3::new(20.0, 0.0, 0.0),
        V3::new(-20.0, 0.0, 0.0),
        0.1
    ));
    assert!(!check_reach(
        wall,
        V3::new(20.0, 0.0, 0.0),
        V3::new(1.0, 0.0, 0.0),
        0.1
    ));
}

#[test]
fn one_way_platforms_and_uneven_rotations_keep_their_bounding_sphere() {
    let turned = Quat::from_axis_angle(0.2, V3::new(0.0, 0.0, 1.0));
    let platform = ParticleCollider {
        one_way: true,
        ..ParticleCollider::new(V3::ZERO, V3::new(40.0, 0.5, 0.0), turned)
    };
    let stretched = ParticleCollider::new(
        V3::ZERO,
        V3::new(40.0, 0.5, 0.0),
        Quat::from_f4(turned.to_f4() * 1.01),
    );
    for collider in [platform, stretched] {
        for y in [-30.0_f32, -10.0, 10.0, 30.0] {
            let point = V3::new(0.0, y, 0.0);
            assert!(!check_reach(collider, point, point + V3::new(0.0, 0.1, 0.0), 0.5));
        }
        assert!(check_reach(
            collider,
            V3::new(0.0, 50.0, 0.0),
            V3::new(0.0, 50.0, 0.0),
            0.5
        ));
    }
}

#[test]
fn a_push_towards_the_next_collider_is_not_passed() {
    let still = identity_quat();
    let colliders = [
        ParticleCollider::new(V3::ZERO, V3::new(1.0, 1.0, 0.0), still),
        ParticleCollider::new(V3::new(1.25, 0.0, 0.0), V3::new(0.2, 3.0, 0.0), still),
    ];
    let point = V3::new(0.9, 0.0, 0.0);
    let first = colliders[0].project(point, point, 0.1);
    let second = colliders[1].project(first, point, 0.1);
    assert!(first.x > point.x);
    assert_ne!(second, first);
    assert_eq!(
        ParticleObstacles::new(&colliders, 0.1).project(point, point),
        second
    );
}

#[test]
fn sensors_report_who_is_inside() {
    let still = identity_quat();
    let sensors = [
        ParticleSensor::new(
            1,
            "near",
            ParticleCollider::new(V3::ZERO, V3::new(1.0, 1.0, 0.0), still),
        ),
        ParticleSensor::new(
            2,
            "far",
            ParticleCollider::new(V3::new(0.0, 9.0, 0.0), V3::new(40.0, 1.0, 0.0), still),
        ),
    ];
    let mut body = ParticleBody::new(ParticleKind::Rope, V3::ZERO, V3::new(1.0, 0.1, 0.0), 8);
    let mut tracker = ParticleSensorTracker::new();
    let mut events: Vec<String> = Vec::new();
    for _ in 0..2 {
        tracker.track(&body, &sensors, |name, entered| {
            events.push(format!("{name} {entered}"));
        });
        body.move_by(V3::new(0.0, 9.0, 0.0));
    }
    assert_eq!(events, vec!["near true", "far true", "near false"]);
}

#[test]
fn a_sensor_holds_the_bodies_with_a_particle_inside() {
    let mut random = Generator::new(2);
    let mut inside = 0usize;
    let mut outside = 0usize;
    for index in 0..2000 {
        let flat = index % 2 == 0;
        let center = random.vector(4.0, flat);
        let width = random.between(0.2, 6.0);
        let body = ParticleBody::from_spec(ParticleBodySpec {
            is_3d: !flat,
            ..ParticleBodySpec::new(ParticleKind::Rope, center, V3::new(width, 0.1, 0.0), 8)
        });
        let sensors: Vec<ParticleSensor> = (0..6)
            .map(|i| {
                ParticleSensor::new(
                    i / 2,
                    format!("{i}"),
                    random_collider(&mut random, flat, i == 5),
                )
            })
            .collect();
        let mut tracker = ParticleSensorTracker::new();
        let mut entered: Vec<String> = Vec::new();
        let mut expected: BTreeMap<i32, String> = BTreeMap::new();
        tracker.track(&body, &sensors, |name, _| {
            entered.push(name.to_string());
        });
        for sensor in &sensors {
            if expected.contains_key(&sensor.key) {
                continue;
            }
            let is_inside = body
                .positions
                .iter()
                .any(|&p| sensor.shape.project(p, p, body.radius) != p);
            if is_inside {
                expected.insert(sensor.key, sensor.name.clone());
            }
        }
        let expected_names: Vec<String> = expected.values().cloned().collect();
        assert_eq!(entered, expected_names);
        inside += expected.len();
        outside += 3 - expected.len();
    }
    assert!(inside > 500);
    assert!(outside > 500);
}

#[test]
fn a_sensor_is_touched_when_one_of_the_points_would_be_moved_out_of_it() {
    let mut random = Generator::new(5);
    let mut touched = 0usize;
    for index in 0..1_500 {
        let flat = index % 2 == 0;
        let shape = random_collider(&mut random, flat, index % 5 == 0);
        let reach = shape.half + V3::splat(shape.rounded + 0.5);
        let place = shape.center + shape.rotation.act(random.vector(1.3, flat) * reach);
        let sx = random.between(0.2, 2.0);
        let sy = random.between(0.2, 2.0);
        let body = ParticleBody::from_spec(ParticleBodySpec {
            is_3d: !flat,
            ..ParticleBodySpec::new(ParticleKind::Soft, place, V3::new(sx, sy, 1.0), 24)
        });
        let area = ParticleObstacles::new(&[shape], body.radius);
        let expected = body.positions.iter().any(|&p| area.project(p, p) != p);
        let mut tracker = ParticleSensorTracker::new();
        let mut entered = false;
        tracker.track(&body, &[ParticleSensor::new(1, "area", shape)], |_, e| {
            entered = e;
        });
        assert_eq!(entered, expected, "{shape:?} {place:?}");
        if expected {
            touched += 1;
        }
    }
    assert!(touched > 200);
    assert!(touched < 1_300);
}

#[test]
fn soft_surface_projects_against_the_captured_ring() {
    let mut body = ParticleBody::new(ParticleKind::Soft, V3::ZERO, V3::new(2.0, 1.5, 1.0), 16);
    let first = body.positions[0];
    let second = body.positions[1];
    let edge = second - first;
    let midpoint = (first + second) * 0.5;
    let outward = V3::new(edge.y, -edge.x, 0.0).normalize();
    let radius: f32 = 0.1;
    let expected = midpoint + outward * radius;
    let near = midpoint + outward * (radius * 0.25);
    let far = midpoint + outward * (radius * 2.0);
    let surface = ParticleSurface::new(&body).expect("soft body surface");
    body.move_by(V3::new(5.0, 0.0, 0.0));

    assert!(surface.project(near, radius).dist(expected) < 1e-6);
    assert_eq!(surface.project(far, radius), far);
    assert_approx(surface.project(V3::ZERO, radius).len(), 3.0 * radius, 1e-6, "center clamp");
    let moved_surface = ParticleSurface::new(&body).expect("moved soft body surface");
    assert_eq!(moved_surface.project(near, radius), near);
}

#[test]
fn surfaces_together_move_a_point_as_one_after_the_other() {
    let mut state: u64 = 3;
    let mut unit = || -> f32 {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 40) as f32) / ((1u32 << 24) as f32) * 2.0 - 1.0
    };
    let mut moved = 0usize;
    for index in 0..200 {
        let is_3d = index % 2 == 1;
        let mut surfaces = Vec::with_capacity(4);
        for _ in 0..4 {
            let x = unit() * 3.0;
            let y = unit() * 3.0;
            let z = if is_3d { unit() * 3.0 } else { 0.0 };
            let body = ParticleBody::from_spec(ParticleBodySpec {
                is_3d,
                ..ParticleBodySpec::new(
                    ParticleKind::Soft,
                    V3::new(x, y, z),
                    V3::new(3.0, 2.0, 2.0),
                    24,
                )
            });
            if let Some(surface) = ParticleSurface::new(&body) {
                surfaces.push(surface);
            }
        }
        let together = ParticleSurfaces::new(surfaces.clone(), 0.2);
        for _ in 0..50 {
            let x = unit() * 3.0;
            let y = unit() * 3.0;
            let z = if is_3d { unit() * 3.0 } else { 0.0 };
            let point = V3::new(x, y, z);
            let expected = surfaces
                .iter()
                .fold(point, |acc, s| s.project(acc, 0.2));
            assert_eq!(together.project(point), expected);
            if expected != point {
                moved += 1;
            }
        }
    }
    assert!(moved > 1000);
}

fn projected_reference(point: V3, ring: &[V3], radius: f32) -> (V3, bool) {
    let mut inside = false;
    let mut found: Vec<(f32, V3)> = Vec::with_capacity(ring.len());
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        let offset = b - a;
        if (a.y > point.y) != (b.y > point.y)
            && point.x < a.x + offset.x * (point.y - a.y) / offset.y
        {
            inside = !inside;
        }
        let share = ((point - a).dot(offset) / offset.len_sq()).clamp(0.0, 1.0);
        let near = a + offset * share;
        found.push((
            point.dist_sq(near),
            near + V3::new(offset.y, -offset.x, 0.0).normalize() * radius,
        ));
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let is_clear =
        found[1].0 - found[0].0 > 1e-4 && (found[0].0 - radius * radius).abs() > 1e-4;
    if !inside && found[0].0 >= radius * radius {
        return (point, is_clear);
    }
    let delta = found[0].1 - point;
    let length = delta.len();
    let place = point + if length > radius * 3.0 {
        delta * (radius * 3.0 / length)
    } else {
        delta
    };
    (place, is_clear)
}

#[test]
fn a_ring_moves_points_like_its_nearest_edge_also_away_from_depth_zero() {
    let mut state: u64 = 11;
    let mut unit = || -> f32 {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 40) as f32) / ((1u32 << 24) as f32) * 2.0 - 1.0
    };
    let mut moved = 0usize;
    let mut checked = 0usize;
    for index in 0..200 {
        let cx = unit() * 3.0;
        let cy = unit() * 3.0;
        let center = V3::new(cx, cy, (index % 3) as f32);
        let sx = 2.0 + unit();
        let sy = 2.0 + unit();
        let body = ParticleBody::new(
            ParticleKind::Soft,
            center,
            V3::new(sx, sy, 1.0),
            8 + index % 9,
        );
        let surface = ParticleSurface::new(&body).expect("soft ring surface");
        for _ in 0..50 {
            let ox = unit() * 1.8;
            let oy = unit() * 1.8;
            let point = center + V3::new(ox, oy, 0.0);
            let (expected_place, is_clear) = projected_reference(point, &body.positions, 0.2);
            if !is_clear {
                continue;
            }
            checked += 1;
            assert!(
                surface.project(point, 0.2).dist(expected_place) < 1e-4,
                "{point:?} {center:?}"
            );
            if expected_place != point {
                moved += 1;
            }
        }
    }
    assert!(checked > 4_000);
    assert!(moved > 1_500);
}

fn vertical_ray(x: f32, z: f32) -> (V3, V3) {
    (V3::new(x, -50.0, z), V3::new(x, 50.0, z))
}

#[test]
fn a_ray_hits_a_rope_all_along_its_length() {
    for kind in [ParticleKind::Rope, ParticleKind::Chain] {
        for is_3d in [false, true] {
            let body = ParticleBody::from_spec(ParticleBodySpec {
                is_3d,
                ..ParticleBodySpec::new(kind, V3::ZERO, V3::new(240.0, 8.0, 8.0), 24)
            });
            for x in -119..=119 {
                let (start, end) = vertical_ray(x as f32, 0.0);
                let (fraction, normal) = body
                    .raycast(start, end)
                    .unwrap_or_else(|| panic!("{kind:?} {x}"));
                assert_approx(
                    fraction,
                    (50.0 - body.radius) / 100.0,
                    0.0001,
                    &format!("{kind:?} {x}"),
                );
                assert_approx(normal.y, -1.0, 0.001, &format!("{kind:?} {x}"));
            }
        }
    }
}

#[test]
fn a_ray_beside_a_rope_or_past_its_ends_misses() {
    let body = ParticleBody::from_spec(ParticleBodySpec {
        is_3d: true,
        ..ParticleBodySpec::new(ParticleKind::Rope, V3::ZERO, V3::new(240.0, 8.0, 8.0), 24)
    });
    for (x, z) in [
        (0.0_f32, body.radius * 1.01),
        (5.0, -body.radius * 1.01),
        (120.0 + body.radius * 1.01, 0.0),
    ] {
        let (start, end) = vertical_ray(x, z);
        assert!(body.raycast(start, end).is_none());
    }
    assert!(
        body.raycast(V3::new(-100.0, -10.0, 0.0), V3::new(100.0, -10.0, 0.0))
            .is_none()
    );
    assert!(
        body.raycast(V3::new(0.0, -50.0, 0.0), V3::new(0.0, -10.0, 0.0))
            .is_none()
    );
}

#[test]
fn a_shallow_ray_hits_a_rope_between_its_particles() {
    let body = ParticleBody::new(ParticleKind::Rope, V3::ZERO, V3::new(60.0, 8.0, 8.0), 4);
    let (fraction, normal) = body
        .raycast(V3::new(-8.0, 4.005, 0.0), V3::new(8.0, 3.995, 0.0))
        .expect("shallow hit");
    assert_approx(fraction, 0.5, 0.001, "shallow fraction");
    assert_approx(normal.y, 1.0, 0.001, "shallow normal");

    let long = ParticleBody::new(ParticleKind::Rope, V3::ZERO, V3::new(6000.0, 0.25, 0.25), 4);
    let (graze_fraction, graze_normal) = long
        .raycast(V3::new(-800.0, 0.13, 0.0), V3::new(800.0, 0.12, 0.0))
        .expect("graze hit");
    assert_approx(graze_fraction, 0.5, 0.01, "graze fraction");
    assert_approx(graze_normal.y, 1.0, 0.001, "graze normal");
}

#[test]
fn a_long_ray_beside_a_thin_rope_misses() {
    let body = ParticleBody::from_spec(ParticleBodySpec {
        is_3d: true,
        ..ParticleBodySpec::new(ParticleKind::Rope, V3::ZERO, V3::new(60.0, 0.25, 0.25), 4)
    });
    assert!(
        body.raycast(V3::new(0.0, 0.25, -2048.0), V3::new(0.0, 0.25, 2048.0))
            .is_none()
    );
    assert!(
        body.raycast(V3::new(0.0, -4096.0, -4096.0), V3::new(0.0, 1.0, 1.17699))
            .is_none()
    );
    let (fraction, normal) = body
        .raycast(V3::new(0.0, 0.1, -2048.0), V3::new(0.0, 0.1, 2048.0))
        .expect("long hit");
    assert_approx(fraction, 0.5, 0.0001, "long fraction");
    assert_approx(normal.len(), 1.0, 0.001, "long normal len");

    let thread = ParticleBody::from_spec(ParticleBodySpec {
        is_3d: true,
        ..ParticleBodySpec::new(
            ParticleKind::Rope,
            V3::ZERO,
            V3::new(6000.0, 0.002, 0.002),
            4,
        )
    });
    let (_, far_normal) = thread
        .raycast(V3::new(0.0, 0.0, -65536.0), V3::new(0.0, 0.0, 65536.0))
        .expect("far thread hit");
    assert_approx(far_normal.z, -1.0, 0.001, "far normal z");
    for step in 0..=8 {
        let x = 999.0 + (step as f32) * 0.25;
        let (_, near_normal) = thread
            .raycast(V3::new(x, 0.0, -65536.0), V3::new(x, 0.0, 65536.0))
            .unwrap_or_else(|| panic!("{x}"));
        assert_approx(near_normal.z, -1.0, 0.001, &format!("{x}"));
    }

    let thin = ParticleBody::from_spec(ParticleBodySpec {
        is_3d: true,
        ..ParticleBodySpec::new(ParticleKind::Rope, V3::ZERO, V3::new(60.0, 0.02, 0.02), 4)
    });
    let directions = [
        V3::new(0.0, 0.0, 1.0),
        V3::new(0.0, 0.6, 0.8),
        V3::new(0.3, 0.5, 0.7).normalize(),
    ];
    for direction in directions {
        let (uneven_fraction, uneven_normal) = thin
            .raycast(direction * -3300.0, direction * 6700.0)
            .expect("uneven hit");
        assert_approx(uneven_fraction, 0.33, 0.0001, "uneven fraction");
        assert_approx(uneven_normal.len(), 1.0, 0.001, "uneven normal len");
        assert_approx(uneven_normal.x, 0.0, 0.001, "uneven normal x");
    }
    let (_, straight_normal) = thin
        .raycast(V3::new(0.0, 0.0, -3300.0), V3::new(0.0, 0.0, 6700.0))
        .expect("straight hit");
    assert_approx(straight_normal.z, -1.0, 0.001, "straight normal z");
}

#[test]
fn a_ray_hits_a_short_link_between_its_particles() {
    let body = ParticleBody::from_spec(ParticleBodySpec {
        is_3d: true,
        ..ParticleBodySpec::new(
            ParticleKind::Rope,
            V3::ZERO,
            V3::new(0.002, 0.00002, 0.00002),
            32,
        )
    });
    for pair in body.positions.windows(2) {
        let a = pair[0];
        let b = pair[1];
        let middle = (a + b) / 2.0;
        assert!(b.x - a.x > 2.0 * body.radius);
        let (fraction, normal) = body
            .raycast(
                middle - V3::new(0.0, 0.0, 0.001),
                middle + V3::new(0.0, 0.0, 0.001),
            )
            .expect("short link hit");
        assert_approx(fraction, 0.5 - body.radius / 0.002, 0.0001, "short link fraction");
        assert_approx(normal.z, -1.0, 0.001, "short link normal z");
    }
}

#[test]
fn a_ray_starting_on_a_link_hits_only_inwards() {
    let body = ParticleBody::new(ParticleKind::Rope, V3::ZERO, V3::new(60.0, 8.0, 8.0), 4);
    let (fraction, normal) = body
        .raycast(V3::new(0.0, 4.0, 0.0), V3::new(1.0, 0.0, 0.0))
        .expect("inward hit");
    assert_eq!(fraction, 0.0);
    assert_approx(normal.y, 1.0, 0.001, "inward normal");
    assert!(
        body.raycast(V3::new(0.0, 4.0, 0.0), V3::new(1.0, 8.0, 0.0))
            .is_none()
    );
    assert!(
        body.raycast(V3::new(0.0, 3.5, 0.0), V3::new(0.0, -20.0, 0.0))
            .is_none()
    );
    assert!(
        body.raycast(V3::new(0.0, 14.0, 0.0), V3::new(0.0, 4.0, 0.0))
            .is_none()
    );
}

#[test]
fn only_the_drawn_links_of_a_bent_chain_stop_a_ray() {
    for is_3d in [false, true] {
        let mut body = ParticleBody::from_spec(ParticleBodySpec {
            is_3d,
            stiffness: 0.0,
            ..ParticleBodySpec::new(ParticleKind::Chain, V3::ZERO, V3::new(60.0, 2.0, 2.0), 4)
        });
        assert!(body.begin_grab(V3::new(-10.0, 0.0, 0.0), f32::MAX).is_some());
        body.update_grab(Some(V3::new(-10.0, 40.0, 0.0)));
        for _ in 0..8 {
            body.step(V3::ZERO);
        }
        let a = body.positions[0];
        let b = body.positions[1];
        let c = body.positions[2];
        assert!(b.y - a.y.max(c.y) > 6.0 * body.radius);
        let link = (a + b) / 2.0;
        let brace = (a + c) / 2.0;
        let ahead = V3::new(0.0, 0.0, 10.0);
        assert!(body.raycast(link - ahead, link + ahead).is_some());
        assert_eq!(body.raycast(brace - ahead, brace + ahead).is_none(), is_3d);
    }
}

#[test]
fn a_ray_along_a_rope_hits_its_end() {
    let body = ParticleBody::new(ParticleKind::Rope, V3::ZERO, V3::new(240.0, 8.0, 8.0), 24);
    let (fraction, normal) = body
        .raycast(V3::new(-200.0, 0.0, 0.0), V3::new(200.0, 0.0, 0.0))
        .expect("end hit");
    assert_approx(fraction, (80.0 - body.radius) / 400.0, 0.0001, "end fraction");
    assert_approx(normal.x, -1.0, 0.001, "end normal");
}

#[test]
fn a_ray_between_the_columns_of_a_flat_cloth_hits_its_threads() {
    let body = ParticleBody::new(ParticleKind::Cloth, V3::ZERO, V3::new(120.0, 120.0, 0.0), 25);
    let (fraction, normal) = body
        .raycast(V3::new(15.0, -100.0, 0.0), V3::new(15.0, 100.0, 0.0))
        .expect("cloth thread hit");
    assert_approx(fraction, (40.0 - body.radius) / 200.0, 0.0001, "cloth fraction");
    assert_approx(normal.y, -1.0, 0.001, "cloth normal");
}

#[test]
fn a_ray_passes_through_a_torn_rope() {
    let mut body = ParticleBody::from_spec(ParticleBodySpec {
        tear_ratio: 1.2,
        ..ParticleBodySpec::new(ParticleKind::Rope, V3::ZERO, V3::new(40.0, 8.0, 0.0), 4)
    });
    for _ in 0..240 {
        if !body.edges.iter().all(|e| e.intact) {
            break;
        }
        body.step_with(
            V3::ZERO,
            |point, _| V3::new(if point.x < 0.0 { -200_000.0 } else { 200_000.0 }, 0.0, 0.0),
            |point, _, _| point,
        );
    }
    let edge = body
        .edges
        .iter()
        .find(|e| !e.intact)
        .expect("torn edge");
    let middle = (body.positions[edge.a] + body.positions[edge.b]) / 2.0;
    assert!((body.positions[edge.a].x - middle.x).abs() > body.radius);
    assert!(
        body.raycast(middle - V3::new(0.0, 50.0, 0.0), middle + V3::new(0.0, 50.0, 0.0))
            .is_none()
    );
}

#[test]
fn soft_step_and_soft_body_lifecycle_and_3d_raycast() {
    assert_eq!(SoftStep::INTERVAL, 1.0 / 240.0);
    assert_eq!(SoftStep::gas_compliance(0.4, 1.0, 0.55, 0.001), 0.0);
    assert_approx(
        SoftStep::gas_compliance(1.0, 1.0, 0.55, 0.001),
        0.001,
        1e-7,
        "gas compliance",
    );

    let mut soft_3d = ParticleBody::from_spec(ParticleBodySpec {
        is_3d: true,
        ..ParticleBodySpec::new(ParticleKind::Soft, V3::ZERO, V3::new(2.0, 2.0, 2.0), 24)
    });
    assert!(soft_3d.rest_measure > 0.0);
    assert_approx(soft_3d.measure(), soft_3d.rest_measure, 1e-5, "3d measure");
    assert!(ParticleSurface::new(&soft_3d).is_some());
    assert!(
        ParticleSurface::new(&ParticleBody::new(
            ParticleKind::Rope,
            V3::ZERO,
            V3::new(2.0, 0.1, 0.0),
            6,
        ))
        .is_none()
    );
    let (hit_frac, hit_normal) = soft_3d
        .raycast(V3::new(0.0, 0.0, -5.0), V3::new(0.0, 0.0, 5.0))
        .expect("3d soft hit");
    assert!(hit_frac > 0.3 && hit_frac < 0.5);
    assert!(hit_normal.z < -0.5);

    soft_3d.rotate(
        Quat::from_axis_angle(0.5, V3::new(0.0, 1.0, 0.0)),
        V3::ZERO,
    );
    assert_eq!(soft_3d.sample(0, 0.5), soft_3d.positions[0]);

    for _ in 0..120 {
        soft_3d.step(V3::ZERO);
    }
    assert!(soft_3d.sleeping);
    soft_3d.kick(V3::new(1.0, 0.0, 0.0), true);
    assert!(!soft_3d.sleeping);
    soft_3d.step(V3::ZERO);
    assert!(soft_3d.center().x > 0.0);

    let soft_2d = ParticleBody::new(ParticleKind::Soft, V3::ZERO, V3::new(2.0, 2.0, 0.0), 16);
    let (frac_2d, norm_2d) = soft_2d
        .raycast(V3::new(-3.0, 0.0, 0.0), V3::new(3.0, 0.0, 0.0))
        .expect("2d soft hit");
    assert_approx(frac_2d, 2.0 / 6.0, 0.02, "2d soft raycast");
    assert!(norm_2d.x < -0.9);

    let mut cloth = ParticleBody::from_spec(ParticleBodySpec {
        is_3d: true,
        tear_ratio: 1.1,
        pinned: true,
        ..ParticleBodySpec::new(ParticleKind::Cloth, V3::ZERO, V3::new(4.0, 4.0, 0.0), 9)
    });
    let initial_tris = cloth.active_triangles().len();
    assert_eq!(initial_tris, cloth.triangles.len());
    for _ in 0..120 {
        cloth.step_with(
            V3::new(0.0, -200_000.0, 0.0),
            |_, _| V3::ZERO,
            |point, _, _| point,
        );
    }
    assert!(cloth.active_triangles().len() < initial_tris);

    for kind in [
        ParticleKind::Soft,
        ParticleKind::Rope,
        ParticleKind::Chain,
        ParticleKind::Cloth,
        ParticleKind::Fluid,
        ParticleKind::Particles,
    ] {
        assert_eq!(ParticleKind::from_raw(kind.as_str()), Some(kind));
    }
    assert_eq!(ParticleKind::from_raw("unknown"), None);
}
