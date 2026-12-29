#![forbid(unsafe_code)]

use loom_model_payload::{Error, Limits, decode};
use loom_model_poses::{Layer, Model, Player, Scratch};
use loom_scene_3d::Trust;
use loom_terrain_particles::rig::{
    ChainBinding, FootIk, GroundHit, LocalPose, Locomotion, LocomotionFrame, LookAt, Playback,
    PoseFrame, Rig, Spring, Targets,
};
use loom_terrain_particles::rig_math::{
    IDENTITY, IDENTITY_MATRIX, Mat4, Quat, Vec3, add, axis_angle, compose, length, multiply,
    point, sub, translation,
};

#[derive(Clone, Copy)]
enum Shape {
    Deep,
    Wide,
    Forest,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Modifier {
    Springs,
    Feet,
    Look,
    Locomotion,
    Layers,
}

struct SplitMix(u64);

impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn value(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (self.next() >> 40) as f32 / 16_777_216.0 * (hi - lo)
    }

    fn index(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }

    fn rotation(&mut self, angle: f32) -> Quat {
        let raw = [self.value(-1.0, 1.0), self.value(-1.0, 1.0), 0.3];
        let len = length(raw);
        let axis = [raw[0] / len, raw[1] / len, raw[2] / len];
        axis_angle(self.value(-angle, angle), axis)
    }
}

fn push_word(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_floats(out: &mut Vec<u8>, values: &[f32]) {
    for &v in values {
        push_word(out, v.to_bits());
    }
}

fn push_name(out: &mut Vec<u8>, name: &str) {
    push_word(out, name.len() as u32);
    out.extend_from_slice(name.as_bytes());
}

struct JointDef {
    name: String,
    parent: i32,
    translation: Vec3,
    rotation: Quat,
    scale: Vec3,
}

struct TrackDef {
    joint: u32,
    times: Vec<f32>,
    translations: Vec<f32>,
    rotations: Vec<f32>,
    scales: Vec<f32>,
}

struct ClipDef {
    name: String,
    duration: f32,
    tracks: Vec<TrackDef>,
}

fn encode_rig_payload(joints: &[JointDef], clips: &[ClipDef]) -> Vec<u8> {
    let mut out = Vec::new();
    push_word(&mut out, 0x334d_4754);
    push_word(&mut out, 2);
    push_word(&mut out, 0);
    push_word(&mut out, 0);
    push_word(&mut out, 1);
    push_word(&mut out, joints.len() as u32);
    push_word(&mut out, clips.len() as u32);
    push_word(&mut out, 0);
    push_word(&mut out, 3);
    push_word(&mut out, 1);
    push_word(&mut out, 0);
    push_word(&mut out, u32::MAX);
    push_floats(&mut out, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    for idx in [0u32, 1, 2] {
        push_word(&mut out, idx);
    }
    for joint in joints {
        push_name(&mut out, &joint.name);
        push_word(&mut out, joint.parent as u32);
        push_floats(&mut out, &joint.translation);
        push_floats(&mut out, &joint.rotation);
        push_floats(&mut out, &joint.scale);
        for col in &IDENTITY_MATRIX {
            push_floats(&mut out, col);
        }
    }
    for clip in clips {
        push_name(&mut out, &clip.name);
        push_word(&mut out, clip.duration.to_bits());
        push_word(&mut out, clip.tracks.len() as u32);
        push_word(&mut out, 0);
        for track in &clip.tracks {
            push_word(&mut out, track.joint);
            push_word(&mut out, track.times.len() as u32);
            let flags = u32::from(!track.translations.is_empty())
                | (u32::from(!track.rotations.is_empty()) << 1)
                | (u32::from(!track.scales.is_empty()) << 2);
            push_word(&mut out, flags);
            push_floats(&mut out, &track.times);
            push_floats(&mut out, &track.translations);
            push_floats(&mut out, &track.rotations);
            push_floats(&mut out, &track.scales);
        }
    }
    out
}

const STEPS: [f32; 10] = [
    1.0 / 60.0,
    1.0 / 60.0,
    0.0,
    1.0 / 240.0,
    1.0 / 30.0,
    0.2,
    1.0 / 144.0,
    0.7,
    1.0 / 60.0,
    1.0 / 60.0,
];

struct RandomRig {
    bytes: Vec<u8>,
    parents: Vec<Option<usize>>,
    spring_chains: Vec<(Vec<usize>, Vec3)>,
    feet: Vec<usize>,
    look_joints: Vec<usize>,
    eyes: Vec<usize>,
    lean_joint: Option<usize>,
    has_locomotion: bool,
    has_foot_ik: bool,
    has_look: bool,
    has_layers: bool,
    random: SplitMix,
    position: Vec3,
    instance: Mat4,
    time: f32,
}

impl RandomRig {
    fn new(seed: u64, shape: Shape, count: usize, modifiers: &[Modifier], uniform_scale: bool) -> Self {
        let mut random = SplitMix(seed);
        let mut parents = vec![-1i32; count];
        for i in 1..count {
            parents[i] = match shape {
                Shape::Deep => {
                    if random.index(8) == 0 {
                        random.index(i) as i32
                    } else {
                        (i - 1) as i32
                    }
                }
                Shape::Wide => random.index(i.min(6)) as i32,
                Shape::Forest => {
                    if random.index(6) == 0 {
                        -1
                    } else {
                        (i - 1).saturating_sub(random.index(3)) as i32
                    }
                }
            };
        }
        let mut place: Vec<usize> = (0..count).collect();
        for i in (1..count).rev() {
            let swap = random.index(i + 1);
            place.swap(i, swap);
        }
        let mut joints: Vec<JointDef> = (0..count)
            .map(|_| JointDef {
                name: String::new(),
                parent: -1,
                translation: [0.0; 3],
                rotation: IDENTITY,
                scale: [1.0; 3],
            })
            .collect();
        for i in 0..count {
            let s = if uniform_scale {
                [1.0; 3]
            } else {
                [
                    random.value(0.7, 1.4),
                    random.value(0.7, 1.4),
                    random.value(0.7, 1.4),
                ]
            };
            joints[place[i]] = JointDef {
                name: format!("j{i}"),
                parent: if parents[i] < 0 {
                    -1
                } else {
                    place[parents[i] as usize] as i32
                },
                translation: [
                    random.value(-0.2, 0.2),
                    random.value(0.05, 0.3),
                    random.value(-0.2, 0.2),
                ],
                rotation: random.rotation(0.6),
                scale: s,
            };
        }
        let ancestors = |i: usize| -> Vec<usize> {
            let mut list = vec![i];
            while let Some(&last) = list.last() {
                if parents[last] >= 0 {
                    list.push(parents[last] as usize);
                } else {
                    break;
                }
            }
            list
        };
        let mut clips = Vec::new();
        let grids: [&[f32]; 4] = [
            &[0.0, 0.25, 0.5, 1.0],
            &[0.0, 0.35, 0.8, 1.0],
            &[0.1, 0.4, 0.9],
            &[0.3],
        ];
        for name in ["walk", "run", "idle"] {
            let mut tracks = Vec::new();
            for i in 0..count {
                if random.index(5) == 0 {
                    continue;
                }
                let times = grids[random.index(grids.len())];
                let mut translations = Vec::new();
                let mut rotations = Vec::new();
                let mut scales = Vec::new();
                for _ in times {
                    let bind = joints[place[i]].translation;
                    let q = random.rotation(0.8);
                    translations.extend_from_slice(&[
                        bind[0] + random.value(-0.02, 0.02),
                        bind[1],
                        bind[2],
                    ]);
                    rotations.extend_from_slice(&q);
                    scales.extend_from_slice(&[random.value(0.8, 1.2), 1.0, 1.0]);
                }
                let drop_t = uniform_scale || random.index(3) > 0;
                let drop_s = uniform_scale || random.index(3) > 0;
                tracks.push(TrackDef {
                    joint: place[i] as u32,
                    times: times.to_vec(),
                    translations: if drop_t { Vec::new() } else { translations },
                    rotations,
                    scales: if drop_s { Vec::new() } else { scales },
                });
            }
            clips.push(ClipDef {
                name: name.to_owned(),
                duration: 1.0,
                tracks,
            });
        }
        let bytes = encode_rig_payload(&joints, &clips);
        let paths: Vec<Vec<usize>> = (0..count)
            .map(ancestors)
            .filter(|p| p.len() > 2)
            .collect();
        let has = |m: Modifier| modifiers.contains(&m);
        let mut spring_chains = Vec::new();
        if has(Modifier::Springs) {
            for _ in 0..4 {
                let path = &paths[random.index(paths.len())];
                let len = (2 + random.index(11)).min(path.len());
                let chain: Vec<usize> = path[..len].iter().rev().map(|&i| place[i]).collect();
                let wind = [random.value(-1.0, 1.0), 0.0, 0.0];
                spring_chains.push((chain, wind));
            }
        }
        let mut feet = Vec::new();
        if has(Modifier::Feet) {
            for _ in 0..2 {
                let idx = paths[random.index(paths.len())][0];
                feet.push(place[idx]);
            }
        }
        let mut look_joints = Vec::new();
        let mut eyes = Vec::new();
        if has(Modifier::Look) {
            let path = &paths[random.index(paths.len())];
            for &i in path.iter().take(3) {
                look_joints.push(place[i]);
            }
            eyes.push(place[path[0]]);
            eyes.push(place[random.index(count)]);
        }
        let lean_joint = if has(Modifier::Locomotion) {
            Some(place[paths[random.index(paths.len())][1]])
        } else {
            None
        };
        let resolved_parents = joints
            .iter()
            .map(|j| usize::try_from(j.parent).ok())
            .collect();
        Self {
            bytes,
            parents: resolved_parents,
            spring_chains,
            feet,
            look_joints,
            eyes,
            lean_joint,
            has_locomotion: has(Modifier::Locomotion),
            has_foot_ik: has(Modifier::Feet),
            has_look: has(Modifier::Look),
            has_layers: has(Modifier::Layers),
            random,
            position: [0.0; 3],
            instance: IDENTITY_MATRIX,
            time: 0.0,
        }
    }

    fn build_rig(&self, model: &Model<'_>) -> Rig {
        let chains: Vec<ChainBinding<'_>> = self
            .spring_chains
            .iter()
            .map(|(joints, wind)| ChainBinding {
                joints: joints.as_slice(),
                spring: Spring {
                    wind: *wind,
                    ..Spring::default()
                },
            })
            .collect();
        model
            .skeleton()
            .resolve(
                Targets {
                    lean_joint: self.lean_joint,
                    locomotion: self.has_locomotion,
                    feet: &self.feet,
                    look_joints: &self.look_joints,
                    eyes: &self.eyes,
                    chains: &chains,
                    ..Targets::default()
                },
                |binding, _| Rig::new(&self.parents, model.bind(), binding),
            )
            .unwrap()
    }

    fn init_player(&self, model: &Model<'_>) -> Player {
        let mut player = Player::new(model);
        player.play(model, model.clip("idle").unwrap(), true, 0.0, None, None);
        if self.has_layers {
            player.set_layers(
                model,
                &[
                    Layer {
                        clip: model.clip("walk").unwrap(),
                        weight: 0.4,
                        joint: model.joint("j1"),
                        sync: false,
                        looped: true,
                        additive: false,
                    },
                    Layer {
                        clip: model.clip("run").unwrap(),
                        weight: 0.3,
                        joint: None,
                        sync: false,
                        looped: true,
                        additive: true,
                    },
                ],
            );
        }
        player
    }

    fn step(
        &mut self,
        model: &Model<'_>,
        player: &mut Player,
        rig: &mut Rig,
        scratch: &mut Scratch,
        dt: f32,
    ) -> (Vec<LocalPose>, Vec<Mat4>, Vec<Mat4>) {
        let delta = [
            self.random.value(1.0, 4.0) * dt,
            self.random.value(-0.2, 0.2) * dt,
            self.random.value(-1.0, 3.0) * dt,
        ];
        self.position = add(self.position, delta);
        let q = axis_angle(self.position[0], [0.0, 1.0, 0.0]);
        self.instance = compose(self.position, q, [1.1; 3]);
        self.instance[3][3] = 1.0;
        player.advance(model, dt);
        if self.has_locomotion {
            let walk = model.clip("walk").unwrap();
            let run = model.clip("run").unwrap();
            let idle = model.clip("idle").unwrap();
            let playback = rig
                .step_locomotion(
                    Some(Locomotion {
                        face: true,
                        ..Locomotion::default()
                    }),
                    LocomotionFrame {
                        position: self.position,
                        instance: self.instance,
                        dt,
                        managed: true,
                        playback_speed: None,
                        walk_duration: Some(model.clips()[walk].duration()),
                        run_duration: Some(model.clips()[run].duration()),
                        idle_available: true,
                    },
                )
                .unwrap();
            match playback {
                Playback::Move { run_weight, speed } => {
                    if player.clip() != Some(walk) || !player.is_playing() {
                        player.play(model, walk, true, 0.25, None, None);
                    }
                    player.set_locomotion(model, Some(run), run_weight);
                    player.set_speed(speed);
                }
                Playback::Idle { use_clip, speed } => {
                    player.set_locomotion(model, None, 0.0);
                    if use_clip && player.clip() != Some(idle) {
                        player.play(model, idle, true, 0.25, None, None);
                    }
                    player.set_speed(speed);
                }
                Playback::Release { speed } => {
                    player.set_locomotion(model, None, 0.0);
                    player.set_speed(speed);
                }
                Playback::Keep => {}
            }
        }
        let animated = player.pose(model, scratch).to_vec();
        let frame = PoseFrame {
            instance: self.instance,
            dt,
            time: self.time,
            foot_ik: self.has_foot_ik.then(FootIk::default),
            look: self.has_look.then(LookAt::default),
            look_target: self.has_look.then_some([3.0, 1.0, 2.0]),
            ..PoseFrame::default()
        };
        let mut probe = |q: loom_terrain_particles::rig::GroundQuery| {
            let n = [-0.3 * (3.0 * q.x).cos(), 1.0, -0.05];
            let l = length(n);
            Some(GroundHit {
                height: 0.1 * (3.0 * q.x).sin() + 0.05 * q.z,
                normal: [n[0] / l, n[1] / l, n[2] / l],
            })
        };
        let applied = rig.apply(&animated, frame, self.has_foot_ik.then_some(&mut probe));
        let (local, global) = if applied.is_ok() {
            (rig.local_pose().to_vec(), rig.global_pose().to_vec())
        } else {
            let mut global = vec![IDENTITY_MATRIX; animated.len()];
            model.compose(&animated, &mut global);
            (animated, global)
        };
        let mut skin = vec![IDENTITY_MATRIX; global.len()];
        model.skin(&global, &mut skin);
        (local, global, skin)
    }
}

fn composed(model: &Model<'_>, local: &[LocalPose]) -> Vec<Mat4> {
    let n = model.bind().len();
    let mut poses = vec![IDENTITY_MATRIX; n];
    for &j in model.skeleton().order() {
        let m = compose(local[j].translation, local[j].rotation, local[j].scale);
        poses[j] = match model.skeleton().parent(j) {
            Some(parent) => multiply(poses[parent], m),
            None => m,
        };
    }
    poses
}

fn bits(matrices: &[Mat4]) -> Vec<u32> {
    matrices
        .iter()
        .flat_map(|m| m.iter().flat_map(|c| c.iter().map(|v| v.to_bits())))
        .collect()
}

fn fixture_bytes() -> Vec<u8> {
    let joints = [
        JointDef {
            name: "hips".to_owned(),
            parent: -1,
            translation: [0.0; 3],
            rotation: IDENTITY,
            scale: [1.0; 3],
        },
        JointDef {
            name: "thigh".to_owned(),
            parent: 0,
            translation: [0.0, 1.0, 0.0],
            rotation: IDENTITY,
            scale: [1.0; 3],
        },
        JointDef {
            name: "shin".to_owned(),
            parent: 1,
            translation: [0.0, -0.5, 0.125],
            rotation: IDENTITY,
            scale: [1.0; 3],
        },
        JointDef {
            name: "foot".to_owned(),
            parent: 2,
            translation: [0.0, -0.5, -0.125],
            rotation: IDENTITY,
            scale: [1.0; 3],
        },
        JointDef {
            name: "head".to_owned(),
            parent: 0,
            translation: [0.0, 1.5, 0.0],
            rotation: IDENTITY,
            scale: [1.0; 3],
        },
        JointDef {
            name: "scarf".to_owned(),
            parent: 4,
            translation: [0.0, 0.0, -0.25],
            rotation: IDENTITY,
            scale: [1.0; 3],
        },
    ];
    encode_rig_payload(
        &joints,
        &[ClipDef {
            name: "walk".to_owned(),
            duration: 1.0,
            tracks: Vec::new(),
        }],
    )
}

#[test]
fn every_modifier_leaves_the_world_pose_of_every_joint() {
    let all = [
        Modifier::Springs,
        Modifier::Feet,
        Modifier::Look,
        Modifier::Locomotion,
        Modifier::Layers,
    ];
    let sets: Vec<Vec<Modifier>> = all
        .into_iter()
        .map(|m| vec![m])
        .chain(std::iter::once(all.to_vec()))
        .collect();
    for modifiers in &sets {
        for shape in [Shape::Deep, Shape::Wide, Shape::Forest] {
            for seed in 1u64..=6 {
                let mut random = RandomRig::new(seed, shape, 40, modifiers, false);
                let bytes = std::mem::take(&mut random.bytes);
                let payload = decode(&bytes, Limits::STANDARD).unwrap();
                let model = Model::new(&payload, Trust::App).unwrap();
                let mut rig = random.build_rig(&model);
                let mut player = random.init_player(&model);
                let mut scratch = Scratch::default();
                for (frame, &dt) in STEPS.iter().enumerate() {
                    let (local, global, skin) = random.step(&model, &mut player, &mut rig, &mut scratch, dt);
                    let expected = composed(&model, &local);
                    assert_eq!(bits(&global), bits(&expected), "seed={seed} frame={frame}");
                    let expected_skin: Vec<_> = expected.iter()
                        .map(|&pose| multiply(pose, IDENTITY_MATRIX))
                        .collect();
                    assert_eq!(bits(&skin), bits(&expected_skin), "seed={seed} frame={frame}");
                }
            }
        }
    }
}

#[test]
fn a_rig_that_refuses_leaves_the_animated_pose() {
    let all = [
        Modifier::Springs,
        Modifier::Feet,
        Modifier::Look,
        Modifier::Locomotion,
        Modifier::Layers,
    ];
    let sets: [&[Modifier]; 2] = [&all, &[Modifier::Look, Modifier::Springs]];
    for modifiers in sets {
        for shape in [Shape::Deep, Shape::Wide, Shape::Forest] {
            let mut random = RandomRig::new(5, shape, 40, modifiers, false);
            let bytes = std::mem::take(&mut random.bytes);
            let payload = decode(&bytes, Limits::STANDARD).unwrap();
            let model = Model::new(&payload, Trust::App).unwrap();
            let mut rig = random.build_rig(&model);
            let mut player = random.init_player(&model);
            let mut scratch = Scratch::default();
            let mut last = vec![0u32; 0];
            for time in [0.0f32, f32::NAN, 1.0, f32::INFINITY] {
                random.time = time;
                let (local, global, skin) = random.step(&model, &mut player, &mut rig, &mut scratch, 1.0 / 60.0);
                let pose = bits(&global);
                assert_ne!(pose, last);
                last = pose.clone();
                let expected = composed(&model, &local);
                assert_eq!(pose, bits(&expected), "time={time}");
                let expected_skin: Vec<_> = expected.iter()
                    .map(|&pose| multiply(pose, IDENTITY_MATRIX))
                    .collect();
                assert_eq!(bits(&skin), bits(&expected_skin), "time={time}");
            }
        }
    }
    let unbound = RandomRig::new(6, Shape::Deep, 40, &[Modifier::Look], false);
    let payload = decode(&unbound.bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let mut player = unbound.init_player(&model);
    let mut scratch = Scratch::default();
    player.advance(&model, 0.1);
    let local = player.pose(&model, &mut scratch).to_vec();
    let mut global = vec![IDENTITY_MATRIX; local.len()];
    model.compose(&local, &mut global);
    assert_eq!(bits(&global), bits(&composed(&model, &local)));
}

#[test]
fn each_spring_link_points_at_its_tail() {
    for shape in [Shape::Deep, Shape::Wide, Shape::Forest] {
        for seed in 1u64..=12 {
            let mut random = RandomRig::new(seed, shape, 40, &[Modifier::Springs], true);
            let bytes = std::mem::take(&mut random.bytes);
            let payload = decode(&bytes, Limits::STANDARD).unwrap();
            let model = Model::new(&payload, Trust::App).unwrap();
            let mut rig = random.build_rig(&model);
            let mut player = random.init_player(&model);
            let mut scratch = Scratch::default();
            for (frame, &dt) in STEPS.iter().enumerate() {
                let (_, global, _) = random.step(&model, &mut player, &mut rig, &mut scratch, dt);
                let bindings: Vec<_> = rig.spring_bindings().collect();
                let chains: Vec<_> = rig.springs().collect();
                let binding = bindings.last().unwrap();
                let (_, links) = chains.last().unwrap();
                assert!(!links.is_empty());
                let mut chain_joints: Vec<usize> = binding.links().map(|(j, _, _)| j).collect();
                chain_joints.push(binding.end);
                if dt == 0.0 || (dt > 1.0 / 120.0 && dt < 0.5) {
                    for (k, link) in links.iter().enumerate() {
                        let end = point(random.instance, translation(global[chain_joints[k + 1]]));
                        assert!(
                            length(sub(end, link.tail)) < 2e-3,
                            "seed={seed} frame={frame} link={k}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn subtrees_hold_each_joint_with_its_descendants() {
    for shape in [Shape::Deep, Shape::Wide, Shape::Forest] {
        let random = RandomRig::new(7, shape, 40, &[], false);
        let payload = decode(&random.bytes, Limits::STANDARD).unwrap();
        let model = Model::new(&payload, Trust::App).unwrap();
        let count = model.bind().len();
        for j in 0..count {
            let inside: Vec<usize> = (0..count)
                .filter(|&i| {
                    let mut cur = Some(i);
                    while let Some(node) = cur {
                        if node == j {
                            return true;
                        }
                        cur = model.skeleton().parent(node);
                    }
                    false
                })
                .collect();
            let sub = model.asset().subtree(j).unwrap();
            let mut sorted = sub.to_vec();
            sorted.sort();
            assert_eq!(sorted, inside);
            assert_eq!(sub.first().copied(), Some(j));
        }
    }
}

#[test]
fn skeletons_with_a_cycle_or_a_missing_parent_are_refused() {
    let cases: [&[i32]; 5] = [&[0], &[1, 0], &[-1, 5], &[-2], &[1, 2, 0]];
    for parents in cases {
        let joints: Vec<JointDef> = parents
            .iter()
            .enumerate()
            .map(|(i, &p)| JointDef {
                name: format!("j{i}"),
                parent: p,
                translation: [0.0; 3],
                rotation: IDENTITY,
                scale: [1.0; 3],
            })
            .collect();
        let bytes = encode_rig_payload(&joints, &[]);
        let result = decode(&bytes, Limits::STANDARD)
            .and_then(|payload| Model::new(&payload, Trust::App).map(|_| ()));
        assert!(result.is_err(), "{parents:?}");
    }
}

#[test]
fn singular_rig_with_nonzero_ground_keeps_look_and_springs() {
    let bytes = fixture_bytes();
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let parents: Vec<Option<usize>> = (0..model.bind().len())
        .map(|j| model.skeleton().parent(j))
        .collect();
    let foot = model.joint("foot").unwrap();
    let head = model.joint("head").unwrap();
    let scarf = model.joint("scarf").unwrap();
    let hips = model.joint("hips");
    let chain = [ChainBinding {
        joints: &[head, scarf],
        spring: Spring::default(),
    }];
    let mut rig = model
        .skeleton()
        .resolve(
            Targets {
                pelvis: hips,
                feet: &[foot],
                look_joints: &[head],
                chains: &chain,
                ..Targets::default()
            },
            |binding, _| Rig::new(&parents, model.bind(), binding),
        )
        .unwrap();
    let target = [1.0, 1.0, 2.0];
    let instance = compose([0.0; 3], IDENTITY, [0.0, 1.0, 1.0]);
    let mut local = model.bind().to_vec();
    let mut probes = 0usize;
    let frame = PoseFrame {
        instance,
        dt: 1.0 / 60.0,
        foot_ik: Some(FootIk::default()),
        look: Some(LookAt {
            smoothing: 0.0,
            ..LookAt::default()
        }),
        look_target: Some(target),
        ..PoseFrame::default()
    };
    rig.prepare(&local, frame).unwrap();
    let mut probe = |_: loom_terrain_particles::rig::GroundQuery| {
        probes += 1;
        Some(GroundHit {
            height: 0.2,
            normal: [0.0, 1.0, 0.0],
        })
    };
    rig.finish_allowing_skipped_foot_ik(Some(&mut probe)).unwrap();
    local.copy_from_slice(rig.local_pose());
    let animated_rotation = axis_angle(0.5, [0.0, 1.0, 0.0]);
    local[head].rotation = animated_rotation;
    rig.prepare(
        &local,
        PoseFrame {
            dt: 0.0,
            ..frame
        },
    )
    .unwrap();
    rig.finish_allowing_skipped_foot_ik(None).unwrap();
    assert_eq!(probes, 1);
    assert_eq!(rig.local_pose()[0].translation, [0.0; 3]);
    assert_ne!(rig.local_pose()[head].rotation, animated_rotation);
    assert_eq!(rig.springs().next().unwrap().1.len(), 1);
    assert!(
        rig.global_pose()
            .iter()
            .all(|m| m.iter().all(|c| c.iter().all(|v| v.is_finite())))
    );
}

#[test]
fn payload_refuses_more_than_65535_joints_even_with_raised_trust_limit() {
    let count = usize::from(u16::MAX) + 1;
    let joints: Vec<JointDef> = (0..count)
        .map(|_| JointDef {
            name: "root".to_owned(),
            parent: -1,
            translation: [0.0; 3],
            rotation: IDENTITY,
            scale: [1.0; 3],
        })
        .collect();
    let bytes = encode_rig_payload(
        &joints,
        &[ClipDef {
            name: "walk".to_owned(),
            duration: 1.0,
            tracks: Vec::new(),
        }],
    );
    let mut limits = Limits::STANDARD;
    limits.joints = count;
    let result = decode(&bytes, limits)
        .and_then(|payload| Model::new(&payload, Trust::App).map(|_| ()));
    assert_eq!(result.err(), Some(Error::LimitExceeded));
}
