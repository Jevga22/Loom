#![forbid(unsafe_code)]

use loom_compiler::{Options, PropKey, Trust, compile, libraries::Libraries};

fn keys(source: &str) -> Option<Vec<Vec<PropKey>>> {
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let compiled = compile(source, &options).ok()?;
    let nodes = compiled.document.nodes.iter();
    Some(nodes.map(|node| node.props.iter().map(|prop| prop.key).collect()).collect())
}

#[test]
fn sound_and_audio_modifiers_compile() {
    let nodes = keys(concat!(
        "state hits = 0\n",
        "VStack {\n",
        "    Text(\"a\").sound(\"builtin:coin\", trigger: hits, volume: 0.5, pitch: 1.2, pan: -0.5, voices: 2, spatial: false, range: 300, fade: 0.1)\n",
        "    Text(\"b\").sound(\"builtin:engine\", loop: true, playing: hits > 0)\n",
        "}.audio(music: \"builtin:music1\", musicVolume: 0.6, loopMusic: true, crossfade: 2, volume: 0.9, effectsVolume: 0.8, paused: false, listener: \"hero\", range: 500, rolloff: 1.5, spatial: .hrtf, voices: 12)",
    ))
    .unwrap();
    assert_eq!([PropKey::Sound as u16, PropKey::Audio as u16], [220, 221]);
    for key in [PropKey::Sound, PropKey::Audio] {
        assert!(nodes.iter().any(|node| node.contains(&key)), "{key:?}");
        assert!(!key.affects_layout(), "{key:?}");
    }
}

#[test]
fn sound_on_3d_nodes_stays_a_separate_prop() {
    let nodes = keys(concat!(
        "Scene3D(camera: .perspective(fov: 50, position: [0, 4, 8], target: [0, 0, 0])) {\n",
        "    Mesh(.box).position([1, 0, 0]).sound(\"builtin:hum\", loop: true).id(\"box\")\n",
        "}.frame(height: 200)",
    ))
    .unwrap();
    let node = nodes.iter().find(|node| node.contains(&PropKey::Node3d)).unwrap();
    assert!(node.contains(&PropKey::Sound));
}

#[test]
fn modifier_errors() {
    for source in [
        "Text(\"x\").sound(loop: true)",
        "Text(\"x\").sound(\"a\", bogus: 1)",
        "Text(\"x\").sound(\"a\", loop: true, loop: false)",
        "Text(\"x\").audio(\"music\")",
        "Text(\"x\").audio(spatial: .stereo)",
        "Text(\"x\").audio(music: \"a\", nope: 1)",
        "Text(\"x\").sound(\"a\") { }",
    ] {
        assert!(keys(source).is_none(), "{source}");
    }
    assert!(keys("Text(\"x\").sound(\"a\").audio(music: \"a\")").is_some());
}
