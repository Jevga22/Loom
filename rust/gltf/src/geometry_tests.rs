use super::checks::{CORNERS, NORMALIZED, assert_malformed, floats, indices, model, words};
use super::robot;
use super::testing::{Writer, list, payload};
use loom_model_payload::{Limits, decode};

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
fn a_matrix_node_is_taken_apart() {
    let mut w = drawn(4, Some(&[0, 1, 2]));
    w.nodes = vec![r#"{"mesh":0,"matrix":[0,1,0,0,-1,0,0,0,0,0,1,0,1,2,3,1]}"#.into()];
    let bytes = payload(&w.glb()).unwrap();
    let positions = floats(model(&bytes).meshes()[0].positions);
    for (found, expected) in positions[3..6].iter().zip([1., 3., 3.]) {
        assert!((found - expected).abs() <= 1e-5, "{positions:?}");
    }
}

fn skinned(heights: &[f32]) -> Writer {
    let mut w = Writer::default();
    w.bounded(&CORNERS, "VEC3");
    w.typed(&[0; 12], 5121, 12, "VEC4", "");
    w.floats(&[1., 0., 0., 0.].repeat(3), "VEC4");
    w.shorts(&[0, 1, 2]);
    w.meshes = vec![
        r#"{"primitives":[{"attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2},"indices":3}]}"#
            .into(),
    ];
    w.nodes = vec![r#"{"name":"bone","translation":[0,1,0]}"#.into()];
    let mut skins = Vec::new();
    for (i, &height) in heights.iter().enumerate() {
        let mut inverse = [0.; 16];
        for diagonal in 0..4 {
            inverse[diagonal * 5] = 1.;
        }
        inverse[13] = height;
        let inverse = w.floats(&inverse, "MAT4");
        skins.push(format!(
            r#"{{"joints":[0],"inverseBindMatrices":{inverse}}}"#
        ));
        w.nodes.push(format!(r#"{{"mesh":0,"skin":{i}}}"#));
    }
    w.extra = vec![format!(r#""skins":[{}]"#, skins.join(","))];
    w.scene_nodes = (0..w.nodes.len()).collect();
    w
}

#[test]
fn a_joint_is_copied_only_for_a_skin_that_binds_it_differently() {
    for (heights, names) in [
        (&[-1., 0.][..], &["bone", "bone~1"][..]),
        (&[0.], &["bone"]),
    ] {
        let bytes = payload(&skinned(heights).glb()).unwrap();
        let model = model(&bytes);
        let joints: Vec<_> = model.joints().iter().map(|j| j.name).collect();
        assert_eq!(joints, names);
        let first: Vec<_> = model
            .meshes()
            .iter()
            .map(|m| m.joint_indices[0][0])
            .collect();
        assert_eq!(first, (0..names.len() as u8).collect::<Vec<_>>());
        let last = floats(model.joints()[names.len() - 1].transform);
        let inverse_bind = &last[10..];
        assert_eq!(inverse_bind[13], 0.);
    }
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
