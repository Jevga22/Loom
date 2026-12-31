use super::checks::{
    NORMALIZED, assert_limited, assert_malformed, floats, indices, instanced, refusal, words,
};
use super::testing::{Accessor, Writer, payload, standard};
use super::{Error, Options, encoded_payload};
use loom_model_payload::{Limits, Model, decode};

const EXTENSION: &str = "EXT_mesh_gpu_instancing";
const NOTHING_TO_COPY: &str = "requires a mesh and instance attributes";

type Budget = fn(&mut Options) -> &mut usize;

fn untrusted() -> Options {
    Limits::UNTRUSTED.into()
}

fn triangle() -> Writer {
    let mut w = Writer::default();
    w.bounded(&[0., 0., 0., 1., 0., 0., 0., 1., 0.], "VEC3");
    w.floats(&[1., 1., 0.].repeat(3), "VEC3");
    w.meshes = vec![r#"{"primitives":[{"attributes":{"POSITION":0,"NORMAL":1}}]}"#.into()];
    w.nodes = vec![r#"{"mesh":0}"#.into()];
    w.scene_nodes = vec![0];
    w.extra = vec![format!(r#""extensionsUsed":["{EXTENSION}"]"#)];
    w
}

fn set_instances(w: &mut Writer, attributes: &str) {
    w.nodes[0] = instanced(r#""mesh":0,"#, attributes);
}

fn positions(model: &Model<'_>) -> Vec<Vec<f32>> {
    model.meshes().iter().map(|m| floats(m.positions)).collect()
}

#[test]
fn a_required_extension_composes_world_and_local_transforms_without_copying_children() {
    let mut w = triangle();
    let t = w.floats(&[1., 0., 0., 0., 2., 0.], "VEC3");
    let r = w.typed(&[0, 0, 127, 0, 0, 0, 0, 127], 5120, 8, "VEC4", NORMALIZED);
    let s = w.floats(&[2., 1., 1., -1., 1., 1.], "VEC3");
    w.nodes = vec![
        instanced(
            r#""mesh":0,"children":[1],"translation":[3,0,0],"#,
            &format!(r#""TRANSLATION":{t},"ROTATION":{r},"SCALE":{s}"#),
        ),
        r#"{"mesh":0,"translation":[0,5,0]}"#.into(),
        r#"{"children":[0],"scale":[2,1,1]}"#.into(),
    ];
    w.scene_nodes = vec![2];
    w.extra
        .push(format!(r#""extensionsRequired":["{EXTENSION}"]"#));
    let bytes = encoded_payload(w.document(true).as_bytes(), untrusted(), None).unwrap();
    let model = decode(&bytes, Limits::UNTRUSTED).unwrap();
    assert_eq!(
        positions(&model),
        [
            [8., 0., 0., 4., 0., 0., 8., -1., 0.],
            [6., 2., 0., 4., 2., 0., 6., 3., 0.],
            [6., 5., 0., 8., 5., 0., 6., 6., 0.],
        ]
    );
    let normals = floats(model.meshes()[0].normals);
    assert!((normals[0] + 1. / 17f32.sqrt()).abs() <= 1e-5);
    assert!((normals[1] + 4. / 17f32.sqrt()).abs() <= 1e-5);
    assert_eq!(indices(&model.meshes()[0]), [0, 1, 2]);
    assert_eq!(indices(&model.meshes()[1]), [0, 2, 1]);
    assert_eq!(model.materials().len(), 1);
}

#[test]
fn interleaved_transforms_are_read_and_an_inactive_node_is_not() {
    let mut w = triangle();
    let t = w.floats(
        &[2., 0., 0., 0., 0., 0., 1., 4., 0., 0., 0., 0., 1., 0.],
        "VEC3",
    );
    let view = w.accessors[t].view;
    w.strides.insert(view.unwrap(), 28);
    w.accessors[t].count = 2;
    w.accessors.push(Accessor {
        view,
        component: 5126,
        count: 2,
        kind: "VEC4",
    });
    let r = w.accessors.len() - 1;
    w.details.insert(r, r#","byteOffset":12"#.into());
    set_instances(&mut w, &format!(r#""TRANSLATION":{t},"ROTATION":{r}"#));
    let inactive = w.implicit(i32::MAX as usize, "VEC3", "");
    w.nodes.push(instanced(
        r#""mesh":0,"#,
        &format!(r#""TRANSLATION":{inactive}"#),
    ));
    let bytes = encoded_payload(&w.glb(), untrusted(), None).unwrap();
    assert_eq!(
        positions(&decode(&bytes, Limits::UNTRUSTED).unwrap()),
        [
            [2., 0., 0., 3., 0., 0., 2., 1., 0.],
            [4., 0., 0., 3., 0., 0., 4., -1., 0.],
        ]
    );
}

#[test]
fn sparse_translations_follow_an_animated_node() {
    let mut w = triangle();
    let places = w.view(&[1]);
    let values = w.floats(&[5., 0., 0.], "VEC3");
    let view = w.accessors[values].view.unwrap();
    let t = w.implicit(2, "VEC3", &format!(
            r#","sparse":{{"count":1,"indices":{{"bufferView":{places},"componentType":5121}},"values":{{"bufferView":{view}}}}}"#
        ),
    );
    set_instances(&mut w, &format!(r#""TRANSLATION":{t}"#));
    let input = w.bounded(&[0., 1.], "SCALAR");
    let output = w.floats(&[0., 0., 0., 0., 4., 0.], "VEC3");
    w.animations = vec![format!(
        r#"{{"samplers":[{{"input":{input},"output":{output}}}],"channels":[{{"sampler":0,"target":{{"node":0,"path":"translation"}}}}]}}"#
    )];
    let bytes = payload(&w.glb()).unwrap();
    let model = decode(&bytes, Limits::STANDARD).unwrap();
    let first: Vec<_> = positions(&model).iter().map(|p| p[0]).collect();
    assert_eq!(first, [0., 5.]);
    assert_eq!(model.joints().len(), 1);
    assert_eq!(model.clips().len(), 1);
    for mesh in model.meshes() {
        assert_eq!(floats(mesh.joint_weights), [1., 0., 0., 0.].repeat(3));
    }
}

#[test]
fn packed_rotations_and_custom_attributes_alone_make_instances() {
    let mut w = triangle();
    let r = w.typed(&words(&[0, 0, 23170, 23170]), 5122, 4, "VEC4", NORMALIZED);
    set_instances(&mut w, &format!(r#""ROTATION":{r}"#));
    let bytes = payload(&w.glb()).unwrap();
    let turned = positions(&decode(&bytes, Limits::STANDARD).unwrap());
    assert!((turned[0][4] - 1.).abs() <= 1e-5);
    let ids = w.accessor(&[5, 7], 5121, 2, "SCALAR");
    set_instances(&mut w, &format!(r#""_ID":{ids}"#));
    let bytes = payload(w.document(true).as_bytes()).unwrap();
    let model = decode(&bytes, Limits::STANDARD).unwrap();
    assert_eq!(model.meshes().len(), 2);
    assert_eq!(
        format!("{:?}", model.meshes()[0]),
        format!("{:?}", model.meshes()[1])
    );
}

#[test]
fn expanded_budgets_include_every_primitive_and_node() {
    let mut w = triangle();
    let t = w.floats(&[1., 0., 0., 2., 0., 0.], "VEC3");
    set_instances(&mut w, &format!(r#""TRANSLATION":{t}"#));
    w.meshes = vec![
        r#"{"primitives":[{"attributes":{"POSITION":0}},{"attributes":{"POSITION":0}}]}"#.into(),
    ];
    w.nodes.push(r#"{"mesh":0}"#.into());
    w.scene_nodes = vec![0, 1];
    let mut exact = untrusted();
    exact.limits.meshes = 6;
    exact.limits.triangles = 6;
    exact.limits.vertices = 18;
    exact.components = 15;
    let data = w.glb();
    let bytes = encoded_payload(&data, exact, None).unwrap();
    let model = decode(&bytes, Limits::UNTRUSTED).unwrap();
    assert_eq!(model.meshes().len(), 6);
    let budgets: [(Budget, &str); 4] = [
        (|o| &mut o.limits.meshes, "more than 5 primitives"),
        (|o| &mut o.limits.triangles, "more than 5 triangles"),
        (|o| &mut o.limits.vertices, "more than 17 vertices"),
        (
            |o| &mut o.components,
            "accessor data exceeds the read budget",
        ),
    ];
    for (budget, ending) in budgets {
        let mut small = exact;
        *budget(&mut small) -= 1;
        assert_limited(&data, small, ending);
    }
}

#[test]
fn a_strip_morphs_before_the_scale_of_its_instance_and_all_triangles_count() {
    let mut w = triangle();
    let delta = w.floats(&[2., 0., 0., 0., 0., 0., 0., 0., 0.], "VEC3");
    let strip = w.shorts(&[0, 1, 2, 0]);
    w.meshes = vec![format!(
        r#"{{"primitives":[{{"attributes":{{"POSITION":0}},"mode":5,"indices":{strip},"targets":[{{"POSITION":{delta}}}]}}],"weights":[0.25]}}"#
    )];
    let s = w.floats(&[2., 1., 1., -3., 1., 1.], "VEC3");
    set_instances(&mut w, &format!(r#""SCALE":{s}"#));
    let mut options = untrusted();
    options.limits.triangles = 4;
    let bytes = encoded_payload(&w.glb(), options, None).unwrap();
    let model = decode(&bytes, Limits::UNTRUSTED).unwrap();
    let first: Vec<_> = positions(&model).iter().map(|p| p[0]).collect();
    assert_eq!(first, [1., -1.5]);
    let corners = |(mesh, places): (_, Vec<f32>)| {
        let places = places.as_chunks::<3>().0;
        let same = |i: &u32| {
            places
                .iter()
                .position(|p| *p == places[*i as usize])
                .unwrap()
        };
        indices(mesh).iter().map(same).collect::<Vec<_>>()
    };
    assert_eq!(
        model
            .meshes()
            .iter()
            .zip(positions(&model))
            .map(corners)
            .collect::<Vec<_>>(),
        [[0, 1, 2, 2, 1, 0], [0, 2, 1, 2, 0, 1]]
    );
    options.limits.triangles = 3;
    assert_limited(&w.glb(), options, "more than 3 triangles");
}

#[test]
fn copies_in_a_row_match_copies_imported_alone() {
    let scales = [
        [2., 1., 1.],
        [2., 1., 1.],
        [-3., 1., 1.],
        [-3., 1., 1.],
        [2., 1., 1.],
        [2., 1., 0.],
        [2., 1., 0.],
    ];
    let copies = |range: std::ops::Range<usize>| {
        let mut w = triangle();
        let cards = w.floats(&[0., 0., 1., 0., 0., 1.], "VEC2");
        w.meshes = vec![format!(
            r#"{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"_CARD":{cards}}}}}]}}"#
        )];
        let places: Vec<f32> = range
            .clone()
            .flat_map(|i| [i as f32, 1., -(i as f32)])
            .collect();
        let t = w.floats(&places, "VEC3");
        let s = w.floats(scales[range].as_flattened(), "VEC3");
        set_instances(&mut w, &format!(r#""TRANSLATION":{t},"SCALE":{s}"#));
        payload(&w.glb()).unwrap()
    };
    let bytes = copies(0..scales.len());
    let model = decode(&bytes, Limits::STANDARD).unwrap();
    let together = model.meshes();
    assert_eq!(together.len(), scales.len());
    for (i, mesh) in together.iter().enumerate() {
        let bytes = copies(i..i + 1);
        let alone = decode(&bytes, Limits::STANDARD).unwrap();
        assert_eq!(alone.meshes().len(), 1, "{i}");
        assert_eq!(
            format!("{mesh:?}"),
            format!("{:?}", alone.meshes()[0]),
            "{i}"
        );
    }
    let second: Vec<_> = together.iter().map(|m| indices(m)[1]).collect();
    assert_eq!(second, [1, 1, 2, 2, 1, 1, 1]);
    assert_ne!(floats(together[1].cards), floats(together[2].cards));
}

#[test]
fn a_huge_implicit_accessor_and_a_far_position_are_refused() {
    let mut w = triangle();
    let far = w.floats(&[2e9, 0., 0.], "VEC3");
    let huge = w.implicit(i32::MAX as usize, "VEC3", "");
    for (index, ending) in [
        (far, "positions are beyond ±1e+09"),
        (huge, "more than 25000 vertices"),
    ] {
        set_instances(&mut w, &format!(r#""TRANSLATION":{index}"#));
        assert_limited(&w.glb(), untrusted(), ending);
    }
}

#[test]
fn malformed_instance_data_is_refused() {
    let mut w = triangle();
    let t = w.floats(&[1., 0., 0.], "VEC3");
    let zero = w.floats(&[0.; 4], "VEC4");
    let invalid = w.floats(&[0., f32::NAN, 0.], "VEC3");
    let unsigned = w.typed(&[0, 0, 0, 255], 5121, 4, "VEC4", NORMALIZED);
    let signed = w.typed(&words(&[0, 0, 0, 32767]), 5122, 4, "VEC4", "");
    for (attributes, ending) in [
        (String::new(), NOTHING_TO_COPY),
        (r#""SCALE":-1"#.into(), "accessor is out of range"),
        (r#""TRANSLATION":99"#.into(), "accessor is out of range"),
        (format!(r#""ROTATION":{t}"#), "ROTATION is invalid"),
        (format!(r#""SCALE":{zero}"#), "SCALE must be a float VEC3"),
        (
            format!(r#""ROTATION":{zero}"#),
            "rotation is not a unit quaternion",
        ),
        (
            format!(r#""TRANSLATION":{invalid}"#),
            "TRANSLATION has non-finite values",
        ),
        (format!(r#""ROTATION":{unsigned}"#), "ROTATION is invalid"),
        (format!(r#""ROTATION":{signed}"#), "ROTATION is invalid"),
        (
            format!(r#""TRANSLATION":{t},"SCALE":0"#),
            "attribute counts differ",
        ),
        (format!(r#""_ID":0,"SCALE":{t}"#), "attribute counts differ"),
        (r#""POSITION":0"#.into(), "has an unknown attribute"),
    ] {
        set_instances(&mut w, &attributes);
        assert_malformed(&w.glb(), ending);
    }
}

#[test]
fn skinned_instances_and_instances_without_a_mesh_are_refused() {
    let mut w = triangle();
    w.nodes[0] = instanced(r#""mesh":0,"skin":0,"#, r#""TRANSLATION":0"#);
    w.extra.push(r#""skins":[{"joints":[0]}]"#.into());
    let error = refusal(&w.glb(), standard());
    let expected =
        matches!(&error, Error::Unsupported(m) if m.ends_with("with a skin is not supported"));
    assert!(expected, "{error:?}");
    w.nodes = vec![instanced("", r#""TRANSLATION":0"#), r#"{"mesh":0}"#.into()];
    w.scene_nodes = vec![0, 1];
    assert_malformed(&w.glb(), NOTHING_TO_COPY);
}
