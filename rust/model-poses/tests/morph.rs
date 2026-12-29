#![forbid(unsafe_code)]

use loom_model_payload::{Error, Limits, decode};
use loom_model_poses::{Layer, Model, Player, Scratch, Target};
use loom_scene_3d::Trust;

const IDENTITY_MATRIX: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

#[derive(Clone)]
struct TargetSpec {
    positions: Vec<f32>,
    normals: Vec<f32>,
}

impl TargetSpec {
    fn empty() -> Self {
        Self {
            positions: Vec::new(),
            normals: Vec::new(),
        }
    }

    fn positions(positions: Vec<f32>) -> Self {
        Self {
            positions,
            normals: Vec::new(),
        }
    }

    fn normals(normals: Vec<f32>) -> Self {
        Self {
            positions: Vec::new(),
            normals,
        }
    }
}

#[derive(Clone)]
struct MeshSpec {
    positions: Vec<f32>,
    normals: Vec<f32>,
    indices: Vec<u32>,
    name: String,
    joint_indices: Vec<u16>,
    joint_weights: Vec<f32>,
    targets: Vec<TargetSpec>,
    rest: Vec<f32>,
}

fn default_mesh(rest: Vec<f32>, targets: Option<Vec<TargetSpec>>, joint: Option<u16>) -> MeshSpec {
    let targets = targets.unwrap_or_else(|| {
        rest.iter()
            .map(|_| TargetSpec::positions(vec![0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]))
            .collect()
    });
    let joint_indices = joint
        .map(|j| (0..12).map(|k| if k % 4 == 0 { j } else { 0 }).collect())
        .unwrap_or_default();
    let joint_weights = if joint.is_some() {
        (0..12)
            .map(|k| if k % 4 == 0 { 1.0 } else { 0.0 })
            .collect()
    } else {
        Vec::new()
    };
    MeshSpec {
        positions: vec![0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        normals: vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0],
        indices: vec![0, 1, 2],
        name: String::new(),
        joint_indices,
        joint_weights,
        targets,
        rest,
    }
}

#[derive(Clone)]
struct MorphTrackSpec {
    mesh: u32,
    times: Vec<f32>,
    weights: Vec<f32>,
}

#[derive(Clone)]
struct MorphClipSpec {
    name: String,
    duration: f32,
    tracks: Vec<MorphTrackSpec>,
}

#[derive(Clone)]
struct JointTrackSpec {
    joint: u32,
    times: Vec<f32>,
    translations: Vec<f32>,
}

#[derive(Clone)]
struct AnimClipSpec {
    name: String,
    duration: f32,
    tracks: Vec<JointTrackSpec>,
}

fn clip(name: &str, weights: Vec<f32>) -> MorphClipSpec {
    clip_timed(name, vec![0.0], weights, 1.0, 0)
}

fn clip_timed(
    name: &str,
    times: Vec<f32>,
    weights: Vec<f32>,
    duration: f32,
    mesh: u32,
) -> MorphClipSpec {
    MorphClipSpec {
        name: name.to_owned(),
        duration,
        tracks: vec![MorphTrackSpec {
            mesh,
            times,
            weights,
        }],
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

fn encode_payload(
    morph_clips: &[MorphClipSpec],
    meshes: &[MeshSpec],
    joints: &[&str],
    animations: &[AnimClipSpec],
) -> Vec<u8> {
    let has_morphs = meshes.iter().any(|m| !m.targets.is_empty());
    let has_v3 = has_morphs;
    let has_v2 = has_v3 || !joints.is_empty() || meshes.iter().any(|m| !m.name.is_empty());
    let version = if has_v3 {
        3
    } else if has_v2 {
        2
    } else {
        1
    };
    let mut out = Vec::new();
    push_word(&mut out, 0x334d_4754);
    push_word(&mut out, version);
    push_word(&mut out, 0);
    push_word(&mut out, 0);
    push_word(&mut out, meshes.len() as u32);
    if has_v2 {
        push_word(&mut out, joints.len() as u32);
        push_word(&mut out, animations.len() as u32);
        push_word(&mut out, 0);
    }
    for mesh in meshes {
        push_word(&mut out, (mesh.positions.len() / 3) as u32);
        push_word(&mut out, (mesh.indices.len() / 3) as u32);
        let flags = u32::from(!mesh.normals.is_empty())
            | (u32::from(!mesh.joint_indices.is_empty()) << 2)
            | (u32::from(!mesh.name.is_empty()) << 3)
            | (u32::from(!mesh.targets.is_empty()) << 6);
        push_word(&mut out, flags);
        push_word(&mut out, u32::MAX);
        if !mesh.name.is_empty() {
            push_name(&mut out, &mesh.name);
        }
        push_floats(&mut out, &mesh.positions);
        push_floats(&mut out, &mesh.normals);
        for &j in &mesh.joint_indices {
            out.extend_from_slice(&j.to_le_bytes());
        }
        push_floats(&mut out, &mesh.joint_weights);
        if !mesh.targets.is_empty() {
            push_word(&mut out, mesh.targets.len() as u32);
            push_floats(&mut out, &mesh.rest);
            for target in &mesh.targets {
                let tflags = u32::from(!target.positions.is_empty())
                    | (u32::from(!target.normals.is_empty()) << 1);
                push_word(&mut out, tflags);
                push_floats(&mut out, &target.positions);
                push_floats(&mut out, &target.normals);
            }
        }
        for &idx in &mesh.indices {
            push_word(&mut out, idx);
        }
    }
    for &joint in joints {
        push_name(&mut out, joint);
        push_word(&mut out, u32::MAX);
        push_floats(&mut out, &[0.0, 0.0, 0.0]);
        push_floats(&mut out, &[0.0, 0.0, 0.0, 1.0]);
        push_floats(&mut out, &[1.0, 1.0, 1.0]);
        push_floats(&mut out, &IDENTITY_MATRIX);
    }
    for anim in animations {
        push_name(&mut out, &anim.name);
        push_word(&mut out, anim.duration.to_bits());
        push_word(&mut out, anim.tracks.len() as u32);
        push_word(&mut out, 0);
        for track in &anim.tracks {
            push_word(&mut out, track.joint);
            push_word(&mut out, track.times.len() as u32);
            push_word(&mut out, u32::from(!track.translations.is_empty()));
            push_floats(&mut out, &track.times);
            push_floats(&mut out, &track.translations);
        }
    }
    if has_morphs {
        push_word(&mut out, morph_clips.len() as u32);
        for mc in morph_clips {
            push_name(&mut out, &mc.name);
            push_word(&mut out, mc.duration.to_bits());
            push_word(&mut out, mc.tracks.len() as u32);
            for track in &mc.tracks {
                push_word(&mut out, track.mesh);
                push_word(&mut out, track.times.len() as u32);
                push_floats(&mut out, &track.times);
                push_floats(&mut out, &track.weights);
            }
        }
    }
    out
}

fn check_weights(player: &mut Player, model: &Model<'_>, expected: &[f32], submesh: usize) {
    let mut scratch = Scratch::default();
    player.pose(model, &mut scratch);
    let weights = player.weights(model, submesh);
    assert_eq!(weights.len(), expected.len());
    for (&a, &b) in weights.iter().zip(expected) {
        assert!((a - b).abs() <= 1e-5, "actual={a} expected={b}");
    }
}

#[test]
fn weights_interpolate_and_clamp_outside_the_keys() {
    let bytes = encode_payload(
        &[clip_timed("smile", vec![1.0, 3.0], vec![0.0, 10.0, 4.0, 20.0], 4.0, 0)],
        &[default_mesh(vec![0.0, 0.0], None, None)],
        &[],
        &[],
    );
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let mut player = Player::new(&model);
    let smile = model.clip("smile").unwrap();
    player.play(&model, smile, false, 0.0, None, None);
    for (time, weights) in [
        (-5.0, [0.0, 10.0]),
        (0.0, [0.0, 10.0]),
        (1.0, [0.0, 10.0]),
        (2.0, [2.0, 15.0]),
        (2.5, [3.0, 17.5]),
        (3.0, [4.0, 20.0]),
        (99.0, [4.0, 20.0]),
    ] {
        player.set_time(&model, time);
        check_weights(&mut player, &model, &weights, 0);
    }
}

#[test]
fn weights_loop() {
    let bytes = encode_payload(
        &[clip_timed("smile", vec![0.0, 2.0], vec![0.0, 1.0], 2.0, 0)],
        &[default_mesh(vec![0.0], None, None)],
        &[],
        &[],
    );
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let mut player = Player::new(&model);
    let smile = model.clip("smile").unwrap();
    player.play(&model, smile, true, 0.0, None, None);
    player.set_time(&model, 2.5);
    check_weights(&mut player, &model, &[0.25], 0);
    player.set_time(&model, -0.5);
    check_weights(&mut player, &model, &[0.75], 0);
    player.set_time(&model, 0.0);
    player.advance(&model, 5.0);
    check_weights(&mut player, &model, &[0.5], 0);
}

#[test]
fn crossfades_start_from_the_current_weights() {
    let bytes = encode_payload(
        &[
            clip("open", vec![1.0]),
            clip("shut", vec![0.0]),
            clip("half", vec![0.25]),
        ],
        &[default_mesh(vec![0.0], None, None)],
        &[],
        &[],
    );
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let mut player = Player::new(&model);
    let open = model.clip("open").unwrap();
    let shut = model.clip("shut").unwrap();
    let half = model.clip("half").unwrap();
    player.play(&model, open, true, 0.0, None, None);
    check_weights(&mut player, &model, &[1.0], 0);
    player.play(&model, shut, true, 1.0, None, None);
    player.advance(&model, 0.25);
    check_weights(&mut player, &model, &[0.75], 0);
    player.play(&model, half, true, 1.0, None, None);
    check_weights(&mut player, &model, &[0.75], 0);
    player.advance(&model, 0.5);
    check_weights(&mut player, &model, &[0.5], 0);
    player.advance(&model, 0.6);
    check_weights(&mut player, &model, &[0.25], 0);
}

#[test]
fn clips_without_a_track_return_to_the_rest_weights() {
    let bytes = encode_payload(
        &[
            clip("one", vec![1.0]),
            clip_timed("two", vec![0.0], vec![0.5], 1.0, 1),
        ],
        &[
            default_mesh(vec![0.2], None, None),
            default_mesh(vec![0.4], None, None),
        ],
        &[],
        &[],
    );
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let mut player = Player::new(&model);
    check_weights(&mut player, &model, &[0.2], 0);
    let one = model.clip("one").unwrap();
    let two = model.clip("two").unwrap();
    player.play(&model, one, true, 0.0, None, None);
    check_weights(&mut player, &model, &[1.0], 0);
    check_weights(&mut player, &model, &[0.4], 1);
    player.play(&model, two, true, 0.0, None, None);
    check_weights(&mut player, &model, &[0.2], 0);
    check_weights(&mut player, &model, &[0.5], 1);
    assert!(player.weights(&model, 2).is_empty());
    assert!(player.weights(&model, usize::MAX).is_empty());
}

#[test]
fn layers_mix_and_add() {
    let bytes = encode_payload(
        &[
            clip("base", vec![0.5]),
            clip("shut", vec![0.0]),
            clip_timed("nod", vec![0.0, 1.0], vec![0.2, 0.6], 1.0, 0),
        ],
        &[default_mesh(vec![0.0], None, None)],
        &[],
        &[],
    );
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let mut player = Player::new(&model);
    let base = model.clip("base").unwrap();
    let shut = model.clip("shut").unwrap();
    let nod = model.clip("nod").unwrap();
    player.play(&model, base, true, 0.0, None, None);
    player.set_layers(
        &model,
        &[Layer {
            clip: shut,
            weight: 0.5,
            joint: None,
            sync: false,
            looped: true,
            additive: false,
        }],
    );
    check_weights(&mut player, &model, &[0.25], 0);
    player.set_layers(
        &model,
        &[Layer {
            clip: shut,
            weight: 1.0,
            joint: None,
            sync: false,
            looped: true,
            additive: false,
        }],
    );
    check_weights(&mut player, &model, &[0.0], 0);
    player.set_layers(
        &model,
        &[Layer {
            clip: nod,
            weight: 0.5,
            joint: None,
            sync: false,
            looped: true,
            additive: true,
        }],
    );
    check_weights(&mut player, &model, &[0.5], 0);
    player.advance(&model, 0.5);
    check_weights(&mut player, &model, &[0.6], 0);
    player.set_layers(
        &model,
        &[Layer {
            clip: shut,
            weight: 1.0,
            joint: Some(usize::MAX),
            sync: false,
            looped: true,
            additive: false,
        }],
    );
    check_weights(&mut player, &model, &[0.5], 0);
}

#[test]
fn joint_layers_only_move_meshes_below_the_joint() {
    let both = MorphClipSpec {
        name: "smile".to_owned(),
        duration: 1.0,
        tracks: vec![
            MorphTrackSpec {
                mesh: 0,
                times: vec![0.0],
                weights: vec![1.0],
            },
            MorphTrackSpec {
                mesh: 1,
                times: vec![0.0],
                weights: vec![1.0],
            },
        ],
    };
    let bytes = encode_payload(
        &[both],
        &[
            default_mesh(vec![0.0], None, Some(0)),
            default_mesh(vec![0.0], None, Some(1)),
        ],
        &["foot", "head"],
        &[],
    );
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let mut player = Player::new(&model);
    let smile = model.clip("smile").unwrap();
    let head = model.joint("head");
    player.set_layers(
        &model,
        &[Layer {
            clip: smile,
            weight: 1.0,
            joint: head,
            sync: false,
            looped: true,
            additive: false,
        }],
    );
    check_weights(&mut player, &model, &[0.0], 0);
    check_weights(&mut player, &model, &[1.0], 1);
}

#[test]
fn morph_clips_join_the_joint_clip_of_the_same_name() {
    let walk = AnimClipSpec {
        name: "walk".to_owned(),
        duration: 1.0,
        tracks: vec![JointTrackSpec {
            joint: 0,
            times: vec![0.0, 1.0],
            translations: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        }],
    };
    let bytes = encode_payload(
        &[clip_timed("walk", vec![0.0, 2.0], vec![0.0, 1.0], 2.0, 0)],
        &[default_mesh(vec![0.0], None, Some(0))],
        &["root"],
        &[walk],
    );
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    assert_eq!(
        model.clips().iter().map(|c| c.duration()).collect::<Vec<_>>(),
        [2.0]
    );
    let mut player = Player::new(&model);
    let walk_idx = model.clip("walk").unwrap();
    player.play(&model, walk_idx, true, 0.0, None, None);
    player.set_time(&model, 1.5);
    let mut scratch = Scratch::default();
    let local = player.pose(&model, &mut scratch).to_vec();
    let mut global = vec![[[0.0; 4]; 4]; 1];
    model.compose(&local, &mut global);
    assert_eq!(player.weights(&model, 0), [0.75]);
    assert_eq!(global[0][3][0], 1.0);
}

#[test]
fn deltas_move_positions_and_normals_from_the_rest_shape() {
    let base_normals = [[0.0, 0.0, 1.0]; 3];
    let t0 = Target::from_deltas(
        3,
        &[[0.0, 0.0, 2.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]],
        &[],
        &base_normals,
    )
    .unwrap();
    let t1 = Target::from_deltas(
        3,
        &[[0.0, 0.0, 1.0], [3.0, 0.0, 0.0], [0.0, 0.0, 0.0]],
        &[[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]],
        &base_normals,
    )
    .unwrap();
    assert_eq!(
        t0.deltas().map(|(v, _, _)| v).collect::<Vec<_>>(),
        [0]
    );
    assert_eq!(
        t1.deltas().map(|(v, _, _)| v).collect::<Vec<_>>(),
        [0, 1]
    );

    let targets = vec![
        TargetSpec::positions(vec![0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        TargetSpec {
            positions: vec![0.0, 0.0, 1.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            normals: vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
        },
    ];
    let bytes = encode_payload(
        &[],
        &[default_mesh(vec![0.5, 0.0], Some(targets), None)],
        &[],
        &[],
    );
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    let sub = &model.asset().meshes[0];
    let morph = model.morph(0).unwrap();
    let mut out = Vec::new();
    assert!(!morph.apply(&[0.5, 0.0], sub, &mut out));
    assert!(!morph.apply(&[1.0], sub, &mut out));
    assert!(out.is_empty());
    let root_half = 0.5_f32.sqrt();
    for _ in 0..2 {
        assert!(morph.apply(&[1.0, 1.0], sub, &mut out));
        assert_eq!(out.iter().map(|v| v.position[2]).collect::<Vec<_>>(), [3.0, 0.0, 0.0]);
        assert_eq!(out.iter().map(|v| v.position[0]).collect::<Vec<_>>(), [0.0, 4.0, 0.0]);
        assert!((out[1].normal[1] - root_half).abs() <= 1e-6);
        assert!((out[1].normal[2] - root_half).abs() <= 1e-6);
        assert_eq!(out[2].normal[2], 1.0);
    }
    assert!(morph.apply(&[0.0, 0.0], sub, &mut out));
    assert_eq!(out.iter().map(|v| v.position[2]).collect::<Vec<_>>(), [0.0, 0.0, 0.0]);
    assert_eq!(out.iter().map(|v| v.position[0]).collect::<Vec<_>>(), [0.0, 1.0, 0.0]);
    assert_eq!(out.iter().map(|v| v.normal[2]).collect::<Vec<_>>(), [1.0, 1.0, 1.0]);
}

#[test]
fn meshes_without_targets_have_no_morph() {
    let bytes = encode_payload(&[], &[default_mesh(vec![], None, None)], &[], &[]);
    let payload = decode(&bytes, Limits::STANDARD).unwrap();
    let model = Model::new(&payload, Trust::App).unwrap();
    assert!(model.morph(0).is_none());
    let player = Player::new(&model);
    assert!(player.weights(&model, 0).is_empty());
}

fn full_payload_bytes() -> Vec<u8> {
    let bent = default_mesh(
        vec![0.5, 0.0],
        Some(vec![
            TargetSpec::positions(vec![0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
            TargetSpec {
                positions: vec![0.0, 0.0, 1.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                normals: vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            },
        ]),
        Some(0),
    );
    let still = MeshSpec {
        positions: vec![0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        normals: Vec::new(),
        indices: vec![0, 1, 2],
        name: "still".to_owned(),
        joint_indices: Vec::new(),
        joint_weights: Vec::new(),
        targets: Vec::new(),
        rest: Vec::new(),
    };
    let turned = MeshSpec {
        positions: vec![0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        normals: vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0],
        indices: vec![2, 1, 0],
        name: String::new(),
        joint_indices: Vec::new(),
        joint_weights: Vec::new(),
        targets: vec![
            TargetSpec::normals(vec![1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
            TargetSpec::empty(),
        ],
        rest: vec![0.0, 1.0],
    };
    let wave = AnimClipSpec {
        name: "wave".to_owned(),
        duration: 1.0,
        tracks: vec![JointTrackSpec {
            joint: 0,
            times: vec![0.0],
            translations: vec![1.0, 0.0, 0.0],
        }],
    };
    let tracks = vec![
        MorphTrackSpec {
            mesh: 0,
            times: vec![0.0, 0.5],
            weights: vec![0.0, 1.0, 1.0, 0.0],
        },
        MorphTrackSpec {
            mesh: 2,
            times: vec![0.0],
            weights: vec![1.0, 0.0],
        },
    ];
    encode_payload(
        &[
            MorphClipSpec {
                name: "wave".to_owned(),
                duration: 0.5,
                tracks,
            },
            clip("blink", vec![1.0, 1.0]),
        ],
        &[bent, still, turned],
        &["root"],
        &[wave],
    )
}

#[test]
fn morphs_survive_encoding() {
    let cases = [
        full_payload_bytes(),
        encode_payload(&[], &[default_mesh(vec![0.0], None, None)], &[], &[]),
        encode_payload(
            &[clip_timed("smile", vec![0.0, 1.0], vec![0.0, 1.0], 1.0, 0)],
            &[default_mesh(vec![0.0], None, None)],
            &[],
            &[],
        ),
    ];
    for data in cases {
        assert_eq!(data[4], 3);
        let read = decode(&data, Limits::STANDARD).unwrap();
        assert_eq!(read.encoded(), data);
    }
    let plain = encode_payload(&[], &[default_mesh(vec![], None, None)], &[], &[]);
    assert_eq!(plain[4], 1);
    let read_plain = decode(&plain, Limits::STANDARD).unwrap();
    assert_eq!(read_plain.encoded(), plain);
}

#[test]
fn rejects_damaged_morph_bytes() {
    let data = full_payload_bytes();
    for count in 0..data.len() {
        assert!(decode(&data[..count], Limits::STANDARD).is_err(), "{count}");
    }
    let mut with_extra = data.clone();
    with_extra.push(0);
    assert!(decode(&with_extra, Limits::STANDARD).is_err());

    let mut older = data.clone();
    older[4] = 2;
    assert!(decode(&older, Limits::STANDARD).is_err());

    for at in 8..data.len() - 3 {
        for word in [0xffff_ffff_u32, 0x7fff_ffff, 0x7fc0_0000, 0] {
            let mut damaged = data.clone();
            damaged[at..at + 4].copy_from_slice(&word.to_le_bytes());
            let Ok(read) = decode(&damaged, Limits::STANDARD) else {
                continue;
            };
            let reencoded = read.encoded();
            let roundtrip = decode(&reencoded, Limits::STANDARD).unwrap();
            assert_eq!(roundtrip.encoded(), reencoded, "{at} {word}");
        }
    }
}

#[test]
fn bounds_cover_the_whole_motion() {
    let clips = [
        clip_timed("out", vec![0.0, 1.0], vec![0.0, 3.0], 1.0, 0),
        clip_timed("back", vec![0.0, 1.0], vec![-2.0, 0.0], 1.0, 0),
    ];
    for joint in [None, Some(0u16)] {
        let joints: &[&str] = if joint.is_some() { &["root"] } else { &[] };
        let bytes = encode_payload(
            &clips,
            &[default_mesh(vec![0.0], None, joint)],
            joints,
            &[],
        );
        let payload = decode(&bytes, Limits::STANDARD).unwrap();
        let model = Model::new(&payload, Trust::App).unwrap();
        assert!(model.bounds().lo[2] <= -3.0);
        assert!(model.bounds().hi[2] >= 7.0);
        assert_eq!(model.asset().meshes[0].bounds.lo[2], -3.0);
        assert_eq!(model.asset().meshes[0].bounds.hi[2], 7.0);
        assert_eq!(model.asset().meshes[0].bounds.hi[0], 1.0);
    }
    let still_bytes = encode_payload(
        &[clip("rest", vec![0.0])],
        &[default_mesh(vec![0.0], None, None)],
        &[],
        &[],
    );
    let still_payload = decode(&still_bytes, Limits::STANDARD).unwrap();
    let still = Model::new(&still_payload, Trust::App).unwrap();
    assert_eq!(still.bounds().hi[2], 1.0);
}

#[test]
fn rejects_invalid_morphs() {
    let good = clip_timed("smile", vec![0.0, 1.0], vec![0.0, 1.0], 1.0, 0);
    let good_bytes = encode_payload(&[good.clone()], &[default_mesh(vec![0.0], None, None)], &[], &[]);
    assert!(decode(&good_bytes, Limits::STANDARD).is_ok());

    let track = good.tracks[0].clone();
    let bad: [(&str, Vec<u8>); 19] = [
        (
            "weights without targets",
            {
                let mut b = Vec::new();
                push_word(&mut b, 0x334d_4754);
                push_word(&mut b, 3);
                push_word(&mut b, 0);
                push_word(&mut b, 0);
                push_word(&mut b, 1);
                push_word(&mut b, 0);
                push_word(&mut b, 0);
                push_word(&mut b, 0);
                push_word(&mut b, 3);
                push_word(&mut b, 1);
                push_word(&mut b, 1 | (1 << 6));
                push_word(&mut b, u32::MAX);
                push_floats(&mut b, &[0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
                push_floats(&mut b, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
                push_word(&mut b, 0);
                push_word(&mut b, 0);
                push_word(&mut b, 1);
                push_word(&mut b, 2);
                push_word(&mut b, 0);
                b
            },
        ),
        (
            "short deltas",
            encode_payload(
                &[],
                &[default_mesh(vec![0.0], Some(vec![TargetSpec::positions(vec![1.0, 2.0, 3.0])]), None)],
                &[],
                &[],
            ),
        ),
        (
            "short normals",
            encode_payload(
                &[],
                &[default_mesh(vec![0.0], Some(vec![TargetSpec::normals(vec![1.0, 2.0, 3.0])]), None)],
                &[],
                &[],
            ),
        ),
        (
            "nan delta",
            encode_payload(
                &[],
                &[default_mesh(
                    vec![0.0],
                    Some(vec![TargetSpec::positions(vec![f32::NAN, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])]),
                    None,
                )],
                &[],
                &[],
            ),
        ),
        (
            "nan rest",
            encode_payload(&[], &[default_mesh(vec![f32::NAN], None, None)], &[], &[]),
        ),
        (
            "mesh out of range",
            encode_payload(
                &[clip_timed("smile", vec![0.0], vec![1.0], 1.0, 1)],
                &[default_mesh(vec![0.0], None, None)],
                &[],
                &[],
            ),
        ),
        (
            "mesh without targets",
            encode_payload(
                &[good.clone()],
                &[default_mesh(vec![], None, None), default_mesh(vec![0.0], None, None)],
                &[],
                &[],
            ),
        ),
        (
            "two tracks of a mesh",
            encode_payload(
                &[MorphClipSpec {
                    name: "smile".to_owned(),
                    duration: 1.0,
                    tracks: vec![track.clone(), track],
                }],
                &[default_mesh(vec![0.0], None, None)],
                &[],
                &[],
            ),
        ),
        (
            "no tracks",
            encode_payload(
                &[MorphClipSpec {
                    name: "smile".to_owned(),
                    duration: 1.0,
                    tracks: Vec::new(),
                }],
                &[default_mesh(vec![0.0], None, None)],
                &[],
                &[],
            ),
        ),
        (
            "same names",
            encode_payload(
                &[good.clone(), good.clone()],
                &[default_mesh(vec![0.0], None, None)],
                &[],
                &[],
            ),
        ),
        (
            "no name",
            encode_payload(&[clip("", vec![1.0])], &[default_mesh(vec![0.0], None, None)], &[], &[]),
        ),
        (
            "no keys",
            encode_payload(
                &[clip_timed("smile", vec![], vec![], 1.0, 0)],
                &[default_mesh(vec![0.0], None, None)],
                &[],
                &[],
            ),
        ),
        (
            "uneven weights",
            encode_payload(
                &[clip_timed("smile", vec![0.0, 1.0], vec![0.0, 1.0, 0.0], 1.0, 0)],
                &[default_mesh(vec![0.0], None, None)],
                &[],
                &[],
            ),
        ),
        (
            "huge weight",
            encode_payload(&[clip("smile", vec![2000.0])], &[default_mesh(vec![0.0], None, None)], &[], &[]),
        ),
        (
            "infinite weight",
            encode_payload(&[clip("smile", vec![f32::INFINITY])], &[default_mesh(vec![0.0], None, None)], &[], &[]),
        ),
        (
            "decreasing times",
            encode_payload(
                &[clip_timed("smile", vec![1.0, 0.0], vec![0.0, 1.0], 1.0, 0)],
                &[default_mesh(vec![0.0], None, None)],
                &[],
                &[],
            ),
        ),
        (
            "nan time",
            encode_payload(
                &[clip_timed("smile", vec![f32::NAN], vec![0.0], 1.0, 0)],
                &[default_mesh(vec![0.0], None, None)],
                &[],
                &[],
            ),
        ),
        (
            "late key",
            encode_payload(
                &[clip_timed("smile", vec![0.0, 2.0], vec![0.0, 1.0], 1.0, 0)],
                &[default_mesh(vec![0.0], None, None)],
                &[],
                &[],
            ),
        ),
        (
            "nan duration",
            encode_payload(
                &[clip_timed("smile", vec![0.0], vec![1.0], f32::NAN, 0)],
                &[default_mesh(vec![0.0], None, None)],
                &[],
                &[],
            ),
        ),
    ];
    for (what, bytes) in bad {
        assert_eq!(decode(&bytes, Limits::STANDARD).unwrap_err(), Error::Malformed, "{what}");
    }

    let mut limits = Limits::STANDARD;
    limits.total_keys = 1;
    assert_eq!(decode(&good_bytes, limits).unwrap_err(), Error::LimitExceeded);

    let big = encode_payload(
        &[good],
        &[default_mesh(vec![0.0; 64], None, None)],
        &[],
        &[],
    );
    let mut limits = Limits::STANDARD;
    limits.payload_bytes = 1024;
    assert_eq!(decode(&big, limits).unwrap_err(), Error::LimitExceeded);

    let many = encode_payload(
        &[],
        &[default_mesh(
            vec![0.0; 65],
            Some(vec![TargetSpec::empty(); 65]),
            None,
        )],
        &[],
        &[],
    );
    assert_eq!(decode(&many, Limits::STANDARD).unwrap_err(), Error::LimitExceeded);
}
