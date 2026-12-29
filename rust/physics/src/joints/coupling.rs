use super::*;
use crate::joint_solver::JointSlot;

enum Drive {
    Gear { axis: V3, a: Quat, b: Quat },
    Pulley { a: V3, b: V3 },
}

pub(crate) struct Coupling {
    pub id: i32,
    drive: Drive,
    ratio: f32,
    reference: f32,
}

fn rotation_change(old: &mut Quat, q: Quat, axis: V3) -> f32 {
    let delta = q * old.conjugate();
    *old = q;
    let angle = 2. * delta.imag().dot(axis).atan2(delta.w);
    let turn = std::f32::consts::TAU;
    angle - (angle / turn).round_ties_even() * turn
}

impl Coupling {
    pub(super) fn new(id: i32, d: JointDef, world: &World) -> Self {
        let (a, b) = (d.body_b, d.body_a);
        let ratio = d.ratio.clamp(0.05, 20.);
        let (drive, reference) = if d.joint_type == JointType::Gear {
            let axis = d.world_axis.unwrap_or_default();
            let axis = if axis.len_sq() > 0.0001 { axis.normalize() } else { V3::new(0., 1., 0.) };
            (Drive::Gear { axis, a: world.rotation(a), b: world.rotation(b) }, 0.)
        } else {
            let (pa, pb) = (world.position(a), world.position(b));
            let up = V3::new(0., 2., 0.);
            let a = d.world_anchor.unwrap_or(pa + up);
            let b = d.world_anchor_b.unwrap_or(pb + up);
            (Drive::Pulley { a, b }, pa.dist(a) + ratio * pb.dist(b))
        };
        Self { id, drive, ratio, reference }
    }

    fn advance(&mut self, world: &mut World, dt: f32) -> f32 {
        let joint = &world.joints[self.id as usize];
        let (a, b, ratio) = (joint.body_b, joint.body_a, self.ratio);
        if !world.is_awake(a) && !world.is_awake(b) {
            return 0.;
        }
        let impulse = |error: f32, speed: f32, weight: f32| {
            -(speed + (error * 0.16 / dt).clamp(-20., 20.)) / weight
        };
        match &mut self.drive {
            Drive::Gear { axis, a: old_a, b: old_b } => {
                let axis = *axis;
                let weight = world.inverse_angular_mass(a, axis) + ratio * ratio * world.inverse_angular_mass(b, axis);
                if weight <= 0. { return 0. }
                self.reference += rotation_change(old_a, world.rotation(a), axis)
                    + ratio * rotation_change(old_b, world.rotation(b), axis);
                let speed = (world.angular_velocity(a) + world.angular_velocity(b) * ratio).dot(axis);
                let push = impulse(self.reference, speed, weight);
                world.apply_angular_impulse(a, axis * push);
                world.apply_angular_impulse(b, axis * (ratio * push));
                push
            }
            Drive::Pulley { a: anchor_a, b: anchor_b } => {
                let pa = world.position(a) - *anchor_a;
                let pb = world.position(b) - *anchor_b;
                let (la, lb) = (pa.len(), pb.len());
                if la <= 0.00001 || lb <= 0.00001 { return 0. }
                let (u, v) = (pa / la, pb / lb);
                let (ma, mb) = (world.mass(a), world.mass(b));
                let weight = (if ma > 0. { 1. / ma } else { 0. }) + (if mb > 0. { ratio * ratio / mb } else { 0. });
                if weight <= 0. { return 0. }
                let speed = world.linear_velocity(a).dot(u) + ratio * world.linear_velocity(b).dot(v);
                let push = impulse(la + ratio * lb - self.reference, speed, weight);
                world.apply_linear_impulse(a, u * push, None);
                world.apply_linear_impulse(b, v * (ratio * push), None);
                push
            }
        }
    }
}

impl World {
    pub(crate) fn advance_couplings(&mut self, dt: f32) {
        let mut couplings = std::mem::take(&mut self.couplings);
        for link in &mut couplings {
            let impulse = link.advance(self, dt);
            self.joint_ws.joint_impulses[link.id as usize * JointSlot::COUNT + JointSlot::AXIAL] = impulse;
        }
        self.couplings = couplings;
    }
}
