use super::checks::{CORNERS, NORMALIZED, assert_malformed, floats, indices, model, read, words};
use super::math::{IDENTITY, Matrix, matrix, product, tqs, transform};
use super::robot;
use super::testing::{Writer, list, payload};
use loom_model_payload::{Limits, Mesh, decode};

fn drawn(mode: usize, corners: Option<&[u16]>) -> Writer {
    let mut w = Writer::triangle(false);
    let order = corners.map_or_else(String::new, |c| format!(r#","indices":{}"#, w.shorts(c)));
    w.meshes = vec![format!(
        r#"{{"primitives":[{{"attributes":{{"POSITION":0}},"mode":{mode}{order}}}]}}"#
    )];
    w
}

#[test]
fn the_robot_has_its_skeleton_clips_materials_and_texture() {
    let bytes = payload(&robot(true)).unwrap();
    let model = model(&bytes);
    let joints = model.joints();
    assert_eq!(
        (joints.len(), joints[0].name, joints[0].parent),
        (19, "robot", -1)
    );
    for name in ["rightHand", "antenna"] {
        assert!(joints.iter().any(|j| j.name == name), "{name}");
    }
    assert_eq!(model.meshes().len(), 5);
    assert!(model.meshes().iter().all(|m| !m.joint_indices.is_empty()));
    let mut clips: Vec<_> = model.clips().iter().map(|c| c.name).collect();
    clips.sort_unstable();
    assert_eq!(clips, ["dance", "idle", "jump", "run", "walk", "wave"]);
    let materials = model.materials();
    assert_eq!(
        (materials.len(), materials[2].texture, materials[3].lighting),
        (4, 0, 4)
    );
    assert!((materials[0].metalness - 0.55).abs() <= 1e-4);
    assert!((materials[0].color[0] - 233. / 255.).abs() <= 0.01);
    let sizes: Vec<_> = model
        .textures()
        .iter()
        .map(|t| (t.width, t.height))
        .collect();
    assert_eq!(sizes, [(256, 128)]);
    assert!(decode(&bytes, Limits::PLUGIN).is_ok());
}

#[test]
fn the_text_form_gives_the_payload_of_the_binary_one() {
    assert_eq!(
        payload(&robot(false)).unwrap(),
        payload(&robot(true)).unwrap()
    );
}

#[test]
fn a_target_is_baked_with_the_weights_of_its_mesh() {
    let bytes = payload(&robot(true)).unwrap();
    let model = model(&bytes);
    let head = model.meshes().iter().find(|m| m.material == 2).unwrap();
    let heights = floats(head.positions).into_iter().skip(1).step_by(3);
    let top = heights.fold(f32::MIN, f32::max);
    assert!(
        (top - (1.80 + 0.17 * (1. - 0.35 * 0.22))).abs() <= 2e-3,
        "{top}"
    );
}

#[test]
fn strips_fans_and_plain_corners_are_read() {
    for (mode, corners, expected) in [
        (5, Some(&[0, 1, 2, 3][..]), &[0, 1, 2, 2, 1, 3][..]),
        (6, Some(&[0, 1, 3, 2]), &[1, 3, 0, 3, 2, 0]),
        (4, None, &[0, 1, 2]),
    ] {
        let bytes = payload(&drawn(mode, corners).glb()).unwrap();
        assert_eq!(indices(&model(&bytes).meshes()[0]), expected, "{mode}");
    }
    let lines = drawn(1, Some(&[0, 1, 2]));
    assert_malformed(&lines.glb(), "model has no triangle meshes");
}

#[test]
fn meshes_flattened_by_a_scale_of_zero_keep_the_normal_of_the_plane() {
    for scale in ["[1,1,0]", "[0.5,2,0]", "[0.00001,0.00001,0]"] {
        let mut w = drawn(4, Some(&[0, 1, 2]));
        let normal = w.floats(&[1., 0., 1.].repeat(4), "VEC3");
        w.meshes = vec![format!(
            r#"{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":{normal}}}}}]}}"#
        )];
        w.nodes = vec![format!(r#"{{"mesh":0,"scale":{scale}}}"#)];
        let bytes = payload(&w.glb()).unwrap();
        assert_eq!(
            floats(model(&bytes).meshes()[0].normals)[..3],
            [0., 0., 1.],
            "{scale}"
        );
    }
}

#[test]
fn still_transforms_are_baked_and_a_mirrored_winding_flips() {
    let mut w = drawn(4, Some(&[0, 1, 2]));
    w.nodes = vec![
        r#"{"children":[1],"translation":[0,2,0]}"#.into(),
        r#"{"mesh":0,"scale":[-1,1,1]}"#.into(),
    ];
    let bytes = payload(&w.glb()).unwrap();
    let model = model(&bytes);
    let mesh = &model.meshes()[0];
    assert!(model.joints().is_empty() && mesh.normals.is_empty());
    assert_eq!(floats(mesh.positions)[..6], [0., 2., 0., -1., 2., 0.]);
    assert_eq!(indices(mesh), [0, 2, 1]);
}

#[test]
fn card_offsets_survive_very_large_and_very_small_scales() {
    for scale in [1e14f32, 1e-16] {
        let inverse = 1. / scale;
        let mut w = Writer::default();
        w.floats(&CORNERS.map(|v| v * inverse), "VEC3");
        w.floats(&[0., 0., inverse, 0., 0., inverse], "VEC2");
        w.shorts(&[0, 1, 2]);
        w.meshes =
            vec![r#"{"primitives":[{"attributes":{"POSITION":0,"_CARD":1},"indices":2}]}"#.into()];
        let size = list(&[f64::from(scale); 3]);
        w.nodes = vec![format!(r#"{{"mesh":0,"scale":{size}}}"#)];
        w.scene_nodes = vec![0];
        let bytes = payload(&w.glb()).unwrap();
        let cards = floats(model(&bytes).meshes()[0].cards);
        assert_eq!(cards.len(), 6);
        for (found, expected) in cards.iter().zip([0., 0., 1., 0., 0., 1.]) {
            assert!((found - expected).abs() <= 1e-4, "{scale} {cards:?}");
        }
    }
}

#[test]
fn a_small_matrix_keeps_its_orientation_under_a_scaled_parent() {
    for scale in [1e-9f64, 1e-24] {
        let mut w = drawn(4, Some(&[0, 1, 2]));
        let parent = list(&[1. / scale; 3]);
        w.nodes = vec![
            format!(r#"{{"children":[1],"scale":{parent}}}"#),
            format!(r#"{{"mesh":0,"matrix":[0,{scale},0,0,{scale},0,0,0,0,0,{scale},0,0,0,0,1]}}"#),
        ];
        let bytes = payload(&w.glb()).unwrap();
        let model = model(&bytes);
        let mesh = &model.meshes()[0];
        let positions = floats(mesh.positions);
        for (found, expected) in positions[3..9].iter().zip([0., 1., 0., 1., 0., 0.]) {
            assert!((found - expected).abs() <= 1e-5, "{scale} {positions:?}");
        }
        assert_eq!(indices(mesh), [0, 2, 1]);
    }
}

#[test]
fn a_flattened_matrix_keeps_its_turn_when_the_lost_axis_has_rounding_noise() {
    let mut w = drawn(4, Some(&[0, 1, 2]));
    w.nodes = vec![r#"{"mesh":0,"matrix":[1,0,0,0,0,-1,0,0,0,-1.2246468e-16,0,0,0,0,0,1]}"#.into()];
    let bytes = payload(&w.glb()).unwrap();
    let positions = floats(model(&bytes).meshes()[0].positions);
    for (found, expected) in positions[3..9].iter().zip([1., 0., 0., 0., -1., 0.]) {
        assert!((found - expected).abs() <= 1e-5, "{positions:?}");
    }
}

#[test]
fn a_matrix_node_is_taken_apart() {
    let mut w = drawn(4, Some(&[0, 1, 2]));
    w.nodes = vec![r#"{"mesh":0,"matrix":[0,1,0,0,-1,0,0,0,0,0,1,0,1,2,3,1]}"#.into()];
    let bytes = payload(&w.glb()).unwrap();
    let positions = floats(model(&bytes).meshes()[0].positions);
    for (found, expected) in positions[3..6].iter().zip([1., 3., 3.]) {
        assert!((found - expected).abs() <= 1e-5, "{positions:?}");
    }
}

fn skinned() -> Writer {
    let mut w = Writer::default();
    w.bounded(&CORNERS, "VEC3");
    w.typed(&[0; 12], 5121, 12, "VEC4", "");
    w.floats(&[1., 0., 0., 0.].repeat(3), "VEC4");
    w.shorts(&[0, 1, 2]);
    w.meshes = vec![
        r#"{"primitives":[{"attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2},"indices":3}]}"#
            .into(),
    ];
    w
}

#[test]
fn a_joint_is_copied_only_for_a_skin_that_binds_it_differently() {
    let turn = tqs([0.; 3], [0., 0., 0.043_619_4, 0.999_048_2], [1.; 3]);
    for (binds, names) in [
        ([IDENTITY, turn], &["body", "bone", "bone~1"][..]),
        ([turn, IDENTITY], &["body", "bone", "body~1"]),
        ([IDENTITY; 2], &["body", "bone"]),
    ] {
        for scale in ["", r#","scale":[1000,1000,1000]"#] {
            let body = format!(r#""name":"body","children":[1]{scale}"#);
            let bytes = payload(&rigged(Rig {
                nodes: &[&body, r#""name":"bone""#],
                skins: &[(&[0, 1], &[IDENTITY; 2]), (&[0, 1], &binds)],
            }))
            .unwrap();
            let model = model(&bytes);
            let joints: Vec<_> = model.joints().iter().map(|j| j.name).collect();
            assert_eq!(joints, names, "{scale}");
        }
    }
}

#[test]
fn the_root_of_a_skeleton_tells_which_side_of_its_skin_is_the_front() {
    let mirrored = r#""scale":[-1,1,1]"#;
    let pair = |root: &str, joint: &str| {
        let joint = format!("{{{joint}}}");
        vec![
            format!(r#"{{"children":[1,2]{root}}}"#),
            joint.clone(),
            joint,
        ]
    };
    let under = |joint| pair(&format!(",{mirrored}"), joint);
    let alone = || vec![format!("{{{mirrored}}}")];
    let [front, back] = [[0, 1, 2], [0, 2, 1]];
    for (nodes, skin, mesh, side, order) in [
        (alone(), r#""joints":[0]"#, "", -1., back),
        (under(""), r#""joints":[1,2]"#, "", -1., back),
        (under(mirrored), r#""joints":[2,1]"#, "", 1., back),
        (
            under(mirrored),
            r#""joints":[1,2],"skeleton":1"#,
            "",
            1.,
            front,
        ),
        (pair("", mirrored), r#""joints":[1,2]"#, "", -1., front),
        (
            pair("", mirrored),
            r#""joints":[1,2],"skeleton":2"#,
            "",
            -1.,
            back,
        ),
        (
            pair("", mirrored),
            r#""joints":[1,2],"skeleton":9"#,
            "",
            -1.,
            front,
        ),
        (pair("", ""), r#""joints":[1,2]"#, mirrored, 1., front),
    ] {
        let label = format!("{nodes:?} {skin} {mesh}");
        let mut w = skinned();
        let comma = if mesh.is_empty() { "" } else { "," };
        w.scene_nodes = vec![0, nodes.len()];
        w.nodes = nodes;
        w.nodes
            .push(format!(r#"{{"mesh":0,"skin":0{comma}{mesh}}}"#));
        w.extra = vec![format!(r#""skins":[{{{skin}}}]"#)];
        let bytes = payload(&w.glb()).unwrap();
        let model = model(&bytes);
        let mesh = &model.meshes()[0];
        let joint = &model.joints()[usize::from(mesh.joint_indices[0][0])];
        assert_eq!(
            floats(mesh.positions),
            [0., 0., 0., side, 0., 0., 0., 1., 0.],
            "{label}"
        );
        assert_eq!(floats(joint.transform)[10], side, "{label}");
        assert_eq!(indices(mesh), order, "{label}");
    }
}

struct Rig<'a> {
    nodes: &'a [&'a str],
    skins: &'a [(&'a [usize], &'a [Matrix])],
}

fn rigged(rig: Rig<'_>) -> Vec<u8> {
    let mut w = skinned();
    w.nodes = rig.nodes.iter().map(|node| format!("{{{node}}}")).collect();
    w.scene_nodes = vec![0];
    let mut skins = Vec::new();
    for (i, (joints, binds)) in rig.skins.iter().enumerate() {
        let binds = w.floats(binds.as_flattened().as_flattened(), "MAT4");
        skins.push(format!(
            r#"{{"joints":{joints:?},"inverseBindMatrices":{binds}}}"#
        ));
        w.scene_nodes.push(w.nodes.len());
        w.nodes.push(format!(r#"{{"mesh":0,"skin":{i}}}"#));
    }
    w.extra = vec![format!(r#""skins":[{}]"#, skins.join(","))];
    w.glb()
}

fn moved(x: f32, y: f32) -> Matrix {
    tqs([x, y, 0.], IDENTITY[3], [1.; 3])
}

fn assert_near(found: &[f32], expected: &[f32]) {
    let near = |(a, b): (&f32, &f32)| (a - b).abs() <= 1e-5;
    let is_near = found.len() == expected.len() && found.iter().zip(expected).all(near);
    assert!(is_near, "{found:?} {expected:?}");
}

const TURNED: &str = r#""rotation":[-0.70710677,0,0,0.70710677]"#;

#[test]
fn a_skinned_mesh_without_a_clip_stands_where_the_top_joint_holds_it() {
    let root = format!(r#""children":[1],"translation":[0,0,3],"scale":[0.5,0.5,0.5],{TURNED}"#);
    let bytes = payload(&rigged(Rig {
        nodes: &[&root, r#""children":[2]"#, r#""translation":[0,1,0]"#],
        skins: &[(&[1, 2], &[IDENTITY, moved(0., -1.)])],
    }))
    .unwrap();
    let model = model(&bytes);
    let found = floats(model.meshes()[0].positions);
    assert_near(&found, &[0., 0., 3., 0.5, 0., 3., 0., 0., 2.5]);
    for (joint, bind) in model.joints()[1..].iter().zip([IDENTITY, moved(0., -1.)]) {
        let inverse = matrix(&floats(joint.transform)[10..]);
        for (from, to) in CORNERS.chunks(3).zip(found.chunks(3)) {
            let [from, to] =
                [(bind, from), (inverse, to)].map(|(m, p)| transform(&m, [p[0], p[1], p[2], 1.]));
            assert_near(&to, &from);
        }
    }
}

#[test]
fn everything_in_a_skinned_mesh_moves_with_it() {
    let mut w = skinned();
    w.floats(&[0., 0., 1.].repeat(3), "VEC3");
    w.floats(&[0., 0., 1., 0., 0., 1.], "VEC2");
    w.floats(&[0., 1., 0.].repeat(3), "VEC3");
    let (input, output) = (w.floats(&[0., 1.], "SCALAR"), w.floats(&[0., 1.], "SCALAR"));
    w.meshes = vec![
        r#"{"primitives":[{"attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2,"NORMAL":4,"_CARD":5},"targets":[{"POSITION":6}],"indices":3}]}"#
            .into(),
    ];
    w.nodes = vec![
        format!(r#"{{"translation":[0,0,3],"scale":[0.5,0.5,0.5],{TURNED}}}"#),
        r#"{"mesh":0,"skin":0}"#.into(),
    ];
    w.scene_nodes = vec![0, 1];
    w.extra = vec![r#""skins":[{"joints":[0]}]"#.into()];
    w.animations = vec![format!(
        r#"{{"samplers":[{{"input":{input},"output":{output}}}],"channels":[{{"sampler":0,"target":{{"node":1,"path":"weights"}}}}]}}"#
    )];
    let bytes = payload(&w.glb()).unwrap();
    let model = model(&bytes);
    let mesh = &model.meshes()[0];
    assert_near(
        &floats(mesh.positions),
        &[0., 0., 3., 0.5, 0., 3., 0., 0., 2.5],
    );
    assert_near(&floats(mesh.normals), &[0., 1., 0.].repeat(3));
    assert_near(&floats(mesh.cards), &[0., 0., 0.5, 0., 0., 0.5]);
    assert_near(
        &floats(mesh.targets[0].positions),
        &[0., 0., -0.5].repeat(3),
    );
}

#[test]
fn a_bent_hand_with_many_fingers_does_not_lay_its_body_down() {
    let arm = format!(r#""name":"arm","children":[2,3,4],{TURNED}"#);
    let file = rigged(Rig {
        nodes: &[r#""mesh":0,"children":[1]"#, &arm, "", "", ""],
        skins: &[(&[0, 1, 2, 3, 4], &[IDENTITY; 5])],
    });
    let mut limits = Limits::STANDARD;
    limits.joints = 5;
    let bytes = read(&file, limits.into()).unwrap();
    let model = model(&bytes);
    for mesh in model.meshes() {
        assert_eq!(floats(mesh.positions), CORNERS);
    }
    for joint in model.joints() {
        assert_eq!(floats(joint.transform)[10..], *IDENTITY.as_flattened());
    }
}

#[test]
fn a_body_that_stands_on_turned_hips_stays_as_it_is() {
    let hips = format!(r#""children":[1,2],{TURNED}"#);
    let back = r#""rotation":[0.70710677,0,0,0.70710677]"#;
    let bytes = payload(&rigged(Rig {
        nodes: &[&hips, back, back],
        skins: &[(&[0, 1, 2], &[IDENTITY; 3])],
    }))
    .unwrap();
    assert_eq!(floats(model(&bytes).meshes()[0].positions), CORNERS);
}

#[test]
fn a_mesh_on_a_joint_stays_when_the_skin_moves() {
    let bytes = payload(&rigged(Rig {
        nodes: &[
            r#""translation":[2,0,0],"children":[1,2,3]"#,
            r#""mesh":0,"translation":[-2,0,0]"#,
            "",
            "",
        ],
        skins: &[(&[0, 1, 2, 3], &[IDENTITY; 4])],
    }))
    .unwrap();
    let model = model(&bytes);
    let binds = [1, 4].map(|i| matrix(&floats(model.joints()[i].transform)[10..]));
    assert_eq!(binds, [IDENTITY, moved(-2., 0.)]);
    let [mesh, skinned] = [0, 1].map(|i| floats(model.meshes()[i].positions));
    assert_eq!(mesh, CORNERS);
    assert_near(&skinned, &[2., 0., 0., 3., 0., 0., 2., 1., 0.]);
}

#[test]
fn a_joint_beside_the_body_does_not_move_it() {
    let target = format!(r#""translation":[0,5,0],{TURNED}"#);
    for order in [[1, 2, 3], [3, 2, 1]] {
        let bytes = payload(&rigged(Rig {
            nodes: &[
                r#""children":[1,2]"#,
                &target,
                r#""translation":[2,0,0],"children":[3]"#,
                "",
            ],
            skins: &[(&order, &[IDENTITY; 3])],
        }))
        .unwrap();
        let found = floats(model(&bytes).meshes()[0].positions);
        assert_near(&found, &[2., 0., 0., 3., 0., 0., 2., 1., 0.]);
    }
}

#[test]
fn a_model_that_a_clip_grows_from_a_point_keeps_its_size() {
    for (scale, expected) in [(0.00001, CORNERS), (0.001, CORNERS.map(|v| v * 0.001))] {
        let root = format!(r#""scale":[{scale},{scale},{scale}]"#);
        let bytes = payload(&rigged(Rig {
            nodes: &[&root],
            skins: &[(&[0], &[IDENTITY])],
        }))
        .unwrap();
        assert_eq!(floats(model(&bytes).meshes()[0].positions), expected);
    }
}

#[test]
fn a_skin_far_from_the_origin_has_no_copies_of_its_joints() {
    let root =
        format!(r#""children":[1],"translation":[50,0,35],"scale":[0.01,0.01,0.01],{TURNED}"#);
    let bytes = payload(&rigged(Rig {
        nodes: &[
            &root,
            r#""translation":[1.3,31.7,0],"children":[2]"#,
            r#""translation":[-17.9,0.7,0],"children":[3]"#,
            r#""translation":[0,41.3,0]"#,
        ],
        skins: &[(
            &[0, 1, 2, 3],
            &[
                IDENTITY,
                moved(-1.3, -31.7),
                moved(16.6, -32.4),
                moved(16.6, -73.7),
            ],
        )],
    }))
    .unwrap();
    let model = model(&bytes);
    assert_eq!(model.joints().len(), 4);
    let found = floats(model.meshes()[0].positions);
    assert_near(&found, &[50., 0., 35., 50.01, 0., 35., 50., 0., 34.99]);
}

#[test]
fn a_hat_in_metres_keeps_its_size_on_a_body_in_centimetres() {
    let head = tqs([0., -100., 0.], IDENTITY[3], [100.; 3]);
    let bytes = payload(&rigged(Rig {
        nodes: &[
            r#""scale":[0.01,0.01,0.01],"children":[1]"#,
            r#""translation":[0,100,0]"#,
        ],
        skins: &[(&[1], &[head]), (&[0, 1], &[IDENTITY, moved(0., -100.)])],
    }))
    .unwrap();
    let model = model(&bytes);
    let [hat, body] = [0, 1].map(|i| floats(model.meshes()[i].positions));
    assert_near(&hat, &CORNERS);
    assert_near(&body, &CORNERS.map(|v| v * 0.01));
}

#[test]
fn each_skeleton_of_a_file_has_its_own_place() {
    let bytes = payload(&rigged(Rig {
        nodes: &[
            r#""children":[1,2]"#,
            r#""name":"man""#,
            r#""name":"flag","children":[3,4],"translation":[2,0,0]"#,
            "",
            "",
        ],
        skins: &[(&[1], &[IDENTITY]), (&[2, 3, 4], &[IDENTITY; 3])],
    }))
    .unwrap();
    let model = model(&bytes);
    let found: Vec<_> = model.meshes().iter().map(|m| floats(m.positions)).collect();
    assert_eq!(found[0], CORNERS);
    assert_near(&found[1], &[2., 0., 0., 3., 0., 0., 2., 1., 0.]);
}

#[test]
fn skins_of_one_skeleton_share_its_place_and_joints() {
    let half = tqs([0.; 3], IDENTITY[3], [0.5; 3]);
    let bent = format!(r#""translation":[0,1,0],{TURNED}"#);
    let bytes = payload(&rigged(Rig {
        nodes: &[r#""translation":[2,0,0],"children":[1]"#, &bent],
        skins: &[
            (&[1], &[moved(0., -1.)]),
            (&[0, 1], &[IDENTITY, moved(0., -1.)]),
            (&[0, 1], &[half, product(&moved(0., -1.), &half)]),
        ],
    }))
    .unwrap();
    let model = model(&bytes);
    assert_eq!(model.joints().len(), 4);
    let whole = [2., 0., 0., 3., 0., 0., 2., 1., 0.];
    let small = [2., 0., 0., 2.5, 0., 0., 2., 0.5, 0.];
    for (mesh, expected) in model.meshes().iter().zip([whole, whole, small]) {
        assert_near(&floats(mesh.positions), &expected);
    }
}

fn corners(mesh: &Mesh<'_>) -> Vec<String> {
    let mut columns = vec![
        mesh.positions,
        mesh.texcoords,
        mesh.cards,
        mesh.joint_weights,
    ];
    columns.extend(mesh.targets.iter().map(|target| target.positions));
    let columns: Vec<_> = columns.into_iter().map(floats).collect();
    let count = columns[0].len() / 3;
    let corner = |i: u32| {
        let i = i as usize;
        let rows = columns
            .iter()
            .map(|c| &c[c.len() / count * i..][..c.len() / count]);
        let rows: Vec<_> = rows.collect();
        let four = i * 4..i * 4 + 4;
        format!(
            "{rows:?} {:?} {:?}",
            &mesh.joint_indices[four.clone()],
            &mesh.colors[four]
        )
    };
    indices(mesh).into_iter().map(corner).collect()
}

#[test]
fn faces_without_normals_part_where_they_turn() {
    let folded = |has_normals: bool| {
        let mut w = Writer::default();
        w.bounded(
            &[0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1., 1., 1., 0.],
            "VEC3",
        );
        w.typed(
            &std::array::from_fn::<_, 20, _>(|i| u8::from(i % 8 == 4)),
            5121,
            20,
            "VEC4",
            "",
        );
        w.floats(&[1., 0., 0., 0.].repeat(5), "VEC4");
        w.floats(&std::array::from_fn::<_, 10, _>(|i| i as f32 / 16.), "VEC2");
        w.floats(&std::array::from_fn::<_, 20, _>(|i| i as f32 / 20.), "VEC4");
        w.floats(&std::array::from_fn::<_, 15, _>(|i| i as f32), "VEC3");
        w.shorts(&[0, 1, 2, 1, 4, 2, 0, 3, 1]);
        w.floats(&[0., 0., 1.].repeat(5), "VEC3");
        let (input, output) = (w.floats(&[0., 1.], "SCALAR"), w.floats(&[0., 1.], "SCALAR"));
        let normals = if has_normals { r#","NORMAL":7"# } else { "" };
        w.meshes = vec![format!(
            r#"{{"primitives":[{{"attributes":{{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2,"TEXCOORD_0":3,"COLOR_0":4{normals}}},"targets":[{{"POSITION":5}}],"indices":6}}]}}"#
        )];
        w.nodes = vec!["{}".into(), "{}".into(), r#"{"mesh":0,"skin":0}"#.into()];
        w.scene_nodes = vec![0, 1, 2];
        w.extra = vec![r#""skins":[{"joints":[0,1]}]"#.into()];
        w.animations = vec![format!(
            r#"{{"samplers":[{{"input":{input},"output":{output}}}],"channels":[{{"sampler":0,"target":{{"node":2,"path":"weights"}}}}]}}"#
        )];
        w.glb()
    };
    let shared = [0, 1, 2, 1, 4, 2, 0, 3, 1];
    let bytes = [true, false].map(|has_normals| payload(&folded(has_normals)).unwrap());
    let [smooth, flat] = bytes.each_ref().map(|bytes| model(bytes));
    let [smooth, flat] = [&smooth, &flat].map(|model| &model.meshes()[0]);
    assert_eq!(indices(smooth), shared);
    assert_eq!(indices(flat), [0, 1, 2, 1, 4, 2, 5, 3, 6]);
    assert_eq!(corners(flat), corners(smooth));

    for (vertices, size, order) in [
        (7, bytes[1].len(), [0, 1, 2, 1, 4, 2, 5, 3, 6]),
        (6, bytes[1].len(), shared),
        (7, bytes[1].len() - 1, shared),
    ] {
        let mut limits = Limits::STANDARD;
        (limits.vertices, limits.payload_bytes) = (vertices, size);
        let bytes = read(&folded(false), limits.into()).unwrap();
        assert_eq!(
            indices(&model(&bytes).meshes()[0]),
            order,
            "{vertices} {size}"
        );
    }
}

#[test]
fn a_face_parts_from_the_first_one_when_it_turns_by_a_degree() {
    for (degrees, first, order) in [
        (0.5f32, 0, [0, 1, 2, 0, 3, 1]),
        (2., 0, [0, 1, 2, 4, 3, 5]),
        (2., 3, [0, 1, 2, 4, 3, 5]),
    ] {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let mut w = Writer::default();
        w.bounded(&[0., 0., 0., 1., 0., 0., 0., 1., 0., 0., -cos, sin], "VEC3");
        w.shorts(&[&[0, 0, 1][..first], &[0, 1, 2, 0, 3, 1]].concat());
        w.meshes = vec![r#"{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}"#.into()];
        w.nodes = vec![r#"{"mesh":0}"#.into()];
        w.scene_nodes = vec![0];
        let bytes = payload(&w.glb()).unwrap();
        let found = indices(&model(&bytes).meshes()[0]);
        assert_eq!(found[first..], order, "{degrees} {first}");
    }
}

#[test]
fn the_faces_of_all_lit_meshes_part_together() {
    let mut w = Writer::default();
    w.bounded(&[0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1.], "VEC3");
    w.shorts(&[0, 1, 2, 0, 3, 1]);
    let primitive = |i| format!(r#"{{"attributes":{{"POSITION":0}},"indices":1,"material":{i}}}"#);
    w.meshes = vec![format!(
        r#"{{"primitives":[{},{},{}]}}"#,
        primitive(0),
        primitive(1),
        primitive(1)
    )];
    w.materials = vec![
        r#"{"extensions":{"KHR_materials_unlit":{}}}"#.into(),
        "{}".into(),
    ];
    w.nodes = vec![r#"{"mesh":0}"#.into()];
    w.scene_nodes = vec![0];
    let [shared, flat] = [[0, 1, 2, 0, 3, 1], [0, 1, 2, 4, 3, 5]];
    for (vertices, orders) in [(16, [shared, flat, flat]), (15, [shared; 3])] {
        let mut limits = Limits::STANDARD;
        limits.vertices = vertices;
        let bytes = read(&w.glb(), limits.into()).unwrap();
        let found: Vec<_> = model(&bytes).meshes().iter().map(indices).collect();
        assert_eq!(found, orders, "{vertices}");
    }
}

#[test]
fn a_primitive_without_positions_is_skipped() {
    let mut w = drawn(4, None);
    w.meshes = vec![r#"{"primitives":[{"attributes":{}},{"attributes":{"POSITION":0}}]}"#.into()];
    let bytes = payload(&w.glb()).unwrap();
    let model = model(&bytes);
    assert_eq!(model.meshes().len(), 1);
    assert_eq!(floats(model.meshes()[0].positions)[..9], CORNERS);
    w.meshes = vec![r#"{"primitives":[{"attributes":{}}]}"#.into()];
    assert_malformed(&w.glb(), "model has no triangle meshes");
}

#[test]
fn sparse_and_quantized_positions_are_read() {
    let mut w = Writer::default();
    let bytes = [0, 0, 0, 255, 0, 0, 0, 255, 0];
    let quantized = w.typed(&bytes, 5121, 9, "VEC3", NORMALIZED);
    let place = w.view(&words(&[2]));
    let value: Vec<u8> = [0f32, 0.5, 0.25]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let value = w.view(&value);
    let sparse = w.floats(&CORNERS, "VEC3");
    w.details.insert(
        sparse,
        format!(
            r#","sparse":{{"count":1,"indices":{{"bufferView":{place},"componentType":5123}},"values":{{"bufferView":{value}}}}}"#
        ),
    );
    let order = w.shorts(&[0, 1, 2]);
    let primitive =
        |at: usize| format!(r#"{{"attributes":{{"POSITION":{at}}},"indices":{order}}}"#);
    w.meshes = vec![format!(
        r#"{{"primitives":[{},{}]}}"#,
        primitive(quantized),
        primitive(sparse)
    )];
    w.nodes = vec![r#"{"mesh":0}"#.into()];
    w.scene_nodes = vec![0];
    let bytes = payload(&w.glb()).unwrap();
    let model = model(&bytes);
    let positions = |mesh: usize| floats(model.meshes()[mesh].positions);
    assert!((positions(0)[3] - 1.).abs() <= 1e-6);
    assert_eq!(positions(1)[6..9], [0., 0.5, 0.25]);
}

fn strided(stride: Option<usize>, index: usize, last: f32) -> Vec<u8> {
    let pack = |values: &[f32]| {
        values
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<u8>>()
    };
    let fields = [
        (
            "POSITION",
            "VEC3",
            5126,
            pack(&[0., 0., 0., 1., 0., 0., 0., 1., 0., 1., last, 0.]),
        ),
        (
            "TEXCOORD_0",
            "VEC2",
            5126,
            pack(&[0., 0., 1., 0., 0., 1., 1., 0.25]),
        ),
        (
            "JOINTS_0",
            "VEC4",
            5121,
            vec![0, 1, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 1, 1, 0, 0],
        ),
        (
            "WEIGHTS_0",
            "VEC4",
            5121,
            vec![255, 0, 0, 0, 200, 55, 0, 0, 55, 200, 0, 0, 0, 51, 0, 0],
        ),
    ];
    let mut w = Writer::default();
    let shared = stride.map(|stride| {
        let row = |vertex: usize| {
            let mut row = Vec::new();
            for (.., bytes) in &fields {
                let width = bytes.len() / 4;
                row.extend_from_slice(&bytes[vertex * width..][..width]);
            }
            row.resize(stride, 0);
            row
        };
        let view = w.view(&(0..4).flat_map(row).collect::<Vec<_>>());
        w.strides.insert(view, stride);
        view
    });
    let mut attributes = Vec::new();
    let mut offset = 0;
    for (name, kind, component, bytes) in &fields {
        let details = if *name == "WEIGHTS_0" { NORMALIZED } else { "" };
        let at = if let Some(view) = shared {
            let at = w.implicit(4, kind, &format!(r#"{details},"byteOffset":{offset}"#));
            (w.accessors[at].view, w.accessors[at].component) = (Some(view), *component);
            offset += bytes.len() / 4;
            at
        } else {
            let count = 4 * super::testing::components(kind);
            w.typed(bytes, *component, count, kind, details)
        };
        attributes.push(format!(r#""{name}":{at}"#));
    }
    let width = match index {
        5121 => 1,
        5123 => 2,
        _ => 4,
    };
    let order: Vec<u8> = [0u32, 1, 2, 2, 1, 3]
        .iter()
        .flat_map(|v| v.to_le_bytes()[..width].to_vec())
        .collect();
    let order = w.typed(&order, index, 6, "SCALAR", "");
    w.meshes = vec![format!(
        r#"{{"primitives":[{{"attributes":{{{}}},"indices":{order}}}]}}"#,
        attributes.join(",")
    )];
    w.nodes = vec![
        r#"{"name":"hip","children":[1]}"#.into(),
        r#"{"name":"knee","translation":[0,1,0]}"#.into(),
        r#"{"mesh":0,"skin":0}"#.into(),
    ];
    w.extra = vec![r#""skins":[{"joints":[0,1]}]"#.into()];
    w.scene_nodes = vec![0, 2];
    w.glb()
}

#[test]
fn the_layout_of_vertices_and_the_kind_of_indices_do_not_change_the_model() {
    let plain = payload(&strided(None, 5125, 1.)).unwrap();
    let model = model(&plain);
    let mesh = &model.meshes()[0];
    assert_eq!(
        floats(mesh.positions),
        [0., 0., 0., 1., 0., 0., 0., 1., 0., 1., 1., 0.]
    );
    assert_eq!(floats(mesh.texcoords), [0., 1., 1., 1., 0., 0., 1., 0.75]);
    assert_eq!(indices(mesh), [0, 1, 2, 2, 1, 3]);
    let joints: Vec<_> = mesh
        .joint_indices
        .iter()
        .map(|&j| u16::from_le_bytes(j))
        .collect();
    assert_eq!(joints, [0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
    assert_eq!(floats(mesh.joint_weights)[12], 1.);
    for stride in [28, 32, 44, 252] {
        for index in [5121, 5123, 5125] {
            let found = payload(&strided(Some(stride), index, 1.)).unwrap();
            assert_eq!(found, plain, "{stride} {index}");
        }
    }
    for stride in [None, Some(32)] {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_malformed(
                &strided(stride, 5123, value),
                "mesh 0 primitive 0 POSITION has non-finite values",
            );
        }
    }
}
