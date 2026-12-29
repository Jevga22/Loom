use super::{LoomRigSpring, LoomRigVector, MAX_CHAINS, MAX_FEET, MAX_LINKS};
use crate::{FAILED_ANSWER, LoomBridgeAnswer};
use loom_render::scene_pictures::DocumentScene;
use loom_runtime::{model::Value, values::Values};

#[repr(C)]
#[derive(Default)]
pub struct Options {
    point: LoomRigVector,
    foot_weight: f32,
    step: f32,
    tilt: f32,
    dust: u32,
    look_weight: f32,
    limits: [f32; 2],
    smoothing: f32,
    speeds: [f32; 2],
    lean: f32,
    turn: f32,
    blend: f32,
    foot: bool,
    align: bool,
    events: bool,
    has_dust: bool,
    look: bool,
    has_point: bool,
    locomotion: bool,
    face: bool,
    chains: usize,
    springs: [LoomRigSpring; MAX_CHAINS],
}

#[repr(C)]
pub struct Controls {
    names: LoomBridgeAnswer,
    options: Options,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            names: FAILED_ANSWER,
            options: Options::default(),
        }
    }
}

#[derive(Clone, Copy)]
struct Field<'a> {
    values: Values<'a>,
    value: Value,
}

impl<'a> Field<'a> {
    fn field(self, key: &str) -> Option<Self> {
        let Value::Record(id) = self.value else {
            return None;
        };
        let (keys, vals) = self.values.record(id).ok()?;
        let i = keys
            .iter()
            .position(|k| self.values.string(*k) == Ok(key))?;
        Some(Self {
            value: *vals.get(i)?,
            ..self
        })
    }

    fn argument(self, key: &str) -> Option<Self> {
        match self.value {
            Value::Record(_) => self.field(key).or_else(|| self.field("_0")),
            Value::Null => None,
            _ => Some(self),
        }
    }

    fn list(self) -> &'a [Value] {
        if let Value::List(range) = self.value {
            self.values.list(range).unwrap_or_default()
        } else {
            &[]
        }
    }

    fn text(self) -> Option<&'a str> {
        let Value::String(id) = self.value else {
            return None;
        };
        self.values.string(id).ok()
    }

    fn names(self, limit: usize) -> Vec<&'a str> {
        if let Some(s) = self.text() {
            return (!s.is_empty()).then_some(s).into_iter().collect();
        }
        self.list()
            .iter()
            .take(limit)
            .filter_map(|&value| Self { value, ..self }.text())
            .filter(|n| !n.is_empty())
            .collect()
    }

    fn truth(self) -> bool {
        self.values.truth(self.value).unwrap_or(false)
    }
    fn number(self) -> Option<f64> {
        self.values.double(self.value)
    }
    fn clamp(self, default: f32, min: f32, max: f32) -> f32 {
        self.number()
            .filter(|f| f.is_finite())
            .map_or(default, |f| (f as f32).clamp(min, max))
    }
    fn scalar(self, key: &str, default: f32, min: f32, max: f32) -> f32 {
        self.field(key)
            .map_or(default, |n| n.clamp(default, min, max))
    }

    fn vector(self, limit: f32) -> Option<[f32; 3]> {
        let [x, y, z] = self.list() else {
            return None;
        };
        let v = [
            self.values.double(*x)?,
            self.values.double(*y)?,
            self.values.double(*z)?,
        ];
        v.iter()
            .all(|n| n.is_finite())
            .then(|| v.map(|n| (n as f32).clamp(-limit, limit)))
    }

    fn range(
        self,
        defaults: [f32; 2],
        min: f32,
        max: [f32; 2],
        second: impl FnOnce(f32, Option<f32>) -> f32,
    ) -> [f32; 2] {
        let (x, y) = if let &[x, y] = self.list() {
            (
                Self { value: x, ..self },
                Some(Self { value: y, ..self }.clamp(defaults[1], min, max[1])),
            )
        } else if self.number().is_some() {
            (self, None)
        } else {
            return defaults;
        };
        let x = x.clamp(defaults[0], min, max[0]);
        [x, second(x, y)]
    }
}

#[derive(Default)]
struct Names(Vec<u8>);

impl Names {
    fn text(&mut self, name: &str) {
        self.0.extend_from_slice(&(name.len() as u32).to_le_bytes());
        self.0.extend_from_slice(name.as_bytes());
    }

    fn list(&mut self, names: &[&str]) {
        self.0
            .extend_from_slice(&(names.len() as u32).to_le_bytes());
        for name in names {
            self.text(name);
        }
    }

    fn optional(&mut self, name: Option<&str>) {
        if let Some(name) = name {
            self.0.push(5);
            self.text(name);
        } else {
            self.0.push(0);
        }
    }
}

pub fn read(bytes: &[u8]) -> Option<Controls> {
    loom_runtime::session::packet::value(bytes, |values, value| {
        let root = Field { values, value };
        let &[foot, look, springs, loco] = root.list() else {
            return None;
        };
        let mut options = Options::default();
        let mut names = Names::default();
        options.feet(
            Field {
                values,
                value: foot,
            },
            &mut names,
        );
        options.look_at(
            Field {
                values,
                value: look,
            },
            &mut names,
        );
        options.spring_bones(
            Field {
                values,
                value: springs,
            },
            &mut names,
        );
        options.movement(
            Field {
                values,
                value: loco,
            },
            &mut names,
        );
        if names.0.is_empty() {
            return None;
        }
        Some(Controls {
            names: crate::bytes(|| Some(names.0)),
            options,
        })
    })?
}

impl Options {
    fn feet(&mut self, f: Field<'_>, names: &mut Names) {
        let Some(feet) = f.argument("feet") else {
            return;
        };
        let feet = feet.names(MAX_FEET);
        if feet.is_empty() {
            return;
        }
        names.list(&feet);
        self.foot = true;
        self.foot_weight = f.scalar("weight", 1., 0., 1.);
        self.step = f.scalar("maxStep", 0.45, 0., 5.);
        self.tilt = f.scalar("tilt", 35., 0., 80.);
        self.align = f.field("align").is_none_or(Field::truth);
        self.events = f.field("events").is_none_or(Field::truth);
        if let Some(dust) = f
            .field("dust")
            .filter(|d| !matches!(d.value, Value::Null | Value::Bool(false)))
        {
            self.has_dust = true;
            self.dust = DocumentScene::packed_color(f.values, dust.value, 0xff8a_b4c9);
        }
    }

    fn look_at(&mut self, f: Field<'_>, names: &mut Names) {
        let Some(target) = f.argument("target") else {
            return;
        };
        let point = target.vector(1e5);
        let node = target.text();
        if point.is_none() && node.is_none() {
            return;
        }
        self.look = true;
        self.has_point = point.is_some();
        self.point = point.unwrap_or_default().into();
        names.optional(node);
        let joints = f.field("joints").map(|j| j.names(4)).unwrap_or_default();
        names.list(if joints.is_empty() {
            &["head", "neck"]
        } else {
            &joints
        });
        names.list(&f.field("eyes").map(|e| e.names(2)).unwrap_or_default());
        self.look_weight = f.scalar("weight", 1., 0., 1.);
        self.limits = f.field("limits").map_or([70., 40.], |l| {
            l.range([70., 40.], 0., [179., 89.], |x, y| y.unwrap_or(x.min(89.)))
        });
        self.smoothing = f.scalar("smoothing", 0.15, 0., 5.);
    }

    fn spring_bones(&mut self, f: Field<'_>, names: &mut Names) {
        for &value in f.list().iter().take(MAX_CHAINS) {
            let s = Field { value, ..f };
            let Some(joints) = s.argument("joints") else {
                continue;
            };
            let joints = joints.names(MAX_LINKS + 1);
            if joints.len() < 2 {
                continue;
            }
            names.list(&joints);
            let g = s.field("gravity");
            let gravity = g
                .and_then(|v| v.vector(50.))
                .unwrap_or_else(|| [0., -g.map_or(0.6, |n| n.clamp(0.6, -50., 50.)), 0.]);
            let w = s.field("wind");
            let wind = w.and_then(|v| v.vector(50.));
            self.springs[self.chains] = LoomRigSpring {
                stiffness: s.scalar("stiffness", 0.6, 0., 20.),
                damping: s.scalar("damping", 0.2, 0., 1.),
                gravity: gravity.into(),
                wind: wind.unwrap_or_default().into(),
                scene_wind: u32::from(wind.is_none() && w.is_some_and(Field::truth)),
            };
            self.chains += 1;
        }
    }

    fn movement(&mut self, f: Field<'_>, names: &mut Names) {
        let Some(walk) = f
            .argument("walk")
            .and_then(Field::text)
            .filter(|s| !s.is_empty())
        else {
            return;
        };
        self.locomotion = true;
        names.text(walk);
        names.optional(f.field("run").and_then(Field::text));
        names.optional(f.field("idle").and_then(Field::text));
        self.speeds = f.field("speeds").map_or([1.2, 2.8], |l| {
            l.range([1.2, 2.8], 0.05, [100.; 2], |x, y| {
                y.map_or(x * 2.3, |run| run.max(x + 0.05))
            })
        });
        let lean = f.field("lean");
        self.lean = lean
            .and_then(|l| l.argument("amount"))
            .map_or(1., |n| n.clamp(1., 0., 3.));
        names.optional(lean.and_then(|l| l.field("joint")).and_then(Field::text));
        self.face = f.field("face").is_some_and(Field::truth);
        self.turn = f.scalar("turn", 10., 0.5, 60.);
        self.blend = f.scalar("blend", 0.25, 0., 2.);
    }
}
