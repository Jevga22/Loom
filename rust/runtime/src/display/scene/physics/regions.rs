use super::{BodyType, Fields, Result, Simulation, V2, number, pair};
use loom_physics::{
    fields::{Field, FieldKind, acceleration},
    math::V3,
};
use std::sync::Arc;

const MOST: usize = 16;

pub(super) fn read(f: &Fields<'_>) -> Result<Option<Arc<[Field]>>> {
    let mut regions = Vec::new();
    for &record in f.list("fields")?.unwrap_or_default().iter().take(MOST) {
        let f = Fields { values: f.values, record };
        let Some(kind) = f.input("case")?.text().and_then(FieldKind::from_raw) else { continue };
        let flat = |v: V2| V3::new(v.x, v.y, 0.);
        let vector = |name| pair(&f, name, V2::ZERO, 1e5).map(flat);
        let mask = f.input("mask")?.double().filter(|n| n.is_finite());
        regions.push(Field {
            kind,
            center: vector("center")?,
            half: if let Some(&[_, _]) = f.list("size")? { Some(vector("size")?.abs() * 0.5) } else { None },
            radius: number(&f, "radius", 0., 0., 1e5)?,
            vector: if kind == FieldKind::Vortex { V3::ZERO } else { vector("vector")? },
            strength: number(&f, "strength", 1., -20_000., 20_000.)?,
            mask: mask.map_or(u32::MAX, |n| n as u32),
        });
    }
    Ok((!regions.is_empty()).then(|| regions.into()))
}

impl Simulation {
    pub(super) fn push_regions(&mut self) {
        let Some(regions) = &self.config.regions else { return };
        let scale = self.config.scale;
        let gravity = self.world.def().gravity;
        let flat = |v: V2| V3::new(v.x * scale, v.y * scale, 0.);
        for member in self.members.values() {
            if member.body.kind != BodyType::Dynamic || !self.world.is_awake(member.id) {
                continue;
            }
            let (point, velocity) = (self.world.position(member.id), self.world.linear_velocity(member.id));
            let gravity = flat(gravity * member.body.gravity);
            let push = acceleration(regions, flat(point), flat(velocity), gravity, member.sides.0);
            if push.len_sq() > 0.0001 {
                let mass = self.world.mass(member.id) / scale;
                self.world.apply_force(member.id, V2::new(push.x, push.y) * mass, None);
            }
        }
    }
}
