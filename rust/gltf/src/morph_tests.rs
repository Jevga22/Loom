use super::checks::{NORMALIZED, assert_limited, assert_malformed, floats, instanced};
use super::encoded_payload;
use super::testing::{Writer, payload, standard};
use loom_model_payload::{Limits, Mesh, Model, decode};

const RAISED: [f32; 9] = [0., 0., 2., 0., 0., 0., 0., 0., 0.];
const SHIFTED: [f32; 9] = [0., 0., 0., 3., 0., 0., 0., 0., 0.];
const TURNED: [f32; 9] = [1., 0., 0., 0., 0., 0., 0., 0., 0.];
const MISCOUNTED: &str = "output count does not match its input and morph targets";
const UNORDERED: &str = "times are negative or decreasing";

fn morphed(targets: &[&[f32]], normals: Option<&[f32]>, mesh: &str, node: &str) -> Writer {
    let mut w = Writer::default();
    let position = w.bounded(&[0., 0., 0., 1., 0., 0., 0., 1., 0.], "VEC3");
    let mut attributes = format!(r#""POSITION":{position}"#);
    if normals.is_some() {
        let normal = w.floats(&[0., 0., 1.].repeat(3), "VEC3");
        attributes += &format!(r#","NORMAL":{normal}"#);
    }
    let targets: Vec<_> = targets
        .iter()
        .map(|deltas| {
            let moves = w.floats(deltas, "VEC3");
            let turns = normals.map_or_else(String::new, |n| {
                format!(r#","NORMAL":{}"#, w.floats(n, "VEC3"))
            });
            format!(r#"{{"POSITION":{moves}{turns}}}"#)
        })
        .collect();
    w.meshes = vec![format!(
        r#"{{"primitives":[{{"attributes":{{{attributes}}},"targets":[{}]}}]{mesh}}}"#,
        targets.join(",")
    )];
    w.nodes = vec![format!(r#"{{"mesh":0{node}}}"#)];
    w.scene_nodes = vec![0];
    w
}

fn raised() -> Writer {
    morphed(&[&RAISED], None, "", "")
}

fn sampler(w: &mut Writer, times: &[f32], weights: &[f32], interpolation: &str) -> String {
    let input = w.floats(times, "SCALAR");
    let output = w.floats(weights, "SCALAR");
    format!(r#"{{"input":{input},"output":{output},"interpolation":"{interpolation}"}}"#)
}

fn clip(name: &str, samplers: &str, node: usize, more: &str) -> String {
    format!(
        r#"{{"name":"{name}","samplers":[{samplers}],"channels":[{{"sampler":0,"target":{{"node":{node},"path":"weights"}}}}{more}]}}"#
    )
}

fn animate(w: &mut Writer, times: &[f32], weights: &[f32], interpolation: &str, node: usize) {
    let sampler = sampler(w, times, weights, interpolation);
    w.animations.push(clip("blink", &sampler, node, ""));
}

fn blinking(mut w: Writer) -> Writer {
    animate(&mut w, &[0., 1.], &[0., 1.], "LINEAR", 0);
    w
}

fn model(bytes: &[u8]) -> Model<'_> {
    decode(bytes, Limits::STANDARD).unwrap()
}

fn track(w: &Writer) -> (Vec<f32>, Vec<f32>) {
    let bytes = payload(&w.glb()).unwrap();
    let model = model(&bytes);
    let track = &model.morph_clips()[0].tracks[0];
    (floats(track.times), floats(track.weights))
}

fn each<T>(model: &Model<'_>, read: impl Fn(&Mesh<'_>) -> T) -> Vec<T> {
    model.meshes().iter().map(read).collect()
}

fn tracked(model: &Model<'_>) -> Vec<u32> {
    let tracks = model.morph_clips()[0].tracks.iter();
    tracks.map(|t| t.mesh).collect()
}

#[track_caller]
fn assert_close(found: &[f32], expected: &[f32]) {
    assert_eq!(found.len(), expected.len());
    for (a, b) in found.iter().zip(expected) {
        assert!((a - b).abs() <= 1e-5, "{found:?} {expected:?}");
    }
}

#[test]
fn linear_weights_keep_every_target() {
    let mut w = morphed(&[&RAISED, &SHIFTED], None, "", "");
    animate(&mut w, &[0., 1.], &[0., 1., 0.5, 0.25], "LINEAR", 0);
    let bytes = payload(&w.glb()).unwrap();
    let model = model(&bytes);
    assert_eq!(model.morph_clips().len(), 1);
    let clip = &model.morph_clips()[0];
    assert_eq!((clip.name, clip.duration), ("blink", 1.));
    assert_eq!(tracked(&model), [0]);
    assert_eq!(track(&w), (vec![0., 1.], vec![0., 1., 0.5, 0.25]));
    let mesh = &model.meshes()[0];
    let targets: Vec<_> = mesh.targets.iter().map(|t| floats(t.positions)).collect();
    assert_eq!(targets, [RAISED, SHIFTED]);
    assert_eq!(floats(mesh.morph_weights), [0., 0.]);
    assert!(model.clips().is_empty());
}

#[test]
fn step_weights_hold_until_the_next_key() {
    let mut w = raised();
    animate(&mut w, &[0., 1.], &[0.25, 0.75], "STEP", 0);
    let (times, weights) = track(&w);
    assert_close(&times, &[0., 0.9999, 1.]);
    assert_eq!(weights, [0.25, 0.25, 0.75]);
}

#[test]
fn cubic_weights_scale_tangents_by_the_interval_of_their_keys() {
    let mut w = morphed(&[&RAISED, &SHIFTED], None, "", "");
    let values = [9., 9., 0., 0., 1., 0., 0., -1., 1., 0., 9., 9.];
    animate(&mut w, &[0., 2.], &values, "CUBICSPLINE", 0);
    let (times, weights) = track(&w);
    for (time, expected) in [
        (0., [0., 0.]),
        (0.5, [0.4375, 0.09375]),
        (1., [0.75, 0.25]),
        (1.5, [0.9375, 0.28125]),
        (2., [1., 0.]),
    ] {
        let key = times.iter().position(|t| *t == time).unwrap();
        assert_close(&weights[key * 2..key * 2 + 2], &expected);
    }
}

#[test]
fn normalized_integer_weights_are_read() {
    let mut w = raised();
    let input = w.floats(&[0., 1.], "SCALAR");
    let output = w.typed(&[0, 255], 5121, 2, "SCALAR", NORMALIZED);
    let sampler = format!(r#"{{"input":{input},"output":{output}}}"#);
    w.animations = vec![clip("blink", &sampler, 0, "")];
    assert_eq!(track(&w).1, [0., 1.]);
}

#[test]
fn morphs_without_a_clip_stay_baked() {
    let source = || morphed(&[&RAISED], None, r#","weights":[0.5]"#, "");
    let bytes = payload(&source().glb()).unwrap();
    let still = model(&bytes);
    let mesh = &still.meshes()[0];
    let raised = [0., 0., 1., 1., 0., 0., 0., 1., 0.];
    assert_eq!(floats(mesh.positions), raised);
    assert!(mesh.targets.is_empty());
    assert!(floats(mesh.morph_weights).is_empty());
    assert!(still.morph_clips().is_empty());
    assert_ne!(bytes[4..8], 3u32.to_le_bytes());
    let bytes = payload(&blinking(source()).glb()).unwrap();
    let moving = model(&bytes);
    assert_eq!(floats(moving.meshes()[0].morph_weights), [0.5]);
    let rest = |mesh: &Mesh<'_>| {
        let Mesh {
            targets: _,
            morph_weights: _,
            colors,
            name,
            joint_indices,
            joint_weights,
            cards,
            positions,
            normals,
            texcoords,
            material,
            indices,
        } = mesh;
        let vertices = [positions, normals, texcoords, cards, joint_weights, indices];
        format!("{vertices:?} {colors:?} {name} {joint_indices:?} {material}")
    };
    assert_eq!(each(&moving, rest), each(&still, rest));
    assert_eq!(
        format!("{:?}", moving.materials()),
        format!("{:?}", still.materials())
    );
    assert!(moving.textures().is_empty() && still.textures().is_empty());
    assert!(moving.joints().is_empty() && still.joints().is_empty());
    assert!(moving.clips().is_empty() && still.clips().is_empty());
}

#[test]
fn only_the_animated_node_of_a_shared_mesh_keeps_targets() {
    let mut w = morphed(&[&RAISED], None, r#","weights":[0.5]"#, "");
    w.nodes.push(r#"{"mesh":0,"weights":[1]}"#.into());
    w.scene_nodes = vec![0, 1];
    animate(&mut w, &[0., 1.], &[0., 1.], "LINEAR", 1);
    let bytes = payload(&w.glb()).unwrap();
    let model = model(&bytes);
    assert_eq!(each(&model, |m| m.targets.len()), [0, 1]);
    assert_eq!(each(&model, |m| floats(m.positions)[2]), [1., 2.]);
    assert_eq!(floats(model.meshes()[1].morph_weights), [1.]);
    assert_eq!(tracked(&model), [1]);
}

#[test]
fn node_transforms_bake_into_the_deltas() {
    for (scale, moves, turns) in [
        ("[2,1,1]", [2., 0., 0.], [0.5, 0., 0.]),
        ("[-1,1,1]", [-1., 0., 0.], [-1., 0., 0.]),
    ] {
        let node = format!(r#","scale":{scale}"#);
        let w = blinking(morphed(&[&TURNED], Some(&TURNED), "", &node));
        let bytes = payload(&w.glb()).unwrap();
        let model = model(&bytes);
        let mesh = &model.meshes()[0];
        assert_close(&floats(mesh.normals)[..3], &[0., 0., 1.]);
        assert_close(&floats(mesh.targets[0].positions)[..3], &moves);
        assert_close(&floats(mesh.targets[0].normals)[..3], &turns);
    }
}

#[test]
fn every_instance_gets_its_own_track() {
    let mut w = raised();
    let scale = w.floats(&[1., 1., 1., 1., 1., 3.], "VEC3");
    w.nodes[0] = instanced(r#""mesh":0,"#, &format!(r#""SCALE":{scale}"#));
    let bytes = payload(&blinking(w).glb()).unwrap();
    let model = model(&bytes);
    let raised = each(&model, |m| floats(m.targets[0].positions)[2]);
    assert_eq!(raised, [2., 6.]);
    assert_eq!(tracked(&model), [0, 1]);
}

#[test]
fn instances_that_share_a_turn_keep_their_deltas() {
    let mut w = morphed(&[&TURNED], Some(&TURNED), "", "");
    let scale = w.floats(&[-2., 1., 1., -2., 1., 1., 1., 1., 1.], "VEC3");
    let place = w.floats(&[0., 0., 0., 5., 0., 0., 9., 0., 0.], "VEC3");
    w.nodes[0] = instanced(
        r#""mesh":0,"#,
        &format!(r#""SCALE":{scale},"TRANSLATION":{place}"#),
    );
    let bytes = payload(&blinking(w).glb()).unwrap();
    let model = model(&bytes);
    assert_eq!(each(&model, |m| floats(m.positions)[0]), [0., 5., 9.]);
    let moves = each(&model, |m| floats(m.targets[0].positions)[0]);
    assert_eq!(moves, [-2., -2., 1.]);
    let turns = each(&model, |m| floats(m.targets[0].normals)[0]);
    assert_eq!(turns, [-0.5, -0.5, 1.]);
    let indices = each(&model, |m| m.indices.integers().collect::<Vec<_>>());
    assert_eq!(indices[0], indices[1]);
    assert_eq!(tracked(&model), [0, 1, 2]);
}

#[test]
fn morph_clips_share_names_with_their_joint_clips() {
    let mut w = raised();
    let first = sampler(&mut w, &[0., 2.], &[0., 1.], "LINEAR");
    let second = sampler(&mut w, &[0., 1.], &[1., 0.], "LINEAR");
    let input = w.floats(&[0., 1.], "SCALAR");
    let moves = w.floats(&[0., 0., 0., 1., 0., 0.], "VEC3");
    w.animations = vec![
        clip(
            "a",
            &format!(r#"{first},{{"input":{input},"output":{moves}}}"#),
            0,
            r#",{"sampler":1,"target":{"node":0,"path":"translation"}}"#,
        ),
        clip("a", &second, 0, ""),
    ];
    let bytes = payload(&w.glb()).unwrap();
    let model = model(&bytes);
    let joints: Vec<_> = model.clips().iter().map(|c| (c.name, c.duration)).collect();
    assert_eq!(joints, [("a", 1.)]);
    let morphs: Vec<_> = model.morph_clips().iter().map(|c| c.name).collect();
    assert_eq!(morphs, ["a", "a_2"]);
}

#[test]
fn malformed_weight_samplers_are_refused() {
    let (even, nan) = ([0., 1.], f32::NAN);
    let bad: [(&str, [f32; 2], &[f32], &str); 8] = [
        (MISCOUNTED, even, &[0.], "LINEAR"),
        (MISCOUNTED, even, &[0., 1., 0.], "LINEAR"),
        (MISCOUNTED, even, &[0., 1.], "CUBICSPLINE"),
        (UNORDERED, [1., 0.], &[0., 1.], "LINEAR"),
        (UNORDERED, [-1., 0.], &[0., 1.], "LINEAR"),
        (
            "input has non-finite values",
            [0., nan],
            &[0., 1.],
            "LINEAR",
        ),
        ("output has non-finite values", even, &[0., nan], "STEP"),
        ("interpolation is invalid", even, &[0., 1.], "SMOOTH"),
    ];
    for (ending, times, weights, interpolation) in bad {
        let mut w = raised();
        animate(&mut w, &times, weights, interpolation, 0);
        assert_malformed(&w.glb(), ending);
    }
    let mut w = raised();
    let input = w.floats(&[0., 1.], "SCALAR");
    let pair = w.floats(&[0., 1., 0., 1.], "VEC2");
    let sampler = format!(r#"{{"input":{input},"output":{pair}}}"#);
    w.animations = vec![clip("blink", &sampler, 0, "")];
    assert_malformed(&w.glb(), "output accessor has type VEC2");
}

#[test]
fn malformed_targets_of_animated_meshes_are_refused() {
    let short = blinking(morphed(&[&[0., 0., 1.]], None, "", ""));
    assert_malformed(&short.glb(), "target 0 count differs from POSITION");
    let mut w = blinking(raised());
    w.meshes = vec![
        r#"{"primitives":[{"attributes":{"POSITION":0},"targets":[{"POSITION":99}]}]}"#.into(),
    ];
    assert_malformed(&w.glb(), "target 0 POSITION is out of range");
    w.meshes = vec![r#"{"primitives":[{"attributes":{"POSITION":0},"targets":[{"POSITION":1}]},{"attributes":{"POSITION":0},"targets":[{"POSITION":1},{"POSITION":1}]}]}"#.into()];
    assert_malformed(
        &w.glb(),
        "morph target count differs from the other primitives",
    );
}

#[test]
fn weights_of_nodes_without_targets_are_ignored() {
    let mut w = raised();
    w.nodes.push("{}".into());
    w.scene_nodes = vec![0, 1];
    animate(&mut w, &[0., 1.], &[0., 1.], "LINEAR", 1);
    let bytes = payload(&w.glb()).unwrap();
    assert!(model(&bytes).morph_clips().is_empty());
}

#[test]
fn morph_data_is_bounded() {
    let w = blinking(raised());
    let mut options = standard();
    options.morph_bytes = 9 * 4 + 2 * 2 * 4;
    let bytes = encoded_payload(&w.glb(), options, None).unwrap();
    assert_eq!(model(&bytes).morph_clips().len(), 1);
    options.morph_bytes -= 1;
    assert_limited(&w.glb(), options, "morph data is larger than the limit");
    options = standard();
    options.limits.total_keys = 1;
    assert_limited(&w.glb(), options, "more than 1 morph keyframes");
    let mut heavy = raised();
    animate(&mut heavy, &[0., 1.], &[0., 2000.], "LINEAR", 0);
    assert_limited(&heavy.glb(), standard(), "morph weights are beyond ±1000.0");
    let mut many = raised();
    let targets = [r#"{"POSITION":1}"#; 65].join(",");
    many.meshes = vec![format!(
        r#"{{"primitives":[{{"attributes":{{"POSITION":0}},"targets":[{targets}]}}]}}"#
    )];
    animate(&mut many, &[0., 1.], &[0.; 130], "LINEAR", 0);
    assert_malformed(&many.glb(), "morph targets are invalid");
}
