use super::*;
use loom_physics::{
    math::{SWIFT_FLOAT_PI, rotate},
    world_types::{JointDef, JointType},
};

pub(crate) fn direction(kind: JointType) -> (f32, bool) {
    let angular = matches!(kind, JointType::Hinge | JointType::Wheel);
    (if angular || kind == JointType::Slider { -1. } else { 1. }, angular)
}

#[derive(PartialEq)]
pub(crate) struct Constraint {
    pub target: String,
    pub key: Option<u64>,
    pub def: JointDef,
    pub measure_rope: bool,
    pub threshold: f32,
}

impl Constraint {
    pub(crate) fn install(&self, world: &mut World, a: i32, b: i32) -> i32 {
        let mut d = self.def;
        d.body_a = a;
        d.body_b = b;
        if d.joint_type.coupled() {
            return world.create_joint(d);
        }
        let xf = world.transform(a);
        let at = xf.p + rotate(xf.q, d.local_anchor_a);
        let anchor = d.world_anchor_b.map_or(at, |point| {
            let other = world.transform(b);
            other.p + rotate(other.q, point)
        });
        d.world_anchor = Some(at);
        d.world_anchor_b = Some(anchor);
        d.world_axis = d.world_axis.map(|axis| rotate(xf.q, axis));
        if self.measure_rope {
            d.upper = at.dist(anchor).min(world.def.limits.max_extent);
        }
        world.create_joint(d)
    }
}

struct Connected {
    owner: Id,
    threshold: f32,
    handle: i32,
    a: i32,
    b: i32,
    spec: JointDef,
    measure_rope: bool,
}

#[derive(Default)]
pub(crate) struct Constraints {
    pub specs: HashMap<u64, Vec<Constraint>>,
    active: HashMap<(u64, usize), Connected>,
    ground: Option<i32>,
    breakable: bool,
}

impl Constraints {
    pub(super) fn reset(&mut self) {
        self.active.clear();
        self.breakable = false;
        self.ground = None;
    }

    pub(super) fn prune(&mut self, world: &mut World, handles: &HashMap<u64, i32>) {
        self.active.retain(|&(key, slot), joint| {
            if !world.is_valid(joint.a) || !world.is_valid(joint.b) {
                return false;
            }
            if let Some(c) = self.specs.get(&key).and_then(|v| v.get(slot))
                && c.threshold == joint.threshold
                && c.def == joint.spec
                && c.measure_rope == joint.measure_rope
                && (if c.target.is_empty() {
                    self.ground
                } else {
                    c.key.and_then(|key| handles.get(&key).copied())
                }) == Some(joint.b)
            {
                return true;
            }
            if joint.handle >= 0 { world.destroy_joint(joint.handle); }
            false
        });
    }

    pub(super) fn motor(&self, world: &mut World, key: u64, speed: f32) {
        for joint in self.active.iter().filter(|((owner, _), _)| *owner == key).map(|(_, joint)| joint) {
            let (sign, angular) = direction(joint.spec.joint_type);
            let speed = if angular { speed * SWIFT_FLOAT_PI / 180. } else { speed };
            world.set_motor_speed(joint.handle, sign * speed);
        }
    }

    pub(super) fn check_breaks(&mut self, world: &mut World, reports: &mut Reports) {
        if !self.breakable { return }
        let mut broken = Vec::new();
        for joint in self.active.values_mut() {
            if joint.threshold <= 0. || joint.handle < 0 { continue }
            let amount = world.joint_impulse(joint.handle);
            if amount >= joint.threshold {
                broken.push((joint.handle, joint.owner, amount));
                joint.handle = -1;
            }
        }
        broken.sort_unstable_by_key(|b| b.0);
        for (handle, owner, amount) in broken {
            world.destroy_joint(handle);
            if reports.broken.len() < 16 { reports.broken.push((owner, amount)); }
        }
    }

    pub(super) fn connect(
        &mut self,
        world: &mut World,
        handles: &HashMap<u64, i32>,
        live: &[Live],
    ) {
        if self.specs.is_empty() {
            return;
        }
        for item in live {
            let Some(specs) = self.specs.get(&item.key) else {
                continue;
            };
            for (slot, c) in specs.iter().enumerate() {
                if world.joint_count >= world.def.limits.max_joints {
                    return;
                }
                if self.active.contains_key(&(item.key, slot)) {
                    continue;
                }
                let a = item.handle;
                let b = if c.target.is_empty() {
                    if self.ground.is_none() {
                        let id = world.create_body(BodyDef::new(
                            BodyType::Static,
                            V3::ZERO,
                            Quat::IDENTITY,
                        ));
                        if id < 0 {
                            continue;
                        }
                        self.ground = Some(id);
                    }
                    self.ground.unwrap_or(-1)
                } else {
                    let Some(&b) = c.key.and_then(|key| handles.get(&key)) else {
                        continue;
                    };
                    b
                };
                if a == b {
                    continue;
                }
                let handle = c.install(world, a, b);
                if handle >= 0 {
                    self.breakable |= c.threshold > 0.;
                    self.active.insert(
                        (item.key, slot),
                        Connected {
                            owner: item.id,
                            threshold: c.threshold,
                            handle,
                            a,
                            b,
                            spec: c.def,
                            measure_rope: c.measure_rope,
                        },
                    );
                }
            }
        }
    }
}
