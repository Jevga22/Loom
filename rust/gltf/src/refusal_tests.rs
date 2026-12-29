use super::checks::{assert_limited, assert_malformed, on_a_small_stack, read, refusal};
use super::testing::{Writer, payload, standard};
use super::{Error, Options, encoded_payload, robot};
use loom_model_payload::{Limits, decode};
use std::cell::Cell;

fn plugin() -> Options {
    Limits::PLUGIN.into()
}

fn indexed(corners: &[u16]) -> Writer {
    let mut w = Writer::triangle(false);
    w.shorts(corners);
    w.meshes = vec![r#"{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}"#.into()];
    w
}

fn with_nodes(nodes: &[&str], roots: &[usize]) -> Writer {
    let mut w = Writer::triangle(true);
    w.nodes = nodes.iter().map(|&n| n.into()).collect();
    w.scene_nodes = roots.to_vec();
    w
}

#[test]
fn damaged_containers_are_refused() {
    for data in [&b"hello"[..], &[0; 64]] {
        assert_eq!(refusal(data, standard()), Error::NotGltf);
    }
    let glb = Writer::triangle(true).glb();
    let mut longer = glb.clone();
    longer[8] = longer[8].wrapping_add(4);
    assert_malformed(&longer, "GLB length does not match the file");
    let mut chunk = glb.clone();
    chunk[12..16].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0x7F]);
    assert_malformed(&chunk, "GLB chunk runs past the file");
    let mut version = glb;
    version[4] = 1;
    let text = "GLB container version is not 2".into();
    assert_eq!(refusal(&version, standard()), Error::Unsupported(text));
    let old = br#"{"asset":{"version":"1.0"}}"#;
    let text = "glTF version 1.0 is not 2.x".into();
    assert_eq!(refusal(old, standard()), Error::Unsupported(text));
    let deep = format!(
        r#"{{"asset":{{"version":"2.0"}},"x":{}{}}}"#,
        "[".repeat(100),
        "]".repeat(100)
    );
    assert_limited(
        deep.as_bytes(),
        standard(),
        "JSON nesting is deeper than 48",
    );
}

#[test]
fn accessors_and_indices_out_of_range_are_refused() {
    let mut w = Writer::triangle(true);
    w.accessors[0].count = 400;
    assert_malformed(&w.glb(), "accessor 0 runs past its bufferView");
    assert_malformed(
        &indexed(&[0, 1, 9]).glb(),
        "mesh 0 primitive 0 index is out of range",
    );
    let mut w = indexed(&[0, 1, 2]);
    w.accessors[1].view = Some(99);
    assert_malformed(&w.glb(), "accessor 1 bufferView is out of range");
    let mut w = indexed(&[0, 1, 2]);
    w.strides.insert(0, 6);
    assert_malformed(&w.glb(), "bufferView 0 byteStride is invalid");
    let mut w = Writer::triangle(true);
    let huge = w.implicit(2_000_000_000, "MAT4", "");
    w.meshes = vec![format!(
        r#"{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":{huge}}}}}]}}"#
    )];
    assert_malformed(&w.glb(), "NORMAL count differs from POSITION");
    let mut w = Writer::triangle(false);
    let broken = w.floats(&[0., f32::NAN, 0., 1., 0., 0., 0., 1., 0.], "VEC3");
    w.meshes = vec![format!(
        r#"{{"primitives":[{{"attributes":{{"POSITION":{broken}}}}}]}}"#
    )];
    assert_malformed(&w.glb(), "POSITION has non-finite values");
}

#[test]
fn positions_beyond_the_bound_of_a_model_are_refused() {
    let mut far = Writer::triangle(false);
    let position = far.floats(&[0., 0., 0., 2e9, 0., 0., 0., 1., 0.], "VEC3");
    far.meshes = vec![format!(
        r#"{{"primitives":[{{"attributes":{{"POSITION":{position}}}}}]}}"#
    )];
    let scaled = |x: &str| {
        let node = format!(r#"{{"mesh":0,"scale":[{x},1,1]}}"#);
        with_nodes(&[&node], &[0]).glb()
    };
    assert_limited(&far.glb(), standard(), "positions are beyond ±1e+09");
    assert_limited(&far.glb(), plugin(), "positions are beyond ±1e+09");
    assert_limited(&scaled("3e9"), plugin(), "positions are beyond ±1e+09");
    let edge = read(&scaled("1e9"), plugin()).unwrap();
    assert!(decode(&edge, Limits::PLUGIN).is_ok());
}

#[test]
fn broken_trees_of_nodes_are_refused() {
    let mesh = r#"{"mesh":0}"#;
    for (nodes, roots, ending) in [
        (
            &[r#"{"mesh":0,"children":[1]}"#, r#"{"children":[0]}"#][..],
            &[][..],
            "node hierarchy has a cycle",
        ),
        (
            &[r#"{"children":[2]}"#, r#"{"children":[2]}"#, mesh],
            &[0, 1],
            "node 2 has more than one parent",
        ),
        (
            &[r#"{"mesh":0,"children":[0]}"#],
            &[0],
            "node 0 child is out of range",
        ),
        (&[r#"{"mesh":7}"#], &[0], "node 0 mesh is out of range"),
    ] {
        assert_malformed(&with_nodes(nodes, roots).glb(), ending);
    }
    assert_limited(
        &nested(399),
        standard(),
        "node hierarchy is deeper than 256",
    );
}

fn nested(depth: usize) -> Vec<u8> {
    let mut w = Writer::triangle(false);
    let children = 1..=depth;
    w.nodes = children
        .map(|i| format!(r#"{{"children":[{i}]}}"#))
        .collect();
    w.nodes.push(r#"{"mesh":0}"#.into());
    w.glb()
}

#[test]
fn a_deep_tree_of_nodes_is_read_on_a_small_stack() {
    on_a_small_stack(|| {
        assert!(payload(&nested(255)).is_ok());
        assert_limited(
            &nested(5000),
            standard(),
            "node hierarchy is deeper than 256",
        );
    });
}

#[test]
fn images_are_allowed_up_to_their_limit() {
    let mut w = Writer::triangle(false);
    w.images = vec![r#"{"uri":"a.png"}"#.into(), r#"{"uri":"b.png"}"#.into()];
    let mut options = standard();
    options.images = 2;
    assert!(read(&w.glb(), options).is_ok());
    options.images = 1;
    assert_limited(&w.glb(), options, "more than 1 images");
}

#[test]
fn files_beside_a_model_need_a_resolver_and_a_plain_path() {
    let mut w = Writer::triangle(true);
    let model = w.external("model.bin");
    let missing = "external resource model.bin is not available; embed it or use .glb";
    assert_eq!(
        refusal(model.as_bytes(), standard()),
        Error::Unsupported(missing.into())
    );
    let asked = Cell::new(0);
    let resolve = |name: &str| {
        asked.set(asked.get() + 1);
        (name == "model.bin").then(|| w.bin.clone())
    };
    let read = |uri: &str| {
        encoded_payload(w.external(uri).as_bytes(), standard(), Some(&resolve)).map(drop)
    };
    assert_eq!(read("model.bin"), Ok(()));
    assert_eq!(asked.take(), 1);
    for uri in [
        "../secret.bin",
        "/etc/passwd",
        "file:///etc/passwd",
        "a/%2E%2E/b.bin",
        "%2e%2e%5csecret.bin",
        "%5c%5chost%5cshare",
        "C%3a/Windows/win.ini",
        "file%3a/etc/passwd",
        "mesh%00.bin",
        "a/%2e%2e/%ZZ",
    ] {
        let text = "external resource path is not a plain relative path".into();
        assert_eq!(read(uri), Err(Error::Malformed(text)), "{uri}");
    }
    assert_eq!(asked.get(), 0);
    w.bin.extend([1, 2, 3]);
    let plain = w.external("data:application/octet-stream,abc");
    assert_eq!(
        refusal(plain.as_bytes(), standard()),
        Error::Unsupported("data URI is not base64".into())
    );
}

#[test]
fn limits_of_each_trust_apply() {
    let robot = robot(true);
    let with = |trust: Limits, change: fn(&mut Limits)| {
        let mut limits = trust;
        change(&mut limits);
        Options {
            limits,
            ..trust.into()
        }
    };
    let joints = with(Limits::UNTRUSTED, |l| l.joints = 8);
    assert_limited(&robot, joints, "more than 8 joints");
    let file = with(Limits::UNTRUSTED, |l| l.file_bytes = 1024);
    assert_limited(&robot, file, "file is larger than 1024 bytes");
    let vertices = with(Limits::PLUGIN, |l| l.vertices = 100);
    assert_limited(&robot, vertices, "more than 100 vertices");
    let pictures = |options: Options| {
        let bytes = read(&robot, options).unwrap();
        let model = decode(&bytes, Limits::PLUGIN).unwrap();
        let widths: Vec<_> = model.textures().iter().map(|t| t.width).collect();
        (widths, model.materials()[2].texture)
    };
    assert_eq!(
        pictures(with(Limits::PLUGIN, |l| l.textures = 0)),
        (vec![], -1)
    );
    let small = with(Limits::PLUGIN, |l| l.texture_dimension = 64);
    assert_eq!(pictures(small), (vec![64], 0));
}

#[test]
fn changed_files_never_break_the_reader() {
    let mut text = robot(false);
    text.truncate(4096);
    let seeds = [robot(true), Writer::triangle(true).glb(), text];
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state & 0x7FFF_FFFF) as usize % limit
    };
    let mut accepted = 0;
    for i in 0..600 {
        let mut bytes = seeds[i % seeds.len()].clone();
        for _ in 0..=next(8) {
            let at = next(bytes.len());
            match next(4) {
                0 => bytes[at] ^= 1 << next(8),
                1 => bytes[at] = next(256) as u8,
                2 => drop(bytes.drain(at..bytes.len().min(at + 1 + next(32)))),
                _ => drop(bytes.splice(at..at, [0xFF, 0xFF, 0xFF, 0x7F])),
            }
            if bytes.is_empty() {
                bytes.push(0);
            }
        }
        if let Ok(found) = read(&bytes, plugin()) {
            accepted += 1;
            assert!(decode(&found, Limits::PLUGIN).is_ok(), "{i}");
        }
    }
    assert!(accepted > 0);
}
