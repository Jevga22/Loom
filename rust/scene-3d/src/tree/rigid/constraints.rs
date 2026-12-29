use super::*;
use loom_physics::{math::rotate, world_types::JointDef};

#[derive(PartialEq)]
pub(crate) struct Constraint {
    pub target: String,
    pub key: Option<u64>,
    pub def: JointDef,
    pub measure_rope: bool,
}

impl Constraint {
    pub(crate) fn install(&self, world: &mut World, a: i32, b: i32) -> i32 {
        let mut d = self.def;
        d.body_a = a;
        d.body_b = b;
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
}

impl Constraints {
    pub(super) fn reset(&mut self) {
        self.active.clear();
        self.ground = None;
    }

    pub(super) fn prune(&mut self, world: &mut World, handles: &HashMap<u64, i32>) {
        self.active.retain(|&(key, slot), joint| {
            if !world.is_valid(joint.a) || !world.is_valid(joint.b) {
                return false;
            }
            if let Some(c) = self.specs.get(&key).and_then(|v| v.get(slot))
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
            world.destroy_joint(joint.handle);
            false
        });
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
                if self.active.len() >= world.def.limits.max_joints {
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
                    self.active.insert(
                        (item.key, slot),
                        Connected {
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
