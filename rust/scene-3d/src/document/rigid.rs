use super::*;
use crate::tree::rigid::constraints::Constraint;
use crate::tree::rigid::vehicle::{Suspension, VEHICLE_BIT, WheelSpec};
use crate::tree::rigid::{Form, Spec, character};
use loom_physics::math::{Quat, V3};
use loom_physics::world_types::{BodyDef, BodyType, ShapeDef};
use loom_physics::world_types::{JointDef, JointType};

#[derive(Default)]
pub(super) struct Layers(Vec<String>);

impl Layers {
    pub(super) fn configure(&mut self, r: Record<'_>) {
        if self.0.is_empty() {
            for value in r.list("layers").unwrap_or_default().iter().take(27) {
                if let Value::String(id) = value
                    && let Ok(name) = r.values.string(*id)
                {
                    self.0.push(name.to_owned());
                }
            }
        }
    }

    pub(super) fn bits(&mut self, values: Values<'_>, v: Value) -> Option<u32> {
        if let Some(n) = values.double(v).filter(|n| n.is_finite()) {
            return Some(n as u32);
        }
        let items = match v {
            Value::String(_) => std::slice::from_ref(&v),
            Value::List(r) => values.list(r).ok()?,
            _ => return None,
        };
        let mut mask = 0;
        for item in items.iter().take(64) {
            let Value::String(id) = item else { continue };
            let Ok(name) = values.string(*id) else {
                continue;
            };
            if let Some(i) = self.0.iter().position(|s| s == name) {
                mask |= 1 << i;
            } else if self.0.len() < 27 {
                mask |= 1 << self.0.len();
                self.0.push(name.to_owned());
            }
        }
        Some(mask)
    }

    pub(super) fn filters(&mut self, r: Record<'_>) -> (u32, u32) {
        let Some(body) = r.get("body") else {
            return (1, u32::MAX);
        };
        let b = Record::new(r.values, body);
        let number = |k, default| {
            b.get(k)
                .and_then(|v| b.values.double(v))
                .filter(|n| n.is_finite())
                .map_or(default, |n| n as u32)
        };
        let layer = b.get("layer").and_then(|v| self.bits(b.values, v));
        let mask = b
            .get("collidesWith")
            .and_then(|v| self.bits(b.values, v))
            .unwrap_or_else(|| number("mask", u32::MAX));
        let category = layer.unwrap_or_else(|| number("category", 1));
        if !b.boolean("collide", true) {
            return (0, 0);
        }
        if category != 0 && b.text("type") == Some("vehicle") {
            return (VEHICLE_BIT | layer.unwrap_or(0), mask);
        }
        (category, mask)
    }
}

impl Record<'_> {
    fn suspension(self, extent: f32) -> Suspension {
        Suspension {
            engine: self.float("engine", 12.).clamp(0., 1000.),
            brake: self.float("brake", 20.).clamp(0., 1000.),
            steer: self.float("steer", 30.).clamp(0., 80.) * loom_physics::math::SWIFT_FLOAT_PI / 180.,
            hertz: self.float("hertz", 4.).clamp(0.5, 30.),
            damping: self.float("damping", 0.5).clamp(0., 5.),
            travel: self
                .float("travel", 0.3)
                .clamp(0.01, extent),
            grip: self.float("grip", 1.2).clamp(0., 10.),
        }
    }

    fn character_settings(self) -> character::Settings {
        character::Settings {
            slope_cos: (self.float("slope", 45.).clamp(0., 89.) * PI / 180.).cos(),
            step: self.float("step", 0.3),
            jump: self.float("jump", 5.).clamp(0., 100.),
        }
    }

    fn capped_vector(self, name: &str, limit: f32) -> Option<V3> {
        let v = self.list(name).filter(|v| v.len() == 3)?;
        let n = |i: usize| {
            self.values
                .double(v[i])
                .filter(|n| n.is_finite())
                .map(|n| (n as f32).clamp(-limit, limit))
        };
        Some(V3::new(n(0)?, n(1)?, n(2)?))
    }
    pub(super) fn wheel(self) -> Option<WheelSpec> {
        let r = Record::new(self.values, self.get("body")?);
        if r.text("type") != Some("wheel") {
            return None;
        }
        Some(WheelSpec {
            name: r.text("vehicle")?.to_owned(),
            chassis: None,
            drive: r.boolean("drive", true),
            steer: r.get("steer").map(|_| r.boolean("steer", false)),
        })
    }

    pub(super) fn mesh_form(self) -> Option<Form> {
        if self.text("kind") != Some("mesh") {
            return None;
        }
        match self.text("shape") {
            Some("sphere") => Some(Form::Sphere),
            Some("cylinder") => Some(Form::Cylinder),
            _ => None,
        }
    }

    pub(super) fn rigid(self, node: Node, trust: Trust, filters: (u32, u32), contacts: bool) -> Option<Spec> {
        if !matches!(self.text("kind"), None | Some("group" | "mesh" | "voxels" | "model")) {
            return None;
        }
        let r = Record::new(self.values, self.get("body")?);
        let kind = r.text("type")?;
        let body_type = match kind {
            "static" | "sensor" => BodyType::Static,
            "kinematic" | "character" => BodyType::Kinematic,
            "dynamic" | "custom" | "breakable" | "vehicle" => BodyType::Dynamic,
            _ => return None,
        };
        let parse_form = |name: Option<&str>| match name {
            Some("sphere") => Form::Sphere,
            Some("capsule") => Form::Capsule,
            Some("cylinder") => Form::Cylinder,
            _ => Form::Box,
        };
        let character = (kind == "character").then(|| r.character_settings());
        let explicit_form = if character.is_some() { Some(Form::Capsule) } else { r.text("shape").map(|name| parse_form(Some(name))) };
        let form = explicit_form.unwrap_or_else(|| parse_form(self.text("shape")));
        let mut body = BodyDef::new(body_type, V3::ZERO, Quat::IDENTITY);
        body.linear_velocity =
            V3::from_array(r.vector("velocity", [0.; 3]).map(|v| v.clamp(-400., 400.)));
        body.angular_velocity = V3::from_array(
            r.vector("spin", [0.; 3])
                .map(|v| v.clamp(-36000., 36000.) * (PI / 180.)),
        );
        body.linear_damping = r.float("linearDamping", 0.).clamp(0., 100.);
        body.angular_damping = r.float("angularDamping", 0.05).clamp(0., 100.);
        body.gravity_scale = r.float("gravityScale", 1.).clamp(-100., 100.);
        body.bullet = r.boolean("bullet", false);
        body.fixed_rotation = character.is_some() || r.boolean("fixedRotation", false);
        let (density, friction, restitution) = match r.text("material") {
            Some("rubber") => (1.1, 0.85, 0.78),
            Some("ice") => (0.92, 0.025, 0.08),
            Some("wood") => (0.65, 0.55, 0.22),
            Some("metal") => (7.8, 0.35, 0.15),
            Some("jelly") => (1., 0.75, 0.05),
            _ => (1., 0.6, 0.),
        };
        let mut shape = ShapeDef::new(
            r.float("density", density).clamp(0.001, 1000.),
            r.float("friction", friction).clamp(0., 10.),
            r.float("restitution", restitution)
                .clamp(0., trust.body_limits().max_restitution),
            kind == "sensor" || r.boolean("sensor", false),
            r.boolean("events", contacts),
        );
        (shape.category, shape.mask) = filters;
        if character.is_some() && shape.category != 0 {
            shape.category = character::BIT | if r.get("layer").is_some() { shape.category } else { 0 };
        }
        let suspension = (kind == "vehicle").then(|| r.suspension(trust.body_limits().max_extent));
        Some(Spec {
            character,
            drag: body_type == BodyType::Dynamic && r.boolean("drag", false),
            suspension,
            mass: r
                .get("mass")
                .and_then(|v| r.values.double(v))
                .filter(|n| n.is_finite())
                .map(|n| n.clamp(0.001, 1e6) as f32),
            inertia: r.capped_vector("inertia", 1e6),
            body,
            shape,
            form,
            explicit_form,
            pose: node.pose,
            size: node.size,
        })
    }
}

impl Record<'_> {
    pub(super) fn constraints(self, trust: Trust) -> Vec<Constraint> {
        self.list("joints")
            .unwrap_or_default()
            .iter()
            .take(16)
            .filter_map(|&v| {
                if !matches!(v, Value::Record(_)) {
                    return None;
                }
                Record::new(self.values, v).constraint(trust.body_limits().max_extent)
            })
            .collect()
    }

    fn constraint(self, ext: f32) -> Option<Constraint> {
        let r = self;
        let kind = r.text("kind").unwrap_or("ball");
        let ty = match kind {
            "gear" | "pulley" => return None,
            "hinge" | "revolute" | "motor" => JointType::Hinge,
            "wheel" => JointType::Wheel,
            "fixed" | "weld" => JointType::Fixed,
            "slider" | "prismatic" => JointType::Slider,
            "distance" | "spring" | "rope" | "mouse" => JointType::Distance,
            _ => JointType::Ball,
        };
        let mut d = JointDef::new(ty, -1, -1);
        d.local_anchor_a = r.capped_vector("at", ext).unwrap_or_default();
        d.world_anchor_b = r.capped_vector("anchor", ext);
        let axis = r
            .capped_vector("axis", 1e6)
            .unwrap_or(if ty == JointType::Slider {
                V3::new(1., 0., 0.)
            } else {
                V3::new(0., 1., 0.)
            });
        if axis.len_sq() > 1e-12 {
            d.world_axis = Some(axis.normalize())
        }
        d.collide_connected = r.boolean("collide", false);
        let angular = ty == JointType::Hinge;
        let radians = loom_physics::math::SWIFT_FLOAT_PI / 180.;
        let unit = if angular { radians } else { 1. };
        let reversed =
            matches!(ty, JointType::Hinge | JointType::Slider | JointType::Wheel);
        if r.get("lower").is_some() || r.get("upper").is_some() {
            d.enable_limit = true;
            let limit = if angular { 180. } else { ext };
            let lower = r.float("lower", -limit).clamp(-ext, ext) * unit;
            let upper = r.float("upper", limit).clamp(-ext, ext) * unit;
            (d.lower, d.upper) = if reversed {
                (-upper, -lower)
            } else {
                (lower, upper)
            };
        }
        let number = |name| {
            r.get(name)
                .and_then(|v| self.values.double(v))
                .filter(|v| v.is_finite())
                .map(|v| v as f32)
        };
        if let Some(motor) = number("motor") {
            d.enable_motor = true;
            let speed = motor
                * if ty == JointType::Wheel {
                    radians
                } else {
                    unit
                };
            d.motor_speed = speed.clamp(-1000., 1000.) * if reversed { -1. } else { 1. };
            d.max_motor_force = r.float("force", 1000.).clamp(0., 1e7);
        }
        if ty == JointType::Distance {
            if kind == "mouse" {
                d.length = 0.
            }
            if let Some(l) = number("length") {
                d.length = l.clamp(0., ext)
            }
            if r.get("min").is_some() || r.get("max").is_some() || kind == "rope" {
                d.enable_limit = true;
                d.lower = r.float("min", 0.).clamp(0., ext);
                d.upper = r.float("max", ext).clamp(0., ext);
            }
        }
        if matches!(kind, "spring" | "mouse" | "wheel") || r.get("hertz").is_some() {
            d.enable_spring = true;
            d.hertz = r.float("hertz", 4.).clamp(0., 240.);
            d.damping_ratio = r.float("damping", 0.5).clamp(0., 100.);
        }
        Some(Constraint {
            target: r.text("to").unwrap_or_default().to_owned(),
            key: None,
            def: d,
            measure_rope: kind == "rope" && number("max").is_none(),
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct InstalledJoint {
    pub id: i32,
    pub sign: f32,
    pub break_impulse: f32,
    pub angular: bool,
}

impl InstalledJoint {
    pub const NONE: Self = Self { id: -1, sign: 1., break_impulse: 0., angular: false };

    pub fn install(world: &mut loom_physics::world::World, values: Values<'_>, value: Value, a: i32, b: i32) -> Option<Self> {
        if !world.is_valid(a) || !world.is_valid(b) || a == b || !matches!(value, Value::Record(_)) {
            return None;
        }
        let record = Record::new(values, value);
        let joint = record.constraint(world.def.limits.max_extent)?;
        let kind = joint.def.joint_type;
        let angular = matches!(kind, JointType::Hinge | JointType::Wheel);
        Some(Self {
            id: joint.install(world, a, b),
            sign: if angular || kind == JointType::Slider { -1. } else { 1. },
            break_impulse: record.float("breakImpulse", 0.).clamp(0., 1e6),
            angular,
        })
    }
}

impl character::Walker {
    pub fn from_value(values: Values<'_>, value: Value, half: V, offset: V, mask: u32, extent: f32) -> Self {
        let r = Record::new(values, value);
        let gravity = r.float("gravityScale", 1.).clamp(-100., 100.);
        Self::configured(r.character_settings(), V3::from_array(offset), half, extent, gravity, mask)
    }
}


impl crate::Vehicle {
    pub fn from_value(values: Values<'_>, value: Value, body: i32, extent: f32) -> Self {
        Self::new(0, body, Record::new(values, value).suspension(extent))
    }
}
