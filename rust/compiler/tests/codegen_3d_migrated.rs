#![forbid(unsafe_code)]

use loom_compiler::{Compiled, CompileError, NodeKind, Options, PropKey, Trust, compile, libraries::Libraries};

fn compiled(source: &str) -> Result<Compiled, CompileError> {
    compile(source, &Options {
        trust: Trust::App,
        libraries: &Libraries::standard(),
        prelude: None,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    })
}

#[test]
fn scene_3d_nodes_panel_and_modifiers_compile() {
    let source = r##"voxels hero(
    palette: ["a": "#f0a", "b": "#112233"],
    size: [2, 1, 1],
    data: "a b",
    scale: 0.25
)
Scene3D(camera: .follow("hero", offset: [0, 3, 6], smoothing: 0.2)) {
    Light(.point, color: "#ffffff", intensity: 2, range: 10)
    Light()
    Mesh(.sphere, size: [1, 1, 1], color: "#ff0000")
        .position(1, 2, 3)
        .move(0, 1, 0, wrap: 10)
        .body3d(.dynamic, shape: .sphere, material: .rubber, mass: 2)
        .joint3d("anchor", kind: .hinge, axis: [0, 1, 0])
    Mesh()
        .body3d(friction: 0.4)
        .joint3d("anchor")
    Terrain(size: [16, 16], height: .flat(0))
        .body3d(.dynamic)
    Model("character.usdz", color: "#cccccc") {
        Mesh(.box).attach("hand")
    }
        .play("idle", loop: true, blend: 0.2)
        .mix("wave", 0.5, joint: "arm")
        .mix("blink", 0.8)
        .stop(false)
    Voxels("hero").position(0, 1, 0)
    Group {
        Panel3D(.texture, width: 240, depth: .front) {
            Text("HUD")
        }.position(0, 2, 0).attach(to: "hero", joint: "head")
    }
}"##;
    let result = compiled(source).unwrap();
    assert!(result.document.nodes.iter().any(|node| node.kind == NodeKind::Scene3D));
    assert!(result.document.nodes.iter().any(|node| node.prop(PropKey::Panel3d).is_some()));
    assert!(result.warnings.iter().any(|warning| warning.message == "Terrain uses a static heightfield body"));
}

#[test]
fn scene_3d_validation_diagnostics() {
    for (source, expected) in [
        (r#"Scene3D(camera: .perspective) {
    Mesh(.pyramid)
}"#,
            r#"Mesh shape is one of .box, .cylinder, .plane, .sphere"#),
        (r#"Scene3D(camera: .perspective) {
    Light(.spot)
}"#,
            r#"Light is one of .ambient, .directional, .point"#),
        (r#"Scene3D(camera: .perspective) {
    Panel3D(.layers)
}"#,
            r#"Panel3D { … } needs its views"#),
        (r#"Scene3D(camera: .perspective) {
    Mesh(.box).body3d(.bogus)
}"#,
            r#"body3d type is one of .breakable, .chain, .character, .cloth, .custom, .dynamic, .kinematic, .rope, .sensor, .soft, .static, .vehicle, .wheel"#),
        (r#"Scene3D(camera: .perspective) {
    Mesh(.box).body3d(shape: .cone)
}"#,
            r#"body3d shape is one of .box, .capsule, .hull, .sphere"#),
        (r#"Scene3D(camera: .perspective) {
    Mesh(.box).joint3d("other", kind: .elastic)
}"#,
            r#"joint3d kind is one of .ball, .distance, .fixed, .gear, .hinge, .motor, .mouse, .prismatic, .pulley, .revolute, .rope, .slider, .spring, .weld, .wheel"#),
        (r#"Scene3D(camera: .perspective) {
    Model("a.usdz").play(loop: true)
}"#,
            r#".play("clip", loop:, blend:) needs a clip name"#),
        (r#"Scene3D(camera: .perspective) {
    Model("a.usdz").play(unknownArg: 1)
}"#,
            r#"unknown .play argument unknownArg (blend, clip, loop, speed, time)"#),
        (r#"Scene3D(camera: .perspective) {
    Model("a.usdz").mix("walk", 0.5, weight: 0.7)
}"#,
            r#"unknown .mix argument weight (additive, clip, joint, loop, sync, weight)"#),
        (r#"Scene3D(camera: .perspective) {
    Model("a.usdz").mix(weight: 0.5)
}"#,
            r#".mix("clip", weight:) needs a clip name"#),
        (r#"Scene3D(camera: .perspective) {
    Mesh(.box).attach()
}"#,
            r#".attach("joint"), .attach(to: "id") or .attach(to: "id", joint: "name") needs a joint or a node"#),
        (r#"Scene3D(camera: .perspective) {
    Mesh(.box).attach(bad: "x")
}"#,
            r#"unknown .attach argument bad (joint, to)"#),
        (r#"Scene3D(camera: .perspective) {
    Mesh(.box).body3d(.dynamic, bad: 1)
}"#,
            r#"unknown body3d argument bad (angularDamping, brake, breakImpulse, bullet, category, collide, collidesWith, compressibility, damping, density, drag, drive, engine, events, fixedRotation, friction, gravityScale, grip, hertz, inertia, jump, layer, linearDamping, mask, mass, material, minVolume, particles, pinned, pressure, restitution, sensor, shape, slope, spin, steer, step, stiffness, tear, travel, type, vehicle, velocity)"#),
        (r#"Scene3D(camera: .perspective) {
    Mesh(.box).body3d(.bogus, bad: 1)
}"#,
            r#"body3d type is one of .breakable, .chain, .character, .cloth, .custom, .dynamic, .kinematic, .rope, .sensor, .soft, .static, .vehicle, .wheel"#),
    ] {
        let error = compiled(source).err().unwrap();
        assert_eq!(error.message, expected, "{source}");
    }
}

#[test]
fn hex_color_rejects_signed_strings_and_decimal_coercion() {
    let source = r##"voxels hero(
    palette: ["a": "#-12345"],
    size: [1, 1, 1],
    data: "a"
)
Scene3D(camera: .perspective) {
    Voxels("hero")
}"##;
    assert_eq!(compiled(source).err().unwrap().message, r##"voxels palette colour for a is "#rrggbb""##);
}
