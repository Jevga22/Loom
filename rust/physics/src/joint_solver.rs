use core::ops::Mul;

use crate::hull_lanes::{QuatW, V3W};
use crate::islands::BodyFlags;
use crate::math::{F4, M3, V3, rotate, transpose4, world_inertia};
use crate::shapes::LANES;
use crate::softness::ContactSoftness;
use crate::solver::{
    gather_velocities, gather_velocities_atomic, scatter_velocities, scatter_velocities_atomic,
};
use crate::workers::AtomicBodyState;
use crate::world_types::{BodySim, BodyState, BodyType, Joint, JointType};

pub struct JointKind;

impl JointKind {
    pub const MOTOR: i32 = 1;
    pub const SPRING: i32 = 2;
    pub const LIMIT: i32 = 4;
    pub const COUNT: i32 = 48;

    #[inline(always)]
    pub fn key(j: &Joint) -> i32 {
        ((j.joint_type as i32) << 3)
            | if j.motor_enabled { Self::MOTOR } else { 0 }
            | if j.has_spring() { Self::SPRING } else { 0 }
            | if j.enable_limit { Self::LIMIT } else { 0 }
    }
}

pub struct JointSlot;

impl JointSlot {
    pub const LINEAR: usize = 0;
    pub const ANGULAR: usize = 3;
    pub const AXIAL: usize = 6;
    pub const LOWER: usize = 7;
    pub const UPPER: usize = 8;
    pub const SPRING: usize = 9;
    pub const COUNT: usize = 10;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JointPlace {
    pub joint: i32,
    pub kind: i32,
    pub level: i32,
}

impl Default for JointPlace {
    #[inline(always)]
    fn default() -> Self {
        Self {
            joint: -1,
            kind: 0,
            level: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct M3W {
    pub c0: V3W,
    pub c1: V3W,
    pub c2: V3W,
}

impl M3W {
    pub const ZERO: Self = Self {
        c0: V3W::ZERO,
        c1: V3W::ZERO,
        c2: V3W::ZERO,
    };
}

impl Mul<V3W> for M3W {
    type Output = V3W;

    #[inline(always)]
    fn mul(self, v: V3W) -> V3W {
        v.x * self.c0 + v.y * self.c1 + v.z * self.c2
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointBundle {
    pub a: [i32; 4],
    pub b: [i32; 4],
    pub joint: [i32; 4],
    pub write_a: u32,
    pub write_b: u32,
    pub joint_type: JointType,
    pub has_motor: bool,
    pub has_spring: bool,
    pub has_limit: bool,
    pub lanes: i32,
    pub first_row: i32,
    pub end_row: i32,
    pub first_extra: i32,
    pub m_a: F4,
    pub m_b: F4,
    pub i_a: M3W,
    pub i_b: M3W,
    pub r_a0: V3W,
    pub r_b0: V3W,
    pub axis_a0: V3W,
    pub axis_b0: V3W,
    pub d_center: V3W,
    pub arm_a: V3W,
    pub arm_b: V3W,
    pub axis: V3W,
    pub u1: V3W,
    pub u2: V3W,
    pub q_a0: QuatW,
    pub q_b0: QuatW,
    pub rest: QuatW,
    pub local_axis: V3W,
    pub length: F4,
    pub lower: F4,
    pub upper: F4,
    pub speed: F4,
    pub force: F4,
    pub spring_rate: F4,
    pub spring_mass: F4,
    pub spring_impulse: F4,
}

impl Default for JointBundle {
    #[inline(always)]
    fn default() -> Self {
        Self {
            a: [0; 4],
            b: [0; 4],
            joint: [-1; 4],
            write_a: 0,
            write_b: 0,
            joint_type: JointType::Ball,
            has_motor: false,
            has_spring: false,
            has_limit: false,
            lanes: 0,
            first_row: 0,
            end_row: 0,
            first_extra: 0,
            m_a: F4::ZERO,
            m_b: F4::ZERO,
            i_a: M3W::ZERO,
            i_b: M3W::ZERO,
            r_a0: V3W::ZERO,
            r_b0: V3W::ZERO,
            axis_a0: V3W::ZERO,
            axis_b0: V3W::ZERO,
            d_center: V3W::ZERO,
            arm_a: V3W::ZERO,
            arm_b: V3W::ZERO,
            axis: V3W::ZERO,
            u1: V3W::ZERO,
            u2: V3W::ZERO,
            q_a0: QuatW::default(),
            q_b0: QuatW::default(),
            rest: QuatW::default(),
            local_axis: V3W::ZERO,
            length: F4::ZERO,
            lower: F4::ZERO,
            upper: F4::ZERO,
            speed: F4::ZERO,
            force: F4::ZERO,
            spring_rate: F4::ZERO,
            spring_mass: F4::ZERO,
            spring_impulse: F4::ZERO,
        }
    }
}

impl JointBundle {
    #[inline(always)]
    pub fn has_point(&self) -> bool {
        matches!(
            self.joint_type,
            JointType::Ball | JointType::Hinge | JointType::Fixed
        )
    }

    #[inline(always)]
    pub fn is_plain(&self) -> bool {
        matches!(self.joint_type, JointType::Ball | JointType::Fixed)
            || (!self.has_motor && !self.has_spring && !self.has_limit)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JointGain {
    pub bias: F4,
    pub gain: F4,
    pub decay: F4,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JointRow {
    pub line: V3W,
    pub angular_a: V3W,
    pub angular_b: V3W,
    pub response_a: V3W,
    pub response_b: V3W,
    pub biased: JointGain,
    pub relaxed_gain: F4,
    pub slot: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JointRowExtra {
    pub relaxed_bias: F4,
    pub relaxed_decay: F4,
    pub target: F4,
    pub lower: F4,
    pub upper: F4,
}

#[derive(Clone, Debug, Default)]
pub struct JointWorkspace {
    pub active_joints: Vec<i32>,
    pub joint_impulses: Vec<f32>,
    pub joint_levels: Vec<i32>,
    pub joint_starts: Vec<i32>,
    pub joint_order: Vec<JointPlace>,
    pub joint_sort: Vec<JointPlace>,
    pub joint_bundles: Vec<JointBundle>,
    pub joint_rows: Vec<JointRow>,
    pub joint_row_extras: Vec<JointRowExtra>,
    pub wide_impulses: Vec<F4>,
}

impl JointWorkspace {
    pub const fn new() -> Self {
        Self {
            active_joints: Vec::new(),
            joint_impulses: Vec::new(),
            joint_levels: Vec::new(),
            joint_starts: Vec::new(),
            joint_order: Vec::new(),
            joint_sort: Vec::new(),
            joint_bundles: Vec::new(),
            joint_rows: Vec::new(),
            joint_row_extras: Vec::new(),
            wide_impulses: Vec::new(),
        }
    }

    #[inline(always)]
    pub fn resize_joint_impulses(&mut self, joint_count: usize) {
        self.joint_impulses
            .resize(joint_count * JointSlot::COUNT, 0.0);
    }

    #[inline(always)]
    pub fn clear_joint_impulse(&mut self, joint_index: usize) {
        let base = joint_index * JointSlot::COUNT;
        if base + JointSlot::COUNT <= self.joint_impulses.len() {
            for slot in 0..JointSlot::COUNT {
                self.joint_impulses[base + slot] = 0.0;
            }
        }
    }

    #[inline(always)]
    pub fn bytes(&self) -> usize {
        self.active_joints.capacity() * core::mem::size_of::<i32>()
            + self.joint_impulses.capacity() * core::mem::size_of::<f32>()
            + self.joint_levels.capacity() * core::mem::size_of::<i32>()
            + self.joint_starts.capacity() * core::mem::size_of::<i32>()
            + self.joint_order.capacity() * core::mem::size_of::<JointPlace>()
            + self.joint_sort.capacity() * core::mem::size_of::<JointPlace>()
            + self.joint_bundles.capacity() * core::mem::size_of::<JointBundle>()
            + self.joint_rows.capacity() * core::mem::size_of::<JointRow>()
            + self.joint_row_extras.capacity() * core::mem::size_of::<JointRowExtra>()
            + self.wide_impulses.capacity() * core::mem::size_of::<F4>()
    }
}

#[derive(Clone, Copy)]
struct JointLine {
    line: V3W,
    angular_a: V3W,
    angular_b: V3W,
    response_a: V3W,
    response_b: V3W,
    mass: F4,
}

impl JointLine {
    #[inline(always)]
    fn new(on: &JointBundle, line: V3W, angular_a: V3W, angular_b: V3W) -> Self {
        let response_a = on.i_a * angular_a;
        let response_b = on.i_b * angular_b;
        let k = on.m_a + on.m_b + angular_a.dot(response_a) + angular_b.dot(response_b);
        let mass = F4::select_gt_val(k, F4::splat(1e-12), F4::ONE / k, F4::ZERO);
        Self {
            line,
            angular_a,
            angular_b,
            response_a,
            response_b,
            mass,
        }
    }

    #[inline(always)]
    fn point_x(on: &JointBundle, r_a: V3W, r_b: V3W) -> Self {
        let ay = r_a.z;
        let az = -r_a.y;
        let by = r_b.z;
        let bz = -r_b.y;
        let response_a = ay * on.i_a.c1 + az * on.i_a.c2;
        let response_b = by * on.i_b.c1 + bz * on.i_b.c2;
        let k = on.m_a
            + on.m_b
            + (ay * response_a.y + az * response_a.z)
            + (by * response_b.y + bz * response_b.z);
        let mass = F4::select_gt_val(k, F4::splat(1e-12), F4::ONE / k, F4::ZERO);
        Self {
            line: V3W::new(F4::ONE, F4::ZERO, F4::ZERO),
            angular_a: V3W::new(F4::ZERO, ay, az),
            angular_b: V3W::new(F4::ZERO, by, bz),
            response_a,
            response_b,
            mass,
        }
    }

    #[inline(always)]
    fn point_y(on: &JointBundle, r_a: V3W, r_b: V3W) -> Self {
        let ax = -r_a.z;
        let az = r_a.x;
        let bx = -r_b.z;
        let bz = r_b.x;
        let response_a = ax * on.i_a.c0 + az * on.i_a.c2;
        let response_b = bx * on.i_b.c0 + bz * on.i_b.c2;
        let k = on.m_a
            + on.m_b
            + (ax * response_a.x + az * response_a.z)
            + (bx * response_b.x + bz * response_b.z);
        let mass = F4::select_gt_val(k, F4::splat(1e-12), F4::ONE / k, F4::ZERO);
        Self {
            line: V3W::new(F4::ZERO, F4::ONE, F4::ZERO),
            angular_a: V3W::new(ax, F4::ZERO, az),
            angular_b: V3W::new(bx, F4::ZERO, bz),
            response_a,
            response_b,
            mass,
        }
    }

    #[inline(always)]
    fn point_z(on: &JointBundle, r_a: V3W, r_b: V3W) -> Self {
        let ax = r_a.y;
        let ay = -r_a.x;
        let bx = r_b.y;
        let by = -r_b.x;
        let response_a = ax * on.i_a.c0 + ay * on.i_a.c1;
        let response_b = bx * on.i_b.c0 + by * on.i_b.c1;
        let k = on.m_a
            + on.m_b
            + (ax * response_a.x + ay * response_a.y)
            + (bx * response_b.x + by * response_b.y);
        let mass = F4::select_gt_val(k, F4::splat(1e-12), F4::ONE / k, F4::ZERO);
        Self {
            line: V3W::new(F4::ZERO, F4::ZERO, F4::ONE),
            angular_a: V3W::new(ax, ay, F4::ZERO),
            angular_b: V3W::new(bx, by, F4::ZERO),
            response_a,
            response_b,
            mass,
        }
    }

    #[inline(always)]
    fn flip(&mut self) {
        self.line = -self.line;
        self.angular_a = -self.angular_a;
        self.angular_b = -self.angular_b;
        self.response_a = -self.response_a;
        self.response_b = -self.response_b;
    }
}

struct JointRows<'a> {
    rows: &'a mut Vec<JointRow>,
    extras: &'a mut Vec<JointRowExtra>,
    store_extra: bool,
    soft: ContactSoftness,
    h: f32,
}

impl<'a> JointRows<'a> {
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn append(
        &mut self,
        line: JointLine,
        slot: usize,
        biased: JointGain,
        relaxed: JointGain,
        target: F4,
        lower: F4,
        upper: F4,
    ) {
        self.rows.push(JointRow {
            line: line.line,
            angular_a: line.angular_a,
            angular_b: line.angular_b,
            response_a: line.response_a,
            response_b: line.response_b,
            biased,
            relaxed_gain: relaxed.gain,
            slot: slot as u32,
        });
        if self.store_extra {
            self.extras.push(JointRowExtra {
                relaxed_bias: relaxed.bias,
                relaxed_decay: relaxed.decay,
                target,
                lower,
                upper,
            });
        }
    }

    #[inline(always)]
    fn softened(&self, c: F4, mass: F4) -> JointGain {
        JointGain {
            bias: c * self.soft.bias_rate,
            gain: (-self.soft.mass_scale) * mass,
            decay: F4::select_eq_val(mass, F4::ZERO, F4::ZERO, F4::splat(self.soft.impulse_scale)),
        }
    }

    #[inline(always)]
    fn hold_plain(&mut self, slot: usize, line: JointLine, c: F4) {
        let biased = self.softened(c, line.mass);
        self.rows.push(JointRow {
            line: line.line,
            angular_a: line.angular_a,
            angular_b: line.angular_b,
            response_a: line.response_a,
            response_b: line.response_b,
            biased,
            relaxed_gain: -line.mass,
            slot: slot as u32,
        });
    }

    #[inline(always)]
    fn hold(&mut self, slot: usize, line: JointLine, c: F4) {
        if !self.store_extra {
            self.hold_plain(slot, line, c);
            return;
        }
        let biased = self.softened(c, line.mass);
        let relaxed = JointGain {
            bias: F4::ZERO,
            gain: -line.mass,
            decay: F4::ZERO,
        };
        self.append(
            line,
            slot,
            biased,
            relaxed,
            F4::ZERO,
            F4::splat(f32::NEG_INFINITY),
            F4::splat(f32::INFINITY),
        );
    }

    #[inline(always)]
    fn drive(&mut self, on: &JointBundle, line: JointLine) {
        let gain = JointGain {
            bias: F4::ZERO,
            gain: -line.mass,
            decay: F4::ZERO,
        };
        self.append(
            line,
            JointSlot::AXIAL,
            gain,
            gain,
            on.speed,
            -on.force,
            on.force,
        );
    }

    #[inline(always)]
    fn spring(&mut self, on: &JointBundle, line: JointLine, c: F4) {
        let gain = JointGain {
            bias: c * on.spring_rate,
            gain: -on.spring_mass * line.mass,
            decay: F4::select_eq_val(line.mass, F4::ZERO, F4::ZERO, on.spring_impulse),
        };
        self.append(
            line,
            JointSlot::SPRING,
            gain,
            gain,
            F4::ZERO,
            F4::splat(f32::NEG_INFINITY),
            F4::splat(f32::INFINITY),
        );
    }

    #[inline(always)]
    fn stop(&mut self, slot: usize, line: JointLine, c: F4) {
        let held = self.softened(c, line.mass);
        let ahead = JointGain {
            bias: F4::select_gt_val(c, F4::ZERO, c / self.h, F4::ZERO),
            gain: -line.mass,
            decay: F4::ZERO,
        };
        let biased = JointGain {
            bias: F4::select_gt_val(c, F4::ZERO, ahead.bias, held.bias),
            gain: F4::select_gt_val(c, F4::ZERO, ahead.gain, held.gain),
            decay: F4::select_gt_val(c, F4::ZERO, F4::ZERO, held.decay),
        };
        self.append(
            line,
            slot,
            biased,
            ahead,
            F4::ZERO,
            F4::ZERO,
            F4::splat(f32::INFINITY),
        );
    }

    #[inline(always)]
    fn limit(&mut self, on: &JointBundle, mut line: JointLine, position: F4) {
        self.stop(JointSlot::LOWER, line, position - on.lower);
        line.flip();
        self.stop(JointSlot::UPPER, line, on.upper - position);
    }
}

#[inline(always)]
fn select_v3w_lt(a: F4, b: F4, when_lt: V3W, when_ge: V3W) -> V3W {
    V3W::new(
        F4::select_lt_val(a, b, when_lt.x, when_ge.x),
        F4::select_lt_val(a, b, when_lt.y, when_ge.y),
        F4::select_lt_val(a, b, when_lt.z, when_ge.z),
    )
}

#[inline(always)]
fn select_v3w_le(a: F4, b: F4, when_le: V3W, when_gt: V3W) -> V3W {
    V3W::new(
        F4::select_le_val(a, b, when_le.x, when_gt.x),
        F4::select_le_val(a, b, when_le.y, when_gt.y),
        F4::select_le_val(a, b, when_le.z, when_gt.z),
    )
}

#[inline(always)]
fn unit_v3w(v: V3W) -> V3W {
    let l = v.dot(v).sqrt();
    V3W::new(v.x / l, v.y / l, v.z / l)
}

#[inline(always)]
fn tangent_basis_wide(n: V3W) -> (V3W, V3W) {
    let zero = F4::ZERO;
    let one = F4::ONE;
    let edge = F4::splat(0.57735);
    let nx_abs = n.x.abs();
    let ny_abs = n.y.abs();
    let ex = F4::select_lt_val(nx_abs, edge, one, zero);
    let ey_y = F4::select_lt_val(ny_abs, edge, one, zero);
    let ey = F4::select_lt_val(nx_abs, edge, zero, ey_y);
    let t1 = unit_v3w(n.cross(V3W::new(ex, ey, one - ex - ey)));
    (t1, n.cross(t1))
}

#[inline(always)]
fn arc(y: F4, x: F4, lanes: i32) -> F4 {
    let mut out = F4::ZERO;
    for lane in 0..(lanes as usize) {
        out.0[lane] = y.0[lane].atan2(x.0[lane]);
    }
    out
}

fn group_joints(ws: &mut JointWorkspace, states: &[BodyState], joints: &[Joint]) {
    let mut levels: i32 = 0;
    ws.joint_levels.resize(states.len(), 0);
    ws.active_joints.clear();
    ws.joint_sort.clear();
    for (j, jt) in joints.iter().enumerate() {
        if !jt.alive || jt.joint_type.coupled() {
            continue;
        }
        let a = jt.body_a as usize;
        let b = jt.body_b as usize;
        if ((states[a].flags() | states[b].flags()) & BodyFlags::AWAKE) == 0 {
            continue;
        }
        ws.active_joints.push(j as i32);
        ws.joint_levels[a] = 0;
        ws.joint_levels[b] = 0;
    }
    for &jid in &ws.active_joints {
        let jt = &joints[jid as usize];
        let a = jt.body_a as usize;
        let b = jt.body_b as usize;
        let level = ws.joint_levels[a].max(ws.joint_levels[b]);
        if (states[a].flags() & BodyFlags::DYNAMIC) != 0 {
            ws.joint_levels[a] = level + 1;
        }
        if (states[b].flags() & BodyFlags::DYNAMIC) != 0 {
            ws.joint_levels[b] = level + 1;
        }
        levels = levels.max(level + 1);
        ws.joint_sort.push(JointPlace {
            joint: jid,
            kind: JointKind::key(jt),
            level,
        });
    }
    ws.joint_order
        .resize(ws.joint_sort.len(), JointPlace::default());
    ws.joint_starts
        .resize(levels.max(JointKind::COUNT) as usize + 1, 0);

    spread_places(
        &ws.joint_sort,
        &mut ws.joint_order,
        &mut ws.joint_starts,
        JointKind::COUNT as usize,
        |p| p.kind as usize,
    );
    spread_places(
        &ws.joint_order,
        &mut ws.joint_sort,
        &mut ws.joint_starts,
        levels as usize,
        |p| p.level as usize,
    );
    core::mem::swap(&mut ws.joint_sort, &mut ws.joint_order);
}

#[inline(always)]
fn spread_places<F: Fn(JointPlace) -> usize>(
    from: &[JointPlace],
    to: &mut [JointPlace],
    starts: &mut [i32],
    buckets: usize,
    bucket: F,
) {
    for s in starts.iter_mut().take(buckets + 1) {
        *s = 0;
    }
    for &item in from {
        starts[bucket(item) + 1] += 1;
    }
    for i in 0..buckets {
        starts[i + 1] += starts[i];
    }
    for &item in from {
        let place = bucket(item);
        let dst = starts[place] as usize;
        to[dst] = item;
        starts[place] += 1;
    }
}

#[inline(always)]
fn prepare_lane(
    bundle: &mut JointBundle,
    lane: usize,
    joint: i32,
    jt: &Joint,
    states: &[BodyState],
    sims: &[BodySim],
    h: f32,
) {
    let a = jt.body_a;
    let b = jt.body_b;
    let au = a as usize;
    let bu = b as usize;
    let sim_a = &sims[au];
    let sim_b = &sims[bu];
    let q_a = sim_a.q;
    let q_b = sim_b.q;

    bundle.joint[lane] = joint;
    bundle.a[lane] = a;
    bundle.b[lane] = b;
    let i_a = if sim_a.body_type == BodyType::Dynamic {
        bundle.write_a |= 1u32 << (lane as u32);
        bundle.m_a.0[lane] = sim_a.inv_mass;
        if (states[au].flags() & BodyFlags::AWAKE) != 0 {
            sim_a.inv_inertia_world
        } else {
            world_inertia(q_a, sim_a.inv_inertia_local)
        }
    } else {
        bundle.m_a.0[lane] = 0.0;
        M3::ZERO
    };
    let i_b = if sim_b.body_type == BodyType::Dynamic {
        bundle.write_b |= 1u32 << (lane as u32);
        bundle.m_b.0[lane] = sim_b.inv_mass;
        if (states[bu].flags() & BodyFlags::AWAKE) != 0 {
            sim_b.inv_inertia_world
        } else {
            world_inertia(q_b, sim_b.inv_inertia_local)
        }
    } else {
        bundle.m_b.0[lane] = 0.0;
        M3::ZERO
    };
    bundle.i_a.c0.set_lane(lane, i_a.cols[0]);
    bundle.i_a.c1.set_lane(lane, i_a.cols[1]);
    bundle.i_a.c2.set_lane(lane, i_a.cols[2]);
    bundle.i_b.c0.set_lane(lane, i_b.cols[0]);
    bundle.i_b.c1.set_lane(lane, i_b.cols[1]);
    bundle.i_b.c2.set_lane(lane, i_b.cols[2]);
    bundle
        .r_a0
        .set_lane(lane, rotate(q_a, jt.local_a - sim_a.local_center));
    bundle
        .r_b0
        .set_lane(lane, rotate(q_b, jt.local_b - sim_b.local_center));
    bundle.d_center.set_lane(lane, sim_b.c - sim_a.c);
    if bundle.joint_type != JointType::Ball {
        bundle.axis_a0.set_lane(lane, rotate(q_a, jt.local_axis_a));
        bundle.axis_b0.set_lane(lane, rotate(q_b, jt.local_axis_b));
        if !bundle.is_plain() || matches!(bundle.joint_type, JointType::Fixed | JointType::Distance | JointType::Slider | JointType::Wheel) {
            bundle.q_a0.set(lane, q_a);
            bundle.q_b0.set(lane, q_b);
            bundle.rest.set(lane, jt.ref_q.conjugate());
            bundle.local_axis.set_lane(lane, jt.local_axis_a);
            bundle.length.0[lane] = jt.length;
            bundle.lower.0[lane] = jt.lower;
            bundle.upper.0[lane] = jt.upper;
            bundle.speed.0[lane] = jt.motor_speed;
            bundle.force.0[lane] = jt.max_motor_force * h;
            let spring = if jt.hertz != 0.0 {
                ContactSoftness::from_frequency(jt.hertz, jt.damping_ratio, h)
            } else {
                ContactSoftness::RIGID
            };
            bundle.spring_rate.0[lane] = spring.bias_rate;
            bundle.spring_mass.0[lane] = spring.mass_scale;
            bundle.spring_impulse.0[lane] = spring.impulse_scale;
        }
    }
}

pub fn prepare_joints(
    ws: &mut JointWorkspace,
    states: &[BodyState],
    sims: &[BodySim],
    joints: &[Joint],
    h: f32,
    soft: ContactSoftness,
) {
    if ws.joint_impulses.len() < joints.len() * JointSlot::COUNT {
        ws.resize_joint_impulses(joints.len());
    }
    group_joints(ws, states, joints);
    let order_len = ws.joint_order.len();
    let mut bundle_count = 0usize;
    let mut k = 0usize;
    while k < order_len {
        let first = ws.joint_order[k];
        if bundle_count == ws.joint_bundles.len() {
            ws.joint_bundles.push(JointBundle::default());
        }
        let mut lane_count = 0usize;
        while lane_count < LANES
            && k + lane_count < order_len
            && ws.joint_order[k + lane_count].level == first.level
            && ws.joint_order[k + lane_count].kind == first.kind
        {
            lane_count += 1;
        }
        let bundle = &mut ws.joint_bundles[bundle_count];
        if lane_count < LANES {
            *bundle = JointBundle::default();
        } else {
            bundle.write_a = 0;
            bundle.write_b = 0;
        }
        bundle.joint_type = joints[first.joint as usize].joint_type;
        bundle.has_motor = (first.kind & JointKind::MOTOR) != 0;
        bundle.has_spring = (first.kind & JointKind::SPRING) != 0;
        bundle.has_limit = (first.kind & JointKind::LIMIT) != 0;
        for lane in 0..lane_count {
            let jid = ws.joint_order[k + lane].joint;
            prepare_lane(
                bundle,
                lane,
                jid,
                &joints[jid as usize],
                states,
                sims,
                h,
            );
        }
        k += lane_count;
        bundle.lanes = lane_count as i32;
        for empty in lane_count..LANES {
            bundle.a[empty] = bundle.a[0];
            bundle.b[empty] = bundle.b[0];
        }
        bundle_count += 1;
    }
    ws.joint_bundles.truncate(bundle_count);
    let total_wide = bundle_count * JointSlot::COUNT;
    ws.wide_impulses.resize(total_wide, F4::ZERO);
    for (bundle, wide) in ws
        .joint_bundles
        .iter()
        .zip(ws.wide_impulses.chunks_exact_mut(JointSlot::COUNT))
    {
        let lanes = bundle.lanes as usize;
        if lanes < LANES {
            for w in wide.iter_mut() {
                *w = F4::ZERO;
            }
        }
        for lane in 0..lanes {
            let base = (bundle.joint[lane] as usize) * JointSlot::COUNT;
            let src = &ws.joint_impulses[base..base + JointSlot::COUNT];
            for slot in 0..JointSlot::COUNT {
                wide[slot].0[lane] = src[slot];
            }
        }
    }
    place_joints_initial(ws, h, soft);
}

#[cold]
#[inline(never)]
fn place_bundle_special(
    on: &mut JointBundle,
    dq_a: QuatW,
    dq_b: QuatW,
    r_a: V3W,
    r_b: V3W,
    reach: V3W,
    d: V3W,
    out: &mut JointRows<'_>,
) {
    let zero = V3W::ZERO;
    let arm = d + r_a;
    let slides = matches!(on.joint_type, JointType::Slider | JointType::Wheel);
    if slides {
        on.arm_a = reach;
        on.axis = dq_a.rotate(on.axis_a0);
        let (u1, u2) = tangent_basis_wide(on.axis);
        on.u1 = u1;
        on.u2 = u2;
    }
    match on.joint_type {
        JointType::Ball | JointType::Fixed | JointType::Gear | JointType::Pulley => {}
        JointType::Distance => {
            let len = d.dot(d).sqrt();
            let n = V3W::new(d.x / len, d.y / len, d.z / len);
            on.axis = select_v3w_lt(len, F4::splat(1e-12), zero, n);
            let line = select_v3w_le(
                len,
                F4::splat(1e-6),
                V3W::new(F4::ZERO, F4::ONE, F4::ZERO),
                n,
            );
            let along = JointLine::new(on, line, r_a.cross(line), r_b.cross(line));
            if !on.has_spring && !on.has_limit {
                out.hold(JointSlot::LINEAR, along, len - on.length);
            }
            if on.has_spring {
                out.spring(on, along, len - on.length);
            }
            if on.has_limit {
                out.limit(on, along, len);
            }
        }
        JointType::Hinge => {
            if on.has_motor || on.has_spring || on.has_limit {
                let around = JointLine::new(on, zero, on.axis, on.axis);
                if on.has_motor {
                    out.drive(on, around);
                }
                if on.has_spring || on.has_limit {
                    let twist = (dq_a * on.q_a0).conjugate() * (dq_b * on.q_b0) * on.rest;
                    let angle = F4::splat(2.0) * arc(twist.v.dot(on.local_axis), twist.w, on.lanes);
                    if on.has_spring {
                        out.spring(on, around, angle);
                    }
                    if on.has_limit {
                        out.limit(on, around, angle);
                    }
                }
            }
        }
        JointType::Slider | JointType::Wheel => {
            if on.has_motor || on.has_spring || on.has_limit {
                let along = JointLine::new(on, on.axis, arm.cross(on.axis), r_b.cross(on.axis));
                let position = on.axis.dot(d);
                if on.has_motor {
                    let motor_line = if on.joint_type == JointType::Wheel {
                        JointLine::new(on, zero, on.axis, on.axis)
                    } else {
                        along
                    };
                    out.drive(on, motor_line);
                }
                if on.has_spring {
                    out.spring(on, along, position);
                }
                if on.has_limit {
                    out.limit(on, along, position);
                }
            }
        }
    }
    if on.joint_type == JointType::Wheel {
        let e = on.axis.cross(dq_b.rotate(on.axis_b0));
        out.hold(
            JointSlot::ANGULAR,
            JointLine::new(on, zero, on.u1, on.u1),
            on.u1.dot(e),
        );
        out.hold(
            JointSlot::ANGULAR + 1,
            JointLine::new(on, zero, on.u2, on.u2),
            on.u2.dot(e),
        );
    }
    let one = F4::ONE;
    let x = V3W::new(one, F4::ZERO, F4::ZERO);
    let y = V3W::new(F4::ZERO, one, F4::ZERO);
    let z = V3W::new(F4::ZERO, F4::ZERO, one);
    if matches!(on.joint_type, JointType::Fixed | JointType::Slider) {
        let q_a = dq_a * on.q_a0;
        let turn = q_a.conjugate() * (dq_b * on.q_b0) * on.rest;
        let v = select_v3w_lt(turn.w, F4::ZERO, -turn.v, turn.v);
        let w = F4::select_lt_val(turn.w, F4::ZERO, -turn.w, turn.w);
        let s = v.dot(v).sqrt();
        let angle = F4::splat(2.0) * arc(s, w, on.lanes);
        let e = q_a.rotate(F4::select_lt_val(s, F4::splat(1e-7), F4::splat(2.0), angle / s) * v);
        out.hold(JointSlot::ANGULAR, JointLine::new(on, zero, x, x), e.x);
        out.hold(JointSlot::ANGULAR + 1, JointLine::new(on, zero, y, y), e.y);
        out.hold(JointSlot::ANGULAR + 2, JointLine::new(on, zero, z, z), e.z);
    }
    if slides {
        out.hold(
            JointSlot::LINEAR,
            JointLine::new(on, on.u1, arm.cross(on.u1), r_b.cross(on.u1)),
            on.u1.dot(d),
        );
        out.hold(
            JointSlot::LINEAR + 1,
            JointLine::new(on, on.u2, arm.cross(on.u2), r_b.cross(on.u2)),
            on.u2.dot(d),
        );
    }
}

#[inline(never)]
fn place_bundle_from_pose(
    on: &mut JointBundle,
    dq_a: &QuatW,
    dq_b: &QuatW,
    dp_a: &V3W,
    dp_b: &V3W,
    out: &mut JointRows<'_>,
) {
    let dq_a = *dq_a;
    let dq_b = *dq_b;
    let dp_a = *dp_a;
    let dp_b = *dp_b;
    let r_a = dq_a.rotate(on.r_a0);
    let r_b = dq_b.rotate(on.r_b0);
    let reach = on.d_center + dp_b - dp_a + r_b;
    let d = reach - r_a;
    on.arm_a = r_a;
    on.arm_b = r_b;
    if on.joint_type == JointType::Hinge {
        on.axis = dq_a.rotate(on.axis_a0);
        let (u1, u2) = tangent_basis_wide(on.axis);
        on.u1 = u1;
        on.u2 = u2;
    }
    let needs_special = match on.joint_type {
        JointType::Ball => false,
        JointType::Hinge => !on.is_plain(),
        _ => true,
    };
    if needs_special {
        place_bundle_special(on, dq_a, dq_b, r_a, r_b, reach, d, out);
    }
    if on.joint_type == JointType::Hinge {
        let zero = V3W::ZERO;
        let e = on.axis.cross(dq_b.rotate(on.axis_b0));
        out.hold(
            JointSlot::ANGULAR,
            JointLine::new(on, zero, on.u1, on.u1),
            on.u1.dot(e),
        );
        out.hold(
            JointSlot::ANGULAR + 1,
            JointLine::new(on, zero, on.u2, on.u2),
            on.u2.dot(e),
        );
    }
    if on.has_point() {
        out.hold(JointSlot::LINEAR, JointLine::point_x(on, r_a, r_b), d.x);
        out.hold(JointSlot::LINEAR + 1, JointLine::point_y(on, r_a, r_b), d.y);
        out.hold(JointSlot::LINEAR + 2, JointLine::point_z(on, r_a, r_b), d.z);
    }
}

fn place_joints_initial(ws: &mut JointWorkspace, h: f32, soft: ContactSoftness) {
    ws.joint_rows.clear();
    ws.joint_row_extras.clear();
    ws.joint_rows.reserve(ws.joint_bundles.len() * 6);
    let mut out = JointRows {
        rows: &mut ws.joint_rows,
        extras: &mut ws.joint_row_extras,
        store_extra: false,
        soft,
        h,
    };
    let id_q = QuatW::new(V3W::ZERO, F4::ONE);
    for bundle in ws.joint_bundles.iter_mut() {
        bundle.first_row = out.rows.len() as i32;
        bundle.first_extra = out.extras.len() as i32;
        out.store_extra = !bundle.is_plain();
        if bundle.joint_type == JointType::Ball {
            let r_a = bundle.r_a0;
            let r_b = bundle.r_b0;
            let reach = bundle.d_center + r_b;
            let d = reach - r_a;
            bundle.arm_a = r_a;
            bundle.arm_b = r_b;
            out.hold_plain(JointSlot::LINEAR, JointLine::point_x(bundle, r_a, r_b), d.x);
            out.hold_plain(
                JointSlot::LINEAR + 1,
                JointLine::point_y(bundle, r_a, r_b),
                d.y,
            );
            out.hold_plain(
                JointSlot::LINEAR + 2,
                JointLine::point_z(bundle, r_a, r_b),
                d.z,
            );
        } else if bundle.joint_type == JointType::Hinge && bundle.is_plain() {
            let r_a = bundle.r_a0;
            let r_b = bundle.r_b0;
            let reach = bundle.d_center + r_b;
            let d = reach - r_a;
            bundle.arm_a = r_a;
            bundle.arm_b = r_b;
            bundle.axis = bundle.axis_a0;
            let (u1, u2) = tangent_basis_wide(bundle.axis);
            bundle.u1 = u1;
            bundle.u2 = u2;
            let e = bundle.axis.cross(bundle.axis_b0);
            out.hold_plain(
                JointSlot::ANGULAR,
                JointLine::new(bundle, V3W::ZERO, u1, u1),
                u1.dot(e),
            );
            out.hold_plain(
                JointSlot::ANGULAR + 1,
                JointLine::new(bundle, V3W::ZERO, u2, u2),
                u2.dot(e),
            );
            out.hold_plain(JointSlot::LINEAR, JointLine::point_x(bundle, r_a, r_b), d.x);
            out.hold_plain(
                JointSlot::LINEAR + 1,
                JointLine::point_y(bundle, r_a, r_b),
                d.y,
            );
            out.hold_plain(
                JointSlot::LINEAR + 2,
                JointLine::point_z(bundle, r_a, r_b),
                d.z,
            );
        } else {
            place_bundle_from_pose(bundle, &id_q, &id_q, &V3W::ZERO, &V3W::ZERO, &mut out);
        }
        bundle.end_row = out.rows.len() as i32;
    }
}

pub fn place_joints(ws: &mut JointWorkspace, states: &[BodyState], h: f32, soft: ContactSoftness) {
    ws.joint_rows.clear();
    ws.joint_row_extras.clear();
    ws.joint_rows.reserve(ws.joint_bundles.len() * 6);
    let mut out = JointRows {
        rows: &mut ws.joint_rows,
        extras: &mut ws.joint_row_extras,
        store_extra: false,
        soft,
        h,
    };
    for bundle in ws.joint_bundles.iter_mut() {
        bundle.first_row = out.rows.len() as i32;
        bundle.first_extra = out.extras.len() as i32;
        out.store_extra = !bundle.is_plain();
        let a = bundle.a;
        let b = bundle.b;
        let sa0 = &states[a[0] as usize];
        let sa1 = &states[a[1] as usize];
        let sa2 = &states[a[2] as usize];
        let sa3 = &states[a[3] as usize];
        let sb0 = &states[b[0] as usize];
        let sb1 = &states[b[1] as usize];
        let sb2 = &states[b[2] as usize];
        let sb3 = &states[b[3] as usize];
        let dq_a = QuatW::from_rows(transpose4(sa0.dq, sa1.dq, sa2.dq, sa3.dq));
        let dq_b = QuatW::from_rows(transpose4(sb0.dq, sb1.dq, sb2.dq, sb3.dq));
        let (ax, ay, az, _) = transpose4(sa0.dp4, sa1.dp4, sa2.dp4, sa3.dp4);
        let (bx, by, bz, _) = transpose4(sb0.dp4, sb1.dp4, sb2.dp4, sb3.dp4);
        place_bundle_from_pose(
            bundle,
            &dq_a,
            &dq_b,
            &V3W::new(ax, ay, az),
            &V3W::new(bx, by, bz),
            &mut out,
        );
        bundle.end_row = out.rows.len() as i32;
    }
}

pub fn place_joints_atomic(
    ws: &mut JointWorkspace,
    states: &[AtomicBodyState],
    h: f32,
    soft: ContactSoftness,
) {
    ws.joint_rows.clear();
    ws.joint_row_extras.clear();
    ws.joint_rows.reserve(ws.joint_bundles.len() * 6);
    let mut out = JointRows {
        rows: &mut ws.joint_rows,
        extras: &mut ws.joint_row_extras,
        store_extra: false,
        soft,
        h,
    };
    for bundle in ws.joint_bundles.iter_mut() {
        bundle.first_row = out.rows.len() as i32;
        bundle.first_extra = out.extras.len() as i32;
        out.store_extra = !bundle.is_plain();
        let a = bundle.a;
        let b = bundle.b;
        let sa0 = &states[a[0] as usize];
        let sa1 = &states[a[1] as usize];
        let sa2 = &states[a[2] as usize];
        let sa3 = &states[a[3] as usize];
        let sb0 = &states[b[0] as usize];
        let sb1 = &states[b[1] as usize];
        let sb2 = &states[b[2] as usize];
        let sb3 = &states[b[3] as usize];
        let dq_a = QuatW::from_rows(transpose4(
            sa0.dq.load(),
            sa1.dq.load(),
            sa2.dq.load(),
            sa3.dq.load(),
        ));
        let dq_b = QuatW::from_rows(transpose4(
            sb0.dq.load(),
            sb1.dq.load(),
            sb2.dq.load(),
            sb3.dq.load(),
        ));
        let (ax, ay, az, _) = transpose4(
            sa0.dp4.load(),
            sa1.dp4.load(),
            sa2.dp4.load(),
            sa3.dp4.load(),
        );
        let (bx, by, bz, _) = transpose4(
            sb0.dp4.load(),
            sb1.dp4.load(),
            sb2.dp4.load(),
            sb3.dp4.load(),
        );
        place_bundle_from_pose(
            bundle,
            &dq_a,
            &dq_b,
            &V3W::new(ax, ay, az),
            &V3W::new(bx, by, bz),
            &mut out,
        );
        bundle.end_row = out.rows.len() as i32;
    }
}

#[cold]
#[inline(never)]
fn bundle_warm_pl_other(bundle: &JointBundle, impulses: &[F4]) -> (V3W, V3W) {
    let axis = bundle.axis;
    let u1 = bundle.u1;
    let u2 = bundle.u2;
    let linear = V3W::new(impulses[0], impulses[1], impulses[2]);
    let angular = V3W::new(impulses[3], impulses[4], impulses[5]);
    let axial = impulses[JointSlot::AXIAL];
    let lower = impulses[JointSlot::LOWER];
    let upper = impulses[JointSlot::UPPER];
    let spring = impulses[JointSlot::SPRING];
    let mut p = linear;
    let mut l = V3W::ZERO;
    match bundle.joint_type {
        JointType::Fixed => {
            l = angular;
        }
        JointType::Distance => {
            p = (linear.x + lower - upper + spring) * axis;
        }
        JointType::Slider => {
            p = linear.x * u1 + linear.y * u2 + (axial + lower - upper + spring) * axis;
            l = angular;
        }
        JointType::Wheel => {
            p = linear.x * u1 + linear.y * u2 + (lower - upper + spring) * axis;
            l = angular.x * u1 + angular.y * u2 + axial * axis;
        }
        JointType::Ball | JointType::Hinge | JointType::Gear | JointType::Pulley => {}
    }
    (p, l)
}

#[inline(never)]
fn bundle_warm_pushes(bundle: &JointBundle, impulses: &[F4], out: &mut [V3W; 4]) {
    let (p, l) = match bundle.joint_type {
        JointType::Ball => (V3W::new(impulses[0], impulses[1], impulses[2]), V3W::ZERO),
        JointType::Hinge => {
            let p = V3W::new(impulses[0], impulses[1], impulses[2]);
            let l = if bundle.is_plain() {
                impulses[3] * bundle.u1 + impulses[4] * bundle.u2
            } else {
                impulses[3] * bundle.u1
                    + impulses[4] * bundle.u2
                    + (impulses[JointSlot::AXIAL] + impulses[JointSlot::LOWER]
                        - impulses[JointSlot::UPPER]
                        + impulses[JointSlot::SPRING])
                        * bundle.axis
            };
            (p, l)
        }
        _ => bundle_warm_pl_other(bundle, impulses),
    };
    out[0] = -bundle.m_a * p;
    out[1] = bundle.i_a * -(bundle.arm_a.cross(p) + l);
    out[2] = bundle.m_b * p;
    out[3] = bundle.i_b * (bundle.arm_b.cross(p) + l);
}

#[cold]
#[inline(never)]
fn push_velocities_partial(
    states: &mut [BodyState],
    bodies: [i32; 4],
    mask: u32,
    linear: &V3W,
    angular: &V3W,
) {
    let (v0, v1, v2, v3) = transpose4(linear.x, linear.y, linear.z, F4::ZERO);
    let (w0, w1, w2, w3) = transpose4(angular.x, angular.y, angular.z, F4::ZERO);
    if (mask & 1) != 0 {
        let s = &mut states[bodies[0] as usize];
        s.v4 += v0;
        s.w4 += w0;
    }
    if (mask & 2) != 0 {
        let s = &mut states[bodies[1] as usize];
        s.v4 += v1;
        s.w4 += w1;
    }
    if (mask & 4) != 0 {
        let s = &mut states[bodies[2] as usize];
        s.v4 += v2;
        s.w4 += w2;
    }
    if (mask & 8) != 0 {
        let s = &mut states[bodies[3] as usize];
        s.v4 += v3;
        s.w4 += w3;
    }
}

#[inline(always)]
fn push_velocities(
    states: &mut [BodyState],
    bodies: [i32; 4],
    mask: u32,
    linear: V3W,
    angular: V3W,
) {
    if mask == 0 {
        return;
    }
    if mask == 15 {
        let (v0, v1, v2, v3) = transpose4(linear.x, linear.y, linear.z, F4::ZERO);
        let (w0, w1, w2, w3) = transpose4(angular.x, angular.y, angular.z, F4::ZERO);
        let s = &mut states[bodies[0] as usize];
        s.v4 += v0;
        s.w4 += w0;
        let s = &mut states[bodies[1] as usize];
        s.v4 += v1;
        s.w4 += w1;
        let s = &mut states[bodies[2] as usize];
        s.v4 += v2;
        s.w4 += w2;
        let s = &mut states[bodies[3] as usize];
        s.v4 += v3;
        s.w4 += w3;
    } else {
        push_velocities_partial(states, bodies, mask, &linear, &angular);
    }
}

#[cold]
#[inline(never)]
fn push_velocities_atomic_partial(
    states: &[AtomicBodyState],
    bodies: [i32; 4],
    mask: u32,
    linear: &V3W,
    angular: &V3W,
) {
    let (v0, v1, v2, v3) = transpose4(linear.x, linear.y, linear.z, F4::ZERO);
    let (w0, w1, w2, w3) = transpose4(angular.x, angular.y, angular.z, F4::ZERO);
    if (mask & 1) != 0 {
        let s = &states[bodies[0] as usize];
        s.v4.store(s.v4.load() + v0);
        s.w4.store(s.w4.load() + w0);
    }
    if (mask & 2) != 0 {
        let s = &states[bodies[1] as usize];
        s.v4.store(s.v4.load() + v1);
        s.w4.store(s.w4.load() + w1);
    }
    if (mask & 4) != 0 {
        let s = &states[bodies[2] as usize];
        s.v4.store(s.v4.load() + v2);
        s.w4.store(s.w4.load() + w2);
    }
    if (mask & 8) != 0 {
        let s = &states[bodies[3] as usize];
        s.v4.store(s.v4.load() + v3);
        s.w4.store(s.w4.load() + w3);
    }
}

#[inline(always)]
fn push_velocities_atomic(
    states: &[AtomicBodyState],
    bodies: [i32; 4],
    mask: u32,
    linear: V3W,
    angular: V3W,
) {
    if mask == 0 {
        return;
    }
    if mask == 15 {
        let (v0, v1, v2, v3) = transpose4(linear.x, linear.y, linear.z, F4::ZERO);
        let (w0, w1, w2, w3) = transpose4(angular.x, angular.y, angular.z, F4::ZERO);
        let s = &states[bodies[0] as usize];
        s.v4.store(s.v4.load() + v0);
        s.w4.store(s.w4.load() + w0);
        let s = &states[bodies[1] as usize];
        s.v4.store(s.v4.load() + v1);
        s.w4.store(s.w4.load() + w1);
        let s = &states[bodies[2] as usize];
        s.v4.store(s.v4.load() + v2);
        s.w4.store(s.w4.load() + w2);
        let s = &states[bodies[3] as usize];
        s.v4.store(s.v4.load() + v3);
        s.w4.store(s.w4.load() + w3);
    } else {
        push_velocities_atomic_partial(states, bodies, mask, &linear, &angular);
    }
}

pub fn warm_start_joints(ws: &mut JointWorkspace, states: &mut [BodyState]) {
    let mut pushes = [V3W::ZERO; 4];
    for (bundle, impulses) in ws
        .joint_bundles
        .iter()
        .zip(ws.wide_impulses.chunks_exact(JointSlot::COUNT))
    {
        bundle_warm_pushes(bundle, impulses, &mut pushes);
        push_velocities(states, bundle.a, bundle.write_a, pushes[0], pushes[1]);
        push_velocities(states, bundle.b, bundle.write_b, pushes[2], pushes[3]);
    }
}

pub fn warm_start_joints_atomic(ws: &mut JointWorkspace, states: &[AtomicBodyState]) {
    let mut pushes = [V3W::ZERO; 4];
    for (bundle, impulses) in ws
        .joint_bundles
        .iter()
        .zip(ws.wide_impulses.chunks_exact(JointSlot::COUNT))
    {
        bundle_warm_pushes(bundle, impulses, &mut pushes);
        push_velocities_atomic(states, bundle.a, bundle.write_a, pushes[0], pushes[1]);
        push_velocities_atomic(states, bundle.b, bundle.write_b, pushes[2], pushes[3]);
    }
}

#[cold]
#[inline(never)]
fn solve_bundle_rows_general<const USE_BIAS: bool>(
    bundle: &JointBundle,
    rows: &[JointRow],
    extras: &[JointRowExtra],
    impulses: &mut [F4],
    vel_a: &mut crate::solver::VelW,
    vel_b: &mut crate::solver::VelW,
) {
    let m_a = bundle.m_a;
    let m_b = bundle.m_b;
    let mut avx = vel_a.vx;
    let mut avy = vel_a.vy;
    let mut avz = vel_a.vz;
    let mut awx = vel_a.wx;
    let mut awy = vel_a.wy;
    let mut awz = vel_a.wz;
    let mut bvx = vel_b.vx;
    let mut bvy = vel_b.vy;
    let mut bvz = vel_b.vz;
    let mut bwx = vel_b.wx;
    let mut bwy = vel_b.wy;
    let mut bwz = vel_b.wz;
    let first = bundle.first_row as usize;
    let end = bundle.end_row as usize;
    let extra_start = bundle.first_extra as usize;
    let row_slice = &rows[first..end];
    let extra_slice = &extras[extra_start..extra_start + row_slice.len()];
    for (row, extra) in row_slice.iter().zip(extra_slice.iter()) {
        let line = row.line;
        let angular_a = row.angular_a;
        let angular_b = row.angular_b;
        let vx = bvx - avx;
        let vy = bvy - avy;
        let vz = bvz - avz;
        let plane = line.x * vx + line.y * vy;
        let along = plane + line.z * vz;
        let turn_b = angular_b.x * bwx + angular_b.y * bwy + angular_b.z * bwz;
        let turn_a = angular_a.x * awx + angular_a.y * awy + angular_a.z * awz;
        let slot = row.slot as usize;
        let old = impulses[slot];
        let speed = along + turn_b - turn_a;
        let lambda = if USE_BIAS {
            let error = speed - extra.target + row.biased.bias;
            row.biased.gain * error - row.biased.decay * old
        } else {
            let error = speed - extra.target + extra.relaxed_bias;
            row.relaxed_gain * error - extra.relaxed_decay * old
        };
        let next = (old + lambda).max(extra.lower).min(extra.upper);
        let applied = next - old;
        impulses[slot] = next;
        let push_a = m_a * applied;
        let push_b = m_b * applied;
        avx -= push_a * line.x;
        avy -= push_a * line.y;
        avz -= push_a * line.z;
        bvx += push_b * line.x;
        bvy += push_b * line.y;
        bvz += push_b * line.z;
        let response_a = row.response_a;
        let response_b = row.response_b;
        awx -= applied * response_a.x;
        awy -= applied * response_a.y;
        awz -= applied * response_a.z;
        bwx += applied * response_b.x;
        bwy += applied * response_b.y;
        bwz += applied * response_b.z;
    }
    vel_a.vx = avx;
    vel_a.vy = avy;
    vel_a.vz = avz;
    vel_a.wx = awx;
    vel_a.wy = awy;
    vel_a.wz = awz;
    vel_b.vx = bvx;
    vel_b.vy = bvy;
    vel_b.vz = bvz;
    vel_b.wx = bwx;
    vel_b.wy = bwy;
    vel_b.wz = bwz;
}

#[inline(always)]
fn solve_angular_row<const USE_BIAS: bool>(
    row: &JointRow,
    imp: &mut F4,
    awx: &mut F4,
    awy: &mut F4,
    awz: &mut F4,
    bwx: &mut F4,
    bwy: &mut F4,
    bwz: &mut F4,
) {
    let ang = row.angular_a;
    let turn_b = ang.x * *bwx + ang.y * *bwy + ang.z * *bwz;
    let turn_a = ang.x * *awx + ang.y * *awy + ang.z * *awz;
    let old = *imp;
    let speed = turn_b - turn_a;
    let lambda = if USE_BIAS {
        let error = speed + row.biased.bias;
        row.biased.gain * error - row.biased.decay * old
    } else {
        row.relaxed_gain * speed
    };
    let next = old + lambda;
    let applied = next - old;
    *imp = next;
    let ra = row.response_a;
    *awx -= applied * ra.x;
    *awy -= applied * ra.y;
    *awz -= applied * ra.z;
    let rb = row.response_b;
    *bwx += applied * rb.x;
    *bwy += applied * rb.y;
    *bwz += applied * rb.z;
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn solve_point_axis_row<const USE_BIAS: bool, const AXIS: u8>(
    row: &JointRow,
    imp: &mut F4,
    m_a: F4,
    m_b: F4,
    av: &mut F4,
    bv: &mut F4,
    awx: &mut F4,
    awy: &mut F4,
    awz: &mut F4,
    bwx: &mut F4,
    bwy: &mut F4,
    bwz: &mut F4,
) {
    let along = *bv - *av;
    let ab = row.angular_b;
    let aa = row.angular_a;
    let (turn_b, turn_a) = match AXIS {
        0 => (
            ab.y * *bwy + ab.z * *bwz,
            aa.y * *awy + aa.z * *awz,
        ),
        1 => (
            ab.x * *bwx + ab.z * *bwz,
            aa.x * *awx + aa.z * *awz,
        ),
        _ => (
            ab.x * *bwx + ab.y * *bwy,
            aa.x * *awx + aa.y * *awy,
        ),
    };
    let old = *imp;
    let speed = along + turn_b - turn_a;
    let lambda = if USE_BIAS {
        let error = speed + row.biased.bias;
        row.biased.gain * error - row.biased.decay * old
    } else {
        row.relaxed_gain * speed
    };
    let next = old + lambda;
    let applied = next - old;
    *imp = next;
    *av -= m_a * applied;
    *bv += m_b * applied;
    let ra = row.response_a;
    *awx -= applied * ra.x;
    *awy -= applied * ra.y;
    *awz -= applied * ra.z;
    let rb = row.response_b;
    *bwx += applied * rb.x;
    *bwy += applied * rb.y;
    *bwz += applied * rb.z;
}

#[inline(never)]
fn solve_bundle_rows<const USE_BIAS: bool>(
    bundle: &JointBundle,
    rows: &[JointRow],
    extras: &[JointRowExtra],
    impulses: &mut [F4],
    vel_a: &mut crate::solver::VelW,
    vel_b: &mut crate::solver::VelW,
) {
    if !bundle.is_plain() {
        solve_bundle_rows_general::<USE_BIAS>(bundle, rows, extras, impulses, vel_a, vel_b);
        return;
    }
    let m_a = bundle.m_a;
    let m_b = bundle.m_b;
    let mut avx = vel_a.vx;
    let mut avy = vel_a.vy;
    let mut avz = vel_a.vz;
    let mut awx = vel_a.wx;
    let mut awy = vel_a.wy;
    let mut awz = vel_a.wz;
    let mut bvx = vel_b.vx;
    let mut bvy = vel_b.vy;
    let mut bvz = vel_b.vz;
    let mut bwx = vel_b.wx;
    let mut bwy = vel_b.wy;
    let mut bwz = vel_b.wz;
    let row_slice = &rows[(bundle.first_row as usize)..(bundle.end_row as usize)];
    match bundle.joint_type {
        JointType::Ball => {
            if let [r0, r1, r2] = row_slice {
                solve_point_axis_row::<USE_BIAS, 0>(
                    r0, &mut impulses[0], m_a, m_b, &mut avx, &mut bvx, &mut awx, &mut awy,
                    &mut awz, &mut bwx, &mut bwy, &mut bwz,
                );
                solve_point_axis_row::<USE_BIAS, 1>(
                    r1, &mut impulses[1], m_a, m_b, &mut avy, &mut bvy, &mut awx, &mut awy,
                    &mut awz, &mut bwx, &mut bwy, &mut bwz,
                );
                solve_point_axis_row::<USE_BIAS, 2>(
                    r2, &mut impulses[2], m_a, m_b, &mut avz, &mut bvz, &mut awx, &mut awy,
                    &mut awz, &mut bwx, &mut bwy, &mut bwz,
                );
            }
        }
        JointType::Hinge => {
            if let [ra0, ra1, r0, r1, r2] = row_slice {
                solve_angular_row::<USE_BIAS>(
                    ra0, &mut impulses[3], &mut awx, &mut awy, &mut awz, &mut bwx, &mut bwy,
                    &mut bwz,
                );
                solve_angular_row::<USE_BIAS>(
                    ra1, &mut impulses[4], &mut awx, &mut awy, &mut awz, &mut bwx, &mut bwy,
                    &mut bwz,
                );
                solve_point_axis_row::<USE_BIAS, 0>(
                    r0, &mut impulses[0], m_a, m_b, &mut avx, &mut bvx, &mut awx, &mut awy,
                    &mut awz, &mut bwx, &mut bwy, &mut bwz,
                );
                solve_point_axis_row::<USE_BIAS, 1>(
                    r1, &mut impulses[1], m_a, m_b, &mut avy, &mut bvy, &mut awx, &mut awy,
                    &mut awz, &mut bwx, &mut bwy, &mut bwz,
                );
                solve_point_axis_row::<USE_BIAS, 2>(
                    r2, &mut impulses[2], m_a, m_b, &mut avz, &mut bvz, &mut awx, &mut awy,
                    &mut awz, &mut bwx, &mut bwy, &mut bwz,
                );
            }
        }
        _ => {
            for row in row_slice {
                let line = row.line;
                let vx = bvx - avx;
                let vy = bvy - avy;
                let vz = bvz - avz;
                let along = (line.x * vx + line.y * vy) + line.z * vz;
                let angular_b = row.angular_b;
                let turn_b = angular_b.x * bwx + angular_b.y * bwy + angular_b.z * bwz;
                let angular_a = row.angular_a;
                let turn_a = angular_a.x * awx + angular_a.y * awy + angular_a.z * awz;
                let slot = row.slot as usize;
                let old = impulses[slot];
                let speed = along + turn_b - turn_a;
                let lambda = if USE_BIAS {
                    let error = speed + row.biased.bias;
                    row.biased.gain * error - row.biased.decay * old
                } else {
                    row.relaxed_gain * speed
                };
                let next = old + lambda;
                let applied = next - old;
                impulses[slot] = next;
                let push_a = m_a * applied;
                let push_b = m_b * applied;
                avx -= push_a * line.x;
                avy -= push_a * line.y;
                avz -= push_a * line.z;
                bvx += push_b * line.x;
                bvy += push_b * line.y;
                bvz += push_b * line.z;
                let response_a = row.response_a;
                awx -= applied * response_a.x;
                awy -= applied * response_a.y;
                awz -= applied * response_a.z;
                let response_b = row.response_b;
                bwx += applied * response_b.x;
                bwy += applied * response_b.y;
                bwz += applied * response_b.z;
            }
        }
    }
    vel_a.vx = avx;
    vel_a.vy = avy;
    vel_a.vz = avz;
    vel_a.wx = awx;
    vel_a.wy = awy;
    vel_a.wz = awz;
    vel_b.vx = bvx;
    vel_b.vy = bvy;
    vel_b.vz = bvz;
    vel_b.wx = bwx;
    vel_b.wy = bwy;
    vel_b.wz = bwz;
}

#[inline(never)]
fn solve_joints_inner<const USE_BIAS: bool>(ws: &mut JointWorkspace, states: &mut [BodyState]) {
    let rows = &ws.joint_rows;
    let extras = &ws.joint_row_extras;
    for (bundle, bundle_impulses) in ws
        .joint_bundles
        .iter()
        .zip(ws.wide_impulses.chunks_exact_mut(JointSlot::COUNT))
    {
        let mut vel_a = gather_velocities(states, bundle.a);
        let mut vel_b = gather_velocities(states, bundle.b);
        solve_bundle_rows::<USE_BIAS>(
            bundle,
            rows,
            extras,
            bundle_impulses,
            &mut vel_a,
            &mut vel_b,
        );
        scatter_velocities(states, bundle.a, bundle.write_a, vel_a);
        scatter_velocities(states, bundle.b, bundle.write_b, vel_b);
    }
}

#[inline(never)]
fn solve_joints_atomic_inner<const USE_BIAS: bool>(
    ws: &mut JointWorkspace,
    states: &[AtomicBodyState],
) {
    let rows = &ws.joint_rows;
    let extras = &ws.joint_row_extras;
    for (bundle, bundle_impulses) in ws
        .joint_bundles
        .iter()
        .zip(ws.wide_impulses.chunks_exact_mut(JointSlot::COUNT))
    {
        let mut vel_a = gather_velocities_atomic(states, bundle.a);
        let mut vel_b = gather_velocities_atomic(states, bundle.b);
        solve_bundle_rows::<USE_BIAS>(
            bundle,
            rows,
            extras,
            bundle_impulses,
            &mut vel_a,
            &mut vel_b,
        );
        scatter_velocities_atomic(states, bundle.a, bundle.write_a, vel_a);
        scatter_velocities_atomic(states, bundle.b, bundle.write_b, vel_b);
    }
}

pub fn solve_joints(ws: &mut JointWorkspace, states: &mut [BodyState], use_bias: bool) {
    if use_bias {
        solve_joints_inner::<true>(ws, states);
    } else {
        solve_joints_inner::<false>(ws, states);
    }
}

pub fn solve_joints_atomic(ws: &mut JointWorkspace, states: &[AtomicBodyState], use_bias: bool) {
    if use_bias {
        solve_joints_atomic_inner::<true>(ws, states);
    } else {
        solve_joints_atomic_inner::<false>(ws, states);
    }
}

pub fn store_joints(ws: &mut JointWorkspace) {
    for (bundle, wide) in ws
        .joint_bundles
        .iter()
        .zip(ws.wide_impulses.chunks_exact(JointSlot::COUNT))
    {
        for lane in 0..(bundle.lanes as usize) {
            let base = (bundle.joint[lane] as usize) * JointSlot::COUNT;
            let dst = &mut ws.joint_impulses[base..base + JointSlot::COUNT];
            for slot in 0..JointSlot::COUNT {
                dst[slot] = wide[slot].0[lane];
            }
        }
    }
}

#[inline(always)]
pub fn joint_impulse_magnitude(ws: &JointWorkspace, id: usize) -> f32 {
    let first = id * JointSlot::COUNT;
    if first + JointSlot::COUNT > ws.joint_impulses.len() {
        return 0.0;
    }
    let imp = &ws.joint_impulses;
    let linear = V3::new(imp[first], imp[first + 1], imp[first + 2]).len();
    let angular = V3::new(imp[first + 3], imp[first + 4], imp[first + 5]).len();
    let axial = imp[first + JointSlot::AXIAL].abs();
    let lower = imp[first + JointSlot::LOWER].abs();
    let upper = imp[first + JointSlot::UPPER].abs();
    let spring = imp[first + JointSlot::SPRING].abs();
    linear
        .max(angular)
        .max(axial)
        .max(lower)
        .max(upper)
        .max(spring)
}
