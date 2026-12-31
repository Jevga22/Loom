use super::checks::{NORMALIZED, assert_limited, assert_malformed, floats, words};
use super::testing::Writer;
use super::{Error, Options, encoded_payload};
use loom_model_payload::{Limits, decode};
use loom_wire_bytes::decode_base64;
use std::cell::RefCell;

const EXTENSION: &str = "KHR_texture_transform";
const OVER_BUDGET: &str = "accessor data exceeds the read budget";
const ATLAS: &[u8] = b"iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAADklEQVR4nGP4z8AAQv8BD/kD/YURmXYAAAAASUVORK5CYII=";

fn untrusted(components: usize) -> Options {
    Options {
        components,
        ..Limits::UNTRUSTED.into()
    }
}

fn material(set: &str, transform: &str) -> String {
    let set = if set.is_empty() {
        String::new()
    } else {
        format!(r#","texCoord":{set}"#)
    };
    let transform = if transform.is_empty() {
        String::new()
    } else {
        format!(r#","extensions":{{"{EXTENSION}":{transform}}}"#)
    };
    format!(r#"{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":0{set}{transform}}}}}}}"#)
}

fn primitive(more: &str, material: usize) -> String {
    format!(r#"{{"attributes":{{"POSITION":0,"TEXCOORD_0":1{more}}},"material":{material}}}"#)
}

fn mesh(primitives: &[String]) -> Vec<String> {
    vec![format!(r#"{{"primitives":[{}]}}"#, primitives.join(","))]
}

fn triangle() -> Writer {
    let mut w = Writer::default();
    w.bounded(&[0., 0., 0., 1., 0., 0., 0., 1., 0.], "VEC3");
    w.floats(&[0., 0., 1., 0., 0., 1.], "VEC2");
    let second = words(&[65535, 0, 0, 65535, 65535, 65535]);
    w.typed(&second, 5123, 6, "VEC2", NORMALIZED);
    w.meshes = mesh(&[primitive(r#","TEXCOORD_1":2"#, 0)]);
    w.nodes = vec![r#"{"mesh":0}"#.into()];
    w.scene_nodes = vec![0];
    w.extra = vec![format!(r#""extensionsUsed":["{EXTENSION}"]"#)];
    w.textures = vec![r#"{"source":0}"#.into()];
    w.images = vec![r#"{"uri":"atlas.png"}"#.into()];
    w
}

#[test]
fn a_required_override_scales_turns_and_moves_before_v_is_flipped() {
    let mut w = triangle();
    let transform = format!(
        r#"{{"texCoord":1,"scale":[2,-3],"rotation":{},"offset":[0.25,0.5]}}"#,
        std::f64::consts::FRAC_PI_2
    );
    w.materials = vec![material("0", &transform)];
    w.extra
        .push(format!(r#""extensionsRequired":["{EXTENSION}"]"#));
    let data = w.document(true).into_bytes();
    let bytes = encoded_payload(&data, untrusted(15), None).unwrap();
    let model = decode(&bytes, Limits::UNTRUSTED).unwrap();
    let found = floats(model.meshes()[0].texcoords);
    let expected = [0.25, 2.5, -2.75, 0.5, -2.75, 2.5];
    assert_eq!(found.len(), expected.len());
    for (a, b) in found.iter().zip(expected) {
        assert!((a - b).abs() <= 1e-6, "{found:?}");
    }
    assert_limited(&data, untrusted(14), OVER_BUDGET);
}

#[test]
fn a_positive_rotation_turns_the_picture_clockwise() {
    let mut w = triangle();
    let quarter = std::f64::consts::FRAC_PI_2;
    let corners = [[0., 1.], [1., 1.], [0., 0.]];
    for (rotation, offset, shown) in [
        (0., [0., 0.], corners),
        (quarter, [0., 1.], [[0., 0.], [0., 1.], [1., 0.]]),
        (2. * quarter, [1., 1.], [[1., 0.], [0., 0.], [1., 1.]]),
        (-quarter, [1., 0.], [[1., 1.], [1., 0.], [0., 1.]]),
    ] {
        w.materials = vec![material(
            "",
            &format!(r#"{{"rotation":{rotation},"offset":{offset:?}}}"#),
        )];
        let bytes = encoded_payload(&w.glb(), untrusted(15), None).unwrap();
        let model = decode(&bytes, Limits::UNTRUSTED).unwrap();
        let found = floats(model.meshes()[0].texcoords);
        assert_eq!(found.len(), 6);
        for (a, b) in found.iter().zip(shown.as_flattened()) {
            assert!((a - b).abs() <= 1e-6, "{rotation}: {found:?}");
        }
    }
}

#[test]
fn materials_of_one_image_and_accessor_keep_their_own_mappings() {
    let mut w = triangle();
    w.materials = vec![
        material("1", r#"{"offset":[-1,2]}"#),
        material("1", ""),
        material("1", r#"{"texCoord":0,"scale":[0,2]}"#),
        material("", "{}"),
        material("", ""),
    ];
    let primitives: Vec<_> = (0..w.materials.len())
        .map(|i| primitive(r#","TEXCOORD_1":2"#, i))
        .collect();
    w.meshes = mesh(&primitives);
    let requests = RefCell::new(Vec::new());
    let resolve = |uri: &str| {
        requests.borrow_mut().push(uri.to_owned());
        decode_base64(ATLAS)
    };
    let mut options = Options::from(Limits::PLUGIN);
    options.components = 21;
    options.limits.vertices = 15;
    let bytes = encoded_payload(&w.glb(), options, Some(&resolve)).unwrap();
    let model = decode(&bytes, Limits::PLUGIN).unwrap();
    assert_eq!(*requests.borrow(), ["atlas.png"]);
    assert_eq!(model.textures().len(), 1);
    let textures: Vec<_> = model.materials().iter().map(|m| m.texture).collect();
    assert_eq!(textures, [0; 5]);
    let materials: Vec<_> = model.meshes().iter().map(|m| m.material).collect();
    assert_eq!(materials, [0, 1, 2, 3, 4]);
    let texcoords: Vec<_> = model.meshes().iter().map(|m| floats(m.texcoords)).collect();
    assert_eq!(
        texcoords,
        [
            [0., -1., -1., -2., 0., -2.],
            [1., 1., 0., 0., 1., 0.],
            [0., 1., 0., 1., 0., -1.],
            [0., 1., 1., 1., 0., 0.],
            [0., 1., 1., 1., 0., 0.],
        ]
    );
    options.limits.vertices -= 1;
    let error = encoded_payload(&w.glb(), options, Some(&resolve)).unwrap_err();
    let expected = matches!(&error, Error::LimitExceeded(m) if m == "more than 14 vertices");
    assert!(expected, "{error:?}");
}

#[test]
fn sparse_values_over_a_strided_set_count_their_indices() {
    let mut w = triangle();
    let base = w.floats(&[0., 0., 99., 1., 0., 99., 0., 1.], "VEC2");
    w.strides.insert(w.accessors[base].view.unwrap(), 12);
    w.accessors[base].count = 3;
    let indices = w.view(&[1]);
    let values = w.floats(&[-2., 0.25], "VEC2");
    let values = w.accessors[values].view.unwrap();
    w.details.insert(
        base,
        format!(
            r#","sparse":{{"count":1,"indices":{{"componentType":5121,"bufferView":{indices}}},"values":{{"bufferView":{values}}}}}"#
        ),
    );
    let sets = format!(r#","TEXCOORD_1":2,"TEXCOORD_2":{base}"#);
    w.meshes = mesh(&[primitive(&sets, 0)]);
    w.materials = vec![material("2", r#"{"scale":[2,3]}"#)];
    let bytes = encoded_payload(&w.glb(), untrusted(16), None).unwrap();
    let model = decode(&bytes, Limits::UNTRUSTED).unwrap();
    assert_eq!(
        floats(model.meshes()[0].texcoords),
        [0., 1., -4., 0.25, 0., -2.]
    );
    assert_limited(&w.glb(), untrusted(15), OVER_BUDGET);
}

#[test]
fn malformed_transforms_and_coordinate_sets_are_refused() {
    let mut w = triangle();
    for (transform, ending) in [
        ("false", "KHR_texture_transform is invalid"),
        ("null", "KHR_texture_transform is invalid"),
        (r#"{"rotation":true}"#, "rotation is invalid"),
        (r#"{"rotation":"0"}"#, "rotation is invalid"),
        (r#"{"scale":[1]}"#, "scale is invalid"),
        (r#"{"scale":[1,1e100]}"#, "scale is invalid"),
        (r#"{"offset":[1,2,3]}"#, "offset is invalid"),
        (r#"{"offset":[0,false]}"#, "offset is invalid"),
        (
            r#"{"texCoord":-1}"#,
            "KHR_texture_transform texCoord is out of range",
        ),
        (
            r#"{"texCoord":0.5}"#,
            "KHR_texture_transform texCoord is out of range",
        ),
        (
            r#"{"texCoord":true}"#,
            "KHR_texture_transform texCoord is out of range",
        ),
        (r#"{"texCoord":2}"#, "is missing TEXCOORD_2"),
    ] {
        w.materials = vec![material("", transform)];
        assert_malformed(&w.glb(), ending);
    }
    w.materials = vec![material("", r#"{"offset":[0,1]}"#)];
    let textures = std::mem::take(&mut w.textures);
    assert_malformed(&w.glb(), "baseColorTexture index is out of range");
    w.textures = textures;
    for set in ["-1", "0.5", "1e100"] {
        w.materials = vec![material(set, r#"{"texCoord":1}"#)];
        assert_malformed(&w.glb(), "baseColorTexture texCoord is out of range");
    }
}

#[test]
fn a_bad_selected_set_and_results_that_are_not_finite_are_refused() {
    let mut w = triangle();
    w.materials = vec![material("1", r#"{"scale":[2,1]}"#)];
    let plain = [0., 0., 1., 0., 0., 1.];
    let overflow = w.floats(&[0., 0., f32::MAX, 0., 0., 1.], "VEC2");
    let nonfinite = w.floats(&[0., 0., 1., f32::NAN, 0., 1.], "VEC2");
    let integers: Vec<u8> = [0u32, 0, 1, 0, 0, 1]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let integers = w.typed(&integers, 5125, 6, "VEC2", "");
    let normalized = w.floats(&plain, "VEC2");
    w.details.insert(normalized, NORMALIZED.into());
    let huge = w.implicit(i32::MAX as usize, "VEC2", "");
    for (set, ending) in [
        (0, "TEXCOORD_1 accessor has type VEC3"),
        (99, "TEXCOORD_1 is out of range"),
        (overflow, "transformed TEXCOORD_1 is not finite"),
        (nonfinite, "TEXCOORD_1 has non-finite values"),
        (integers, "TEXCOORD_1 component type is invalid"),
        (normalized, "TEXCOORD_1 component type is invalid"),
        (huge, "TEXCOORD_1 count differs from POSITION"),
    ] {
        w.meshes = mesh(&[primitive(&format!(r#","TEXCOORD_1":{set}"#), 0)]);
        assert_malformed(&w.glb(), ending);
    }
}
