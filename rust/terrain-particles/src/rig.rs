use crate::Error;
use crate::rig_math::*;
use crate::skeleton::Skeleton;
use std::ops::Range;

const SPRING_STEP: f32 = 1.0 / 120.0;
const MAX_SPRING_STEPS: usize = 8;
const MAX_LOCOMOTION_DT: f32 = 1.0;
const MAX_JOINTS: usize = u16::MAX as usize;
const MAX_FEET: usize = 4;
const MAX_CHAINS: usize = 8;
const MAX_CHAIN_JOINTS: usize = 12;
const MAX_LOOK_JOINTS: usize = 4;
const MAX_EYES: usize = 2;

#[derive(Clone, Copy, Debug)]
pub struct LocalPose {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for LocalPose {
    fn default() -> Self {
        Self {
            translation: [0.0; 3],
            rotation: IDENTITY,
            scale: [1.0; 3],
        }
    }
}

impl LocalPose {
    fn valid(self) -> bool {
        let [x, y, z, w] = self.rotation;
        finite(self.translation)
            && finite(self.scale)
            && (x * x + y * y + z * z + w * w).is_finite()
            && self
                .rotation
                .iter()
                .any(|&component| component.abs() >= 1e-10)
    }
}

fn finite<const N: usize>(values: [f32; N]) -> bool {
    values.into_iter().all(f32::is_finite)
}

struct Pose {
    skeleton: Skeleton,
    local: Vec<LocalPose>,
    global: Vec<Mat4>,
}

impl Pose {
    fn new(parent: &[Option<usize>], bind: &[LocalPose]) -> Result<Self, Error> {
        if bind.len() != parent.len() || !bind.iter().all(|joint| joint.valid()) {
            return Err(Error::InvalidData);
        }
        let mut pose = Self {
            skeleton: Skeleton::new(parent)?,
            local: bind.to_vec(),
            global: vec![IDENTITY_MATRIX; parent.len()],
        };
        pose.compose(0..parent.len());
        Ok(pose)
    }

    fn compose_joint(&mut self, joint: usize) {
        self.skeleton
            .compose_joint(joint, &self.local, &mut self.global);
    }

    fn compose(&mut self, range: Range<usize>) {
        self.skeleton.compose(range, &self.local, &mut self.global);
    }

    fn compose_subtree(&mut self, joint: usize) {
        self.compose(self.skeleton.subtree(joint));
    }

    fn parent_rotation(&self, joint: usize) -> Quat {
        self.skeleton
            .parent(joint)
            .map_or(IDENTITY, |p| rotation(self.global[p]))
    }

    fn set_global_rotation(&mut self, joint: usize, q: Quat, parent: Quat) {
        self.local[joint].rotation = unit_quat(mul_quat(inverse_quat(parent), q));
    }

    fn rotate_global(&mut self, joint: usize, delta: Quat) {
        let current = rotation(self.global[joint]);
        self.set_global_rotation(
            joint,
            unit_quat(mul_quat(delta, current)),
            self.parent_rotation(joint),
        );
    }

    fn translate_global(&mut self, joint: usize, delta: Vec3) {
        let local = match self.skeleton.parent(joint) {
            Some(p) => match inverse(self.global[p]) {
                Some(inverse) => direction(inverse, delta),
                None => return,
            },
            None => delta,
        };
        self.local[joint].translation = add(self.local[joint].translation, local);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Locomotion {
    pub walk_speed: f32,
    pub run_speed: f32,
    pub lean: f32,
    pub face: bool,
    pub turn: f32,
}

impl Default for Locomotion {
    fn default() -> Self {
        Self {
            walk_speed: 1.2,
            run_speed: 2.8,
            lean: 1.0,
            face: false,
            turn: 10.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LocomotionFrame {
    pub position: Vec3,
    pub instance: Mat4,
    pub dt: f32,
    pub managed: bool,
    pub playback_speed: Option<f32>,
    pub walk_duration: Option<f32>,
    pub run_duration: Option<f32>,
    pub idle_available: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Playback {
    Keep,
    Release { speed: f32 },
    Idle { use_clip: bool, speed: f32 },
    Move { run_weight: f32, speed: f32 },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LocomotionState {
    velocity: Vec3,
    frame_position: Option<Vec3>,
    previous_frame_position: Option<Vec3>,
    previous_frame_dt: f32,
    speed: f32,
    acceleration: f32,
    moving: bool,
    managing: bool,
    heading: f32,
    heading_velocity: f32,
    heading_ready: bool,
    last_node_yaw: f32,
    turn_rate: f32,
    yaw_offset: f32,
    lean_roll: f32,
    lean_pitch: f32,
}

impl LocomotionState {
    pub fn velocity(&self) -> Vec3 {
        self.velocity
    }
    pub fn speed(&self) -> f32 {
        self.speed
    }
    pub fn moving(&self) -> bool {
        self.moving
    }
    pub fn heading(&self) -> f32 {
        self.heading
    }
    pub fn yaw_offset(&self) -> f32 {
        self.yaw_offset
    }
    pub fn lean(&self) -> [f32; 2] {
        [self.lean_roll, self.lean_pitch]
    }

    pub fn step(
        &mut self,
        config: Option<Locomotion>,
        frame: LocomotionFrame,
    ) -> Result<Playback, Error> {
        self.step_with_sample_interval(config, frame, frame.dt.min(MAX_LOCOMOTION_DT))
    }

    fn step_with_sample_interval(
        &mut self,
        config: Option<Locomotion>,
        frame: LocomotionFrame,
        sample_interval: f32,
    ) -> Result<Playback, Error> {
        if !frame.playback_speed.is_none_or(f32::is_finite) {
            return Err(Error::InvalidData);
        }
        let Some(config) = config else {
            return Ok(self.release(frame.playback_speed));
        };
        if !finite([
            config.walk_speed,
            config.run_speed,
            config.lean,
            config.turn,
            frame.dt,
        ]) || config.walk_speed <= 0.0
            || config.run_speed <= config.walk_speed
            || !(0.5..=60.0).contains(&config.turn)
            || !finite(frame.position)
            || !frame.instance.iter().copied().all(finite)
            || ![frame.walk_duration, frame.run_duration]
                .into_iter()
                .flatten()
                .all(|v| v.is_finite() && v >= 0.0)
        {
            return Err(Error::InvalidData);
        }
        let forward = direction(frame.instance, FORWARD);
        let yaw = forward[0].atan2(forward[2]);
        let dt = frame.dt.min(MAX_LOCOMOTION_DT);
        if dt > 0.0 {
            let mut measured = [0.0; 3];
            if let (Some(a), Some(b)) = (self.previous_frame_position, self.frame_position) {
                let delta = sub(b, a);
                if self.previous_frame_dt > 0.0
                    && length(delta) < 5.0_f32.max(config.run_speed * self.previous_frame_dt * 4.0)
                {
                    measured = delta.map(|v| v / self.previous_frame_dt);
                }
            }
            self.previous_frame_position = self.frame_position;
            self.previous_frame_dt = sample_interval;
            measured[1] = 0.0;
            let gain = approach(dt, 10.0);
            let smooth = |measured| add(self.velocity, scale(sub(measured, self.velocity), gain));
            let planar_speed = |[x, _, z]: Vec3| (x * x + z * z).sqrt();
            let mut velocity = smooth(measured);
            let mut speed = planar_speed(velocity);
            if !speed.is_finite() {
                velocity = smooth([0.0; 3]);
                speed = planar_speed(velocity);
            }
            self.velocity = velocity;
            let acceleration = self.acceleration
                + ((speed - self.speed) / dt - self.acceleration) * approach(dt, 6.0);
            if acceleration.is_finite() {
                self.acceleration = acceleration;
            }
            self.speed = speed;
            if self.heading_ready {
                let rate = wrap(yaw - self.last_node_yaw) / dt;
                self.turn_rate += (rate.clamp(-20.0, 20.0) - self.turn_rate) * approach(dt, 8.0);
            }
        }
        self.frame_position = Some(frame.position);
        self.last_node_yaw = yaw;
        let start = 0.08_f32.max(config.walk_speed * 0.2);
        let stop = start * 0.5;
        self.moving = self.speed > if self.moving { stop } else { start };
        let playback = match frame.walk_duration.filter(|_| frame.managed) {
            Some(walk_duration) => self.update_playback(config, frame, walk_duration),
            None => self.release(frame.playback_speed),
        };
        if !self.heading_ready {
            self.heading = yaw;
            self.heading_velocity = 0.0;
            self.heading_ready = true;
        }
        let target = if config.face && self.speed > start && self.moving {
            self.velocity[0].atan2(self.velocity[2])
        } else if config.face {
            self.heading
        } else {
            yaw
        };
        let omega = config.turn;
        let mut remaining = dt;
        while remaining > 1e-6 {
            let h = remaining.min(SPRING_STEP);
            let diff = wrap(target - self.heading);
            self.heading_velocity +=
                (omega * omega * diff - 2.0 * omega * self.heading_velocity) * h;
            self.heading = wrap(self.heading + self.heading_velocity * h);
            remaining -= h;
        }
        self.yaw_offset = if config.face {
            wrap(self.heading - yaw)
        } else {
            0.0
        };
        let turning = if config.face {
            self.heading_velocity
        } else {
            self.turn_rate
        };
        let roll = (-turning * self.speed * 0.07 * config.lean).clamp(-0.26, 0.26);
        let pitch =
            ((self.acceleration * 0.045 + self.speed * 0.025) * config.lean).clamp(-0.2, 0.2);
        let k = approach(dt, 7.0);
        self.lean_roll += (roll - self.lean_roll) * k;
        self.lean_pitch += (pitch - self.lean_pitch) * k;
        Ok(playback)
    }

    fn update_playback(
        &mut self,
        config: Locomotion,
        frame: LocomotionFrame,
        walk_duration: f32,
    ) -> Playback {
        self.managing = true;
        if !self.moving {
            return Playback::Idle {
                use_clip: frame.idle_available,
                speed: f32::from(u8::from(frame.idle_available)),
            };
        }
        let mut run_weight = 0.0;
        if frame.run_duration.is_some() {
            let t = ((self.speed - config.walk_speed)
                / (config.run_speed - config.walk_speed).max(1e-4))
            .clamp(0.0, 1.0);
            run_weight = t * t * (3.0 - 2.0 * t);
        }
        let run_duration = frame.run_duration.unwrap_or(walk_duration);
        let cycle = config.walk_speed * walk_duration * (1.0 - run_weight)
            + config.run_speed * run_duration * run_weight;
        let rate = if cycle > 1e-4 {
            walk_duration * self.speed / cycle
        } else {
            1.0
        };
        Playback::Move {
            run_weight,
            speed: rate.clamp(0.2, 4.0),
        }
    }

    fn release(&mut self, speed: Option<f32>) -> Playback {
        if std::mem::take(&mut self.managing) {
            Playback::Release {
                speed: speed.unwrap_or(1.0),
            }
        } else {
            Playback::Keep
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FootIk {
    pub weight: f32,
    pub max_step: f32,
    pub align: bool,
    pub track_contact: bool,
    pub tilt: f32,
}

impl Default for FootIk {
    fn default() -> Self {
        Self {
            weight: 1.0,
            max_step: 0.45,
            align: true,
            track_contact: true,
            tilt: 35.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LookAt {
    pub weight: f32,
    pub limits: [f32; 2],
    pub smoothing: f32,
}

impl Default for LookAt {
    fn default() -> Self {
        Self {
            weight: 1.0,
            limits: [70.0, 40.0],
            smoothing: 0.15,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub stiffness: f32,
    pub damping: f32,
    pub gravity: Vec3,
    pub wind: Vec3,
    pub scene_wind: bool,
}

impl Default for Spring {
    fn default() -> Self {
        Self {
            stiffness: 0.6,
            damping: 0.2,
            gravity: [0.0, -0.6, 0.0],
            wind: [0.0; 3],
            scene_wind: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ChainBinding<'a> {
    pub joints: &'a [usize],
    pub spring: Spring,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Binding<'a> {
    pub pelvis: Option<usize>,
    pub root: Option<usize>,
    pub lean_joint: Option<usize>,
    pub feet: &'a [usize],
    pub look_joints: &'a [usize],
    pub eyes: &'a [usize],
    pub chains: &'a [ChainBinding<'a>],
}

#[derive(Clone, Copy, Default)]
pub struct Targets<'a> {
    pub pelvis: Option<usize>,
    pub lean_joint: Option<usize>,
    pub locomotion: bool,
    pub feet: &'a [usize],
    pub look_joints: &'a [usize],
    pub eyes: &'a [usize],
    pub chains: &'a [ChainBinding<'a>],
}

impl Skeleton {
    pub fn resolve<T>(&self, targets: Targets<'_>, apply: impl FnOnce(Binding<'_>, u32) -> T) -> T {
        let valid = |&j: &usize| j < self.order().len();
        let hip = |foot| self.parent(foot).and_then(|knee| self.parent(knee));
        let feet: Vec<_> = targets
            .feet
            .iter()
            .take(MAX_FEET)
            .copied()
            .filter(valid)
            .filter(|&foot| hip(foot).is_some())
            .collect();
        let root_of = |mut j| {
            while let Some(parent) = self.parent(j) {
                j = parent;
            }
            j
        };
        let pelvis = feet
            .first()
            .and_then(|&foot| hip(foot))
            .and_then(|j| self.parent(j))
            .or(targets.pelvis.filter(valid))
            .or_else(|| (!self.order().is_empty()).then(|| root_of(0)));
        let root = pelvis.map(root_of);
        let lean_joint = if targets.locomotion {
            targets.lean_joint.filter(valid).or(pelvis)
        } else {
            None
        };
        let look: Vec<_> = targets
            .look_joints
            .iter()
            .take(MAX_LOOK_JOINTS)
            .rev()
            .copied()
            .filter(valid)
            .collect();
        let eyes: Vec<_> = targets
            .eyes
            .iter()
            .take(MAX_EYES)
            .copied()
            .filter(valid)
            .collect();
        let mut sources = 0;
        let mut chains = Vec::new();
        for (i, chain) in targets.chains.iter().take(MAX_CHAINS).enumerate() {
            let mut n = 0;
            for &joint in chain.joints.iter().take(MAX_CHAIN_JOINTS) {
                if !valid(&joint) || (n != 0 && self.parent(joint) != Some(chain.joints[n - 1])) {
                    break;
                }
                n += 1;
            }
            if n >= 2 {
                sources |= 1 << i;
                chains.push(ChainBinding {
                    joints: &chain.joints[..n],
                    spring: chain.spring,
                });
            }
        }
        apply(
            Binding {
                pelvis,
                root,
                lean_joint,
                feet: &feet,
                look_joints: &look,
                eyes: &eyes,
                chains: &chains,
            },
            sources,
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PoseFrame {
    pub instance: Mat4,
    pub dt: f32,
    pub time: f32,
    pub scene_wind: Vec3,
    pub look_target: Option<Vec3>,
    pub foot_ik: Option<FootIk>,
    pub look: Option<LookAt>,
}

impl Default for PoseFrame {
    fn default() -> Self {
        Self {
            instance: IDENTITY_MATRIX,
            dt: 0.0,
            time: 0.0,
            scene_wind: [0.0; 3],
            look_target: None,
            foot_ik: None,
            look: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GroundQuery {
    pub x: f32,
    pub z: f32,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct GroundHit {
    pub height: f32,
    pub normal: Vec3,
}

#[derive(Clone, Copy, Debug)]
pub struct LegState {
    pub offset: f32,
    pub normal: Vec3,
    pub contact: bool,
    pub landed: Option<Vec3>,
}

pub struct LegDetails {
    pub ankle: f32,
    pub settled: bool,
}

#[derive(Clone, Copy)]
struct Leg {
    foot: usize,
    knee: usize,
    hip: usize,
    ankle: f32,
    settled: bool,
    animated: Vec3,
    animated_rotation: Quat,
    state: LegState,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LookState {
    pub yaw: f32,
    pub pitch: f32,
    pub weight: f32,
}

#[derive(Clone, Copy)]
struct Aim {
    joint: usize,
    forward: Vec3,
}

#[derive(Clone, Copy, Debug)]
pub struct LinkState {
    pub tail: Vec3,
    pub previous: Vec3,
}

struct Link {
    joint: usize,
    axis: Vec3,
    length: f32,
}

struct Chain {
    links: Vec<Link>,
    end: usize,
    root_world: Vec3,
    source: usize,
    spring: Spring,
    state: Vec<LinkState>,
}

pub struct SpringBinding<'a> {
    pub source: usize,
    pub end: usize,
    links: &'a [Link],
}

impl SpringBinding<'_> {
    pub fn links(&self) -> impl ExactSizeIterator<Item = (usize, Vec3, f32)> + '_ {
        self.links
            .iter()
            .map(|link| (link.joint, link.axis, link.length))
    }
}

struct PreparedFrame {
    frame: PoseFrame,
    foot_ik: Option<FootIk>,
    look: Option<LookAt>,
    inv: Option<Mat4>,
    settled: bool,
    previous_local: Option<Vec<LocalPose>>,
}

pub struct Rig {
    pose: Pose,
    pelvis: Option<usize>,
    root: Option<usize>,
    lean_joint: Option<usize>,
    locomotion: LocomotionState,
    locomotion_enabled: bool,
    legs: Vec<Leg>,
    pelvis_offset: f32,
    feet_ready: bool,
    look_joints: Vec<Aim>,
    eyes: Vec<Aim>,
    look: LookState,
    look_settled: bool,
    chains: Vec<Chain>,
    spring_sources: usize,
    spring_clock: f32,
    animated_rotation: Vec<Quat>,
    active: bool,
    prepared: Option<PreparedFrame>,
}

impl Rig {
    pub fn new(
        parent: &[Option<usize>],
        bind: &[LocalPose],
        binding: Binding<'_>,
    ) -> Result<Self, Error> {
        if parent.len() > MAX_JOINTS
            || binding.feet.len() > MAX_FEET
            || binding.look_joints.len() > MAX_LOOK_JOINTS
            || binding.eyes.len() > MAX_EYES
            || binding.chains.len() > MAX_CHAINS
            || binding
                .chains
                .iter()
                .any(|chain| chain.joints.len() > MAX_CHAIN_JOINTS)
        {
            return Err(Error::InvalidDimensions);
        }
        let pose = Pose::new(parent, bind)?;
        let valid = |j| j < parent.len();
        if ![binding.pelvis, binding.root, binding.lean_joint]
            .into_iter()
            .flatten()
            .all(valid)
        {
            return Err(Error::InvalidData);
        }
        let mut legs = Vec::with_capacity(binding.feet.len());
        for &foot in binding.feet {
            let knee = parent
                .get(foot)
                .copied()
                .flatten()
                .ok_or(Error::InvalidData)?;
            let hip = parent[knee].ok_or(Error::InvalidData)?;
            legs.push(Leg {
                foot,
                knee,
                hip,
                ankle: translation(pose.global[foot])[1],
                settled: false,
                animated: [0.0; 3],
                animated_rotation: IDENTITY,
                state: LegState {
                    offset: 0.0,
                    normal: UP,
                    contact: true,
                    landed: None,
                },
            });
        }
        let aim = |indices: &[usize]| -> Result<Vec<Aim>, Error> {
            indices
                .iter()
                .map(|&joint| {
                    let matrix = pose.global.get(joint).ok_or(Error::InvalidData)?;
                    Ok(Aim {
                        joint,
                        forward: act(inverse_quat(rotation(*matrix)), FORWARD),
                    })
                })
                .collect()
        };
        let look_joints = aim(binding.look_joints)?;
        let eyes = aim(binding.eyes)?;
        let mut chains = Vec::with_capacity(binding.chains.len());
        for (source, chain) in binding.chains.iter().enumerate() {
            if chain.joints.len() < 2
                || !chain.joints.iter().copied().all(valid)
                || !chain.spring.valid()
            {
                return Err(Error::InvalidData);
            }
            if chain.joints.windows(2).any(|p| parent[p[1]] != Some(p[0])) {
                return Err(Error::InvalidData);
            }
            let mut links = Vec::with_capacity(chain.joints.len() - 1);
            let mut end = chain.joints[0];
            for pair in chain.joints.windows(2) {
                let offset = bind[pair[1]].translation;
                let len = length(offset);
                if len <= 1e-5 || !len.is_finite() {
                    break;
                }
                links.push(Link {
                    joint: pair[0],
                    axis: offset.map(|v| v / len),
                    length: len,
                });
                end = pair[1];
            }
            if !links.is_empty() {
                let state = Vec::with_capacity(links.len());
                chains.push(Chain {
                    links,
                    end,
                    root_world: [0.0; 3],
                    source,
                    spring: chain.spring,
                    state,
                });
            }
        }
        Ok(Self {
            pose,
            pelvis: binding.pelvis,
            root: binding.root,
            lean_joint: binding.lean_joint,
            locomotion: LocomotionState::default(),
            locomotion_enabled: false,
            legs,
            pelvis_offset: 0.0,
            feet_ready: false,
            look_joints,
            eyes,
            look: LookState::default(),
            look_settled: false,
            chains,
            spring_sources: binding.chains.len(),
            spring_clock: 0.0,
            animated_rotation: Vec::new(),
            active: false,
            prepared: None,
        })
    }

    pub fn rebind(
        &mut self,
        parent: &[Option<usize>],
        bind: &[LocalPose],
        binding: Binding<'_>,
    ) -> Result<(), Error> {
        let mut next = Self::new(parent, bind, binding)?;
        next.locomotion = self.locomotion;
        next.locomotion_enabled = self.locomotion_enabled;
        next.look = self.look;
        next.active = self.active;
        *self = next;
        Ok(())
    }

    pub fn update_springs(&mut self, springs: &[Spring]) -> Result<(), Error> {
        if springs.len() != self.spring_sources || !springs.iter().all(|spring| spring.valid()) {
            return Err(Error::InvalidData);
        }
        for chain in &mut self.chains {
            chain.spring = springs[chain.source];
        }
        Ok(())
    }

    pub fn step_locomotion(
        &mut self,
        config: Option<Locomotion>,
        frame: LocomotionFrame,
    ) -> Result<Playback, Error> {
        let playback = self.locomotion.step(config, frame)?;
        self.locomotion_enabled = config.is_some();
        Ok(playback)
    }

    pub fn step_locomotion_with_frame_interval(
        &mut self,
        config: Option<Locomotion>,
        frame: LocomotionFrame,
    ) -> Result<Playback, Error> {
        let playback = self
            .locomotion
            .step_with_sample_interval(config, frame, frame.dt)?;
        self.locomotion_enabled = config.is_some();
        Ok(playback)
    }

    pub fn locomotion(&self) -> &LocomotionState {
        &self.locomotion
    }
    pub fn release_locomotion(&mut self, speed: Option<f32>) -> Result<Playback, Error> {
        if !speed.is_none_or(f32::is_finite) {
            return Err(Error::InvalidData);
        }
        Ok(self.locomotion.release(speed))
    }
    pub fn local_pose(&self) -> &[LocalPose] {
        &self.pose.local
    }
    pub fn global_pose(&self) -> &[Mat4] {
        &self.pose.global
    }
    pub fn active(&self) -> bool {
        self.active
    }
    pub fn pelvis_offset(&self) -> f32 {
        self.pelvis_offset
    }
    pub fn legs(&self) -> impl ExactSizeIterator<Item = &LegState> {
        self.legs.iter().map(|leg| &leg.state)
    }
    pub fn leg_details(&self) -> impl ExactSizeIterator<Item = LegDetails> + '_ {
        self.legs.iter().map(|leg| LegDetails {
            ankle: leg.ankle,
            settled: leg.settled,
        })
    }
    pub fn spring_bindings(&self) -> impl ExactSizeIterator<Item = SpringBinding<'_>> {
        self.chains.iter().map(|chain| SpringBinding {
            source: chain.source,
            end: chain.end,
            links: &chain.links,
        })
    }
    pub fn look(&self) -> LookState {
        self.look
    }
    pub fn spring_clock(&self) -> f32 {
        self.spring_clock
    }
    pub fn springs(&self) -> impl ExactSizeIterator<Item = (Vec3, &[LinkState])> {
        self.chains
            .iter()
            .map(|chain| (chain.root_world, chain.state.as_slice()))
    }

    pub fn apply(
        &mut self,
        animated: &[LocalPose],
        frame: PoseFrame,
        probe: Option<&mut dyn FnMut(GroundQuery) -> Option<GroundHit>>,
    ) -> Result<(), Error> {
        self.prepare(animated, frame)?;
        self.finish(probe)
    }

    pub fn prepare(&mut self, animated: &[LocalPose], frame: PoseFrame) -> Result<(), Error> {
        if animated.len() != self.pose.local.len()
            || !animated.iter().all(|x| x.valid())
            || !frame.valid()
        {
            return Err(Error::InvalidData);
        }
        let foot_ik = frame
            .foot_ik
            .filter(|ik| !self.legs.is_empty() && ik.weight > 0.0);
        let look = frame.look.filter(|_| !self.look_joints.is_empty());
        let look_target = look.and(frame.look_target);
        let springs = !self.chains.is_empty();
        let inv = if foot_ik.is_some() || look_target.is_some() || springs {
            inverse(frame.instance)
        } else {
            None
        };
        let previous_local = (inv.is_none() && foot_ik.is_some() && self.pelvis.is_some())
            .then(|| self.pose.local.clone());
        self.pose.local.copy_from_slice(animated);
        self.pose.compose(0..animated.len());
        let settled = !self.locomotion_enabled || self.apply_locomotion();
        self.prepared = Some(PreparedFrame {
            frame,
            foot_ik,
            look,
            inv,
            settled,
            previous_local,
        });
        Ok(())
    }

    pub fn ground_queries(&self) -> impl Iterator<Item = GroundQuery> + '_ {
        self.prepared
            .iter()
            .filter_map(|prepared| Some((prepared.frame.instance, prepared.foot_ik?.max_step)))
            .flat_map(move |(instance, max_step)| {
                self.legs
                    .iter()
                    .map(move |leg| leg.ground_query(&self.pose.global, instance, max_step).0)
            })
    }

    pub fn finish(
        &mut self,
        probe: Option<&mut dyn FnMut(GroundQuery) -> Option<GroundHit>>,
    ) -> Result<(), Error> {
        self.finish_frame(probe, false)
    }

    pub fn finish_allowing_skipped_foot_ik(
        &mut self,
        probe: Option<&mut dyn FnMut(GroundQuery) -> Option<GroundHit>>,
    ) -> Result<(), Error> {
        self.finish_frame(probe, true)
    }

    fn finish_frame(
        &mut self,
        probe: Option<&mut dyn FnMut(GroundQuery) -> Option<GroundHit>>,
        allow_skipping_foot_ik: bool,
    ) -> Result<(), Error> {
        let PreparedFrame {
            frame,
            foot_ik,
            look,
            inv,
            mut settled,
            previous_local,
        } = self.prepared.take().ok_or(Error::InvalidData)?;
        let previous_feet = previous_local
            .as_ref()
            .map(|_| (self.legs.clone(), self.pelvis_offset, self.feet_ready));
        for leg in &mut self.legs {
            leg.state.landed = None;
        }
        if let Some(ik) = foot_ik {
            match self.solve_feet(ik, frame, inv, probe) {
                Ok(feet_settled) => settled &= feet_settled,
                Err(error) => {
                    let Some((legs, pelvis_offset, feet_ready)) = previous_feet else {
                        return Err(error);
                    };
                    self.legs = legs;
                    self.pelvis_offset = pelvis_offset;
                    self.feet_ready = feet_ready;
                    if !allow_skipping_foot_ik {
                        if let Some(local) = previous_local {
                            self.pose.local = local;
                            self.pose.compose(0..self.pose.local.len());
                        }
                        return Err(error);
                    }
                    for leg in &mut self.legs {
                        leg.state.landed = None;
                    }
                }
            }
        }
        if let Some(look) = look {
            settled &= self.solve_look(look, frame.dt, frame.look_target, inv);
        }
        if !self.chains.is_empty() {
            settled &= self.solve_springs(frame, inv);
        }
        self.active = !settled;
        Ok(())
    }

    fn apply_locomotion(&mut self) -> bool {
        let state = self.locomotion;
        if let Some(root) = self.root.filter(|_| state.yaw_offset.abs() > 1e-5) {
            self.pose
                .rotate_global(root, axis_angle(state.yaw_offset, UP));
            self.pose.compose_subtree(root);
        }
        if let Some(j) = self
            .lean_joint
            .filter(|_| state.lean_roll.abs() > 1e-5 || state.lean_pitch.abs() > 1e-5)
        {
            let facing = axis_angle(state.yaw_offset, UP);
            let forward = act(facing, FORWARD);
            let side = act(facing, SIDE);
            self.pose.rotate_global(
                j,
                mul_quat(
                    axis_angle(state.lean_roll, forward),
                    axis_angle(state.lean_pitch, side),
                ),
            );
            self.pose.compose_subtree(j);
        }
        !(state.moving
            || state.heading_velocity.abs() > 0.01
            || state.lean_roll.abs() > 0.002
            || state.lean_pitch.abs() > 0.002)
    }

    fn solve_feet(
        &mut self,
        ik: FootIk,
        frame: PoseFrame,
        inv: Option<Mat4>,
        mut probe: Option<&mut dyn FnMut(GroundQuery) -> Option<GroundHit>>,
    ) -> Result<bool, Error> {
        let k = approach(frame.dt, 16.0);
        let mut lowest = f32::MAX;
        let mut settled = true;
        for leg in &mut self.legs {
            let foot = self.pose.global[leg.foot];
            leg.animated = translation(foot);
            leg.animated_rotation = rotation(foot);
            let mut offset = leg.state.offset;
            let mut normal = leg.state.normal;
            if let Some(probe) = probe.as_deref_mut() {
                let (query, flat) =
                    leg.ground_query(&self.pose.global, frame.instance, ik.max_step);
                let hit = probe(query);
                (offset, normal) = (0.0, UP);
                if let Some(hit) = hit.filter(|hit| hit.height.is_finite()) {
                    offset = (hit.height - flat).clamp(-ik.max_step, ik.max_step) * ik.weight;
                    normal = inv
                        .filter(|_| finite(hit.normal))
                        .map_or(UP, |inv| normalized(direction(inv, hit.normal), UP));
                    if normal[1] < 0.0 {
                        normal = normal.map(|v| -v);
                    }
                }
            }
            if !leg.settled {
                leg.state.offset = offset;
                leg.state.normal = normal;
                leg.settled = true;
            } else if frame.dt > 0.0 {
                leg.state.offset += (offset - leg.state.offset) * k;
                leg.state.normal = normalized(
                    add(leg.state.normal, scale(sub(normal, leg.state.normal), k)),
                    UP,
                );
            }
            settled &= (offset - leg.state.offset).abs() <= 0.002;
            lowest = lowest.min(leg.state.offset);
        }
        let target = if lowest.is_finite() { lowest } else { 0.0 };
        if !self.feet_ready {
            self.pelvis_offset = target;
            self.feet_ready = true;
        } else if frame.dt > 0.0 {
            self.pelvis_offset += (target - self.pelvis_offset) * k;
        }
        settled &= (target - self.pelvis_offset).abs() <= 0.002;
        if let Some(pelvis) = self.pelvis.filter(|_| self.pelvis_offset.abs() > 1e-6) {
            let inv = inv.ok_or(Error::InvalidData)?;
            self.pose
                .translate_global(pelvis, direction(inv, [0.0, self.pelvis_offset, 0.0]));
            self.pose.compose_subtree(pelvis);
        }
        let hint = act(axis_angle(self.locomotion.yaw_offset, UP), FORWARD);
        let max_tilt = ik.tilt * PI / 180.0;
        for leg in &mut self.legs {
            let target_world = add(
                point(frame.instance, leg.animated),
                [0.0, leg.state.offset, 0.0],
            );
            self.pose
                .solve_two_bone(leg, inv.map(|inv| point(inv, target_world)), hint);
            self.pose.compose_subtree(leg.hip);
            if ik.align {
                let tilt = limited(from_to(UP, leg.state.normal), max_tilt * ik.weight);
                let q = unit_quat(mul_quat(tilt, leg.animated_rotation));
                self.pose
                    .set_global_rotation(leg.foot, q, self.pose.parent_rotation(leg.foot));
                self.pose.compose_subtree(leg.foot);
            }
            if ik.track_contact {
                leg.update_contact(frame.instance, translation(self.pose.global[leg.foot]));
            }
        }
        Ok(settled)
    }

    fn solve_look(
        &mut self,
        look: LookAt,
        dt: f32,
        target: Option<Vec3>,
        inv: Option<Mat4>,
    ) -> bool {
        let Some(head) = self.look_joints.last() else {
            return true;
        };
        let facing = axis_angle(self.locomotion.yaw_offset, UP);
        let (mut yaw, mut pitch, mut want) = (0.0, 0.0, 0.0);
        if let Some(target) = target {
            let head = translation(self.pose.global[head.joint]);
            let direction = inv.map_or(FORWARD, |inv| {
                normalized(sub(point(inv, target), head), FORWARD)
            });
            let local = act(inverse_quat(facing), direction);
            let raw_yaw = local[0].atan2(local[2]);
            let raw_pitch = local[1].clamp(-1.0, 1.0).asin();
            let yaw_limit = look.limits[0] * PI / 180.0;
            let pitch_limit = look.limits[1] * PI / 180.0;
            yaw = raw_yaw.clamp(-yaw_limit, yaw_limit);
            pitch = raw_pitch.clamp(-pitch_limit, pitch_limit);
            let beyond = (raw_yaw.abs() - yaw_limit - 0.5).max(0.0);
            want = look.weight * (1.0 - beyond / 0.6).max(0.0);
        }
        if !self.look_settled || look.smoothing <= 0.0 {
            self.look = LookState {
                yaw,
                pitch,
                weight: want,
            };
            self.look_settled = true;
        } else if dt > 0.0 {
            let k = approach(dt, 1.0 / look.smoothing.max(0.01));
            self.look.yaw += (yaw - self.look.yaw) * k;
            self.look.pitch += (pitch - self.look.pitch) * k;
            self.look.weight += (want - self.look.weight) * k;
        }
        let state = self.look;
        let settled = (yaw - state.yaw).abs() < 0.002
            && (pitch - state.pitch).abs() < 0.002
            && (want - state.weight).abs() < 0.002;
        if state.weight <= 1e-4 {
            return settled;
        }
        let direction = act(
            facing,
            [
                state.yaw.sin() * state.pitch.cos(),
                state.pitch.sin(),
                state.yaw.cos() * state.pitch.cos(),
            ],
        );
        let count = self.look_joints.len();
        for (k, aim) in self.look_joints.iter().enumerate() {
            let share = state.weight / (count - k) as f32;
            let current = act(rotation(self.pose.global[aim.joint]), aim.forward);
            self.pose.rotate_global(
                aim.joint,
                slerp(IDENTITY, from_to(current, direction), share),
            );
            self.pose.compose_subtree(aim.joint);
        }
        let yaw_limit = look.limits[0] * PI / 180.0;
        for eye in &self.eyes {
            let current = act(rotation(self.pose.global[eye.joint]), eye.forward);
            let q = limited(from_to(current, direction), yaw_limit.min(0.6));
            self.pose
                .rotate_global(eye.joint, slerp(IDENTITY, q, state.weight));
        }
        for eye in &self.eyes {
            self.pose.compose_subtree(eye.joint);
        }
        settled
    }

    fn solve_springs(&mut self, frame: PoseFrame, inv: Option<Mat4>) -> bool {
        self.animated_rotation.clear();
        self.animated_rotation
            .extend(self.pose.local.iter().map(|pose| pose.rotation));
        let mut steps = 0;
        if frame.dt > 0.5 {
            for chain in &mut self.chains {
                chain.state.clear();
            }
        } else if frame.dt > 0.0 {
            self.spring_clock += frame.dt;
            steps = MAX_SPRING_STEPS.min((self.spring_clock / SPRING_STEP) as usize);
            self.spring_clock -= steps as f32 * SPRING_STEP;
            if self.spring_clock > SPRING_STEP {
                self.spring_clock = 0.0;
            }
        }
        let mut settled = true;
        for (index, chain) in self.chains.iter_mut().enumerate() {
            let wind = if chain.spring.scene_wind {
                frame.scene_wind
            } else {
                chain.spring.wind
            };
            let root = chain.links[0].joint;
            let root_now = point(frame.instance, translation(self.pose.global[root]));
            if chain.state.is_empty() {
                for joint in chain
                    .links
                    .iter()
                    .skip(1)
                    .map(|link| link.joint)
                    .chain([chain.end])
                {
                    let tail = point(frame.instance, translation(self.pose.global[joint]));
                    chain.state.push(LinkState {
                        tail,
                        previous: tail,
                    });
                }
                chain.root_world = root_now;
            }
            let context = SpringContext {
                frame,
                inv,
                wind,
                animated: &self.animated_rotation,
            };
            if steps == 0 {
                chain.solve(&mut self.pose, context, [0.0; 3], None);
            } else {
                for step in 0..steps {
                    let lag = scale(
                        sub(chain.root_world, root_now),
                        1.0 - (step + 1) as f32 / steps as f32,
                    );
                    let time = frame.time - (steps - step - 1) as f32 * SPRING_STEP;
                    let gust = 0.7
                        + 0.3 * (time * 1.7 + index as f32 * 1.3).sin() * (time * 0.63 + 0.4).sin();
                    chain.solve(&mut self.pose, context, lag, Some(gust));
                }
            }
            self.pose.compose_subtree(root);
            chain.root_world = root_now;
            settled &= length(wind) <= 1e-4
                && chain
                    .state
                    .iter()
                    .all(|link| length(sub(link.tail, link.previous)) <= 0.0005);
        }
        settled
    }
}

#[derive(Clone, Copy)]
struct SpringContext<'a> {
    frame: PoseFrame,
    inv: Option<Mat4>,
    wind: Vec3,
    animated: &'a [Quat],
}

impl Chain {
    fn solve(&mut self, pose: &mut Pose, context: SpringContext<'_>, lag: Vec3, gust: Option<f32>) {
        let mut links = self.links.iter().zip(&mut self.state).peekable();
        while let Some((link, state)) = links.next() {
            let j = link.joint;
            let mut head = point(context.frame.instance, translation(pose.global[j]));
            let parent = pose.parent_rotation(j);
            let animated_global = mul_quat(parent, context.animated[j]);
            let rest_model = act(animated_global, link.axis);
            if let Some(gust) = gust {
                head = add(head, lag);
                let rest = normalized(direction(context.frame.instance, rest_model), DOWN);
                let length = length(direction(
                    context.frame.instance,
                    scale(rest_model, link.length),
                ));
                let tail = state.tail;
                let mut next = add(
                    tail,
                    scale(sub(tail, state.previous), 1.0 - self.spring.damping),
                );
                next = add(
                    next,
                    add(
                        scale(scale(rest, self.spring.stiffness), SPRING_STEP),
                        scale(
                            add(self.spring.gravity, scale(context.wind, gust)),
                            SPRING_STEP,
                        ),
                    ),
                );
                state.previous = tail;
                state.tail = add(head, scale(normalized(sub(next, head), rest), length));
            }
            let wanted = context.inv.map_or(rest_model, |inv| {
                normalized(direction(inv, sub(state.tail, head)), rest_model)
            });
            let q = unit_quat(mul_quat(from_to(rest_model, wanted), animated_global));
            pose.set_global_rotation(j, q, parent);
            if let Some((next, _)) = links.peek() {
                pose.compose_joint(j);
                pose.compose_joint(next.joint);
            }
        }
    }
}

impl Leg {
    fn ground_query(&self, global: &[Mat4], instance: Mat4, max_step: f32) -> (GroundQuery, f32) {
        let foot = translation(global[self.foot]);
        let foot_world = point(instance, foot);
        let [x, _, z] = foot;
        let flat = point(instance, [x, 0.0, z])[1];
        let hip = point(instance, translation(global[self.hip]));
        (
            GroundQuery {
                x: foot_world[0],
                z: foot_world[2],
                top: hip[1].max(flat + max_step) + 0.05,
                bottom: flat - max_step * 2.0 - 0.05,
            },
            flat,
        )
    }

    fn update_contact(&mut self, instance: Mat4, foot: Vec3) {
        let [x, height, z] = point(instance, foot);
        let ground =
            point(instance, [self.animated[0], 0.0, self.animated[2]])[1] + self.state.offset;
        let rest = direction(instance, [0.0, self.ankle, 0.0])[1].abs();
        let lift = height - ground - rest;
        let threshold = 0.015_f32.max(rest * 0.25);
        if self.state.contact {
            if lift > threshold * 2.0 {
                self.state.contact = false;
            }
        } else if lift < threshold {
            self.state.contact = true;
            self.state.landed = Some([x, ground, z]);
        }
    }
}

impl Pose {
    fn solve_two_bone(&mut self, leg: &Leg, target: Option<Vec3>, hint: Vec3) {
        let (a, b, c) = (
            translation(self.global[leg.hip]),
            translation(self.global[leg.knee]),
            translation(self.global[leg.foot]),
        );
        let ab = sub(b, a);
        let bc = sub(c, b);
        let lab = length(ab);
        let lcb = length(bc);
        if !(lab > 1e-5 && lcb > 1e-5) {
            return;
        }
        let epsilon = 1e-3_f32;
        let at = target.map(|target| sub(target, a));
        let lat = at.map_or(epsilon, |at| {
            epsilon.max(length(at).min(lab + lcb - epsilon))
        });
        let ac = normalized(sub(c, a), DOWN);
        let ab = normalized(ab, DOWN);
        let ba = normalized(sub(a, b), UP);
        let bc = normalized(bc, DOWN);
        let at = at.map_or(ac, |at| normalized(at, ac));
        let acos = |c: f32| c.clamp(-1.0, 1.0).acos();
        let ac_ab0 = acos(dot(ac, ab));
        let ba_bc0 = acos(dot(ba, bc));
        let ac_at0 = acos(dot(ac, at));
        let ac_ab1 = acos((lcb * lcb - lab * lab - lat * lat) / (-2.0 * lab * lat));
        let ba_bc1 = acos((lat * lat - lab * lab - lcb * lcb) / (-2.0 * lab * lcb));
        let mut bend = cross(ac, ab);
        if length(bend) < 0.05 {
            bend = cross(ac, hint);
        }
        let axis0 = normalized(bend, SIDE);
        let axis1 = normalized(cross(ac, at), axis0);
        let a_inverse = inverse_quat(rotation(self.global[leg.hip]));
        let b_inverse = inverse_quat(rotation(self.global[leg.knee]));
        let r0 = axis_angle(ac_ab1 - ac_ab0, act(a_inverse, axis0));
        let r1 = axis_angle(ba_bc1 - ba_bc0, act(b_inverse, axis0));
        let r2 = if ac_at0 > 1e-6 {
            axis_angle(ac_at0, act(a_inverse, axis1))
        } else {
            IDENTITY
        };
        self.local[leg.hip].rotation =
            unit_quat(mul_quat(mul_quat(self.local[leg.hip].rotation, r0), r2));
        self.local[leg.knee].rotation = unit_quat(mul_quat(self.local[leg.knee].rotation, r1));
    }
}

impl Spring {
    fn valid(self) -> bool {
        finite([self.stiffness, self.damping])
            && finite(self.gravity)
            && finite(self.wind)
            && (0.0..=1.0).contains(&self.damping)
            && self.stiffness >= 0.0
    }
}

impl PoseFrame {
    fn valid(self) -> bool {
        finite([self.dt, self.time])
            && self.instance.into_iter().all(finite)
            && finite(self.scene_wind)
            && self.look_target.is_none_or(finite)
            && self
                .foot_ik
                .is_none_or(|ik| finite([ik.weight, ik.max_step, ik.tilt]) && ik.max_step >= 0.0)
            && self.look.is_none_or(|look| {
                finite([look.weight, look.smoothing, look.limits[0], look.limits[1]])
                    && look.limits.into_iter().all(|angle| angle >= 0.0)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_indices_cycles_and_chain_paths() {
        let bind = [LocalPose::default(); 3];
        for parent in [
            [Some(0), None, None],
            [Some(1), Some(0), None],
            [None, Some(0), Some(3)],
        ] {
            assert!(matches!(
                Rig::new(&parent, &bind, Binding::default()),
                Err(Error::InvalidData)
            ));
        }
        let parent = [Some(2), Some(0), None];
        assert!(matches!(
            Rig::new(
                &parent,
                &bind,
                Binding {
                    feet: &[0],
                    ..Binding::default()
                }
            ),
            Err(Error::InvalidData)
        ));
        assert!(matches!(
            Rig::new(
                &parent,
                &bind,
                Binding {
                    eyes: &[3],
                    ..Binding::default()
                }
            ),
            Err(Error::InvalidData)
        ));
        assert!(matches!(
            Rig::new(
                &parent,
                &bind,
                Binding {
                    chains: &[ChainBinding {
                        joints: &[2, 1],
                        spring: Spring::default()
                    }],
                    ..Binding::default()
                }
            ),
            Err(Error::InvalidData)
        ));
    }

    #[test]
    fn enforces_skeleton_and_resolved_binding_limits() {
        let parent: [Option<usize>; 13] = std::array::from_fn(|j| j.checked_sub(1));
        let bind = [LocalPose {
            translation: [0.0, -0.5, 0.0],
            ..LocalPose::default()
        }; 13];
        let joints: [usize; 13] = std::array::from_fn(|j| j);
        let chain = ChainBinding {
            joints: &joints[..12],
            spring: Spring::default(),
        };
        let chains = [chain; 9];
        let long = [ChainBinding {
            joints: &joints,
            ..chain
        }];
        let supported = Binding {
            feet: &[2, 3, 4, 5],
            look_joints: &[0, 1, 2, 3],
            eyes: &[4, 5],
            chains: &chains[..8],
            ..Binding::default()
        };
        assert!(Rig::new(&parent, &bind, supported).is_ok());
        for binding in [
            Binding {
                feet: &[2, 3, 4, 5, 6],
                ..supported
            },
            Binding {
                look_joints: &[0, 1, 2, 3, 4],
                ..supported
            },
            Binding {
                eyes: &[4, 5, 6],
                ..supported
            },
            Binding {
                chains: &chains,
                ..supported
            },
            Binding {
                chains: &long,
                ..supported
            },
        ] {
            assert!(matches!(
                Rig::new(&parent, &bind, binding),
                Err(Error::InvalidDimensions)
            ));
        }
        let roots = vec![None; usize::from(u16::MAX) + 1];
        assert!(matches!(
            Rig::new(&roots, &[], Binding::default()),
            Err(Error::InvalidDimensions)
        ));
    }

    #[test]
    fn recomposes_shuffled_hierarchy_and_preserves_pose_on_invalid_input() -> Result<(), Error> {
        let parent = [Some(2), Some(0), None, None];
        let bind = [LocalPose {
            translation: [0.0, 1.0, 0.0],
            ..LocalPose::default()
        }; 4];
        let mut rig = Rig::new(&parent, &bind, Binding::default())?;
        assert_eq!(translation(rig.global_pose()[1]), [0.0, 3.0, 0.0]);
        let mut pose = bind;
        pose[2].scale = [2.0; 3];
        rig.apply(&pose, PoseFrame::default(), None)?;
        assert_eq!(translation(rig.global_pose()[1]), [0.0, 5.0, 0.0]);
        assert_eq!(translation(rig.global_pose()[3]), [0.0, 1.0, 0.0]);
        pose[2].translation[1] = f32::NAN;
        assert_eq!(
            rig.apply(&pose, PoseFrame::default(), None),
            Err(Error::InvalidData)
        );
        assert_eq!(translation(rig.global_pose()[1]), [0.0, 5.0, 0.0]);
        Ok(())
    }

    #[test]
    fn rejects_quaternion_norm_overflow_before_composing_pose() -> Result<(), Error> {
        let parent = [None];
        let bind = [LocalPose::default()];
        let mut rig = Rig::new(&parent, &bind, Binding::default())?;
        for rotation in [[1e20, 0.0, 0.0, 1.0], [1.2e19; 4]] {
            let invalid = [LocalPose {
                translation: [1.0, 2.0, 3.0],
                rotation,
                ..bind[0]
            }];
            assert!(matches!(
                Rig::new(&parent, &invalid, Binding::default()),
                Err(Error::InvalidData)
            ));
            assert_eq!(
                rig.apply(&invalid, PoseFrame::default(), None),
                Err(Error::InvalidData)
            );
            assert_eq!(rig.local_pose()[0].rotation, IDENTITY);
            assert_eq!(rig.global_pose()[0], IDENTITY_MATRIX);
        }
        Ok(())
    }

    #[test]
    fn singular_instance_accepts_pose_and_uses_forward_look_fallback() -> Result<(), Error> {
        let bind = [LocalPose::default()];
        let animated = [LocalPose {
            translation: [1.0, 2.0, 3.0],
            ..LocalPose::default()
        }];
        let instance = compose([0.0; 3], IDENTITY, [0.0, 1.0, 1.0]);
        let look = Some(LookAt::default());
        let target = Some([2.0, 0.0, 3.0]);
        let options = [
            (Binding::default(), None, None, 0.0),
            (
                Binding {
                    eyes: &[0],
                    ..Binding::default()
                },
                look,
                target,
                0.0,
            ),
            (
                Binding {
                    look_joints: &[0],
                    ..Binding::default()
                },
                look,
                None,
                0.0,
            ),
            (
                Binding {
                    look_joints: &[0],
                    ..Binding::default()
                },
                look,
                target,
                1.0,
            ),
        ];
        for (binding, look, look_target, weight) in options {
            let mut rig = Rig::new(&[None], &bind, binding)?;
            rig.apply(
                &animated,
                PoseFrame {
                    instance,
                    look,
                    look_target,
                    ..PoseFrame::default()
                },
                None,
            )?;
            assert_eq!(translation(rig.global_pose()[0]), animated[0].translation);
            assert_eq!(rig.local_pose()[0].rotation, IDENTITY);
            assert_eq!(rig.look().yaw, 0.0);
            assert_eq!(rig.look().pitch, 0.0);
            assert_eq!(rig.look().weight, weight);
        }
        Ok(())
    }

    #[test]
    fn rejects_singular_pelvis_translation_without_mutating_pose_or_feet() -> Result<(), Error> {
        let bind = [LocalPose {
            translation: [0.0, -0.5, 0.0],
            ..LocalPose::default()
        }; 4];
        let mut rig = Rig::new(
            &[None, Some(0), Some(1), Some(2)],
            &bind,
            Binding {
                pelvis: Some(0),
                feet: &[3],
                ..Binding::default()
            },
        )?;
        let frame = PoseFrame {
            instance: compose([0.0; 3], IDENTITY, [0.0, 1.0, 1.0]),
            foot_ik: Some(FootIk::default()),
            dt: 1.0 / 60.0,
            ..PoseFrame::default()
        };
        rig.apply(&bind, frame, None)?;
        let global = rig.global_pose().to_vec();
        let mut animated = bind;
        animated[0].translation = [1.0, 2.0, 3.0];
        assert_eq!(
            rig.apply(
                &animated,
                frame,
                Some(&mut |_| Some(GroundHit {
                    height: 0.25,
                    normal: UP
                })),
            ),
            Err(Error::InvalidData)
        );
        assert_eq!(rig.global_pose(), global);
        assert_eq!(rig.local_pose()[0].translation, bind[0].translation);
        assert_eq!(rig.pelvis_offset(), 0.0);
        assert_eq!(rig.legs().next().map(|leg| leg.offset), Some(0.0));
        rig.apply(&animated, frame, None)?;
        assert_eq!(translation(rig.global_pose()[0]), animated[0].translation);
        Ok(())
    }

    #[test]
    fn invalid_ground_height_is_ignored_and_invalid_normal_keeps_finite_height() -> Result<(), Error>
    {
        let bind = [LocalPose {
            translation: [0.0, -0.5, 0.0],
            ..LocalPose::default()
        }; 3];
        for (height, normal, offset) in [
            (f32::NAN, UP, 0.0),
            (f32::INFINITY, UP, 0.0),
            (f32::NEG_INFINITY, UP, 0.0),
            (0.25, [f32::NAN, 1.0, 0.0], 0.25),
            (0.25, [0.0, f32::INFINITY, 0.0], 0.25),
            (0.25, [f32::MAX; 3], 0.25),
        ] {
            let mut rig = Rig::new(
                &[None, Some(0), Some(1)],
                &bind,
                Binding {
                    feet: &[2],
                    ..Binding::default()
                },
            )?;
            rig.apply(
                &bind,
                PoseFrame {
                    foot_ik: Some(FootIk::default()),
                    ..PoseFrame::default()
                },
                Some(&mut |_| Some(GroundHit { height, normal })),
            )?;
            let leg = rig.legs().next().ok_or(Error::InvalidData)?;
            assert_eq!(leg.offset, offset);
            assert_eq!(leg.normal, UP);
        }
        Ok(())
    }

    #[test]
    fn locomotion_delays_velocity_and_releases_playback() -> Result<(), Error> {
        let mut state = LocomotionState::default();
        let config = Some(Locomotion::default());
        let mut frame = LocomotionFrame {
            position: [0.0; 3],
            instance: IDENTITY_MATRIX,
            dt: 0.125,
            managed: true,
            playback_speed: Some(0.75),
            walk_duration: Some(1.0),
            run_duration: Some(0.75),
            idle_available: true,
        };
        assert_eq!(
            state.step(config, frame)?,
            Playback::Idle {
                use_clip: true,
                speed: 1.0
            }
        );
        frame.position[0] = 0.375;
        assert_eq!(
            state.step(config, frame)?,
            Playback::Idle {
                use_clip: true,
                speed: 1.0
            }
        );
        frame.position[0] = 0.75;
        assert!(
            matches!(state.step(config, frame)?, Playback::Move { run_weight, speed } if run_weight > 0.0 && speed > 1.0)
        );
        assert!(state.moving());
        frame.managed = false;
        assert_eq!(
            state.step(config, frame)?,
            Playback::Release { speed: 0.75 }
        );
        assert_eq!(state.step(config, frame)?, Playback::Keep);
        Ok(())
    }

    fn unmanaged_frame(x: f32, dt: f32) -> LocomotionFrame {
        LocomotionFrame {
            position: [x, 0.0, 0.0],
            instance: IDENTITY_MATRIX,
            dt,
            managed: false,
            playback_speed: None,
            walk_duration: None,
            run_duration: None,
            idle_available: false,
        }
    }

    #[test]
    fn locomotion_holds_motion_at_speeds_between_start_and_stop() -> Result<(), Error> {
        for (walk_speed, start) in [(1.25, 0.25_f32), (0.1, 0.08)] {
            let config = Some(Locomotion {
                walk_speed,
                ..Locomotion::default()
            });
            let frame = unmanaged_frame(0.0, 0.0);
            let mut state = LocomotionState {
                speed: start,
                ..LocomotionState::default()
            };
            state.step(config, frame)?;
            assert!(!state.moving());
            state.speed = start.next_up();
            state.step(config, frame)?;
            assert!(state.moving());
            let stop = start * 0.5;
            state.speed = stop.next_up();
            state.step(config, frame)?;
            assert!(state.moving());
            state.speed = stop;
            state.step(config, frame)?;
            assert!(!state.moving());
            state.speed = stop.next_up();
            state.step(config, frame)?;
            assert!(!state.moving());
        }
        Ok(())
    }

    #[test]
    fn rebinds_new_skeleton_and_resets_only_pose_history() -> Result<(), Error> {
        let pose = |translation| LocalPose {
            translation,
            ..LocalPose::default()
        };
        let before = [
            pose([0.0, 1.0, 0.0]),
            pose([0.0, -0.5, 0.0]),
            pose([0.0, -0.5, 0.0]),
        ];
        let spring = Spring::default();
        let mut rig = Rig::new(
            &[None, Some(0), Some(1)],
            &before,
            Binding {
                feet: &[2],
                pelvis: Some(0),
                look_joints: &[1],
                chains: &[ChainBinding {
                    joints: &[0, 1],
                    spring,
                }],
                ..Binding::default()
            },
        )?;
        for x in [0.0, 0.0625, 0.125] {
            rig.step_locomotion(Some(Locomotion::default()), unmanaged_frame(x, 1.0 / 60.0))?;
        }
        rig.apply(
            &before,
            PoseFrame {
                dt: 0.01,
                foot_ik: Some(FootIk::default()),
                look: Some(LookAt::default()),
                look_target: Some([1.0, 1.0, 2.0]),
                ..PoseFrame::default()
            },
            Some(&mut |_| {
                Some(GroundHit {
                    height: 0.25,
                    normal: UP,
                })
            }),
        )?;
        let velocity = rig.locomotion().velocity();
        assert!(rig.locomotion().moving());
        assert_eq!(rig.pelvis_offset(), 0.25);
        assert_eq!(rig.look().weight, 1.0);
        assert!(rig.spring_clock() > 0.0);

        let after = [
            before[1],
            before[2],
            pose([1.0, 1.0, 0.0]),
            pose([4.0, 5.0, 6.0]),
        ];
        rig.rebind(
            &[Some(2), Some(0), None, None],
            &after,
            Binding {
                feet: &[1],
                pelvis: Some(2),
                look_joints: &[0],
                chains: &[ChainBinding {
                    joints: &[2, 0],
                    spring,
                }],
                ..Binding::default()
            },
        )?;
        assert_eq!(translation(rig.global_pose()[1]), [1.0, 0.0, 0.0]);
        assert_eq!(translation(rig.global_pose()[3]), [4.0, 5.0, 6.0]);
        assert_eq!(rig.locomotion().velocity(), velocity);
        assert!(rig.locomotion().moving());
        assert_eq!(rig.pelvis_offset(), 0.0);
        assert_eq!(rig.legs().next().map(|leg| leg.offset), Some(0.0));
        assert_eq!(rig.spring_clock(), 0.0);
        assert_eq!(rig.springs().next().map(|(_, links)| links.len()), Some(0));

        rig.apply(
            &after,
            PoseFrame {
                look: Some(LookAt::default()),
                ..PoseFrame::default()
            },
            None,
        )?;
        assert_eq!(rig.look().weight, 0.0);
        let (root, links) = rig.springs().next().ok_or(Error::InvalidData)?;
        assert_eq!(root, [1.0, 1.0, 0.0]);
        assert_eq!(links.first().map(|link| link.tail), Some([1.0, 0.5, 0.0]));
        Ok(())
    }

    #[test]
    fn locomotion_recovers_from_overflowing_velocity_sample() -> Result<(), Error> {
        let config = Some(Locomotion::default());
        let mut state = LocomotionState::default();
        let dt = 1.0 / 60.0;
        state.step(config, unmanaged_frame(0.0, dt))?;
        state.step(config, unmanaged_frame(2.0, 1e-20))?;
        state.step(config, unmanaged_frame(2.0, dt))?;
        assert_eq!(state.speed(), 0.0);
        state.step(config, unmanaged_frame(2.0625, dt))?;
        state.step(config, unmanaged_frame(2.125, dt))?;
        assert!(state.speed().is_finite() && state.speed() > 0.0);
        assert!(finite(state.lean()));
        Ok(())
    }

    #[test]
    fn locomotion_bounds_oversized_dt_to_a_scene_frame() -> Result<(), Error> {
        let config = Some(Locomotion {
            face: true,
            ..Locomotion::default()
        });
        let mut state = LocomotionState::default();
        state.step(config, unmanaged_frame(0.0, 1.0 / 60.0))?;
        state.step(config, unmanaged_frame(0.0625, 1.0 / 60.0))?;
        let mut expected = state;
        expected.step(config, unmanaged_frame(0.125, 1.0))?;
        state.step(config, unmanaged_frame(0.125, 200_000.0))?;
        assert_eq!(state.previous_frame_dt, 1.0);
        assert_eq!(state.velocity(), expected.velocity());
        assert_eq!(state.heading(), expected.heading());
        assert_eq!(state.lean(), expected.lean());
        Ok(())
    }

    #[test]
    fn springs_reset_after_long_frame_and_keep_unused_tail_visible() -> Result<(), Error> {
        let bind = [LocalPose {
            translation: [0.0, 1.0, 0.0],
            ..LocalPose::default()
        }; 3];
        let mut rig = Rig::new(
            &[None, Some(0), Some(1)],
            &bind,
            Binding {
                chains: &[ChainBinding {
                    joints: &[0, 1, 2],
                    spring: Spring {
                        wind: [0.25, 0.0, 0.0],
                        ..Spring::default()
                    },
                }],
                ..Binding::default()
            },
        )?;
        rig.apply(
            &bind,
            PoseFrame {
                dt: 1.0 / 60.0,
                ..PoseFrame::default()
            },
            None,
        )?;
        assert!(rig.active());
        assert!(translation(rig.global_pose()[2])[0] > 0.0);
        rig.apply(
            &bind,
            PoseFrame {
                dt: 0.7,
                ..PoseFrame::default()
            },
            None,
        )?;
        let (_, links) = rig.springs().next().ok_or(Error::InvalidData)?;
        assert_eq!(links[0].tail, [0.0, 2.0, 0.0]);
        assert_eq!(links[0].tail, links[0].previous);
        assert_eq!(links[1].tail, links[1].previous);
        assert_eq!(translation(rig.global_pose()[2]), [0.0, 3.0, 0.0]);
        Ok(())
    }
}

#[test]
fn resolves_feet_aim_and_contiguous_spring_prefixes() -> Result<(), Error> {
    let skeleton = Skeleton::new(&[Some(4), None, Some(0), Some(2), None, Some(3)])?;
    let chain = |joints| ChainBinding {
        joints,
        spring: Spring::default(),
    };
    let missing = usize::MAX;
    let chains = [chain(&[0, 1]), chain(&[0, 2, 3, 1]), chain(&[2, 3, 5])];
    let targets = Targets {
        feet: &[missing, 1, 5],
        look_joints: &[3, missing, 2, 0, 4],
        eyes: &[0, 3, 2],
        pelvis: Some(1),
        locomotion: true,
        chains: &chains,
        ..Targets::default()
    };
    skeleton.resolve(targets, |binding, sources| {
        assert_eq!(binding.feet, [5]);
        assert_eq!(binding.pelvis, Some(0));
        assert_eq!(binding.root, Some(4));
        assert_eq!(binding.lean_joint, Some(0));
        assert_eq!(binding.look_joints, [0, 2, 3]);
        assert_eq!(binding.eyes, [0, 3]);
        assert_eq!(sources, 6);
        assert_eq!(binding.chains[0].joints, [0, 2, 3]);
        assert_eq!(binding.chains[1].joints, [2, 3, 5]);
    });
    skeleton.resolve(Targets::default(), |binding, _| {
        assert_eq!(binding.pelvis, Some(4));
        assert_eq!(binding.root, Some(4));
        assert_eq!(binding.lean_joint, None);
    });
    Ok(())
}
