#![forbid(unsafe_code)]

use loom_physics::math::{Quat, V3};
use loom_physics::shapes::Geometry;
use loom_physics::world::World;
use loom_physics::world_types::{BodyDef, BodyType, JointDef, JointType, ShapeDef, WorldDef};

fn body(w: &mut World, x: f32) -> i32 {
    let body = w.create_body(BodyDef::new(BodyType::Dynamic, V3::new(x, 0., 0.), Quat::IDENTITY));
    assert!(body >= 0);
    assert!(w.add_shape(body, &Geometry::Sphere { radius: 0.5 }, ShapeDef::default()) >= 0);
    body
}

fn world() -> World {
    let mut world = World::new(WorldDef { gravity: V3::ZERO, ..WorldDef::default() });
    world.watchdog.enabled = false;
    world
}

#[test]
fn coupling_impulse_is_cleared_on_reuse_and_removal() {
    let mut w = world();
    let a = body(&mut w, 0.);
    let b = body(&mut w, 2.);
    let mut def = JointDef::new(JointType::Gear, b, a);
    def.ratio = 2.;
    let key = w.create_joint(def);
    assert!(key >= 0);
    w.set_angular_velocity(a, V3::new(0., 5., 0.));
    w.step(1. / 60., 4);
    assert!(w.joint_impulse(key) > 0.);
    assert!(w.angular_velocity(a).y > 1.);
    assert!((w.angular_velocity(a).y + 2. * w.angular_velocity(b).y).abs() < 0.0001);
    w.destroy_joint(key);
    assert_eq!(w.joint_count, 0);
    assert_eq!(w.joint_impulse(key), 0.);
    w.set_angular_velocity(a, V3::ZERO);
    w.set_angular_velocity(b, V3::ZERO);
    def.joint_type = JointType::Pulley;
    let rope = w.create_joint(def);
    assert_eq!(rope, key);
    assert_eq!(w.joint_impulse(rope), 0.);
    w.set_linear_velocity(a, V3::new(0., -3., 0.));
    w.step(1. / 60., 4);
    assert!(w.joint_impulse(rope) > 0.);
    assert!(w.position(a).y < 0.);
    assert!((w.position(a).y + 2. * w.position(b).y).abs() < 0.0001);
    w.destroy_body(a);
    assert_eq!(w.joint_count, 0);
    let next = body(&mut w, 0.);
    w.set_linear_velocity(next, V3::new(0., -5., 0.));
    w.step(1. / 60., 4);
    assert!(w.linear_velocity(next).y < -4.9);
}

#[test]
fn invalid_ratios_and_stale_bodies_do_not_install_a_coupling() {
    let mut w = world();
    let a = body(&mut w, 0.);
    let b = body(&mut w, 3.);
    let mut def = JointDef::new(JointType::Gear, b, a);
    def.ratio = f32::NAN;
    assert!(w.create_joint(def) < 0);
    def.ratio = 1.;
    w.destroy_body(a);
    assert!(w.create_joint(def) < 0);
    assert_eq!(w.joint_count, 0);
}
