use crate::coloring::ColoringContact;
use crate::islands::{BodyFlags, IslandContact, IslandJoint, IslandSim, IslandState};
use crate::limits::Limits;
use crate::math::{Aabb, F4, M3, Quat, Transform, V3, rotate};
use crate::shapes::ShapeKind;
use crate::admission::{MAX_WORKERS, valid_f32, valid_v3};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum BodyType {
    #[default]
    Static = 0,
    Kinematic = 1,
    Dynamic = 2,
}

impl BodyType {
    #[inline(always)]
    pub const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Kinematic,
            2 => Self::Dynamic,
            _ => Self::Static,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyDef {
    pub body_type: BodyType,
    pub position: V3,
    pub rotation: Quat,
    pub linear_velocity: V3,
    pub angular_velocity: V3,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub gravity_scale: f32,
    pub bullet: bool,
    pub fixed_rotation: bool,
    pub awake: bool,
    pub sleep_enabled: bool,
    pub user_data: i32,
}

impl Default for BodyDef {
    fn default() -> Self {
        Self::new(BodyType::Dynamic, V3::ZERO, Quat::IDENTITY)
    }
}

impl BodyDef {
    pub const fn new(body_type: BodyType, position: V3, rotation: Quat) -> Self {
        Self {
            body_type,
            position,
            rotation,
            linear_velocity: V3::ZERO,
            angular_velocity: V3::ZERO,
            linear_damping: 0.0,
            angular_damping: 0.05,
            gravity_scale: 1.0,
            bullet: false,
            fixed_rotation: false,
            awake: true,
            sleep_enabled: true,
            user_data: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeDef {
    pub density: f32,
    pub friction: f32,
    pub restitution: f32,
    pub is_sensor: bool,
    pub enable_events: bool,
    pub category: u32,
    pub mask: u32,
    pub position: V3,
    pub rotation: Quat,
    pub user_data: i32,
}

impl Default for ShapeDef {
    fn default() -> Self {
        Self::new(1.0, 0.6, 0.0, false, false)
    }
}

impl ShapeDef {
    pub const fn new(
        density: f32,
        friction: f32,
        restitution: f32,
        is_sensor: bool,
        enable_events: bool,
    ) -> Self {
        Self {
            density,
            friction,
            restitution,
            is_sensor,
            enable_events,
            category: 1,
            mask: u32::MAX,
            position: V3::ZERO,
            rotation: Quat::IDENTITY,
            user_data: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactEvent {
    pub shape_a: i32,
    pub shape_b: i32,
    pub body_a: i32,
    pub body_b: i32,
    pub point: V3,
    pub normal: V3,
    pub speed: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RayHit {
    pub shape: i32,
    pub body: i32,
    pub point: V3,
    pub normal: V3,
    pub fraction: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShapeCastHit {
    pub shape: i32,
    pub body: i32,
    pub point: V3,
    pub normal: V3,
    pub fraction: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum QueryShape {
    Sphere { radius: f32 },
    Box { half_extents: V3 },
    Capsule { half_height: f32, radius: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldDef {
    pub gravity: V3,
    pub contact_hertz: f32,
    pub contact_damping_ratio: f32,
    pub joint_hertz: f32,
    pub joint_damping_ratio: f32,
    pub contact_push_max_velocity: f32,
    pub restitution_threshold: f32,
    pub max_linear_speed: f32,
    pub sleep_threshold: f32,
    pub time_to_sleep: f32,
    pub enable_sleep: bool,
    pub enable_continuous: bool,
    pub workers: usize,
    pub parallel_solve_bundles: usize,
    pub limits: Limits,
}

impl Default for WorldDef {
    fn default() -> Self {
        Self::new(V3::new(0.0, -9.81, 0.0))
    }
}

impl WorldDef {
    pub const fn new(gravity: V3) -> Self {
        Self {
            gravity,
            contact_hertz: 30.0,
            contact_damping_ratio: 10.0,
            joint_hertz: 60.0,
            joint_damping_ratio: 5.0,
            contact_push_max_velocity: 3.0,
            restitution_threshold: 1.0,
            max_linear_speed: 400.0,
            sleep_threshold: 0.05,
            time_to_sleep: 0.5,
            enable_sleep: true,
            enable_continuous: true,
            workers: 4,
            parallel_solve_bundles: 512,
            limits: Limits::APP,
        }
    }

    pub fn validated(self) -> Self {
        let base = Self::default();
        let mut d = self;
        let number = |value: f32, fallback: f32, lo: f32, hi: f32| -> f32 {
            if valid_f32(value) {
                value.max(lo).min(hi)
            } else {
                fallback
            }
        };
        if !valid_v3(d.gravity) {
            d.gravity = base.gravity;
        }
        d.contact_hertz = number(d.contact_hertz, base.contact_hertz, 0.0, 1000.0);
        d.contact_damping_ratio =
            number(d.contact_damping_ratio, base.contact_damping_ratio, 0.0, 1000.0);
        d.joint_hertz = number(d.joint_hertz, base.joint_hertz, 0.0, 1000.0);
        d.joint_damping_ratio = number(d.joint_damping_ratio, base.joint_damping_ratio, 0.0, 1000.0);
        d.contact_push_max_velocity = number(
            d.contact_push_max_velocity,
            base.contact_push_max_velocity,
            0.0,
            1e6,
        );
        d.restitution_threshold =
            number(d.restitution_threshold, base.restitution_threshold, 0.0, 1e6);
        d.max_linear_speed = number(d.max_linear_speed, base.max_linear_speed, 0.0, 1e6);
        d.sleep_threshold = number(d.sleep_threshold, base.sleep_threshold, 0.0, 1e6);
        d.time_to_sleep = number(d.time_to_sleep, base.time_to_sleep, 0.0, 1e6);
        d.workers = d.workers.clamp(1, MAX_WORKERS);
        d.parallel_solve_bundles = d.parallel_solve_bundles.max(1);
        d.limits = d.limits.validated();
        d
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Profile {
    pub pairs: f64,
    pub collide: f64,
    pub solve: f64,
    pub finalize: f64,
    pub continuous: f64,
    pub sleep: f64,
    pub total: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C, align(64))]
pub struct BodyState {
    pub v4: F4,
    pub w4: F4,
    pub dp4: F4,
    pub dq: F4,
}

impl Default for BodyState {
    #[inline(always)]
    fn default() -> Self {
        Self {
            v4: F4::new(0.0, 0.0, 0.0, 1.0),
            w4: F4::ZERO,
            dp4: F4::ZERO,
            dq: F4::new(0.0, 0.0, 0.0, 1.0),
        }
    }
}

impl BodyState {
    #[inline(always)]
    pub fn v(&self) -> V3 {
        self.v4.xyz()
    }

    #[inline(always)]
    pub fn set_v(&mut self, v: V3) {
        self.v4 = F4::from_v3(v, self.v4.0[3]);
    }

    #[inline(always)]
    pub fn w(&self) -> V3 {
        self.w4.xyz()
    }

    #[inline(always)]
    pub fn set_w(&mut self, w: V3) {
        self.w4 = F4::from_v3(w, 0.0);
    }

    #[inline(always)]
    pub fn dp(&self) -> V3 {
        self.dp4.xyz()
    }

    #[inline(always)]
    pub fn set_dp(&mut self, dp: V3) {
        self.dp4 = F4::from_v3(dp, 0.0);
    }

    #[inline(always)]
    pub fn dq_quat(&self) -> Quat {
        Quat::from_f4(self.dq)
    }

    #[inline(always)]
    pub fn set_dq_quat(&mut self, q: Quat) {
        self.dq = q.to_f4();
    }

    #[inline(always)]
    pub fn flags(&self) -> u32 {
        self.v4.0[3].to_bits() & 0x7F_FFFF
    }

    #[inline(always)]
    pub fn set_flags(&mut self, flags: u32) {
        self.v4.0[3] = f32::from_bits(0x3F80_0000 | (flags & 0x7F_FFFF));
    }

    #[inline(always)]
    pub fn is_moving(&self) -> bool {
        self.v().len_sq() > 0.0 || self.w().len_sq() > 0.0
    }

    #[inline(always)]
    pub fn stop(&mut self) {
        let f = self.flags() & !BodyFlags::AWAKE;
        self.set_flags(f);
        self.set_v(V3::ZERO);
        self.set_w(V3::ZERO);
    }
}

impl IslandState for BodyState {
    #[inline(always)]
    fn flags(&self) -> u32 {
        BodyState::flags(self)
    }

    #[inline(always)]
    fn set_flags(&mut self, flags: u32) {
        BodyState::set_flags(self, flags);
    }

    #[inline(always)]
    fn is_moving(&self) -> bool {
        BodyState::is_moving(self)
    }

    #[inline(always)]
    fn stop(&mut self) {
        BodyState::stop(self);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodySim {
    pub c: V3,
    pub q: Quat,
    pub c0: V3,
    pub q0: Quat,
    pub local_center: V3,
    pub force: V3,
    pub torque: V3,
    pub inv_inertia_local: M3,
    pub inv_inertia_world: M3,
    pub mass: f32,
    pub inv_mass: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub gravity_scale: f32,
    pub sleep_time: f32,
    pub min_extent: f32,
    pub max_extent: f32,
    pub body_type: BodyType,
    pub first_shape: i32,
    pub first_joint: i32,
    pub user_data: i32,
    pub generation: u32,
}

impl Default for BodySim {
    fn default() -> Self {
        Self {
            c: V3::ZERO,
            q: Quat::IDENTITY,
            c0: V3::ZERO,
            q0: Quat::IDENTITY,
            local_center: V3::ZERO,
            force: V3::ZERO,
            torque: V3::ZERO,
            inv_inertia_local: M3::ZERO,
            inv_inertia_world: M3::ZERO,
            mass: 0.0,
            inv_mass: 0.0,
            linear_damping: 0.0,
            angular_damping: 0.0,
            gravity_scale: 1.0,
            sleep_time: 0.0,
            min_extent: 0.0,
            max_extent: 0.0,
            body_type: BodyType::Static,
            first_shape: -1,
            first_joint: -1,
            user_data: 0,
            generation: 0,
        }
    }
}

impl BodySim {
    #[inline(always)]
    pub fn is_static(&self) -> bool {
        self.body_type == BodyType::Static
    }

    #[inline(always)]
    pub fn is_kinematic(&self) -> bool {
        self.body_type == BodyType::Kinematic
    }

    #[inline(always)]
    pub fn is_dynamic(&self) -> bool {
        self.body_type == BodyType::Dynamic
    }

    #[inline(always)]
    pub fn origin(&self) -> V3 {
        self.c - rotate(self.q, self.local_center)
    }

    #[inline(always)]
    pub fn transform(&self) -> Transform {
        Transform::new(self.origin(), self.q)
    }
}

impl IslandSim for BodySim {
    #[inline(always)]
    fn sleep_time(&self) -> f32 {
        self.sleep_time
    }

    #[inline(always)]
    fn set_sleep_time(&mut self, time: f32) {
        self.sleep_time = time;
    }
}

pub struct ShapeFlags;

impl ShapeFlags {
    pub const ALIVE: u8 = 1;
    pub const SENSOR: u8 = 2;
    pub const EVENTS: u8 = 4;
    pub const MOVED: u8 = 8;
}

pub struct ContactFlags;

impl ContactFlags {
    pub const TOUCHING: u8 = 1;
    pub const SENSOR: u8 = 2;
    pub const EVENTS: u8 = 4;
}

pub struct CollideResult;

impl CollideResult {
    pub const PROCESSED: u8 = 1;
    pub const DISJOINT: u8 = 2;
    pub const TOUCHING: u8 = 4;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeData {
    pub body: i32,
    pub next: i32,
    pub kind: ShapeKind,
    pub flags: u8,
    pub tree: u8,
    pub poly: i32,
    pub radius: f32,
    pub half_height: f32,
    pub local: Transform,
    pub density: f32,
    pub friction: f32,
    pub restitution: f32,
    pub category: u32,
    pub mask: u32,
    pub proxy: i32,
    pub fat: Aabb,
    pub world_transform: Transform,
    pub tight: Aabb,
    pub user_data: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ManifoldPoint {
    pub anchor_a: V3,
    pub anchor_b: V3,
    pub separation: f32,
    pub normal_impulse: f32,
    pub max_normal_impulse: f32,
    pub id: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Manifold {
    pub normal: V3,
    pub friction_impulse: V3,
    pub points: [ManifoldPoint; 4],
    pub twist_impulse: f32,
    pub count: i32,
}

impl Manifold {
    #[inline(always)]
    pub fn point(&self, i: usize) -> ManifoldPoint {
        self.points[i.min(3)]
    }

    #[inline(always)]
    pub fn set_point(&mut self, i: usize, p: ManifoldPoint) {
        self.points[i.min(3)] = p;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SatCache {
    pub feature: u8,
    pub index_a: i16,
    pub index_b: i16,
    pub flip: i8,
    pub pose: Transform,
}

impl SatCache {
    pub fn same_bits(&self, other: &Self) -> bool {
        let bits = |cache: &Self| {
            let (p, q) = (cache.pose.p, cache.pose.q);
            [p.x, p.y, p.z, q.x, q.y, q.z, q.w].map(f32::to_bits)
        };
        (self.feature, self.index_a, self.index_b, self.flip)
            == (other.feature, other.index_a, other.index_b, other.flip)
            && bits(self) == bits(other)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Contact {
    pub shape_a: i32,
    pub shape_b: i32,
    pub body_a: i32,
    pub body_b: i32,
    pub flags: u8,
    pub color: u8,
    pub friction: f32,
    pub restitution: f32,
    pub manifold: Manifold,
    pub sat: SatCache,
}

impl ColoringContact for Contact {
    #[inline(always)]
    fn body_a(&self) -> i32 {
        self.body_a
    }

    #[inline(always)]
    fn body_b(&self) -> i32 {
        self.body_b
    }

    #[inline(always)]
    fn flags(&self) -> u8 {
        self.flags
    }

    #[inline(always)]
    fn color(&self) -> u8 {
        self.color
    }

    #[inline(always)]
    fn set_color(&mut self, color: u8) {
        self.color = color;
    }
}

impl IslandContact for Contact {
    #[inline(always)]
    fn body_a(&self) -> i32 {
        self.body_a
    }

    #[inline(always)]
    fn body_b(&self) -> i32 {
        self.body_b
    }

    #[inline(always)]
    fn flags(&self) -> u8 {
        self.flags
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum JointType {
    #[default]
    Ball = 0,
    Hinge = 1,
    Fixed = 2,
    Slider = 3,
    Distance = 4,
    Wheel = 5,
    Gear = 6,
    Pulley = 7,
}

impl JointType {
    pub fn coupled(self) -> bool {
        matches!(self, Self::Gear | Self::Pulley)
    }

    #[inline(always)]
    pub const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Hinge,
            2 => Self::Fixed,
            3 => Self::Slider,
            4 => Self::Distance,
            5 => Self::Wheel,
            6 => Self::Gear,
            7 => Self::Pulley,
            _ => Self::Ball,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointDef {
    pub ratio: f32,
    pub joint_type: JointType,
    pub body_a: i32,
    pub body_b: i32,
    pub world_anchor: Option<V3>,
    pub world_anchor_b: Option<V3>,
    pub world_axis: Option<V3>,
    pub local_anchor_a: V3,
    pub local_anchor_b: V3,
    pub local_axis_a: V3,
    pub collide_connected: bool,
    pub enable_limit: bool,
    pub lower: f32,
    pub upper: f32,
    pub enable_motor: bool,
    pub motor_speed: f32,
    pub max_motor_force: f32,
    pub enable_spring: bool,
    pub hertz: f32,
    pub damping_ratio: f32,
    pub length: f32,
}

impl JointDef {
    pub const fn new(joint_type: JointType, body_a: i32, body_b: i32) -> Self {
        Self {
            joint_type,
            ratio: 1.,
            body_a,
            body_b,
            world_anchor: None,
            world_anchor_b: None,
            world_axis: None,
            local_anchor_a: V3::ZERO,
            local_anchor_b: V3::ZERO,
            local_axis_a: V3::new(0.0, 1.0, 0.0),
            collide_connected: false,
            enable_limit: false,
            lower: 0.0,
            upper: 0.0,
            enable_motor: false,
            motor_speed: 0.0,
            max_motor_force: 0.0,
            enable_spring: false,
            hertz: 0.0,
            damping_ratio: 0.0,
            length: -1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    pub joint_type: JointType,
    pub alive: bool,
    pub collide_connected: bool,
    pub body_a: i32,
    pub body_b: i32,
    pub next_a: i32,
    pub next_b: i32,
    pub local_a: V3,
    pub local_b: V3,
    pub local_axis_a: V3,
    pub local_axis_b: V3,
    pub ref_q: Quat,
    pub enable_limit: bool,
    pub lower: f32,
    pub upper: f32,
    pub motor_enabled: bool,
    pub motor_speed: f32,
    pub max_motor_force: f32,
    pub enable_spring: bool,
    pub hertz: f32,
    pub damping_ratio: f32,
    pub length: f32,
}

impl Joint {
    #[inline(always)]
    pub fn has_spring(&self) -> bool {
        self.enable_spring && self.hertz > 0.0
    }

    #[inline(always)]
    pub fn allows(&self, angle: f32) -> bool {
        let tolerance: f32 = 1e-4;
        !self.enable_limit || (self.lower - tolerance <= angle && angle <= self.upper + tolerance)
    }
}

impl IslandJoint for Joint {
    #[inline(always)]
    fn alive(&self) -> bool {
        self.alive && !self.joint_type.coupled()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParticleColliderInfo {
    pub pose: Transform,
    pub half: V3,
    pub radius: f32,
    pub category: u32,
    pub mask: u32,
    pub sensor: bool,
    pub body: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VelocityStep {
    pub linear: F4,
    pub angular: F4,
}
