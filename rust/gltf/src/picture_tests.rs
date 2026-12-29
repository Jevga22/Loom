use super::checks::{CORNERS, TEXTURED, model, png};
use super::encoded_payload;
use super::image::dds_tests::{BLUE, old as dds};
use super::image::ktx_tests::sample;
use super::testing::{Writer, base64, payload, standard};
use loom_wire_bytes::decode_base64;
use std::cell::Cell;

const WEBP: &[u8] = b"UklGRiIAAABXRUJQVlA4TBYAAAAvAQAAEA9wMvaDIV/GbQBDGhWI6H8A";
const COLOR: [u8; 8] = [0, 248, 31, 0, 228, 228, 228, 228];
const BASE: &str = r#"{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}"#;
const NORMAL: &str = r#"{"normalTexture":{"index":0}}"#;

fn painted(materials: &[String]) -> Writer {
    let mut w = Writer::triangle(true);
    let primitives: Vec<_> = (0..materials.len())
        .map(|i| format!(r#"{{"attributes":{{"POSITION":0}},"indices":1,"material":{i}}}"#))
        .collect();
    w.meshes = vec![format!(r#"{{"primitives":[{}]}}"#, primitives.join(","))];
    w.materials = materials.to_vec();
    w
}

fn mapped(material: &str) -> Writer {
    let mut w = Writer::default();
    w.bounded(&CORNERS, "VEC3");
    w.floats(&[0., 0., 1., 0., 0., 1.], "VEC2");
    w.meshes = vec![TEXTURED.into()];
    w.nodes = vec![r#"{"mesh":0}"#.into()];
    w.scene_nodes = vec![0];
    w.materials = vec![material.into()];
    w
}

fn embedded(kind: &str, data: &[u8]) -> String {
    format!(r#"{{"uri":"data:image/{kind};base64,{}"}}"#, base64(data))
}

fn extended(extension: &str, own: &str) -> String {
    format!(r#"{{{own}"extensions":{{"{extension}":{{"source":0}}}}}}"#)
}

fn compressed(material: &str, data: &[u8]) -> Vec<u8> {
    let mut w = mapped(material);
    let view = w.view(data);
    w.images = vec![format!(
        r#"{{"bufferView":{view},"mimeType":"image/vnd-ms.dds"}}"#
    )];
    w.textures = vec![extended("MSFT_texture_dds", "")];
    w.extra = vec![r#""extensionsUsed":["MSFT_texture_dds"]"#.into()];
    payload(&w.glb()).unwrap()
}

#[test]
fn materials_of_one_image_keep_their_factors_and_ask_for_it_apart() {
    let image = png(1, 1, &[0, 128, 64, 255]);
    let mut w = painted(&[
        r#"{"pbrMetallicRoughness":{"metallicRoughnessTexture":{"index":0}}}"#.into(),
        r#"{"pbrMetallicRoughness":{"metallicRoughnessTexture":{"index":1},"metallicFactor":0.5,"roughnessFactor":0.25}}"#.into(),
    ]);
    w.image(&image);
    w.textures.push(r#"{"source":0}"#.into());
    let bytes = payload(&w.glb()).unwrap();
    let model = model(&bytes);
    let [first, second] = model.materials() else {
        panic!("{:?}", model.materials());
    };
    assert!((first.roughness - 128. / 255.).abs() <= 0.01);
    assert!((first.metalness - 64. / 255.).abs() <= 0.01);
    assert_eq!(second.roughness, first.roughness * 0.25);
    assert_eq!(second.metalness, first.metalness * 0.5);

    w.images = vec![r#"{"uri":"surface.png"}"#.into()];
    let asked = Cell::new(0);
    let resolve = |name: &str| {
        assert_eq!(name, "surface.png");
        asked.set(asked.get() + 1);
        Some(image.clone())
    };
    let external = encoded_payload(&w.glb(), standard(), Some(&resolve)).unwrap();
    assert_eq!(external, bytes);
    assert_eq!(asked.get(), 2);
}

#[test]
fn alpha_of_a_texture_is_ignored_unless_the_material_uses_it() {
    let png = png(2, 1, &[200, 100, 50, 0, 40, 80, 160, 128]);
    let webp = decode_base64(WEBP).unwrap();
    for (name, image) in [("png", png), ("webp", webp)] {
        let look = r#""pbrMetallicRoughness":{"baseColorTexture":{"index":0},"metallicRoughnessTexture":{"index":0}}"#;
        let materials = ["", r#","alphaMode":"OPAQUE""#, r#","alphaMode":"MASK""#];
        let mut w = painted(&materials.map(|mode| format!("{{{look}{mode}}}")));
        w.image(&image);
        let bytes = payload(&w.glb()).unwrap();
        let model = model(&bytes);
        let used: Vec<_> = model.materials().iter().map(|m| m.texture).collect();
        assert_eq!(used, [0, 0, 1], "{name}");
        let pixels: Vec<_> = model.textures().iter().map(|t| t.rgba).collect();
        assert_eq!(
            pixels,
            [
                [200, 100, 50, 255, 40, 80, 160, 255],
                [0, 0, 0, 0, 20, 40, 80, 128]
            ],
            "{name}"
        );
        let first = &model.materials()[0];
        assert!((first.roughness - 90. / 255.).abs() <= 0.003, "{name}");
        assert!((first.metalness - 105. / 255.).abs() <= 0.003, "{name}");
    }
}

#[test]
fn opaque_and_blended_materials_share_a_texture_without_alpha() {
    let look = r#""pbrMetallicRoughness":{"baseColorTexture":{"index":0}}"#;
    let mut w = Writer::triangle(true);
    w.materials = vec![
        format!(r#"{{{look},"alphaMode":"BLEND"}}"#),
        format!("{{{look}}}"),
    ];
    w.image(&png(1, 1, &[200, 100, 50, 255]));
    let bytes = payload(&w.glb()).unwrap();
    let model = model(&bytes);
    let used: Vec<_> = model.materials().iter().map(|m| m.texture).collect();
    assert_eq!(used[..2], [0, 0]);
    assert_eq!(model.textures().len(), 1);
}

#[test]
fn names_of_materials_and_meshes_reach_the_payload() {
    let names = [r#"{"name":"Scarf.002"}"#, r#"{"name":"bad/name"}"#];
    let bytes = payload(&painted(&names.map(String::from)).glb()).unwrap();
    let model = model(&bytes);
    let materials: Vec<_> = model.materials().iter().map(|m| m.name).collect();
    assert_eq!(materials, ["Scarf.002", "bad_name"]);
    assert!(model.meshes().iter().all(|m| !m.name.is_empty()));
}

#[test]
fn a_model_with_only_a_dds_texture_shows_it() {
    let bytes = compressed(BASE, &dds(&COLOR, b"DXT1"));
    let model = model(&bytes);
    assert_eq!(model.materials()[0].texture, 0);
    let texture = &model.textures()[0];
    assert_eq!((texture.width, texture.height), (4, 4));
    let row = [
        255, 0, 0, 255, 0, 0, 255, 255, 170, 0, 85, 255, 85, 0, 170, 255,
    ];
    assert_eq!(texture.rgba[..16], row);
}

#[test]
fn normal_maps_of_two_channels_get_their_height() {
    let half = |value: u8| [value, value, 0, 0, 0, 0, 0, 0];
    let map = dds(&[half(204), half(128)].concat(), b"ATI2");
    let bytes = compressed(NORMAL, &map);
    let normal = model(&bytes);
    assert_eq!(normal.materials()[0].normal, Some((0, 1.)));
    assert_eq!(normal.textures()[0].rgba[..4], [204, 128, 229, 255]);
    let bytes = compressed(BASE, &map);
    assert_eq!(model(&bytes).textures()[0].rgba[..4], [204, 128, 0, 255]);
}

#[test]
fn a_png_source_wins_over_dds_and_dds_can_hold_metal_and_roughness() {
    let mut w = mapped(
        r#"{"pbrMetallicRoughness":{"baseColorTexture":{"index":0},"metallicRoughnessTexture":{"index":1}}}"#,
    );
    w.images = vec![
        embedded("vnd-ms.dds", &dds(&BLUE, b"DXT1")),
        embedded("png", &png(1, 1, &[0, 255, 0, 255])),
    ];
    w.textures = vec![
        extended("MSFT_texture_dds", r#""source":1,"#),
        extended("MSFT_texture_dds", ""),
    ];
    let bytes = payload(w.document(true).as_bytes()).unwrap();
    let model = model(&bytes);
    let material = &model.materials()[0];
    assert_eq!((material.metalness, material.roughness), (1., 1.));
    assert_eq!(material.finish, Some(1));
    let [color, finish] = model.textures() else {
        panic!("{}", model.textures().len());
    };
    assert_eq!(color.rgba, [0, 255, 0, 255]);
    assert_eq!(finish.rgba[..4], [255, 0, 255, 255]);
}

#[test]
fn a_model_that_requires_basis_textures_loads_them() {
    for name in ["alpha", "opaque", "packed"] {
        let packed = sample(name);
        let mut w = mapped(BASE);
        w.images = vec![embedded("ktx2", &packed.data)];
        w.textures = vec![extended("KHR_texture_basisu", "")];
        w.extra = ["Used", "Required"]
            .iter()
            .map(|list| format!(r#""extensions{list}":["KHR_texture_basisu"]"#))
            .collect();
        let bytes = payload(w.document(true).as_bytes()).unwrap();
        let model = model(&bytes);
        let texture = &model.textures()[0];
        let size = (packed.width, packed.height);
        assert_eq!((texture.width, texture.height), size, "{name}");
    }
}

#[test]
fn a_model_with_another_image_keeps_using_it() {
    let mut w = mapped(BASE);
    w.images = ["opaque", "alpha"]
        .iter()
        .map(|name| embedded("ktx2", &sample(name).data))
        .collect();
    w.textures = vec![extended("KHR_texture_basisu", r#""source":1,"#)];
    let bytes = payload(w.document(true).as_bytes()).unwrap();
    let widths: Vec<_> = model(&bytes).textures().iter().map(|t| t.width).collect();
    assert_eq!(widths, [29]);
}

#[test]
fn an_unreadable_image_is_read_once_for_all_materials() {
    let look = r#"{"pbrMetallicRoughness":{"metallicRoughnessTexture":{"index":0}}}"#;
    let mut w = painted(&vec![look.into(); 20]);
    w.textures = vec![extended("KHR_texture_basisu", "")];
    w.images = vec![r#"{"uri":"damaged.ktx2"}"#.into()];
    let mut data = sample("packed").data;
    data.truncate(data.len() - 8);
    let asked = Cell::new(0);
    let resolve = |_: &str| {
        asked.set(asked.get() + 1);
        Some(data.clone())
    };
    let bytes = encoded_payload(w.document(true).as_bytes(), standard(), Some(&resolve)).unwrap();
    assert_eq!(model(&bytes).meshes().len(), 20);
    assert_eq!(asked.get(), 1);
}
