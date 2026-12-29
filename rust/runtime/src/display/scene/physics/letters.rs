use super::super::{Affine, Effect, MAX_LAYERS, Op, Pen, Shell, Step};
use super::{Arc, BodyDef, BodyType, Fields, Frame, Geometry, InstanceId, Result, ShapeDef, Simulation, Simulations, V2, World, flag};
use crate::layout::page::{PageLayout, ShownText, TextHost};
use crate::session::Session;
use loom_physics_2d::joints::{JointDef, JointType};
use loom_scene_2d::{LetterBody, LetterPhysics, LetterSettings, Letters};

#[derive(Debug, PartialEq)]
pub(in crate::display) struct Spec {
    pub name: Arc<str>,
    pub(super) settings: LetterSettings,
}

impl Spec {
    pub(in crate::display) fn read(f: &Fields<'_>, name: &str) -> Result<Self> {
        let value = |key: &str, fallback: f32| -> Result<f32> {
            Ok(f.input(key)?.double().map_or(fallback, |v| v as f32))
        };
        let d = LetterSettings::default();
        Ok(Self {
            name: Arc::from(name),
            settings: LetterSettings {
                hertz: value("hertz", d.hertz)?,
                damping: value("damping", d.damping)?,
                gravity_scale: value("gravityScale", d.gravity_scale)?,
                catch_after: value("catchAfter", d.catch_after)?,
                collide: flag(f, "collide", d.collide)?,
                density: value("density", d.density)?,
                friction: value("friction", d.friction)?,
                restitution: value("restitution", d.restitution)?,
                linear_damping: value("linearDamping", d.linear_damping)?,
                angular_damping: value("angularDamping", d.angular_damping)?,
            }.validated(),
        })
    }
}

pub(super) struct Bodies<'a>(pub(super) &'a mut World, pub(super) bool);

fn definitions(p: [f32; 2], half: [f32; 2], settings: &LetterSettings, events: bool) -> (BodyDef, Geometry, ShapeDef) {
    let body = BodyDef {
        linear_damping: settings.linear_damping,
        angular_damping: settings.angular_damping,
        gravity_scale: settings.gravity_scale,
        ..BodyDef::new(BodyType::Dynamic, V2::new(p[0], p[1]))
    };
    let geometry = Geometry::Box {
        center: V2::ZERO, half_width: half[0], half_height: half[1], angle: 0., radius: 0.,
    };
    let shape = ShapeDef {
        density: settings.density,
        friction: settings.friction,
        restitution: settings.restitution,
        events,
        category: settings.category(),
        mask: settings.mask(),
        ..ShapeDef::default()
    };
    (body, geometry, shape)
}

fn spring(ground: i32, id: i32, anchor: [f32; 2], hertz: f32, damping: f32) -> JointDef {
    JointDef {
        local_anchor_a: V2::new(anchor[0], anchor[1]),
        linear_hertz: hertz,
        angular_hertz: hertz,
        damping_ratio: damping,
        ..JointDef::new(JointType::Weld, ground, id)
    }
}

impl LetterPhysics for Bodies<'_> {
    fn create_letter(&mut self, p: [f32; 2], half: [f32; 2], settings: &LetterSettings) -> Option<i32> {
        let (body, geometry, shape) = definitions(p, half, settings, self.1);
        let id = self.0.create_body(&body);
        if !self.0.is_valid(id) { return None; }
        if self.0.add_shape(id, &geometry, &shape) < 0 {
            self.destroy(id);
            return None;
        }
        Some(id)
    }

    fn catch(&mut self, id: i32, anchor: [f32; 2], hertz: f32, damping: f32) -> bool {
        let ground = self.0.ground_body();
        self.0.create_joint(&spring(ground, id, anchor, hertz, damping)) >= 0
    }

    fn body(&self, id: i32, alpha: f32) -> Option<LetterBody> {
        if !self.0.is_valid(id) { return None; }
        let at = self.0.position(id);
        let speed = self.0.linear_velocity(id);
        let xf = self.0.interpolated_transform(id, alpha);
        Some(LetterBody {
            position: [at.x, at.y], angle: self.0.angle(id),
            velocity: [speed.x, speed.y], spin: self.0.angular_velocity(id),
            shown: [xf.p.x, xf.p.y], rotation: [xf.q.x, xf.q.y],
        })
    }

    fn wake(&mut self, id: i32) { self.0.wake(id); }
    fn destroy(&mut self, id: i32) { self.0.destroy_body(id); }
}

impl PageLayout {
    pub fn physical_letters(&self, element: u32) -> Option<&ShownText> {
        self.letter_text.get(&element)?.text.as_deref()
    }

    pub(crate) fn prepare_letters(&mut self, session: &Session<'_>, resources: u64, host: &mut impl TextHost) -> Result<()> {
        if self.letter_text.is_empty() { return Ok(()); }
        let mut fields = std::mem::take(&mut self.letter_text);
        for (&e, layout) in &mut fields {
            let key = (session.revision(), resources, self.layout.tree.n(e).frame);
            if layout.measured == Some(key) { continue; }
            layout.measured = Some(key);
            let slot = &mut layout.text;
            let Some(spot) = self.text_spot(session, self.instance_of(e), Default::default())? else {
                *slot = None;
                continue;
            };
            let Some(mut shown) = host.shown_text(spot, session) else {
                *slot = None;
                continue;
            };
            let mut units = shown.text.encode_utf16().enumerate().peekable();
            shown.letters.retain(|letter| {
                while units.peek().is_some_and(|(at, _)| *at < letter.units.start) { units.next(); }
                units.peek().is_some_and(|&(_, u)| !char::from_u32(u.into()).is_some_and(char::is_whitespace))
            });
            if shown.letters.is_empty() || shown.letters.len() > 4000 {
                *slot = None;
            } else if slot.as_deref() != Some(&shown) {
                *slot = Some(Arc::new(shown));
            }
        }
        self.letter_text = fields;
        Ok(())
    }
}

pub(super) struct Set {
    pub(super) spec: Arc<Spec>,
    pub(super) drawn: bool,
    pub(super) active: Option<Letters>,
    text: Arc<ShownText>,
    origin: [f64; 2],
}

impl Simulation {
    pub(super) fn letters_active(&self) -> bool { self.letters.values().any(|set| set.active.is_some()) }

    pub(super) fn letter_count(&self) -> usize {
        self.letters.values().filter_map(|set| set.active.as_ref()).map(|a| a.bodies().len()).sum()
    }

    pub(super) fn end_letters(&mut self) {
        for set in self.letters.values_mut() {
            if let Some(mut active) = set.active.take() { active.end(&mut Bodies(&mut self.world, true)); }
        }
    }

    pub(super) fn letter_ids(&mut self, name: &str) -> Option<Vec<i32>> {
        let used = self.members.len() + self.letter_count();
        let mut limit = self.config.limit.min(self.limit);
        if let Some(room) = &self.room {
            limit = limit.min(room.total).min(room.statics.saturating_add(room.moving));
        }
        let set = self.letters.values_mut().find(|set| set.spec.name.as_ref() == name)?;
        if set.active.is_none() {
            let frames: Vec<_> = set.text.letters.iter().map(|l| {
                let f = l.frame;
                [f.x, f.y, f.width, f.height]
            }).collect();
            set.active = Letters::begin(
                &mut Bodies(&mut self.world, true), &frames, set.origin, self.config.scale,
                used, limit, set.spec.settings, self.clock.steps() as f64 * self.clock.dt(),
            );
        }
        Some(set.active.as_ref()?.bodies().collect())
    }

    pub(super) fn step_letters(&mut self) {
        let gravity = self.world.def().gravity;
        let time = self.clock.steps() as f64 * self.clock.dt();
        for set in self.letters.values_mut() {
            if let Some(active) = &mut set.active
                && active.step(&mut Bodies(&mut self.world, true), [gravity.x, gravity.y], self.config.scale, self.shown_alpha, time).is_empty()
            {
                set.active = None;
            }
        }
    }

    pub(super) fn release_letters(&mut self) {
        self.letters.retain(|_, set| {
            if std::mem::take(&mut set.drawn) { return true; }
            if let Some(active) = &mut set.active { active.end(&mut Bodies(&mut self.world, true)); }
            false
        });
    }
}

impl super::super::Scene {
    pub fn letter_stats(&self) -> Option<(usize, usize)> {
        let sims = self.simulations.lock().ok()?;
        let sets = sims.worlds.values().flat_map(|sim| sim.letters.values()).filter(|s| s.active.is_some()).count();
        Some((sets, sims.worlds.values().map(|sim| sim.letter_count()).sum()))
    }
}

impl Simulations {
    pub(in crate::display::scene) fn paint_letters(
        &mut self, world: InstanceId, id: InstanceId, spec: &Arc<Spec>, text: &Arc<ShownText>,
        origin: [f64; 2], frame: Frame, op: Op, pen: &mut Pen<'_>,
    ) -> bool {
        let Some(sim) = self.worlds.get_mut(&world) else { return false };
        let set = sim.letters.entry(id).or_insert_with(|| Set {
            spec: spec.clone(), text: text.clone(), origin, drawn: true, active: None,
        });
        set.drawn = true;
        if set.text != *text || set.spec != *spec || set.origin != origin {
            if let Some(mut active) = set.active.take() { active.end(&mut Bodies(&mut sim.world, true)); }
            (set.text, set.spec, set.origin) = (text.clone(), spec.clone(), origin);
        }
        let Some(active) = &set.active else { return false };
        let shown = active.transforms();
        if shown.len() != text.letters.len() || pen.into.commands.len().saturating_add(3 * shown.len()) > MAX_LAYERS {
            return false;
        }
        pen.into.breaks += 1;
        for (letter, transform) in text.letters.iter().zip(shown) {
            let f = letter.frame;
            let clip = Frame { x: frame.x + f.x, y: frame.y + f.y, ..f };
            let (x, y) = (clip.x + clip.width / 2., clip.y + clip.height / 2.);
            let [a, b] = transform.rotation;
            let [dx, dy] = transform.offset;
            let level = pen.level();
            pen.open(Effect::Transform(Affine {
                a, b, c: -b, d: a, tx: x + dx - a * x + b * y, ty: y + dy - b * x - a * y,
            }));
            pen.open(Effect::Clip(Shell { frame: clip, radii: [0.; 4], smooth: false }));
            pen.put(Step::Content(op));
            pen.close(level);
        }
        true
    }
}

#[test]
fn letter_collision_and_catch_definitions() {
    let settings = LetterSettings::default();
    let (body, geometry, shape) = definitions([0.; 2], [0.001; 2], &settings, false);
    assert_eq!(body.kind, BodyType::Dynamic);
    assert_eq!((body.gravity_scale, body.linear_damping, body.angular_damping), (1., 0., 0.05));
    assert_eq!(geometry, Geometry::Box {
        half_width: 0.001, half_height: 0.001, center: V2::ZERO, angle: 0., radius: 0.,
    });
    assert_eq!((shape.density, shape.friction, shape.restitution), (1., 0.6, 0.));
    assert_eq!((shape.events, shape.category, shape.mask), (false, 0x2000_0000, 0));
    let collide = LetterSettings { collide: true, ..settings };
    let (_, _, shape) = definitions([0.; 2], [1.; 2], &collide, true);
    assert_eq!((shape.events, shape.mask), (true, !0x2000_0000));
    let anchor = [2., 4. - 30. / (2. * f32::from_bits(0x40490fda) * 5.).powi(2)];
    let joint = spring(0, 7, anchor, settings.hertz, settings.damping);
    assert_eq!((joint.kind, joint.body_a, joint.body_b), (JointType::Weld, 0, 7));
    assert_eq!(joint.local_anchor_a, V2::new(anchor[0], anchor[1]));
    assert_eq!((joint.local_anchor_b, joint.reference_angle), (V2::ZERO, 0.));
    assert_eq!((joint.linear_hertz, joint.angular_hertz, joint.damping_ratio), (5., 5., 0.55));
}

#[test]
fn letter_group_keeps_positions_until_snap_and_releases_bodies() {
    let mut world = World::new(Default::default());
    let frames = [[10., 20., 40., 100.], [60., 20., 40., 100.]];
    let mut start = |used| Letters::begin(
        &mut Bodies(&mut world, false), &frames, [5., 7.], 50., used, 2, LetterSettings::default(), 0.,
    );
    assert!(start(1).is_none());
    let mut set = start(0).unwrap();
    let ids: Vec<_> = set.bodies().collect();
    assert_eq!(ids, [0, 1]);
    let g = world.def().gravity;
    let gravity = [g.x, g.y];
    let out = set.step(&mut Bodies(&mut world, false), gravity, 50., 1., 0.);
    assert_eq!(world.body_count(), 3);
    assert!(world.joint_count() > 0);
    for (i, x) in [35., 85.].into_iter().enumerate() {
        let position = world.position(ids[i]);
        assert_eq!(out[i].offset, [position.x as f64 * 50. - x, position.y as f64 * 50. - 77.]);
        assert_eq!(out[i].rotation, [1., 0.]);
        assert!(out[i].offset.iter().all(|n| n.abs() < 1e-5));
    }
    assert_eq!(set.bodies().len(), 2);
    assert!(!set.step(&mut Bodies(&mut world, false), gravity, 50., 1., 0.26).is_empty());
    assert_eq!(set.bodies().len(), 0);
    assert!(set.step(&mut Bodies(&mut world, false), gravity, 50., 1., 0.39).is_empty());
    assert_eq!(world.body_count(), 1);
}
