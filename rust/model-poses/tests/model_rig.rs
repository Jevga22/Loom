#![forbid(unsafe_code)]

use loom_model_payload::{Limits, Material as PayloadMaterial, Surface, decode};
use loom_model_poses::{FARTHEST_POSITION, Model, Player, Scratch};
use loom_scene_3d::{Bounds, ModelMaterial, Pose, Trust, demo_model};
use loom_terrain_particles::rig::{
    ChainBinding, FootIk, GroundHit, Locomotion, LocomotionFrame, LookAt, Playback, PoseFrame, Rig,
    Spring, Targets,
};
use loom_terrain_particles::rig_math::{
    IDENTITY_MATRIX, Mat4, Vec3, add, inverse, length, sub,
};

const ANKLE_HEIGHT: f32 = 0.08;
const WALK_SPEED: f32 = 1.2;

struct JointSpec<'a> {
    name: &'a str,
    parent: i32,
    translation: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
    inverse_bind: Mat4,
}

impl<'a> JointSpec<'a> {
    fn new(name: &'a str, parent: i32) -> Self {
        Self {
            name,
            parent,
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            inverse_bind: IDENTITY_MATRIX,
        }
    }
}

struct TrackSpec {
    joint: u32,
    times: Vec<f32>,
    translations: Vec<f32>,
    rotations: Vec<f32>,
    scales: Vec<f32>,
}

struct ClipSpec<'a> {
    name: &'a str,
    duration: f32,
    tracks: Vec<TrackSpec>,
}

struct MeshSpec {
    positions: Vec<f32>,
    indices: Vec<u32>,
    joint_indices: Vec<u16>,
    joint_weights: Vec<f32>,
    cards: Vec<f32>,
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

fn encode_model(meshes: &[MeshSpec], joints: &[JointSpec<'_>], clips: &[ClipSpec<'_>]) -> Vec<u8> {
    let skinned = !joints.is_empty() || meshes.iter().any(|m| !m.cards.is_empty());
    let mut out = Vec::new();
    push_word(&mut out, 0x334d_4754);
    push_word(&mut out, if skinned { 2 } else { 1 });
    push_word(&mut out, 0);
    push_word(&mut out, 0);
    push_word(&mut out, meshes.len() as u32);
    if skinned {
        push_word(&mut out, joints.len() as u32);
        push_word(&mut out, clips.len() as u32);
        push_word(&mut out, 0);
    }
    for mesh in meshes {
        push_word(&mut out, (mesh.positions.len() / 3) as u32);
        push_word(&mut out, (mesh.indices.len() / 3) as u32);
        let flags = (u32::from(!mesh.joint_indices.is_empty()) << 2)
            | (u32::from(!mesh.cards.is_empty()) << 4);
        push_word(&mut out, flags);
        push_word(&mut out, u32::MAX);
        push_floats(&mut out, &mesh.positions);
        for &j in &mesh.joint_indices {
            out.extend_from_slice(&j.to_le_bytes());
        }
        push_floats(&mut out, &mesh.joint_weights);
        push_floats(&mut out, &mesh.cards);
        for &idx in &mesh.indices {
            push_word(&mut out, idx);
        }
    }
    for joint in joints {
        push_name(&mut out, joint.name);
        push_word(&mut out, joint.parent as u32);
        push_floats(&mut out, &joint.translation);
        push_floats(&mut out, &joint.rotation);
        push_floats(&mut out, &joint.scale);
        for col in &joint.inverse_bind {
            push_floats(&mut out, col);
        }
    }
    for clip in clips {
        push_name(&mut out, clip.name);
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

fn bounds_of(points: &[Vec3]) -> [Vec3; 2] {
    let mut lo = [f32::MAX; 3];
    let mut hi = [-f32::MAX; 3];
    for &p in points {
        for axis in 0..3 {
            lo[axis] = lo[axis].min(p[axis]);
            hi[axis] = hi[axis].max(p[axis]);
        }
    }
    [lo, hi]
}

fn skin_point(p: Vec3, joints: [usize; 4], weights: [f32; 4], skin: &[Mat4]) -> Vec3 {
    let mut out = [0.0f32; 3];
    for (joint, weight) in joints.into_iter().zip(weights) {
        if weight == 0.0 {
            continue;
        }
        let m = skin[joint];
        for row in 0..3 {
            let v = m[0][row] * p[0] + m[1][row] * p[1] + m[2][row] * p[2] + m[3][row];
            out[row] += v * weight;
        }
    }
    out
}

fn triangle_positions(model: &Model<'_>, skin: &[Mat4]) -> Vec<Vec3> {
    let sub = &model.asset().meshes[0];
    sub.positions
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let j = std::array::from_fn(|k| usize::from(u16::from_le_bytes(sub.joints[i * 4 + k])));
            skin_point(p, j, sub.weights[i], skin)
        })
        .collect()
}

fn encode_triangle(
    positions: &[f32],
    joints: &[JointSpec<'_>],
    indices: [u16; 4],
    weights: [f32; 4],
    tracks: Vec<TrackSpec>,
    cards: Vec<f32>,
) -> Vec<u8> {
    let mut joint_indices = Vec::with_capacity(12);
    let mut joint_weights = Vec::with_capacity(12);
    for _ in 0..3 {
        joint_indices.extend_from_slice(&indices);
        joint_weights.extend_from_slice(&weights);
    }
    let mesh = MeshSpec {
        positions: positions.to_vec(),
        indices: vec![0, 1, 2],
        joint_indices,
        joint_weights,
        cards,
    };
    let clip = ClipSpec {
        name: "move",
        duration: 1.0,
        tracks,
    };
    encode_model(&[mesh], joints, &[clip])
}

fn parents_of(model: &Model<'_>) -> Vec<Option<usize>> {
    (0..model.bind().len())
        .map(|j| model.skeleton().parent(j))
        .collect()
}

fn demo_rig(model: &Model<'_>, targets: Targets<'_>) -> Rig {
    let parents = parents_of(model);
    model
        .skeleton()
        .resolve(targets, |binding, _| Rig::new(&parents, model.bind(), binding))
        .unwrap()
}

fn translation_matrix(position: Vec3) -> Mat4 {
    let mut m = IDENTITY_MATRIX;
    m[3] = [position[0], position[1], position[2], 1.0];
    m
}

#[test]
fn model_builds_its_skeleton_clips_and_bounds() {
    let bytes = demo_model(true);
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    assert_eq!(model.bind().len(), 26);
    let mut clip_names = model.asset().clip_names.clone();
    clip_names.sort();
    assert_eq!(clip_names, ["breathe", "idle", "jog", "walk"]);
    assert_eq!(model.asset().meshes.len(), 4);
    assert!(
        model
            .asset()
            .meshes
            .iter()
            .all(|m| !m.joints.is_empty() && (m.indices.len() / 3) * 3 == m.indices.len())
    );
    assert!(decode(&[1, 2, 3], Limits::STANDARD).is_err());
}

#[test]
fn bounds_of_a_skinned_model_match_its_vertices() {
    let mut seed = 182u32;
    let mut next = |limit: usize| -> usize {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((seed >> 16) as usize) % limit
    };
    let shares: [[f32; 4]; 4] = [
        [1.0, 0.0, 0.0, 0.0],
        [0.4, 0.6, 0.0, 0.0],
        [0.2, 0.3, 0.5, 0.0],
        [0.1, 0.2, 0.3, 0.4],
    ];
    let mut points = Vec::new();
    let mut positions = Vec::new();
    let mut weights = Vec::new();
    let mut joints = Vec::new();
    let mut strongest = Vec::new();
    let mut held: [Vec<Vec3>; 4] = Default::default();
    for i in 0..80 {
        let point = [
            (next(400) as isize - 200) as f32 / 8.0,
            (next(400) as isize - 200) as f32 / 8.0,
            (next(400) as isize - 200) as f32 / 8.0,
        ];
        let turn = next(4);
        points.push(point);
        positions.extend_from_slice(&point);
        weights.extend_from_slice(&shares[i % 4]);
        for k in 0..4 {
            let bone = (k + turn) % 4;
            joints.push(bone as u16);
            if k <= i % 4 {
                held[bone].push(point);
            }
        }
        strongest.push((i % 4 + turn) % 4);
    }
    let mut indices = Vec::new();
    let mut owned: [Vec<u32>; 4] = Default::default();
    for _ in 0..60 {
        let first = next(80);
        let tri = [first as u32, next(80) as u32, next(80) as u32];
        indices.extend_from_slice(&tri);
        owned[strongest[first]].extend_from_slice(&tri);
    }
    let origins: [Vec3; 4] = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 2.0, 0.0],
        [0.0, 0.0, -3.0],
    ];
    let names = ["j0", "j1", "j2", "j3"];
    let skeleton: Vec<JointSpec<'_>> = origins
        .iter()
        .enumerate()
        .map(|(i, &origin)| {
            let mut inv = IDENTITY_MATRIX;
            inv[3] = [-origin[0], -origin[1], -origin[2], 1.0];
            JointSpec {
                name: names[i],
                parent: -1,
                translation: origin,
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0; 3],
                inverse_bind: inv,
            }
        })
        .collect();
    let mesh = MeshSpec {
        positions,
        indices,
        joint_indices: joints,
        joint_weights: weights,
        cards: Vec::new(),
    };
    let bytes = encode_model(
        &[mesh],
        &skeleton,
        &[ClipSpec {
            name: "still",
            duration: 1.0,
            tracks: Vec::new(),
        }],
    );
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let built = &model.asset().meshes[0];
    assert_eq!([built.bounds.lo, built.bounds.hi], bounds_of(&points));
    let rank_offsets: Vec<u32> = built.triangle_offsets().collect();
    let rank_bounds = built.rank_bounds();
    let mut reach = points.clone();
    for (joint, origin) in origins.into_iter().enumerate() {
        let rank = model.skeleton().subtree(joint).start;
        let range = (rank_offsets[rank] as usize) * 3..(rank_offsets[rank + 1] as usize) * 3;
        assert_eq!(&built.indices[range], owned[joint].as_slice());
        let expected_part = bounds_of(
            &owned[joint]
                .iter()
                .map(|&idx| points[idx as usize])
                .collect::<Vec<_>>(),
        );
        let rb = rank_bounds[rank].unwrap();
        assert_eq!([rb.lo, rb.hi], expected_part);
        let mut radius = 0.0f32;
        for &p in &held[joint] {
            radius = radius.max(length(sub(p, origin)));
        }
        reach.push(sub(origin, [radius; 3]));
        reach.push(add(origin, [radius; 3]));
    }
    assert_eq!([model.bounds().lo, model.bounds().hi], bounds_of(&reach));
}

#[test]
fn a_model_with_a_position_out_of_range_is_refused() {
    let limit = FARTHEST_POSITION;
    for cards in [Vec::new(), vec![0.5, 0.0, 0.0, 0.5, 0.0, 0.0]] {
        for axis in 0..3 {
            for (value, accepted) in [
                (limit, true),
                (-limit, true),
                (limit.next_up(), false),
                ((-limit).next_down(), false),
            ] {
                let mut positions = vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
                positions[axis] = value;
                let mesh = MeshSpec {
                    positions,
                    indices: vec![0, 1, 2],
                    joint_indices: Vec::new(),
                    joint_weights: Vec::new(),
                    cards: cards.clone(),
                };
                let bytes = encode_model(&[mesh], &[], &[]);
                let result = decode(&bytes, Limits::STANDARD)
                    .and_then(|payload| Model::new(&payload, Trust::App).map(|_| ()));
                assert_eq!(result.is_ok(), accepted, "{value} {axis}");
            }
        }
    }
}

#[test]
fn skin_starts_in_the_bind_pose_before_a_clip_plays() {
    let mut inverse_bind = IDENTITY_MATRIX;
    inverse_bind[3][0] = -5.0;
    let bytes = encode_triangle(
        &[4.0, -1.0, 0.0, 6.0, -1.0, 0.0, 6.0, 1.0, 0.0],
        &[
            JointSpec {
                translation: [5.0, 0.0, 0.0],
                ..JointSpec::new("root", -1)
            },
            JointSpec {
                scale: [0.0; 3],
                inverse_bind,
                ..JointSpec::new("part", 0)
            },
        ],
        [1, 0, 0, 0],
        [1.0, 0.0, 0.0, 0.0],
        vec![TrackSpec {
            joint: 1,
            times: vec![0.0, 1.0],
            translations: Vec::new(),
            rotations: Vec::new(),
            scales: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        }],
        Vec::new(),
    );
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let mut player = Player::new(&model);
    let mut scratch = Scratch::default();
    let mut skin = vec![IDENTITY_MATRIX; 2];
    player.evaluate(&model, &mut scratch, &mut skin);
    assert_eq!(triangle_positions(&model, &skin), [[5.0, 0.0, 0.0]; 3]);
    let collapsed = model.posed_bounds(&skin, |_| false).unwrap();
    assert_eq!(collapsed.lo, collapsed.hi);
    let move_clip = model.clip("move").unwrap();
    player.play(&model, move_clip, false, 0.0, None, Some(1.0));
    player.evaluate(&model, &mut scratch, &mut skin);
    assert_eq!(
        triangle_positions(&model, &skin),
        [[4.0, -1.0, 0.0], [6.0, -1.0, 0.0], [6.0, 1.0, 0.0]]
    );
}

#[test]
fn animated_bounds_do_not_depend_on_the_bind_scale() {
    let build = |s: [f32; 3]| {
        let mut inv = IDENTITY_MATRIX;
        inv[0][0] = 1.0 / s[0];
        inv[1][1] = 1.0 / s[1];
        inv[2][2] = 1.0 / s[2];
        encode_triangle(
            &[-1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0],
            &[JointSpec {
                scale: s,
                inverse_bind: inv,
                ..JointSpec::new("moving", -1)
            }],
            [0, 0, 0, 0],
            [1.0, 0.0, 0.0, 0.0],
            vec![TrackSpec {
                joint: 0,
                times: vec![0.0, 1.0],
                translations: vec![0.0, 0.0, 0.0, 10.0, 0.0, 0.0],
                rotations: Vec::new(),
                scales: Vec::new(),
            }],
            Vec::new(),
        )
    };
    let ref_bytes = build([1.0; 3]);
    let ref_payload = decode(&ref_bytes, Limits::STANDARD).unwrap();
    let reference = Model::new(&ref_payload, Trust::App).unwrap();
    for s in [[0.01; 3], [100.0; 3], [-2.0, 0.25, 4.0]] {
        let bytes = build(s);
        let payload = decode(&bytes, Limits::STANDARD).unwrap();
        let scaled = Model::new(&payload, Trust::App).unwrap();
        assert!(length(sub(scaled.bounds().lo, reference.bounds().lo)) < 0.001);
        assert!(length(sub(scaled.bounds().hi, reference.bounds().hi)) < 0.001);
        let mut player = Player::new(&scaled);
        let mut scratch = Scratch::default();
        let mut skin = vec![IDENTITY_MATRIX; 1];
        player.play(&scaled, scaled.clip("move").unwrap(), false, 0.0, None, Some(1.0));
        player.evaluate(&scaled, &mut scratch, &mut skin);
        let vertex = triangle_positions(&scaled, &skin)[1];
        assert!((vertex[0] - 11.0).abs() <= 0.001);
        assert!(scaled.bounds().hi[0] + 0.001 >= vertex[0]);
    }
}

#[test]
fn animated_bounds_contain_mixed_skin_weights() {
    let bytes = encode_triangle(
        &[-1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0],
        &[JointSpec::new("base", -1), JointSpec::new("accent", 0)],
        [0, 1, 0, 0],
        [0.995, 0.005, 0.0, 0.0],
        vec![TrackSpec {
            joint: 1,
            times: vec![0.0, 1.0],
            translations: Vec::new(),
            rotations: Vec::new(),
            scales: vec![1.0, 1.0, 1.0, 500.0, -30.0, 2.0],
        }],
        Vec::new(),
    );
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let mut player = Player::new(&model);
    let mut scratch = Scratch::default();
    let mut skin = vec![IDENTITY_MATRIX; 2];
    player.play(&model, model.clip("move").unwrap(), false, 0.0, None, None);
    for t in [0.0f32, 0.5, 1.0] {
        player.set_time(&model, t);
        player.evaluate(&model, &mut scratch, &mut skin);
        for position in triangle_positions(&model, &skin) {
            for axis in 0..3 {
                assert!(position[axis] + 0.001 >= model.bounds().lo[axis]);
                assert!(position[axis] - 0.001 <= model.bounds().hi[axis]);
            }
        }
    }
}

#[test]
fn animated_bounds_skip_unused_joints_but_keep_point_influences() {
    let bytes = encode_triangle(
        &[0.0; 9],
        &[
            JointSpec {
                translation: [100.0, 0.0, 0.0],
                ..JointSpec::new("parent", -1)
            },
            JointSpec {
                translation: [-100.0, 0.0, 0.0],
                ..JointSpec::new("child", 0)
            },
        ],
        [1, 0, 0, 0],
        [1.0, 0.0, 0.0, 0.0],
        vec![TrackSpec {
            joint: 1,
            times: vec![0.0, 1.0],
            translations: vec![-100.0, 0.0, 0.0, -90.0, 0.0, 0.0],
            rotations: Vec::new(),
            scales: Vec::new(),
        }],
        Vec::new(),
    );
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let mut player = Player::new(&model);
    let mut scratch = Scratch::default();
    let mut skin = vec![IDENTITY_MATRIX; 2];
    player.play(&model, model.clip("move").unwrap(), false, 0.0, None, Some(1.0));
    player.evaluate(&model, &mut scratch, &mut skin);
    assert_eq!(triangle_positions(&model, &skin), [[10.0, 0.0, 0.0]; 3]);
    assert_eq!(model.bounds().lo, [0.0; 3]);
    assert_eq!(model.bounds().hi, [10.0, 0.0, 0.0]);
}

#[test]
fn animated_bounds_contain_accepted_skin_weight_totals() {
    for origin in [-1000.0f32, 1000.0] {
        let mut inverse_bind = IDENTITY_MATRIX;
        inverse_bind[0][0] = 0.01;
        inverse_bind[1][1] = 0.01;
        inverse_bind[2][2] = 0.01;
        inverse_bind[3][0] = -origin / 100.0;
        for weight in [0.99f32, 1.01] {
            let bytes = encode_triangle(
                &[
                    origin - 1.0,
                    -1.0,
                    0.0,
                    origin + 1.0,
                    -1.0,
                    0.0,
                    origin + 1.0,
                    1.0,
                    0.0,
                ],
                &[JointSpec {
                    translation: [origin, 0.0, 0.0],
                    scale: [100.0; 3],
                    inverse_bind,
                    ..JointSpec::new("moving", -1)
                }],
                [0, 0, 0, 0],
                [weight, 0.0, 0.0, 0.0],
                vec![TrackSpec {
                    joint: 0,
                    times: vec![0.0, 1.0],
                    translations: vec![origin, 0.0, 0.0, origin + 10.0, 0.0, 0.0],
                    rotations: Vec::new(),
                    scales: Vec::new(),
                }],
                Vec::new(),
            );
            let payload = decode(&bytes, Limits::STANDARD).unwrap();
            let model = Model::new(&payload, Trust::App).unwrap();
            let mut player = Player::new(&model);
            let mut scratch = Scratch::default();
            let mut skin = vec![IDENTITY_MATRIX; 1];
            player.play(&model, model.clip("move").unwrap(), false, 0.0, None, None);
            for time in [0.0f32, 1.0] {
                player.set_time(&model, time);
                player.evaluate(&model, &mut scratch, &mut skin);
                let points = triangle_positions(&model, &skin);
                assert!((points[1][0] - (origin + 1.0 + 10.0 * time) * weight).abs() <= 0.001);
                assert!(points[0][0] + 0.001 >= model.bounds().lo[0]);
                assert!(points[1][0] - 0.001 <= model.bounds().hi[0]);
            }
        }
    }
    let static_bytes = encode_model(
        &[MeshSpec {
            positions: vec![-1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0],
            indices: vec![0, 1, 2],
            joint_indices: Vec::new(),
            joint_weights: Vec::new(),
            cards: Vec::new(),
        }],
        &[],
        &[],
    );
    let static_payload = decode(&static_bytes, Limits::STANDARD).unwrap();
    let static_model = Model::new(&static_payload, Trust::App).unwrap();
    assert_eq!(static_model.bounds().lo, [-1.0, -1.0, 0.0]);
    assert_eq!(static_model.bounds().hi, [1.0, 1.0, 0.0]);
}

#[test]
fn animated_bounds_keep_the_reach_of_skinned_cards() {
    let mut inv = IDENTITY_MATRIX;
    inv[0][0] = 0.01;
    inv[1][1] = 0.01;
    inv[2][2] = 0.01;
    let bytes = encode_triangle(
        &[-1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0],
        &[JointSpec {
            scale: [100.0; 3],
            inverse_bind: inv,
            ..JointSpec::new("moving", -1)
        }],
        [0, 0, 0, 0],
        [1.0, 0.0, 0.0, 0.0],
        vec![TrackSpec {
            joint: 0,
            times: vec![0.0, 1.0],
            translations: vec![0.0, 0.0, 0.0, 100.0, 0.0, 0.0],
            rotations: Vec::new(),
            scales: Vec::new(),
        }],
        vec![0.0, 0.0, 3.0, 4.0, 0.0, 0.0],
    );
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let mut player = Player::new(&model);
    let mut scratch = Scratch::default();
    let mut skin = vec![IDENTITY_MATRIX; 1];
    player.play(&model, model.clip("move").unwrap(), false, 0.0, None, Some(1.0));
    player.evaluate(&model, &mut scratch, &mut skin);
    let position = triangle_positions(&model, &skin)[1];
    let packed = model.asset().meshes[0].cards[1];
    let dx = f32::from(packed as u16 as i16) / 1024.0;
    let dy = f32::from((packed >> 16) as u16 as i16) / 1024.0;
    assert!((position[0] - 101.0).abs() <= 0.001);
    assert_eq!([dx, dy, 0.0], [3.0, 4.0, 0.0]);
    let right = [0.6f32, -0.8, 0.0];
    let up = [0.8f32, 0.6, 0.0];
    for s in [[1.0; 3], [2.0, 0.25, 3.0], [2.0, 0.0, 1.0]] {
        let mut diag = IDENTITY_MATRIX;
        diag[0][0] = s[0];
        diag[1][1] = s[1];
        diag[2][2] = s[2];
        let world = Bounds {
            lo: model.bounds().lo,
            hi: model.bounds().hi,
        }
        .placed(diag);
        let corner_x = position[0] * s[0] + (right[0] * dx + up[0] * dy) * s[0].abs();
        assert!(corner_x <= world.hi[0]);
    }
}

#[test]
fn material_names_drop_their_copy_number() {
    let key = |name: &'static str| {
        let m = PayloadMaterial {
            surface: Surface::default(),
            normal: None,
            finish: None,
            name,
            color: [1.0; 4],
            metalness: 0.0,
            roughness: 0.5,
            texture: -1,
            lighting: 1,
            double_sided: false,
        };
        ModelMaterial::from(&m).glyph_key
    };
    assert_eq!(key("Skin.001"), "skin");
    assert_eq!(key(" Leather.12 "), "leather");
    assert_eq!(key("v1.5a"), "v1.5a");
    assert_eq!(key("stone."), "stone.");
}

#[test]
fn generated_normals_follow_small_triangles() {
    for edge in [1.0f32, 0.0005, 0.000001] {
        let bytes = encode_model(
            &[MeshSpec {
                positions: vec![0.0, 0.0, 0.0, 0.0, edge, 0.0, 0.0, 0.0, edge],
                indices: vec![0, 1, 2],
                joint_indices: Vec::new(),
                joint_weights: Vec::new(),
                cards: Vec::new(),
            }],
            &[],
            &[],
        );
        let payload = decode(&bytes, Limits::STANDARD).unwrap();
        let model = Model::new(&payload, Trust::App).unwrap();
        for &n in &model.asset().meshes[0].normals {
            assert!(length(sub(n, [1.0, 0.0, 0.0])) <= 1e-5, "{edge}");
        }
    }
    for back in [[0u32, 2, 1], [2, 1, 0], [1, 0, 2]] {
        let mut indices = vec![0, 1, 2];
        indices.extend_from_slice(&back);
        let bytes = encode_model(
            &[MeshSpec {
                positions: vec![0.1, 0.2, 0.3, 1.7, 0.4, 0.9, 0.3, 1.1, 0.6],
                indices,
                joint_indices: Vec::new(),
                joint_weights: Vec::new(),
                cards: Vec::new(),
            }],
            &[],
            &[],
        );
        let payload = decode(&bytes, Limits::STANDARD).unwrap();
        let model = Model::new(&payload, Trust::App).unwrap();
        for &n in &model.asset().meshes[0].normals {
            assert_eq!(n, [0.0, 1.0, 0.0], "{back:?}");
        }
    }
}

#[test]
fn feet_stand_on_the_ground_under_each_of_them() {
    let bytes = demo_model(true);
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let foot_l = model.joint("foot_L").unwrap();
    let foot_r = model.joint("foot_R").unwrap();
    let hips = model.joint("hips");
    let mut rig = demo_rig(
        &model,
        Targets {
            pelvis: hips,
            feet: &[foot_l, foot_r],
            ..Targets::default()
        },
    );
    let mut player = Player::new(&model);
    let mut scratch = Scratch::default();
    let idle = model.clip("idle").unwrap();
    player.play(&model, idle, true, 0.0, Some(0.0), None);
    let local = player.pose(&model, &mut scratch).to_vec();
    let mut probe = |q: loom_terrain_particles::rig::GroundQuery| {
        Some(GroundHit {
            height: if q.x > 0.0 { 0.2 } else { 0.0 },
            normal: [0.0, 1.0, 0.0],
        })
    };
    rig.apply(
        &local,
        PoseFrame {
            instance: IDENTITY_MATRIX,
            dt: 0.0,
            foot_ik: Some(FootIk::default()),
            ..PoseFrame::default()
        },
        Some(&mut probe),
    )
    .unwrap();
    let globals = rig.global_pose();
    assert!((globals[foot_l][3][1] - (0.2 + ANKLE_HEIGHT)).abs() <= 0.01);
    assert!((globals[foot_r][3][1] - ANKLE_HEIGHT).abs() <= 0.01);
    let thigh_l = model.joint("thigh_L").unwrap();
    let shin_l = model.joint("shin_L").unwrap();
    let hip = [globals[thigh_l][3][0], globals[thigh_l][3][1], globals[thigh_l][3][2]];
    let knee = [globals[shin_l][3][0], globals[shin_l][3][1], globals[shin_l][3][2]];
    assert!((length(sub(knee, hip)) - length([0.0, 0.42, -0.01])).abs() <= 1e-3);
    assert!(knee[2] > 0.02);
}

#[test]
fn head_turns_to_the_target_and_stops_at_its_limit() {
    let bytes = demo_model(true);
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let head = model.joint("head").unwrap();
    let neck = model.joint("neck").unwrap();
    let spine3 = model.joint("spine_3").unwrap();
    let hips = model.joint("hips");
    let yaw = |target: Vec3| -> f32 {
        let mut rig = demo_rig(
            &model,
            Targets {
                pelvis: hips,
                look_joints: &[head, neck, spine3],
                ..Targets::default()
            },
        );
        let mut player = Player::new(&model);
        let mut scratch = Scratch::default();
        player.play(&model, model.clip("idle").unwrap(), true, 0.0, Some(0.0), None);
        let local = player.pose(&model, &mut scratch).to_vec();
        rig.apply(
            &local,
            PoseFrame {
                instance: IDENTITY_MATRIX,
                dt: 0.0,
                look: Some(LookAt {
                    smoothing: 0.0,
                    ..LookAt::default()
                }),
                look_target: Some(target),
                ..PoseFrame::default()
            },
            None,
        )
        .unwrap();
        let forward = rig.global_pose()[head][2];
        forward[0].atan2(forward[2]) * 180.0 / std::f32::consts::PI
    };
    assert!((yaw([1.73, 1.65, 3.0]) - 30.0).abs() <= 2.0);
    assert!((yaw([5.0, 1.65, 0.01]) - 70.0).abs() <= 2.0);
}

#[test]
fn locomotion_picks_the_clip_from_the_measured_speed() {
    let bytes = demo_model(true);
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let walk = model.clip("walk").unwrap();
    let jog = model.clip("jog").unwrap();
    let idle = model.clip("idle").unwrap();
    let walk_duration = Some(model.clips()[walk].duration());
    let run_duration = Some(model.clips()[jog].duration());
    let hips = model.joint("hips");
    let spine1 = model.joint("spine_1");

    let run = |target_speed: f32| -> Player {
        let mut rig = demo_rig(
            &model,
            Targets {
                pelvis: hips,
                lean_joint: spine1,
                locomotion: true,
                ..Targets::default()
            },
        );
        let mut player = Player::new(&model);
        let mut scratch = Scratch::default();
        let config = Some(Locomotion::default());
        for frame in 0..120 {
            let pos = [0.0, 0.0, frame as f32 / 60.0 * target_speed];
            let playback = rig
                .step_locomotion(
                    config,
                    LocomotionFrame {
                        position: pos,
                        instance: translation_matrix(pos),
                        dt: 1.0 / 60.0,
                        managed: true,
                        playback_speed: None,
                        walk_duration,
                        run_duration,
                        idle_available: true,
                    },
                )
                .unwrap();
            match playback {
                Playback::Move { run_weight, speed } => {
                    if player.clip() != Some(walk) || !player.is_playing() {
                        player.play(&model, walk, true, 0.25, None, None);
                    }
                    player.set_locomotion(&model, Some(jog), run_weight);
                    player.set_speed(speed);
                }
                Playback::Idle { use_clip, speed } => {
                    player.set_locomotion(&model, None, 0.0);
                    if use_clip && player.clip() != Some(idle) {
                        player.play(&model, idle, true, 0.25, None, None);
                    }
                    player.set_speed(speed);
                }
                Playback::Release { speed } => {
                    player.set_locomotion(&model, None, 0.0);
                    player.set_speed(speed);
                }
                Playback::Keep => {}
            }
            let local = player.pose(&model, &mut scratch).to_vec();
            rig.apply(
                &local,
                PoseFrame {
                    instance: translation_matrix(pos),
                    dt: 1.0 / 60.0,
                    ..PoseFrame::default()
                },
                None,
            )
            .unwrap();
            player.advance(&model, 1.0 / 60.0);
        }
        assert!((rig.locomotion().speed() - target_speed).abs() <= 0.05);
        player
    };

    assert_eq!(run(0.0).clip(), Some(idle));
    let walking = run(WALK_SPEED);
    assert_eq!(walking.clip(), Some(walk));
    assert!((walking.speed() - 1.0).abs() <= 0.05);
}

#[test]
fn spring_chain_keeps_its_bone_lengths() {
    let scarf: [Vec3; 5] = [
        [0.0, 1.46, -0.1],
        [0.0, 1.34, -0.13],
        [0.0, 1.22, -0.15],
        [0.0, 1.1, -0.16],
        [0.0, 0.98, -0.17],
    ];
    let bytes = demo_model(true);
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let joints: [usize; 5] = [
        model.joint("scarf_1").unwrap(),
        model.joint("scarf_2").unwrap(),
        model.joint("scarf_3").unwrap(),
        model.joint("scarf_4").unwrap(),
        model.joint("scarf_5").unwrap(),
    ];
    let chain = [ChainBinding {
        joints: &joints,
        spring: Spring {
            wind: [4.0, 0.0, 1.0],
            ..Spring::default()
        },
    }];
    let mut rig = demo_rig(
        &model,
        Targets {
            pelvis: model.joint("hips"),
            chains: &chain,
            ..Targets::default()
        },
    );
    let mut player = Player::new(&model);
    let mut scratch = Scratch::default();
    player.play(&model, model.clip("idle").unwrap(), true, 0.0, None, None);
    for frame in 0..90 {
        let local = player.pose(&model, &mut scratch).to_vec();
        let pos = [(frame as f32 / 9.0).sin(), 0.0, 0.0];
        rig.apply(
            &local,
            PoseFrame {
                instance: translation_matrix(pos),
                dt: 1.0 / 60.0,
                ..PoseFrame::default()
            },
            None,
        )
        .unwrap();
        let globals = rig.global_pose();
        for link in 1..5 {
            let a = [
                globals[joints[link - 1]][3][0],
                globals[joints[link - 1]][3][1],
                globals[joints[link - 1]][3][2],
            ];
            let b = [
                globals[joints[link]][3][0],
                globals[joints[link]][3][1],
                globals[joints[link]][3][2],
            ];
            let bound = sub(scarf[link], scarf[link - 1]);
            assert!((length(sub(b, a)) - length(bound)).abs() <= 1e-3);
        }
    }
}

#[test]
fn transforms_undo_themselves() {
    let transform = Pose {
        position: [1.0, 2.0, 3.0],
        rotation: [0.0, 90.0, 0.0],
        scale: [2.0, 1.0, 1.0],
    }
    .matrix();
    let mul4 = |m: Mat4, v: [f32; 4]| -> [f32; 4] {
        std::array::from_fn(|row| {
            m[0][row] * v[0] + m[1][row] * v[1] + m[2][row] * v[2] + m[3][row] * v[3]
        })
    };
    let corner = mul4(transform, [0.5, 0.5, 0.5, 1.0]);
    for (actual, expected) in corner[..3].iter().zip([1.5f32, 2.5, 2.0]) {
        assert!((actual - expected).abs() <= 1e-5);
    }
    let back = mul4(inverse(transform).unwrap(), corner);
    for (actual, expected) in back.iter().zip([0.5f32, 0.5, 0.5, 1.0]) {
        assert!((actual - expected).abs() <= 1e-5);
    }
}
