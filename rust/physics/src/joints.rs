mod coupling;
pub(crate) use coupling::Coupling;
use crate::admission::{valid_f32, valid_v3};
use crate::joint_solver::joint_impulse_magnitude;
use crate::math::{Quat, V3, inv_rotate, rotate};
use crate::world::World;
use crate::world_types::{BodyType, Joint, JointDef, JointType};

#[inline(always)]
fn clean_joint_value(x: f32, lo: f32, hi: f32) -> f32 {
    if x.is_finite() {
        x.max(lo).min(hi)
    } else {
        0.0
    }
}

impl World {
    pub fn create_joint(&mut self, d: JointDef) -> i32 {
        if !self.is_valid(d.body_a)
            || !self.is_valid(d.body_b)
            || d.body_a == d.body_b
            || (d.joint_type.coupled() && !d.ratio.is_finite())
            || self.joint_count >= self.def.limits.max_joints
        {
            return self.reject_admission("Invalid joint definition, body reference or joint limit reached");
        }
        let a_idx = d.body_a as usize;
        let b_idx = d.body_b as usize;
        if self.sims[a_idx].body_type != BodyType::Dynamic
            && self.sims[b_idx].body_type != BodyType::Dynamic
        {
            return self.reject_admission("Invalid joint definition, body reference or joint limit reached");
        }
        let a = self.sims[a_idx];
        let b = self.sims[b_idx];
        let xf_a = a.transform();
        let xf_b = b.transform();
        if !d.world_anchor.is_none_or(valid_v3)
            || !d.world_anchor_b.is_none_or(valid_v3)
            || !d.world_axis.is_none_or(valid_v3)
        {
            return self.reject_admission("Invalid joint definition, body reference or joint limit reached");
        }
        let mut local_a = d.local_anchor_a;
        let mut local_b = d.local_anchor_b;
        if let Some(w) = d.world_anchor {
            local_a = xf_a.inv_apply(w);
            local_b = xf_b.inv_apply(d.world_anchor_b.unwrap_or(w));
        } else if let Some(wb) = d.world_anchor_b {
            local_b = xf_b.inv_apply(wb);
        }
        if !valid_v3(local_a) || !valid_v3(local_b) || !valid_v3(d.local_axis_a) {
            return self.reject_admission("Invalid joint definition, body reference or joint limit reached");
        }
        let mut axis_a = d.local_axis_a.norm_or_zero();
        if let Some(w) = d.world_axis
            && valid_v3(w)
            && w.len_sq() > 1e-12
        {
            axis_a = inv_rotate(a.q, w.norm_or_zero());
        }
        if axis_a.len_sq() < 0.5 {
            axis_a = V3::new(0.0, 1.0, 0.0);
        }
        let axis_b = inv_rotate(b.q, rotate(a.q, axis_a));
        let mut length = d.length;
        if d.joint_type == JointType::Distance && !(length >= 0.0) {
            length = (xf_b.apply(local_b) - xf_a.apply(local_a)).len();
        }
        let big: f32 = 1e6;
        let mut lower = clean_joint_value(d.lower, -big, big);
        let mut upper = clean_joint_value(d.upper, -big, big);
        if lower > upper {
            core::mem::swap(&mut lower, &mut upper);
        }
        let j = Joint {
            joint_type: d.joint_type,
            alive: true,
            collide_connected: d.collide_connected || d.joint_type.coupled(),
            body_a: d.body_a,
            body_b: d.body_b,
            next_a: -1,
            next_b: -1,
            local_a,
            local_b,
            local_axis_a: axis_a,
            local_axis_b: axis_b,
            ref_q: a.q.conjugate() * b.q,
            enable_limit: d.enable_limit,
            lower,
            upper,
            motor_enabled: d.enable_motor,
            motor_speed: clean_joint_value(d.motor_speed, -1000.0, 1000.0),
            max_motor_force: clean_joint_value(d.max_motor_force, 0.0, 1e9),
            enable_spring: d.enable_spring,
            hertz: clean_joint_value(d.hertz, 0.0, 1000.0),
            damping_ratio: clean_joint_value(d.damping_ratio, 0.0, 100.0),
            length: clean_joint_value(length, 0.0, big),
        };
        let index = if let Some(recycled) = self.free_joints.pop() {
            self.joints[recycled as usize] = j;
            recycled
        } else {
            let idx = self.joints.len() as i32;
            self.joints.push(j);
            self.joint_ws.resize_joint_impulses(self.joints.len());
            idx
        };
        self.joint_ws.clear_joint_impulse(index as usize);
        self.joints[index as usize].next_a = self.sims[a_idx].first_joint;
        self.sims[a_idx].first_joint = index;
        self.joints[index as usize].next_b = self.sims[b_idx].first_joint;
        self.sims[b_idx].first_joint = index;
        self.joint_count += 1;
        if d.joint_type.coupled() {
            self.couplings.push(Coupling::new(index, d, self));
            return index;
        }
        if !d.collide_connected {
            if let Some(listed) = self.listed_contacts(d.body_a) {
                for i in listed.into_iter().rev() {
                    let iu = i as usize;
                    if self.contacts[iu].body_a == d.body_b
                        || self.contacts[iu].body_b == d.body_b
                    {
                        self.destroy_contact(iu, false);
                    }
                }
            } else {
                let mut i = self.contacts.len();
                while i > 0 {
                    i -= 1;
                    let c = self.contacts[i];
                    if (c.body_a == d.body_a && c.body_b == d.body_b)
                        || (c.body_a == d.body_b && c.body_b == d.body_a)
                    {
                        self.destroy_contact(i, false);
                    }
                }
            }
        }
        self.wake(d.body_a);
        self.wake(d.body_b);
        index
    }

    pub fn destroy_joint(&mut self, j: i32) {
        if j < 0 || (j as usize) >= self.joints.len() || !self.joints[j as usize].alive {
            return;
        }
        let jt = self.joints[j as usize];
        self.unlink_joint(j, jt.body_a);
        self.unlink_joint(j, jt.body_b);
        self.joints[j as usize].alive = false;
        self.free_joints.push(j);
        self.joint_count -= 1;
        if jt.joint_type.coupled() {
            self.couplings.retain(|c| c.id != j);
            return;
        }
        self.wake(jt.body_a);
        self.wake(jt.body_b);
        for body in [jt.body_a, jt.body_b] {
            let mut shape = self.sims[body as usize].first_shape;
            while shape != -1 {
                self.mark_moved(shape);
                shape = self.shapes[shape as usize].next;
            }
        }
    }

    fn unlink_joint(&mut self, joint: i32, body: i32) {
        let mut prev: i32 = -1;
        let mut cur = self.sims[body as usize].first_joint;
        while cur != -1 {
            let cu = cur as usize;
            let next = if self.joints[cu].body_a == body {
                self.joints[cu].next_a
            } else {
                self.joints[cu].next_b
            };
            if cur == joint {
                if prev == -1 {
                    self.sims[body as usize].first_joint = next;
                } else {
                    let pu = prev as usize;
                    if self.joints[pu].body_a == body {
                        self.joints[pu].next_a = next;
                    } else {
                        self.joints[pu].next_b = next;
                    }
                }
                return;
            }
            prev = cur;
            cur = next;
        }
    }

    pub fn set_motor_speed(&mut self, j: i32, speed: f32) {
        if j < 0
            || (j as usize) >= self.joints.len()
            || !self.joints[j as usize].alive
            || self.joints[j as usize].joint_type.coupled()
            || !valid_f32(speed)
        {
            return;
        }
        let ju = j as usize;
        self.joints[ju].motor_speed = speed.clamp(-1000.0, 1000.0);
        let a = self.joints[ju].body_a;
        let b = self.joints[ju].body_b;
        self.wake(a);
        self.wake(b);
    }

    pub fn hinge_angle(&self, j: i32) -> f32 {
        if j < 0 || (j as usize) >= self.joints.len() || !self.joints[j as usize].alive {
            return 0.0;
        }
        let jt = &self.joints[j as usize];
        Self::twist_angle(jt, self.sims[jt.body_a as usize].q, self.sims[jt.body_b as usize].q)
    }

    pub fn joint_impulse(&self, id: i32) -> f32 {
        if id < 0 || (id as usize) >= self.joints.len() || !self.joints[id as usize].alive {
            return 0.0;
        }
        joint_impulse_magnitude(&self.joint_ws, id as usize)
    }

    pub fn slider_translation(&self, j: i32) -> f32 {
        if j < 0 || (j as usize) >= self.joints.len() || !self.joints[j as usize].alive {
            return 0.0;
        }
        let jt = self.joints[j as usize];
        let a = self.sims[jt.body_a as usize];
        let b = self.sims[jt.body_b as usize];
        let p_a = a.transform().apply(jt.local_a);
        let p_b = b.transform().apply(jt.local_b);
        rotate(a.q, jt.local_axis_a).dot(p_b - p_a)
    }

    #[inline(always)]
    fn twist(jt: &Joint, q_a: Quat, q_b: Quat) -> (f32, f32) {
        let rel = q_a.conjugate() * q_b * jt.ref_q.conjugate();
        (rel.imag().dot(jt.local_axis_a), rel.real())
    }

    #[inline(always)]
    fn twist_angle(jt: &Joint, q_a: Quat, q_b: Quat) -> f32 {
        let (sine, cosine) = Self::twist(jt, q_a, q_b);
        2.0 * sine.atan2(cosine)
    }

    pub(crate) fn reset_hinge_turns(&mut self, body: i32) {
        let mut index = self.sims[body as usize].first_joint;
        while index != -1 {
            let joint = self.joints[index as usize];
            if joint.joint_type == JointType::Hinge {
                let (sine, cosine) = Self::twist(
                    &joint,
                    self.sims[joint.body_a as usize].q,
                    self.sims[joint.body_b as usize].q,
                );
                let is_opposite = cosine < 0.0 || (cosine == 0.0 && sine < 0.0);
                let sign: f32 = if is_opposite { -1.0 } else { 1.0 };
                let short_angle = 2.0 * (sign * sine).atan2(sign * cosine);
                let long_angle = 2.0 * (-sign * sine).atan2(-sign * cosine);
                let prefers_long = short_angle.abs() > 1e-6
                    && !joint.allows(short_angle)
                    && joint.allows(long_angle);
                if is_opposite != prefers_long {
                    let q = joint.ref_q;
                    self.joints[index as usize].ref_q = Quat::new(-q.x, -q.y, -q.z, -q.w);
                }
            }
            index = if joint.body_a == body {
                joint.next_a
            } else {
                joint.next_b
            };
        }
    }
}
