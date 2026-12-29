use super::checks::{self, CORNERS, NORMALIZED, TEXTURED, floats, model, png};
use super::encoded_payload;
use super::testing::{Writer, base64, payload, standard};
use loom_model_payload::{Limits, Surface, decode};
use std::cell::RefCell;

const BASE: &str = r#"{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}"#;
const UNLIT: &str = r#""extensions":{"KHR_materials_unlit":{}}"#;
const HIDDEN: &str = r#""extensions":{"KHR_node_visibility":{"visible":false}}"#;
const FLAT: [u8; 4] = [128, 128, 255, 255];
const CLAMPED: u32 = 1;

fn painted(material: &str, samplers: &str) -> Writer {
    let mut w = Writer::default();
    let position = w.bounded(&CORNERS, "VEC3");
    let uv = w.floats(&[0., 0., 1., 0., 0., 1.], "VEC2");
    w.meshes = vec![format!(
        r#"{{"primitives":[{{"attributes":{{"POSITION":{position},"TEXCOORD_0":{uv},"TEXCOORD_1":{uv}}},"material":0}}]}}"#
    )];
    w.nodes = vec![r#"{"mesh":0}"#.into()];
    w.scene_nodes = vec![0];
    w.materials = vec![material.into()];
    w.images = [[200, 100, 50, 128], [10, 20, 30, 255]]
        .iter()
        .map(|color| {
            let image = base64(&png(1, 1, color));
            format!(r#"{{"uri":"data:image/png;base64,{image}"}}"#)
        })
        .collect();
    w.textures = vec![
        r#"{"source":0,"sampler":0}"#.into(),
        r#"{"source":1,"sampler":1}"#.into(),
    ];
    w.extra = vec![format!(r#""samplers":[{samplers}]"#)];
    w
}

fn encoded(data: &[u8]) -> Vec<u8> {
    let bytes = payload(data).unwrap();
    assert_eq!(model(&bytes).encoded(), bytes);
    bytes
}

fn surface(material: &str, samplers: &str) -> Surface {
    let bytes = encoded(painted(material, samplers).document(true).as_bytes());
    model(&bytes).materials()[0].surface
}

#[test]
fn coverage_is_read() {
    for (material, coverage, cutoff) in [
        ("{}", 0, 0.),
        (r#"{"alphaMode":"MASK"}"#, 1, 0.5),
        (r#"{"alphaMode":"MASK","alphaCutoff":0.25}"#, 1, 0.25),
        (r#"{"alphaMode":"MASK","alphaCutoff":7}"#, 1, 1.),
        (r#"{"alphaMode":"BLEND","alphaCutoff":0.25}"#, 2, 0.),
    ] {
        let found = surface(material, "");
        assert_eq!(
            (found.coverage, found.cutoff),
            (coverage, cutoff),
            "{material}"
        );
    }
}

#[test]
fn textures_continue_as_their_sampler_says() {
    for (material, samplers, wrap) in [
        (BASE, "", 0),
        (BASE, r#"{"wrapS":33071,"wrapT":33648}"#, CLAMPED | 2 << 2),
        (BASE, r#"{"wrapS":1}"#, 0),
        ("{}", r#"{"wrapS":33071}"#, 0),
    ] {
        assert_eq!(
            surface(material, samplers).wrap,
            wrap,
            "{material} {samplers}"
        );
    }
}

#[test]
fn an_emissive_texture_needs_the_places_of_the_base_color() {
    let both = |emissive: &str| {
        let material = format!(
            r#"{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}}}},"emissiveFactor":[1,1,1],"emissiveTexture":{emissive}}}"#
        );
        surface(&material, "")
    };
    assert_eq!(both(r#"{"index":1}"#).emission_texture, 1);
    assert_eq!(both(r#"{"index":1,"texCoord":0}"#).emission_texture, 1);
    assert_eq!(both(r#"{"index":1,"texCoord":1}"#), Surface::default());
}

#[test]
fn a_broken_glow_is_left_out_and_the_model_opens() {
    for texture in [
        r#"{"index":99}"#,
        r#"{"index":-1}"#,
        r#"{"index":"a"}"#,
        "{}",
        r#"{"index":1,"texCoord":7}"#,
        r#"{"index":1,"extensions":{"KHR_texture_transform":{"scale":[1]}}}"#,
    ] {
        let material = format!(r#"{{"emissiveFactor":[1,1,1],"emissiveTexture":{texture}}}"#);
        assert_eq!(surface(&material, ""), Surface::default(), "{texture}");
    }
    let glowing = r#"{"emissiveFactor":[1,1,1],"emissiveTexture":{"index":1}}"#;
    let mut w = painted(glowing, "");
    w.images = vec![
        r#"{"uri":"paint.png"}"#.into(),
        r#"{"uri":"glow.png"}"#.into(),
    ];
    let bytes = encoded_payload(w.document(true).as_bytes(), standard(), Some(&|_| None)).unwrap();
    assert_eq!(model(&bytes).materials()[0].surface, Surface::default());
}

#[test]
fn plain_materials_keep_their_bytes() {
    let start = |material: &str| {
        let bytes = encoded(painted(material, "").document(true).as_bytes());
        bytes[..8].to_vec()
    };
    assert_eq!(start("{}"), *b"TGM3\x02\0\0\0");
    assert_eq!(start(r#"{"alphaMode":"BLEND"}"#), *b"TGM3\x03\0\0\0");
}

fn damaged(bytes: &[u8], at: usize, word: u32) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
    bytes
}

#[test]
fn damaged_surfaces_are_refused() {
    let material = r#"{"alphaMode":"MASK","emissiveFactor":[1,0,0]}"#;
    let bytes = encoded(painted(material, "").document(true).as_bytes());
    let start = 32 + 36;
    for (word, value) in [
        (0, 3),
        (0, 0),
        (1, f32::NAN.to_bits()),
        (1, 1.5f32.to_bits()),
        (2, 3),
        (2, 16),
        (3, 2f32.to_bits()),
        (3, f32::INFINITY.to_bits()),
        (6, 0),
        (7, 12),
    ] {
        let changed = damaged(&bytes, start + word * 4, value);
        assert!(
            decode(&changed, Limits::STANDARD).is_err(),
            "word {word} value {value}"
        );
    }
    assert!(decode(&damaged(&bytes, 4, 2), Limits::STANDARD).is_err());
    for length in start..start + 32 {
        assert!(
            decode(&bytes[..length], Limits::STANDARD).is_err(),
            "{length}"
        );
    }
}

fn colored(add: impl FnOnce(&mut Writer) -> usize) -> (Vec<u8>, u8) {
    let mut w = Writer::default();
    let position = w.bounded(&CORNERS, "VEC3");
    let color = add(&mut w);
    w.meshes = vec![format!(
        r#"{{"primitives":[{{"attributes":{{"POSITION":{position},"COLOR_0":{color}}}}}]}}"#
    )];
    w.nodes = vec![r#"{"mesh":0}"#.into()];
    w.scene_nodes = vec![0];
    let bytes = encoded(&w.glb());
    (model(&bytes).meshes()[0].colors.to_vec(), bytes[4])
}

#[test]
fn vertex_colors_are_read() {
    let (colors, _) = colored(|w| w.floats(&[1., 0., 0., 0., 1., 0., 0., 0., 0.5], "VEC3"));
    assert_eq!(colors, [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 188, 255]);
    let bytes = [255, 0, 0, 128, 0, 255, 0, 255, 0, 0, 255, 0];
    let (colors, _) = colored(|w| w.typed(&bytes, 5121, 12, "VEC4", NORMALIZED));
    assert_eq!(colors, bytes);
    let (colors, version) = colored(|w| w.floats(&[1.; 12], "VEC4"));
    assert!(colors.is_empty() && version < 3);
    for (values, kind) in [
        (&[1., 0., 0.][..], "VEC3"),
        (&[1., 0., 0.], "SCALAR"),
        (&[1., 0., 0., 0., f32::NAN, 0., 0., 0., 1.], "VEC3"),
    ] {
        assert!(
            colored(|w| w.floats(values, kind)).0.is_empty(),
            "{values:?} {kind}"
        );
    }
}

#[test]
fn glow_gives_way_when_the_payload_is_too_large() {
    let glowing = r#"{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}},"emissiveFactor":[1,1,1],"emissiveTexture":{"index":1}}"#;
    let data = painted(glowing, "").document(true).into_bytes();
    let whole = encoded(&data);
    assert_eq!(model(&whole).textures().len(), 2);
    let small = squeezed(&data, &whole);
    let small = model(&small);
    assert_eq!(small.textures().len(), 1);
    assert_eq!(small.materials()[0].texture, 0);
    assert_eq!(small.materials()[0].surface, Surface::default());
}

fn squeezed(data: &[u8], whole: &[u8]) -> Vec<u8> {
    let mut options = standard();
    options.limits.payload_bytes = whole.len();
    assert_eq!(checks::read(data, options).unwrap(), whole);
    options.limits.payload_bytes -= 1;
    checks::read(data, options).unwrap()
}

#[test]
fn hidden_nodes_are_not_drawn() {
    let hidden = |more: &str| format!("{{{HIDDEN}{more}}}");
    let meshes = |nodes: &[String]| {
        let mut w = painted("{}", "");
        w.nodes = nodes.to_vec();
        model(&encoded(w.document(true).as_bytes())).meshes().len()
    };
    let plain = r#"{"mesh":0}"#.to_owned();
    let parent = r#"{"mesh":0,"children":[1]}"#.to_owned();
    assert_eq!(meshes(&[parent.clone(), plain.clone()]), 2);
    assert_eq!(meshes(&[parent, hidden(r#","mesh":0"#)]), 1);
    let two = r#"{"mesh":0,"children":[1,3]}"#.to_owned();
    let branch = hidden(r#","children":[2]"#);
    assert_eq!(meshes(&[two, branch, plain.clone(), plain]), 2);
    assert_eq!(meshes(&[hidden(r#","mesh":0"#)]), 1);
    let empty = r#"{"children":[1]}"#.to_owned();
    assert_eq!(meshes(&[empty, hidden(r#","mesh":0"#)]), 1);
}

#[test]
fn names_with_escapes_are_found_as_they_are_on_disk() {
    let w = Writer::triangle(false);
    let asked = RefCell::new(Vec::new());
    let find = |name: &str| {
        asked.borrow_mut().push(name.to_owned());
        (name == "my model.bin").then(|| w.bin.clone())
    };
    let read = |uri: &str| {
        let found = encoded_payload(w.external(uri).as_bytes(), standard(), Some(&find));
        (found.is_ok(), asked.take())
    };
    let names = ["my%20model.bin".to_owned(), "my model.bin".into()];
    assert_eq!(read("my%20model.bin"), (true, names.to_vec()));
    for name in [
        "%252e%252e/x.bin",
        "a/%252e%252e/%252e%252e/x.bin",
        "%255c%255chost.bin",
    ] {
        assert_eq!(read(name), (false, vec![name.to_owned()]));
    }
}

fn mapped(material: &str, images: &[Vec<u8>], sets: usize) -> Vec<u8> {
    let mut w = Writer::default();
    let position = w.bounded(&CORNERS, "VEC3");
    let mut attributes = format!(r#""POSITION":{position}"#);
    for set in 0..sets {
        let uv = w.floats(&[0., 0., 1., 0., set as f32, 1.], "VEC2");
        attributes += &format!(r#","TEXCOORD_{set}":{uv}"#);
    }
    for image in images {
        w.image(image);
    }
    w.materials = vec![material.into()];
    w.meshes = vec![format!(
        r#"{{"primitives":[{{"attributes":{{{attributes}}},"material":0}}]}}"#
    )];
    w.nodes = vec![r#"{"mesh":0}"#.into()];
    w.scene_nodes = vec![0];
    w.glb()
}

fn pixels(bytes: &[u8]) -> Vec<Vec<u8>> {
    let model = model(bytes);
    model.textures().iter().map(|t| t.rgba.to_vec()).collect()
}

#[track_caller]
fn assert_finish(bytes: &[u8], roughness: f32, metalness: f32) {
    let model = model(bytes);
    let found = (
        model.materials()[0].roughness,
        model.materials()[0].metalness,
    );
    assert!((found.0 - roughness).abs() <= 0.003, "{found:?}");
    assert!((found.1 - metalness).abs() <= 0.003, "{found:?}");
}

#[test]
fn one_image_serves_as_occlusion_roughness_and_metalness() {
    let gloss = [10, 20, 30, 255, 40, 50, 60, 255];
    let material = r#"{"normalTexture":{"index":0,"scale":0.5},"occlusionTexture":{"index":1},"pbrMetallicRoughness":{"metallicRoughnessTexture":{"index":1},"roughnessFactor":0.75,"metallicFactor":0.25}}"#;
    let images = [png(1, 1, &FLAT), png(2, 1, &gloss)];
    let bytes = encoded(&mapped(material, &images, 1));
    let model = model(&bytes);
    let m = &model.materials()[0];
    assert_eq!(
        (m.texture, m.normal, m.finish),
        (-1, Some((0, 0.5)), Some(1))
    );
    assert_eq!((m.roughness, m.metalness), (0.75, 0.25));
    assert_eq!(pixels(&bytes), [FLAT.to_vec(), gloss.to_vec()]);
    assert_eq!(bytes[4], 3);
}

#[test]
fn separate_images_are_packed_with_the_strength_of_the_occlusion() {
    let gloss = png(2, 1, &[1, 20, 30, 255, 2, 50, 60, 255]);
    let shade = png(1, 2, &[0, 9, 9, 255, 155, 9, 9, 255]);
    let material = r#"{"occlusionTexture":{"index":0,"strength":0.5},"pbrMetallicRoughness":{"metallicRoughnessTexture":{"index":1}}}"#;
    let bytes = encoded(&mapped(material, &[shade, gloss], 1));
    let model = model(&bytes);
    assert_eq!(model.materials()[0].finish, Some(0));
    let sizes: Vec<_> = model
        .textures()
        .iter()
        .map(|t| (t.width, t.height))
        .collect();
    assert_eq!(sizes, [(2, 2)]);
    let packed = [
        [128, 20, 30, 255],
        [128, 50, 60, 255],
        [205, 20, 30, 255],
        [205, 50, 60, 255],
    ];
    assert_eq!(pixels(&bytes), [packed.concat()]);
}

#[test]
fn one_image_is_packed_again_for_a_weaker_occlusion() {
    let material = r#"{"occlusionTexture":{"index":0,"strength":0.5},"pbrMetallicRoughness":{"metallicRoughnessTexture":{"index":0}}}"#;
    let bytes = encoded(&mapped(material, &[png(1, 1, &[0, 102, 51, 255])], 1));
    assert_eq!(pixels(&bytes), [[128, 102, 51, 255]]);
}

#[test]
fn an_occlusion_is_left_out_with_a_broken_roughness() {
    let material = r#"{"occlusionTexture":{"index":0},"pbrMetallicRoughness":{"metallicRoughnessTexture":{"index":1}}}"#;
    let images = [png(1, 1, &[0, 102, 51, 255]), vec![1, 2, 3]];
    let bytes = encoded(&mapped(material, &images, 1));
    assert!(model(&bytes).textures().is_empty());
}

#[test]
fn a_map_needs_its_coordinates_in_every_part_with_the_material() {
    let mut w = painted(r#"{"normalTexture":{"index":0}}"#, "{}");
    w.meshes = vec![
        r#"{"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},"material":0},{"attributes":{"POSITION":0},"material":0}]}"#.into(),
    ];
    let bytes = encoded(w.document(true).as_bytes());
    assert!(model(&bytes).textures().is_empty());
}

#[test]
fn roughness_alone_leaves_the_occlusion_open() {
    let material = r#"{"pbrMetallicRoughness":{"metallicRoughnessTexture":{"index":0}}}"#;
    let bytes = encoded(&mapped(material, &[png(1, 1, &[7, 20, 30, 255])], 1));
    assert_eq!(pixels(&bytes), [[255, 20, 30, 255]]);
    let model = model(&bytes);
    let m = &model.materials()[0];
    assert_eq!((m.roughness, m.metalness), (1., 1.));
}

#[test]
fn maps_follow_the_coordinates_of_the_base_color() {
    let image = [0, 102, 51, 255];
    let material = r#"{"normalTexture":{"index":0,"texCoord":1},"occlusionTexture":{"index":0,"texCoord":0},"pbrMetallicRoughness":{"baseColorTexture":{"index":0},"metallicRoughnessTexture":{"index":0,"texCoord":1}}}"#;
    let bytes = encoded(&mapped(material, &[png(1, 1, &image)], 2));
    let model = model(&bytes);
    let m = &model.materials()[0];
    assert_eq!((m.normal, m.finish), (None, Some(1)));
    assert_eq!(pixels(&bytes), [image, [0, 255, 255, 255]]);
    assert_finish(&bytes, 0.4, 0.2);
}

#[test]
fn maps_alone_choose_their_own_coordinates() {
    let material = r#"{"normalTexture":{"index":0,"texCoord":1}}"#;
    let bytes = encoded(&mapped(material, &[png(1, 1, &FLAT)], 2));
    let model = model(&bytes);
    assert_eq!(model.materials()[0].normal, Some((0, 1.)));
    assert_eq!(
        floats(model.meshes()[0].texcoords),
        [0., 1., 1., 1., 1., 0.]
    );
}

#[test]
fn models_that_cannot_use_maps_keep_their_payload() {
    let image = [png(1, 1, &[0, 102, 51, 255])];
    let maps = r#""normalTexture":{"index":0},"occlusionTexture":{"index":0},"pbrMetallicRoughness":{"metallicRoughnessTexture":{"index":0}}"#;
    let bare = encoded(&mapped(&format!("{{{maps}}}"), &image, 0));
    assert_finish(&bare, 0.4, 0.2);
    let unlit = encoded(&mapped(&format!("{{{maps},{UNLIT}}}"), &image, 1));
    for bytes in [bare, unlit] {
        assert!(model(&bytes).textures().is_empty());
        assert!(bytes[4] < 3);
    }
}

#[test]
fn maps_repeat_like_the_base_color() {
    let with_sampler = |second: usize| {
        let material = r#"{"normalTexture":{"index":0},"pbrMetallicRoughness":{"metallicRoughnessTexture":{"index":1}}}"#;
        let mut w = Writer::default();
        w.bounded(&CORNERS, "VEC3");
        w.floats(&[0., 0., 1., 0., 0., 1.], "VEC2");
        w.image(&png(1, 1, &FLAT));
        w.image(&png(1, 1, &[255, 102, 51, 255]));
        w.textures = [0, second]
            .iter()
            .enumerate()
            .map(|(i, sampler)| format!(r#"{{"source":{i},"sampler":{sampler}}}"#))
            .collect();
        w.materials = vec![material.into()];
        w.meshes = vec![TEXTURED.into()];
        w.nodes = vec![r#"{"mesh":0}"#.into()];
        w.scene_nodes = vec![0];
        w.extra = vec![r#""samplers":[{"wrapS":33071},{"wrapS":10497}]"#.into()];
        encoded(w.document(true).as_bytes())
    };
    let maps = |bytes: &[u8]| {
        let model = model(bytes);
        let m = &model.materials()[0];
        (m.normal, m.finish, m.surface.wrap)
    };
    assert_eq!(maps(&with_sampler(0)), (Some((0, 1.)), Some(1), CLAMPED));
    let different = with_sampler(1);
    assert_eq!(maps(&different), (Some((0, 1.)), None, CLAMPED));
    assert_finish(&different, 0.4, 0.2);
}

#[test]
fn maps_give_way_when_the_payload_is_too_large() {
    let images = [[1, 2, 3, 255], FLAT, [255, 102, 51, 255]].map(|p| png(1, 1, &p));
    let material = r#"{"normalTexture":{"index":1},"pbrMetallicRoughness":{"baseColorTexture":{"index":0},"metallicRoughnessTexture":{"index":2}}}"#;
    let data = mapped(material, &images, 1);
    let whole = encoded(&data);
    assert_eq!(model(&whole).textures().len(), 3);
    let bytes = squeezed(&data, &whole);
    let small = model(&bytes);
    let m = &small.materials()[0];
    assert_eq!(small.textures().len(), 1);
    assert_eq!((m.texture, m.normal, m.finish), (0, None, None));
    assert_finish(&bytes, 0.4, 0.2);
}

#[test]
fn broken_maps_are_left_out() {
    let images = [png(1, 1, &[1, 2, 3, 255]), vec![1, 2, 3]];
    for map in [
        r#"{"index":9}"#,
        r#"{"index":0,"texCoord":-1}"#,
        r#"{"index":0,"extensions":{"KHR_texture_transform":{"scale":[1]}}}"#,
        r#""text""#,
        r#"{"index":1}"#,
    ] {
        let material = format!(r#"{{"normalTexture":{map},"occlusionTexture":{map}}}"#);
        let bytes = encoded(&mapped(&material, &images, 1));
        assert!(model(&bytes).textures().is_empty(), "{map}");
    }
}

#[test]
fn maps_outside_the_textures_are_refused() {
    let material = r#"{"normalTexture":{"index":0}}"#;
    let bytes = encoded(&mapped(material, &[png(1, 1, &FLAT)], 1));
    let start = 32 + 36;
    assert_eq!(bytes[start..start + 8], [0, 0, 0, 0, 0, 0, 128, 63]);
    for (word, value) in [
        (0, 1),
        (0, u32::MAX),
        (1, f32::NAN.to_bits()),
        (1, f32::INFINITY.to_bits()),
    ] {
        let changed = damaged(&bytes, start + word * 4, value);
        assert!(
            decode(&changed, Limits::STANDARD).is_err(),
            "word {word} value {value}"
        );
    }
    let material = r#"{"pbrMetallicRoughness":{"metallicRoughnessTexture":{"index":0}}}"#;
    let bytes = encoded(&mapped(material, &[png(1, 1, &FLAT)], 1));
    assert_eq!(bytes[start..start + 4], [0; 4]);
    assert!(decode(&damaged(&bytes, start, 1), Limits::STANDARD).is_err());
}
