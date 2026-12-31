#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::SlotId,
    session::{Event, Input, Session},
};
use loom_scene_3d::{DocumentScene, NoPhysics, Rest, Trust};

fn compile(source: &str) -> Vec<u8> {
    let libs = Libraries::standard();
    let opts = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &libs,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &opts)
        .unwrap()
        .document
        .encoded()
        .unwrap()
}
#[test]
fn compiled_scene_retains_handles_moves_one_mesh_and_hides_its_group() {
    let document = compile(include_str!("fixtures/room.loom"));
    let mut session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session
        .instances()
        .iter()
        .position(|e| e.kind == 24)
        .unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let frame = scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert_eq!(frame.snapshot.added.len(), 3);
    assert_eq!(frame.picture.instances.len(), 2);
    assert_eq!(frame.picture.view.eye, [0., 5., 5.]);
    assert_eq!(frame.picture.view.background, 0xff563412);
    assert!(frame.light.projection.is_none());
    let cube = frame.snapshot.added[1];
    assert_eq!(frame.snapshot.get(cube).unwrap().world[3], [1., 2., 0., 1.]);
    assert_eq!(frame.picture.instances[0].color, 0xff0000ff);
    session
        .step(&[Event::Set(SlotId(0), Input::Int(5))])
        .unwrap();
    let frame = scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert_eq!(frame.snapshot.get(cube).unwrap().world[3], [5., 2., 0., 1.]);
    assert!(frame.snapshot.added.is_empty());
    let frame = scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert!(frame.snapshot.changed.is_empty());
    session
        .step(&[Event::Set(SlotId(1), Input::Bool(false))])
        .unwrap();
    let frame = scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert!(frame.picture.instances.is_empty());
    assert!(frame.snapshot.get(cube).unwrap().bounds.is_none());
}

#[test]
#[allow(non_snake_case)]
fn testContainersDiscoveryKeepsPrimaryHandlesRootAndEnforcesCap() {
    let bytes = compile(
        r#"state before = false
VStack {
    if before { Scene3D(shadows: false) { Mesh(.box).id("first") } }
    for i in [0, 1, 2, 3, 4] key i { Scene3D(shadows: false) { Mesh(.box) } }
}"#,
    );
    let mut session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let initial = DocumentScene::containers(&session, 0, None, 4);
    assert_eq!(initial.len(), 4);
    let primary = session.instances()[initial[0]].identity.0;
    assert_eq!(
        DocumentScene::containers(&session, initial[0], None, 4),
        [initial[0]]
    );
    session
        .step(&[Event::Set(SlotId(0), Input::Bool(true))])
        .unwrap();
    let kept = DocumentScene::containers(&session, 0, Some(primary), 4);
    assert_eq!(kept.len(), 4);
    assert_eq!(session.instances()[kept[0]].identity.0, primary);
    assert_eq!(
        DocumentScene::containers(&session, 0, Some(primary), 1).len(),
        1
    );
    assert!(!DocumentScene::holds_panels(session.document()));
    let bare = compile("Scene3D { Rect() }");
    let bare = Session::open(
        decode(&bare, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    assert!(DocumentScene::containers(&bare, 0, None, 4).is_empty());
    let panel = compile("Scene3D(shadows: false) { Panel3D(.texture, width: 2) { Rect() } }");
    assert!(DocumentScene::holds_panels(
        &decode(&panel, DecodeProfile::Bundled).unwrap()
    ));
}

#[test]
fn voxel_instances_share_compiled_geometry_and_drop_with_their_group() {
    let bytes = compile(
        r####"voxels crate(palette: ["w": "#c8874a", "d": "#8a5a2e"], size: [2, 2, 2], data: """
wd wd
dd ww
""", scale: 0.5)
state shown = true
Scene3D(shadows: false) {
    if shown { Voxels("crate")
        Voxels("crate").position([1,0,0]) }
}"####,
    );
    let mut session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let f = scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert_eq!(f.picture.instances.len(), 2);
    let mesh = &f.picture.instances[0].mesh;
    assert!(!mesh.indices().is_empty());
    assert!(std::ptr::eq(
        mesh.vertices(),
        f.picture.instances[1].mesh.vertices()
    ));
    session
        .step(&[Event::Set(SlotId(0), Input::Bool(false))])
        .unwrap();
    let f = scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert!(f.picture.instances.is_empty());
}

#[test]
fn a_linear_scene_leaves_out_terrain_and_fog() {
    let nodes = r##"Light(.ambient, intensity: 1) Mesh(.box).size(1).material(.unlit("#336699"))"##;
    let ground = "Terrain(size: [16, 16], cell: 1, height: .flat(-1))";
    let camera = "camera: .perspective(fov: 45, position: [0, 0, 5], target: [0, 0, 0]), shadows: false";
    let draw = |scene: &mut DocumentScene, session: &Session<'_>| {
        let root = DocumentScene::containers(session, 0, None, 4)[0];
        let frame = scene
            .frame_session(session, 1, root, 0., [40.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        loom_raster_3d::Renderer::default().draw(frame.picture, 80, 80).unwrap().pixels.to_vec()
    };
    let shot = |nodes: &str, arguments: &str| {
        let bytes = compile(&format!(
            "state is_linear = true
            Scene3D({camera}, linear: is_linear{arguments}) {{ {nodes} }}.frame(width: 40, height: 40)"
        ));
        let mut session = Session::open(
            decode(&bytes, DecodeProfile::Bundled).unwrap(),
            loom_runtime::model::Trust::App,
        )
        .unwrap();
        let mut scene = DocumentScene::new(Trust::App);
        [true, false, true].map(|is_linear| {
            session.step(&[Event::Set(SlotId(0), Input::Bool(is_linear))]).unwrap();
            draw(&mut scene, &session)
        })
    };
    let plain = shot(nodes, "");
    let at = (40 * 80 + 40) * 4;
    assert_eq!(plain[0][at..at + 4], [0x33, 0x66, 0x99, 255]);
    assert_eq!(plain[0][..4], [0; 4]);
    let with_ground = shot(&format!("{nodes} {ground}"), "");
    let with_fog = shot(nodes, r##", fog: [1, 2], fogColor: "#ff0000""##);
    for i in [0, 2] {
        assert!(with_ground[i] == plain[i], "terrain, picture {i}");
        assert!(with_fog[i] == plain[i], "fog, picture {i}");
    }
    assert!(with_ground[1] != plain[1]);
    assert!(with_fog[1] != plain[1]);
}

fn emitter_stage(nodes: &str, trust: Trust) -> (Vec<u8>, DocumentScene) {
    let source = format!(
        r##"Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "#0000ff", shadows: false) {{
        {nodes}
    }}.frame(width: 96, height: 96)"##
    );
    (compile(&source), DocumentScene::new(trust))
}

#[test]
fn unchanged_emitters_keep_their_images_when_scene_ticks_stop() {
    let bytes = compile(
        r#"state spinning = true
        state image = "gold"
        Scene3D(ticks: spinning) {
            Emitter3D(image: "dust", rate: 4, life: 3, warmUp: 1)
            Emitter3D(image: image, rate: 5, life: 3, warmUp: 1)
        }.frame(width: 96, height: 96)"#,
    );
    let mut session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let mut scene = DocumentScene::new(Trust::App);
    for (events, expected) in [
        (vec![], ["dust", "gold"]),
        (
            vec![Event::Set(SlotId(0), Input::Bool(false))],
            ["dust", "gold"],
        ),
        (
            vec![Event::Set(SlotId(1), Input::Text("silver"))],
            ["dust", "silver"],
        ),
    ] {
        session.step(&events).unwrap();
        let frame = scene
            .frame_session(&session, 1, root, 0.1, [96.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        assert_eq!(frame.snapshot.emitters().count(), 2);
        assert_eq!(scene.emitter_images().collect::<Vec<_>>(), expected);
    }
}

#[test]
#[allow(non_snake_case)]
fn testClippedParticlesLeaveRoomForVisibleOnes() {
    let (bytes, mut scene) = emitter_stage(
        r#"Emitter3D(image: "spark", rate: 20, life: 3, velocity: 0, size: 0.5, warmUp: 0.6).position([100, 0, 0])
        Emitter3D(image: "spark", rate: 2, life: 3, velocity: 0, size: 0.5, warmUp: 0.6)"#,
        Trust::App,
    );
    let session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    scene.driver.texture(
        "spark",
        Some(&loom_raster_3d::Texture::new(1, 1, vec![255, 0, 0, 255]).unwrap()),
    );
    let frame = scene
        .frame_session(&session, 1, root, 0., [96.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let mut renderer = loom_raster_3d::Renderer::default();
    let pixels = renderer.draw(frame.picture, 96, 96).unwrap().pixels;
    let center = (48 * 96 + 48) * 4;
    assert_eq!(&pixels[center..center + 4], &[255, 0, 0, 255]);
}

#[test]
#[allow(non_snake_case)]
fn testOnlyAppScenesAskTheHostForPictures() {
    for (trust, rt) in [
        (Trust::User, loom_runtime::model::Trust::User),
        (Trust::Untrusted, loom_runtime::model::Trust::Untrusted),
    ] {
        let (bytes, mut scene) = emitter_stage(
            r#"Emitter3D(image: "spark", rate: 2, life: 3, velocity: 0, size: 0.5, warmUp: 0.6)"#,
            trust,
        );
        let session = Session::open_restricted(&bytes, rt, &[], &[]).unwrap();
        let root = DocumentScene::containers(&session, 0, None, 4)[0];
        scene.driver.texture(
            "spark",
            Some(&loom_raster_3d::Texture::new(1, 1, vec![255, 0, 0, 255]).unwrap()),
        );
        let frame = scene
            .frame_session(&session, 1, root, 0., [96.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        assert!(!frame.lively);
        assert!(frame.picture.detail.emitters.is_empty());
        let mut renderer = loom_raster_3d::Renderer::default();
        let pixels = renderer.draw(frame.picture, 96, 96).unwrap().pixels;
        let center = (48 * 96 + 48) * 4;
        assert_eq!(&pixels[center..center + 4], &[0, 0, 255, 255]);
    }
}

const SIGN: [[u8; 4]; 4] = [[200, 0, 0, 255], [0, 200, 0, 255], [0, 0, 0, 255], [200, 200, 200, 255]];

fn card(texels: [[u8; 4]; 4], double_sided: bool) -> Vec<u8> {
    let floats = |values: &[f32]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    let mut words = vec![0x334d_4754, 1, 1, 1, 1];
    words.extend(floats(&[1., 1., 1., 1., 0., 1.]));
    words.extend([0, 1, u32::from(double_sided), 2, 2]);
    words.extend(texels.map(u32::from_le_bytes));
    words.extend([4, 2, 3, 0]);
    words.extend(floats(&[-1., -1., 0., 1., -1., 0., 1., 1., 0., -1., 1., 0.]));
    words.extend(floats(&[0., 0., 1.].repeat(4)));
    words.extend(floats(&[0., 0., 1., 0., 1., 1., 0., 1.]));
    words.extend([0, 1, 2, 0, 2, 3]);
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn model_picture(payload: &[u8], arguments: &str, nodes: &str) -> impl Fn(usize, usize) -> [u8; 4] + use<> {
    let camera = "camera: .perspective(fov: 45, position: [0, 0, 5], target: [0, 0, 0])";
    let bytes = compile(&format!("Scene3D({camera}{arguments}) {{ {nodes} }}.frame(width: 40, height: 40)"));
    let session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let mut scene = DocumentScene::new(Trust::App);
    let model = loom_model_payload::decode(payload, Trust::App.payload_limits()).unwrap();
    let asset = loom_scene_3d::ModelAsset::prepare(&model, Trust::App).unwrap();
    scene.model_asset("sign", Some(asset)).unwrap();
    let half = (0..32 * 32).flat_map(|i| if i % 32 < 16 { [255, 0, 0, 255] } else { [0, 0, 255, 255] });
    let half = loom_raster_3d::Texture::sprite(32, 32, half.collect()).unwrap();
    scene.driver.texture("half", Some(&half));
    let frame = scene
        .frame_session(&session, 1, root, 0., [40.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let pixels = loom_raster_3d::Renderer::default().draw(frame.picture, 80, 80).unwrap().pixels.to_vec();
    move |x, y| pixels[(y * 80 + x) * 4..][..4].try_into().unwrap()
}

fn assert_near(a: [u8; 4], b: [u8; 4], gap: u8) {
    assert!(a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= gap), "{a:?} is not {b:?}");
}

#[test]
fn a_model_keeps_its_material_and_texture() {
    let nodes = r#"Light(.ambient, intensity: 1) Model("sign")"#;
    for (arguments, gap) in [(", shadows: false, linear: true", 30), (", shadows: false", 60)] {
        let at = model_picture(&card(SIGN, false), arguments, nodes);
        assert_near(at(30, 30), [200, 0, 0, 255], gap);
        assert_near(at(49, 30), [0, 200, 0, 255], gap);
    }
}

#[test]
fn a_gloss_on_a_model_replaces_its_texture() {
    let at = model_picture(
        &card(SIGN, false),
        ", shadows: false, linear: true",
        r##"Light(.ambient, intensity: 1) Model("sign").material(.gloss("#ffffff", texture: "half"))"##,
    );
    assert_near(at(32, 40), [255, 0, 0, 255], 1);
    assert_near(at(48, 40), [0, 0, 255, 255], 1);
    let at = model_picture(
        &card(SIGN, false),
        ", shadows: false, linear: true",
        r##"Light(.ambient, intensity: 1) Model("sign").material(.gloss("#ffffff", texture: "late"))"##,
    );
    assert_eq!(at(40, 40), [0; 4]);
}

#[test]
fn the_back_of_a_double_sided_model_is_lit_from_its_own_side() {
    let shown = |double_sided: bool, turn: usize| {
        let nodes = format!(
            r#"Light(.directional, intensity: 0.5, direction: [0, 0, -1]) Model("sign").rotation([0, {turn}, 0])"#
        );
        let payload = card([[255; 4]; 4], double_sided);
        model_picture(&payload, ", shadows: false, linear: true", &nodes)(40, 40)
    };
    let front = shown(true, 0);
    assert!(front[0] > 150);
    assert_near(shown(true, 180), front, 1);
    assert_eq!(shown(false, 180), [0; 4]);
}

#[test]
fn every_model_shows_its_own_texture_in_all_bands() {
    let side = 256;
    let payload = |color: [u8; 4]| {
        let floats = |values: &[f32]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        let mut words = vec![0x334d_4754, 1, 1, 1, 1];
        words.extend(floats(&[1., 1., 1., 1., 0., 1.]));
        words.extend([0, 4, 0, 1, 1, u32::from_le_bytes(color)]);
        words.extend([4, 2, 3, 0]);
        words.extend(floats(&[-1., -2., 0., 1., -2., 0., 1., 2., 0., -1., 2., 0.]));
        words.extend(floats(&[0., 0., 1.].repeat(4)));
        words.extend(floats(&[0., 1., 1., 1., 1., 0., 0., 0.]));
        words.extend([0, 1, 2, 0, 2, 3]);
        words.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>()
    };
    let bytes = compile(&format!(
        r#"Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0])) {{
            Model("red").position([-1, 0, 0])
            Model("green").position([1, 0, 0])
        }}.frame(width: {side}, height: {side})"#
    ));
    let session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), loom_runtime::model::Trust::App).unwrap();
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let mut scene = DocumentScene::new(Trust::App);
    let (red, green) = ([255, 0, 0, 255], [0, 255, 0, 255]);
    for (name, color) in [("red", red), ("green", green)] {
        let payload = payload(color);
        let model = loom_model_payload::decode(&payload, Trust::App.payload_limits()).unwrap();
        scene.model_asset(name, Some(loom_scene_3d::ModelAsset::prepare(&model, Trust::App).unwrap())).unwrap();
    }
    let frame =
        scene.frame_session(&session, 1, root, 0., [side as f32; 2], &mut NoPhysics, &mut Rest).unwrap();
    let mut renderer = loom_raster_3d::Renderer::default();
    let pixels = renderer.draw(frame.picture, side, side).unwrap().pixels;
    for y in (4..side).step_by(8) {
        for (x, color) in [(40, red), (200, green)] {
            assert_eq!(pixels[(y * side + x) * 4..][..4], color, "{x} {y}");
        }
    }
}

#[test]
fn a_material_and_a_color_on_a_model_change_every_piece() {
    let draw = |arguments: &str, look: &str| {
        let nodes = format!(r##"Light(.ambient, intensity: 0.5) Model("sign"){look}"##);
        model_picture(&card(SIGN, false), arguments, &nodes)
    };
    for arguments in [", shadows: false", ", shadows: false, linear: true"] {
        let own = draw(arguments, "")(30, 30);
        let unlit = draw(arguments, ".material(.unlit)")(30, 30);
        assert!(own[0] > 50 && unlit[0] > own[0] + 30, "{own:?} {unlit:?}");
        let tinted = draw(arguments, r##".material(.unlit("#80ffff"))"##)(30, 30);
        assert!(tinted[0] < unlit[0] - 40 && tinted[1..] == unlit[1..], "{unlit:?} {tinted:?}");
        assert_eq!(draw(arguments, r##".color("#80ffff").material(.unlit)"##)(30, 30), tinted);
        assert_eq!(draw(arguments, r##".color("#ffffff")"##)(30, 30), own);
    }
}

#[test]
fn a_model_and_a_mesh_with_the_same_material_look_the_same() {
    for (turn, finish) in [
        (0, "roughness: 0.3"),
        (0, "roughness: 1"),
        (0, "roughness: 0.5, metalness: 0.6"),
        (80, "roughness: 0.1, metalness: 1"),
        (80, "roughness: 0.4"),
    ] {
        let shot = |node: &str| {
            let nodes = format!(
                r##"Light(.ambient, intensity: 0.6) Light(.directional, intensity: 0.4, direction: [0.1, -0.2, -1])
                Group {{ {node}.material(.pbr("#c08040", {finish})) }}.rotation([0, {turn}, 0])"##
            );
            model_picture(&card([[255; 4]; 4], false), ", shadows: false", &nodes)
        };
        let (model, mesh) = (shot(r#"Model("sign")"#), shot("Mesh(.plane).size(2).rotation([90, 0, 0])"));
        for (x, y) in (39..41).flat_map(|x| (24..56).map(move |y| (x, y))) {
            assert!(model(x, y)[3] == 255);
            assert_near(model(x, y), mesh(x, y), 1);
        }
    }
}

#[test]
fn a_model_casts_and_receives_a_shadow_only_when_it_should() {
    let shot = |look: &str| {
        let nodes = format!(
            r##"Light(.directional, intensity: 1, direction: [-0.5, 0, -1])
            Mesh(.box).size([6, 6, 0.1]).position([0, 0, -1]).color("#ffffff")
            Mesh(.box).size([0.4, 0.4, 0.1]).position([1.5, 0, 1]).color("#ffffff")
            Model("sign").scale(0.4).position([1, 0, 0]){look}"##
        );
        model_picture(&card(SIGN, true), "", &nodes)
    };
    let own = shot("");
    let changed = |look: &str| {
        let other = shot(look);
        let points = (0..80 * 80).map(|i| (i % 80, i / 80)).filter(|&(x, y)| own(x, y) != other(x, y));
        points.partition::<Vec<_>, _>(|&(x, y)| (52..68).contains(&x) && (31..49).contains(&y))
    };
    let (on_model, on_ground) = changed(".castShadow(true).receiveShadow(true)");
    assert!(on_model.is_empty() && on_ground.is_empty());
    let (on_model, on_ground) = changed(".castShadow(false)");
    assert!(on_model.is_empty() && on_ground.len() > 20, "{on_model:?} {on_ground:?}");
    let (on_model, on_ground) = changed(".receiveShadow(false)");
    assert!(on_model.len() > 20 && on_ground.is_empty(), "{on_model:?} {on_ground:?}");
}

#[test]
fn compiled_game_queries_follow_the_authored_navigation_grid() {
    use loom_scene_3d::{GameAnswer, GridAnswer};
    let bytes = compile(
        r#"state grid = "farm"
state start = [-8, -8]
state end = [-2,8]
state radius = 0.3
state layout = [[0,0,12,1], [6,6,1.5]]
Scene3D(camera: .ortho) {
    NavGrid("farm", origin: [-10,-10], size: [20,20], cell: 0.5, blocked: layout, open: [[0,0,1.6,3]])
}"#,
    );
    let mut session =
        Session::open_restricted(&bytes, loom_runtime::model::Trust::Untrusted, &[], &[]).unwrap();
    let mut scene = DocumentScene::new(Trust::Untrusted);
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    for attempt in 0..2 {
        scene
            .frame_session(&session, 1, root, 0., [96.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        let args = &session.state()[..4];
        let Some(GameAnswer::Grid(GridAnswer::Path(route))) =
            scene.query(&session, 1, "g3d.path", args, 0.)
        else {
            panic!("missing route")
        };
        assert_eq!(route.first(), Some(&[-8., -8.]));
        assert_eq!(route.last(), Some(&[-2., 8.]));
        assert_eq!(
            scene.query(&session, 1, "g3d.reachable", args, 0.),
            Some(GameAnswer::Grid(GridAnswer::Reachable(true)))
        );
        assert_eq!(
            scene.query(
                &session,
                1,
                "g3d.nearestFree",
                &[args[0], args[2], args[3]],
                0.
            ),
            Some(GameAnswer::Grid(GridAnswer::NearestFree([-2., 8.])))
        );
        assert_eq!(scene.query(&session, 1, "g3d.height", &[], 0.), None);
        if attempt == 0 {
            session
                .step(&[Event::Set(
                    SlotId(4),
                    Input::List(&[Input::List(&[
                        Input::Int(0),
                        Input::Int(0),
                        Input::Int(20),
                        Input::Int(1),
                    ])]),
                )])
                .unwrap();
        }
    }
    let count = (0..200)
        .filter(|_| {
            scene
                .query(&session, 1, "g3d.reachable", &session.state()[..3], 10.)
                .is_some()
        })
        .count();
    assert!((1..=120).contains(&count));
}

#[test]
fn navigation_mesh_tracks_the_authored_bridge() {
    use loom_runtime::model::Value;
    use loom_scene_3d::GameAnswer;
    let bytes = compile(
        r#"state gap = 0
Scene3D(camera: .ortho) {
    Mesh(.box).size([6,1,6]).position([0,-0.5,0]).navmesh()
    Mesh(.box).size([2,1,6]).position([4,-0.5-gap,0]).navmesh()
    Mesh(.box).size([6,1,6]).position([8,-0.5,0]).navmesh()
}"#,
    );
    let mut session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let args = [0, 0, 0, 9, 0, 2].map(Value::Int);
    scene
        .frame_session(&session, 1, root, 0., [96.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let Some(GameAnswer::Path(route)) = scene.query(&session, 1, "g3d.navPath", &args, 0.) else {
        panic!("missing bridge")
    };
    assert_eq!(route.last(), Some(&[9., 0., 2.]));
    assert_eq!(
        scene.query(&session, 1, "g3d.navNearest", &args[3..], 0.),
        Some(GameAnswer::Point([9., 0., 2.]))
    );
    session
        .step(&[Event::Set(SlotId(0), Input::Int(5))])
        .unwrap();
    scene
        .frame_session(&session, 1, root, 0., [96.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert_eq!(scene.query(&session, 1, "g3d.navPath", &args, 0.), None);
}

use loom_runtime::{
    access::AccessHost,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
};
struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size::default(),
            reusable: true,
        }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}
fn render_panel(nodes: &str, width: usize, pixels: Vec<u8>) -> Vec<u8> {
    use loom_runtime::page::{Page, Surface};
    let bytes = compile(&format!(
        r##"Scene3D(camera: .ortho(size: 4,position:[0,0,10],target:[0,0,0]),background:"#000000") {{
        {nodes}
        Panel3D(.texture, width:2) {{ Rect() }}.frame(width:100,height:100).material(.unlit)
    }}.frame(width:100,height:100)"##
    ));
    let session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let page = Page::open(
        session,
        Surface {
            viewport: Size {
                width: 100.,
                height: 100.,
            },
            ..Default::default()
        },
        &mut Host,
    )
    .unwrap();
    let view = page.snapshot().unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let f = scene
        .frame(&view, root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert_eq!(f.panels.len(), 1);
    assert_eq!(f.panels[0].pixels, Some([100, 100]));
    let id = f.panels[0].id;
    let img = loom_raster_3d::Texture::new(width, pixels.len() / (4 * width), pixels).unwrap();
    scene.driver.panel_pictures(&[(id, Some(&img))]);
    let f = scene
        .frame(&view, root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert_eq!(f.picture.detail.panels.len(), 1);
    loom_raster_3d::Renderer::default()
        .draw(f.picture, 100, 100)
        .unwrap()
        .pixels
        .to_vec()
}
#[test]
#[allow(non_snake_case)]
fn testAMeshHidesAPanelAndAPanelHidesAMesh() {
    let pixels = render_panel(
        r##"Mesh(.box).size([1,1,0.2]).material(.unlit("#00ff00")).position([-0.5,0,1])
    Mesh(.box).size([1,1,0.2]).material(.unlit("#00ff00")).position([0.5,0,-1])"##,
        1,
        vec![255, 0, 0, 255],
    );
    for (x, color) in [(40, [0, 255, 0, 255]), (60, [255, 0, 0, 255])] {
        let i = (50 * 100 + x) * 4;
        assert_eq!(pixels[i..i + 4], color);
    }
}
#[test]
#[allow(non_snake_case)]
fn testAClearPartShowsWhatIsBehindAndAThinOneMixesWithIt() {
    let pixels = render_panel(
        r##"Mesh(.box).size([4,4,0.2]).position([0,0,-1]).material(.unlit("#0000ff"))"##,
        2,
        vec![0, 0, 0, 0, 128, 0, 0, 128],
    );
    for (x, color) in [(28, [0, 0, 255, 255]), (71, [128, 0, 127, 255])] {
        let i = (50 * 100 + x) * 4;
        assert_eq!(pixels[i..i + 4], color);
    }
}

#[test]
#[allow(non_snake_case)]
fn testAPanelIsDrawnAtItsWidthAndTheRightWayUp() {
    let colors = [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [255, 255, 255, 255],
    ];
    let pixels = render_panel("", 2, colors.concat());
    let read = |x: usize, y: usize| {
        let i = (y * 100 + x) * 4;
        &pixels[i..i + 4]
    };
    for ((x, y), color) in [(28, 28), (71, 28), (28, 71), (71, 71)]
        .into_iter()
        .zip(colors)
    {
        assert_eq!(read(x, y), color);
    }
    for (x, y) in [(24, 50), (75, 50), (50, 24), (50, 75)] {
        assert_eq!(read(x, y), [0, 0, 0, 255]);
    }
}

#[test]
#[allow(non_snake_case)]
fn testTapsNameTheNodeOrTheGround() {
    let bytes = compile(
        r#"Scene3D(camera:.perspective(fov:60,position:[0,3,6],target:[0,0,0])) {
        Mesh(.box).id("left").position([-1,0,0])
        Mesh(.box).id("right").position([1,0,0]).hoverable(false)
    }"#,
    );
    let session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let mut scene = DocumentScene::new(Trust::App);
    scene
        .frame_session(&session, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert_eq!(scene.pointer_hit([35., 50.], false).unwrap().0, "left");
    assert_eq!(scene.pointer_hit([65., 50.], false).unwrap().0, "right");
    let (id, ground) = scene.pointer_hit([50., 50.], false).unwrap();
    assert_eq!(id, "");
    assert!(ground[2].abs() <= 0.01);
    assert!(scene.pointer_hit([50., 0.], false).is_none());
    assert_eq!(scene.pointer_hit([35., 50.], true).unwrap().0, "left");
    assert_eq!(scene.pointer_hit([65., 50.], true).unwrap().0, "");
}

#[test]
fn a_tap_and_a_query_find_the_slope_of_a_terrain() {
    use loom_scene_3d::GameAnswer;
    let bytes = compile(
        r#"state x = 2
        state z = -2
        state away = 20
        state bank = "bank"
        state flat = "flat"
        state box = "box"
        state left = 1.5
        state right = 2.5
        state thin = "thin"
        Scene3D(camera: .perspective(position: [2, 10, 4], target: [2, 4.5, -2])) {
            Mesh(.box).position([-9, 0, 0]).id("box")
            Terrain(height: .grid([[0, 1], [0, 1]])).position([2, 3, -2]).scale([2, 3, 2]).id("bank")
            Terrain(size: [40, 40], height: .flat(1)).rotation([0, 0, 180]).id("flat")
            Terrain(height: .flat(1)).scale([1, 0, 1]).body3d().id("thin")
        }"#,
    );
    let session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let mut scene = DocumentScene::new(Trust::App);
    scene.frame_session(&session, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest).unwrap();
    let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.002);
    let (id, point) = scene.pointer_hit([50., 50.], false).unwrap();
    assert_eq!(id, "bank");
    assert!(near(point, [2., 4.5, -2.]), "{point:?}");
    for (x, side) in [(44., 1.5), (56., 2.5)] {
        let (id, [x, y, _]) = scene.pointer_hit([x, 50.], false).unwrap();
        assert!(id == "bank" && (x - side).abs() < 0.3, "{x}");
        assert!((y - 1.5 * (x + 1.)).abs() < 0.002, "{x} {y}");
    }
    let args = session.state();
    let mut ask = |name: &str, x: usize, id: Option<usize>| {
        let args: Vec<_> = [Some(x), Some(1), id].into_iter().flatten().map(|i| args[i]).collect();
        match scene.world_query(session.values(), name, &args)? {
            GameAnswer::Height(height) => Some([0., height, 0.]),
            GameAnswer::Point(normal) => Some(normal),
            answer => panic!("{answer:?}"),
        }
    };
    let side = 13f64.sqrt();
    assert!(near(ask("g3d.height", 0, None).unwrap(), [0., 4.5, 0.]));
    assert!(near(ask("g3d.height", 6, None).unwrap(), [0., 3.75, 0.]));
    assert!(near(ask("g3d.height", 7, Some(3)).unwrap(), [0., 5.25, 0.]));
    assert_eq!(ask("g3d.height", 0, Some(8)), None);
    assert!(near(ask("g3d.normal", 0, Some(3)).unwrap(), [-3. / side, 2. / side, 0.]));
    assert!(near(ask("g3d.height", 2, Some(4)).unwrap(), [0., -1., 0.]));
    assert_eq!(ask("g3d.normal", 2, None), None);
    assert_eq!(ask("g3d.height", 0, Some(5)), None);
    for x in [f64::NAN, f64::INFINITY] {
        let args = [loom_runtime::model::Value::Double(x), args[1]];
        assert_eq!(scene.world_query(session.values(), "g3d.height", &args), None);
    }
}

#[test]
fn scene_uploads_packed_and_dynamic_meshes_and_rejects_invalid_indices() {
    let document = compile(
        r#"
state x = 1
Scene3D(shadows: false) {
    Mesh(geometry: ["positions": [0,0,0, 1,0,0, 0,1,0]])
    Mesh(geometry: ["positions": [0,0,0, x,0,0, 0,1,0], "indices": [0,1,2]])
    Mesh(geometry: ["positions": [0,0,0, x,0,0, 0,1,0], "indices": [0,1,3]])
}.frame(width: 64, height: 64)
"#,
    );
    assert!(document.windows(11).any(|s| s == b"loom.mesh1:"));
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session
        .instances()
        .iter()
        .position(|e| e.kind == 24)
        .unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let frame = scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert_eq!(frame.picture.instances.len(), 2);
    for instance in &frame.picture.instances {
        assert_eq!(instance.mesh.indices(), &[0, 1, 2]);
        assert_eq!(instance.mesh.vertices()[0].normal, [0., 0., 1.]);
    }
}

#[test]
fn terrain_tiles_keep_their_indices_and_centered_grid() {
    let document = compile(
        r##"
Scene3D(shadows: false) {
    Terrain(size: [40,40], cell: 0.5, height: .noise(seed: 11, amplitude: 0.8, scale: 3, octaves: 3), colors: [[0,"#304756"],[0.5,"#486b67"],[0.8,"#849475"]])
}.frame(width: 64, height: 64)
"##,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session
        .instances()
        .iter()
        .position(|e| e.kind == 24)
        .unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let frame = scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let tiles = || frame.picture.instances.iter().map(|tile| &tile.mesh);
    assert_eq!(tiles().map(|mesh| mesh.indices().len()).collect::<Vec<_>>(), [32 * 32 * 6, 32 * 8 * 6, 8 * 32 * 6, 8 * 8 * 6]);
    let points: Vec<_> = tiles().flat_map(|mesh| mesh.vertices()).collect();
    assert!(
        points
            .iter()
            .any(|p| p.position[0] == -10. && p.position[2] == -10.)
    );
    assert!(
        points
            .iter()
            .any(|p| p.position[0] == 10. && p.position[2] == 10.)
    );
    assert!(
        points
            .iter()
            .any(|p| p.position[1] != 0. && p.color != u32::MAX)
    );
}

#[test]
fn scene_particles_use_visible_world_positions_and_frustum_ranking() {
    let document = compile(
        r##"
Scene3D(camera: .ortho(size: 4, position: [0,0,10], target: [0,0,0]), background: "#000000") {
    Particles3D(count: 20000, area: 0.1, life: 60, size: 1).position([500,0,0])
    Particles3D(count: 7).visible(false)
    Particles3D(count: 1, area: 0.1, life: 60, size: 1, lit: false, color: "#ff0000", glyphs: "o").position([1,0,0])
}.frame(width: 100, height: 100)
"##,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session
        .instances()
        .iter()
        .position(|e| e.kind == 24)
        .unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    for delta in [0., 0.02] {
        let frame = scene
            .frame_session(
                &session,
                1,
                root,
                delta,
                [100.; 2],
                &mut NoPhysics,
                &mut Rest,
            )
            .unwrap();
        let cards = &frame.picture.detail.particles;
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].code, b'o');
        assert!(!cards[0].lit);
        assert!((cards[0].centre[0] - 1.).abs() < 0.1);
        assert_eq!(cards[0].color[1..], [0., 0.]);
    }
}

struct Rain {
    session: Session<'static>,
    scene: DocumentScene,
}

impl Rain {
    fn over(nodes: &str, options: &str) -> Self {
        let source = format!(
            r#"state lift = 0.0
            Scene3D(gravity: [0, 0, 0], camera: .ortho(size: 8, position: [0, 0, 10], target: [0, 0, 0])) {{
                {nodes}
                Particles3D(count: 400, at: [0, 3, 0], area: [2, 0.1, 2], velocity: [0, -4, 0], life: 1.5, size: 0.1, glyphs: "o"{options})
            }}.frame(width: 100, height: 100)"#
        );
        let document = decode(compile(&source).leak(), DecodeProfile::Bundled).unwrap();
        let session = Session::open(document, loom_runtime::model::Trust::App).unwrap();
        Self { session, scene: DocumentScene::new(Trust::App) }
    }

    fn cards(&mut self, seconds: f64) -> Vec<loom_raster_3d::ParticleCard> {
        let root = DocumentScene::containers(&self.session, 0, None, 4)[0];
        let frame = self.scene.frame_session(&self.session, 1, root, seconds, [100.; 2], &mut NoPhysics, &mut Rest).unwrap();
        frame.picture.detail.particles.clone()
    }

    fn floor(&mut self, seconds: f64) -> f32 {
        self.cards(seconds).iter().map(|card| card.centre[1]).fold(f32::MAX, f32::min)
    }
}

#[test]
fn falling_particles_stop_at_the_first_shown_terrain_and_at_what_casts_a_shadow() {
    let plate = "Mesh(.box).size([4, 0.2, 4]).position([0, 0.9, 0])";
    let row = "[0, 0, 0, 0, 0]";
    let low = &format!("Terrain(height: .grid([[0, 0, 0, 0, 3], {row}, {row}, {row}, {row}])).position([0, -1, 0])");
    let high = "Terrain(size: [8, 8], height: .flat(2))";
    for (nodes, options, floor) in [
        (String::new(), "", -3.05),
        (plate.to_owned(), "", -3.05),
        (String::new(), ", collide: true", 0.),
        (plate.to_owned(), ", collide: true", 1.),
        (format!("Group {{ {plate} }}.position([0, 0.5, 0])"), ", collide: true", 1.5),
        (format!("{plate}.visible(false)"), ", collide: true", 0.),
        (format!("{plate}.castShadow(false)"), ", collide: true", 0.),
        (format!("{plate}.position([3.5, 0.9, 0])"), ", collide: true", 0.),
        (low.clone(), ", collide: true", -1.),
        (format!("{low}; {plate}"), ", collide: true", 1.),
        (format!("{low}; {high}"), ", collide: true", -1.),
        (format!("{high}.visible(false); {low}"), ", collide: true", -1.),
        (format!("{low}.scale(0); {plate}"), ", collide: true", 1.),
        ("Mesh(.sphere).size(3).position([0, 0.5, 0]).body3d(.soft)".to_owned(), ", collide: true", 2.),
    ] {
        let lowest = Rain::over(&nodes, options).floor(0.);
        assert!((floor..floor + 0.1).contains(&lowest), "{nodes} {options} {lowest}");
    }
}

#[test]
fn a_particle_that_lands_hops_or_splashes() {
    let plate = "Mesh(.box).size([4, 0.2, 4]).position([0, 0.9, 0])";
    let landed = |options: &str| Rain::over(plate, &format!(", collide: true{options}")).cards(0.);
    let plain = landed("");
    let hopping = landed(", bounce: 1");
    assert!(hopping.len() > plain.len() + 40, "{} {}", hopping.len(), plain.len());
    assert!(hopping.iter().all(|card| card.centre[1] >= 0.99));
    let (marks, drops): (Vec<_>, Vec<_>) = landed(r#", splash: ["glyphs": "+", "count": 2, "life": 0.3]"#).into_iter().partition(|card| card.code == b'+');
    assert_eq!(drops.len(), plain.len());
    assert!(marks.len() > 40, "{}", marks.len());
    assert!(marks.iter().all(|card| (1.019..1.061).contains(&card.centre[1])));
}

#[test]
fn falling_particles_notice_a_moved_plate_in_a_quarter_of_a_second() {
    let mut rain = Rain::over("Mesh(.box).size([4, 0.2, 4]).position([0, lift - 0.1, 0])", ", collide: true");
    assert!((0. ..0.1).contains(&rain.floor(0.)));
    rain.session.step(&[Event::Set(SlotId(0), Input::Double(1.5))]).unwrap();
    assert_eq!([0.1; 3].map(|seconds| rain.floor(seconds) > 1.499), [false, false, true]);
}

#[test]
fn a_model_stops_falling_particles_unless_it_casts_no_shadow() {
    for (look, floor) in [("", 0.7), (".castShadow(false)", 0.)] {
        let mut rain = Rain::over(&format!(r#"Model("sign").rotation([90, 0, 0]).scale(2).position([0, 0.7, 0]){look}"#), ", collide: true");
        let payload = card(SIGN, true);
        let model = loom_model_payload::decode(&payload, Trust::App.payload_limits()).unwrap();
        rain.scene.model_asset("sign", Some(loom_scene_3d::ModelAsset::prepare(&model, Trust::App).unwrap())).unwrap();
        let lowest = rain.floor(0.);
        assert!((floor - 0.001..floor + 0.1).contains(&lowest), "{look} {lowest}");
    }
}

#[test]
fn particles_that_follow_the_camera_stay_around_its_target() {
    let document = compile(
        r#"Scene3D(camera: .perspective(position: [0, 6, 12], target: [3, 1, 0])) {
            Particles3D(follow: "camera", count: 200, area: 2, life: 60, size: 0.1)
        }.frame(width: 100, height: 100)"#,
    );
    let session = Session::open(decode(&document, DecodeProfile::Bundled).unwrap(), loom_runtime::model::Trust::App).unwrap();
    let root = DocumentScene::containers(&session, 0, None, 4)[0];
    let mut scene = DocumentScene::new(Trust::App);
    let frame = scene.frame_session(&session, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest).unwrap();
    let cards = &frame.picture.detail.particles;
    assert!(cards.len() > 100, "{}", cards.len());
    for card in cards {
        assert!((0..3).all(|axis| (card.centre[axis] - [3., 1., 0.][axis]).abs() < 1.1), "{:?}", card.centre);
    }
}

#[test]
fn placed_sprite_shader_nodes_composite_in_order_in_each_depth_layer() {
    let document = compile(
        r##"
        shader firstPaint """
        LOOM_INSTANCE(firstPaint) { return half4(instance.args); }
        """
        shader secondPaint """
        LOOM_INSTANCE(secondPaint) { return half4(half3(instance.args.rgb), half(instance.args.w)); }
        """
        shader paintPlace """
        LOOM_PLACE(paintPlace) {
            float4 at = u.args[0];
            return float4x4(float4(u.size.x * at.x, u.size.y * at.y, u.size.y * at.z, at.w),
                             u.args[1], float4(0), float4(1, 0, 0, 0));
        }
        """
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "clear", shadows: false) {
            Sprites3D("firstPaint", [0.5, 0.5, 0.8, 0], [0.5, 0, 0, 0.5], instances: 1, place: "paintPlace", depth: .back)
            Sprites3D("secondPaint", [0.5, 0.5, 0.8, 0], [0, 0, 0.5, 0.5], instances: 1, place: "paintPlace", depth: .back)
            Mesh(.box).size([1, 1, 1]).material(.unlit).color("#00FF00")
            Sprites3D("firstPaint", [0.5, 0.5, 0.16, 0.1], [0.5, 0, 0, 0.5], instances: 1, place: "paintPlace", depth: .front)
            Sprites3D("secondPaint", [0.5, 0.5, 0.16, -0.1], [0, 0, 0.5, 0.5], instances: 1, place: "paintPlace", depth: .front)
            Sprites3D("secondPaint", [-5, -5, 0.2, 0], [1, 1, 1, 1], instances: 1, place: "paintPlace", depth: .front)
        }.frame(width: 100, height: 100)
        "##,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session
        .instances()
        .iter()
        .position(|e| e.kind == 24)
        .unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let frame = scene
        .frame_session(&session, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let mut renderer = loom_raster_3d::Renderer::default();
    let pixels = renderer.draw(frame.picture, 100, 100).unwrap().pixels;
    let pixel = |x: usize, y: usize| {
        let i = (y * 100 + x) * 4;
        &pixels[i..i + 4]
    };
    assert_eq!(pixel(15, 50), [64, 0, 128, 191]);
    assert_eq!(pixel(39, 50), [0, 255, 0, 255]);
    assert_eq!(pixel(50, 50), [64, 64, 128, 255]);
    assert_eq!(pixel(2, 2), [0, 0, 0, 0]);
}

#[test]
fn the_arguments_of_a_sprite_layer_move_with_its_animation() {
    let document = compile(
        r##"
        state shade = 0
        state count = 1
        shader paint """
        LOOM_INSTANCE(paint) { return half4(half3(instance.args.rgb), 1.0h); }
        """
        shader paintPlace """
        LOOM_PLACE(paintPlace) {
            float4 at = u.args[0];
            return float4x4(float4(u.size.x * at.x, u.size.y * at.y, u.size.y * at.z, 0.0), u.args[1], float4(0.0), float4(1.0, 0.0, 0.0, 0.0));
        }
        """
        Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "#000000", shadows: false) {
            Sprites3D("paint", [0.5, 0.5, 0.2, 0], [0, 0, shade, 1], instances: count, place: "paintPlace").animation(duration: 1, curve: "linear")
        }.frame(width: 40, height: 40)
        "##,
    );
    let mut session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let mut renderer = loom_raster_3d::Renderer::default();
    let mut blue = |session: &Session<'_>, frames: usize| {
        let mut shown = (0, false);
        for dt in std::iter::once(0.).chain(std::iter::repeat_n(0.1, frames)) {
            let frame = scene
                .frame_session(session, 1, root, dt, [40.; 2], &mut NoPhysics, &mut Rest)
                .unwrap();
            let lively = frame.lively;
            let pixels = renderer.draw(frame.picture, 40, 40).unwrap().pixels;
            shown = (pixels[(20 * 40 + 20) * 4].max(pixels[(20 * 40 + 20) * 4 + 2]), lively);
        }
        shown
    };
    let near = |(blue, lively): (u8, bool), expected: u8| lively && blue.abs_diff(expected) <= 3;
    assert_eq!(blue(&session, 1).0, 0);
    session.step(&[Event::Set(SlotId(0), Input::Double(1.))]).unwrap();
    assert!(near(blue(&session, 5), 127));
    session.step(&[Event::Set(SlotId(0), Input::Double(0.))]).unwrap();
    assert!(near(blue(&session, 5), 64));
    assert_eq!(blue(&session, 6), (0, false));
    session.step(&[Event::Set(SlotId(0), Input::Double(1.)), Event::Set(SlotId(1), Input::Int(2))]).unwrap();
    assert_eq!(blue(&session, 0).0, 255);
}

#[test]
fn a_mesh_switches_between_a_shader_and_the_default_for_unknown_materials() {
    let document = compile(
        r#"state mode = 0
shader stripe """
LOOM_MATERIAL(stripe) { return half4(1, 0, 0, 1); }
"""
Scene3D(camera: .ortho(size: 2, position: [0, 0, 5])) {
    Light(.ambient, intensity: 0.8)
    Mesh(.box).material(mode == 0 ? .shader("stripe") : (mode == 1 ? .lit : .unknown))
}"#,
    );
    let mut session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let mut renderer = loom_raster_3d::Renderer::default();
    for mode in [0, 1, 0, 2, 0] {
        session.step(&[Event::Set(SlotId(0), Input::Int(mode))]).unwrap();
        let frame = scene
            .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        let pixels = renderer.draw(frame.picture, 64, 64).unwrap().pixels;
        let center = (32 * 64 + 32) * 4;
        let expected = if mode == 0 { [255, 0, 0, 255] } else { [163, 163, 163, 255] };
        assert_eq!(&pixels[center..center + 4], expected, "mode {mode}");
    }
}

#[test]
fn material_fragments_share_code_but_keep_their_own_arguments() {
    let document = compile(
        r##"
shader painted """
LOOM_MATERIAL(painted) {
    return half4(u.args[0].x, 0.25, 0, 1);
}
"""
Scene3D(camera: .ortho(size: 4, position: [0,0,10], target: [0,0,0]), background: "clear", shadows: false) {
    Mesh(.box).position([-1,0,0]).material(.shader("painted", args: [0.75]))
    Mesh(.box).position([1,0,0]).material(.shader("painted", args: [0.5]))
}.frame(width: 64, height: 64)
"##,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session
        .instances()
        .iter()
        .position(|e| e.kind == 24)
        .unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let frame = scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let mut renderer = loom_raster_3d::Renderer::default();
    let pixels = renderer.draw(frame.picture, 64, 64).unwrap().pixels;
    let left = (32 * 64 + 16) * 4;
    let right = (32 * 64 + 48) * 4;
    assert_eq!(&pixels[left..left + 4], [191, 64, 0, 255]);
    assert_eq!(&pixels[right..right + 4], [128, 64, 0, 255]);
}

#[test]
fn materials_look_the_same_with_any_number_of_lanes() {
    let document = compile(
        r##"
shader rim """
LOOM_MATERIAL(rim) {
    float edge = pow(1 - saturate(dot(surface.normal, surface.view)), 3);
    return half4(half3(surface.color.rgb * u.args[0].x + edge), 1);
}
"""
shader waves """
LOOM_MATERIAL(waves) {
    float sum = 0;
    for (int i = 1; i < 5; i++) { sum += sin(surface.local.x * 9 * i + surface.local.y) / i; }
    return half4(half3(saturate(sum), u.args[0].x, surface.normal.z), 1);
}
"""
Scene3D(camera: .ortho(size: 4, position: [0,0,10], target: [0,0,0]), background: "#102030") {
    Mesh(.sphere).size([3,3,3]).position([-1,0,0]).material(.shader("rim", args: [0.75]))
    Mesh(.sphere).size([3,3,3]).position([1,0,0]).material(.shader("waves", args: [0.5]))
    Mesh(.sphere).size([2,2,2]).position([0,1,2]).material(.shader("waves", args: [0.25]))
}.frame(width: 160, height: 128)
"##,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session
        .instances()
        .iter()
        .position(|e| e.kind == 24)
        .unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let frame = scene
        .frame_session(
            &session,
            1,
            root,
            0.,
            [160., 128.],
            &mut NoPhysics,
            &mut Rest,
        )
        .unwrap();
    let mut draw = |lanes| {
        let mut renderer = loom_raster_3d::Renderer::default();
        renderer.set_lanes(lanes);
        let image = renderer.draw(frame.picture, 160, 128).unwrap();
        image.pixels.to_vec()
    };
    let expected = draw(1);
    let colors: std::collections::HashSet<_> = expected.as_chunks::<4>().0.iter().collect();
    assert!(colors.len() > 500, "{}", colors.len());
    for lanes in [2, 3, 6, 6, 6] {
        assert!(draw(lanes) == expected, "{lanes} lanes");
    }
}

#[test]
fn scene_picture_is_inside_the_authored_rounded_clip() {
    use loom_runtime::{
        display::{Effect, Grid, Scene, Step},
        layout::{page::PageLayout, tree::Kind},
    };
    let bytes = compile(
        r##"Scene3D(background:"#1d2433"){Mesh(.box)}.frame(width:100,height:100).cornerRadius(12).clip()"##,
    );
    let mut session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let mut layout = PageLayout::default();
    let viewport = Size {
        width: 100.,
        height: 100.,
    };
    layout.show(&mut session, &mut Host, viewport).unwrap();
    let mut scene = Scene::default();
    layout.scene(viewport, Grid::default(), &mut scene);
    let at = scene
        .commands
        .iter()
        .position(|c| {
            matches!(
                c.step,
                Step::Control {
                    kind: Kind::Scene3D,
                    ..
                }
            )
        })
        .unwrap();
    assert!(scene.commands[..at].iter().any(|c|matches!(c.step,Step::Group{effect:Effect::Clip(shell),end} if shell.radii==[12.;4]&&end as usize>at)));
}

#[test]
fn mesh_shadow_flags_reach_the_raster_independently() {
    let document = compile(
        "Scene3D(shadows: true) {
            Mesh(.box).castShadow(false)
            Mesh(.box).receiveShadow(false)
            Mesh(.box)
        }.frame(width: 64, height: 64)",
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let frame = scene
        .frame_session(&session, 1, root, 0., [64.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let flags: Vec<_> = frame
        .picture
        .instances
        .iter()
        .map(|v| (v.surface.casts, v.surface.receives))
        .collect();
    assert_eq!(flags, [(false, true), (true, false), (true, true)]);
}

#[test]
fn animated_pose_keeps_the_displayed_position_when_retargeted() {
    let document = compile(
        r#"state x = 0
        state size = 1
        Scene3D(shadows: false) {
            Mesh(.box).size([size, 1, 1]).position([x, 0, 0]).animation(duration: 0.2, curve: "linear")
        }.frame(width: 64, height: 64)"#,
    );
    let mut session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session
        .instances()
        .iter()
        .position(|e| e.kind == 24)
        .unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let mut x = |s: &Session<'_>, dt| {
        scene
            .frame_session(s, 1, root, dt, [64.; 2], &mut NoPhysics, &mut Rest)
            .unwrap()
            .picture
            .instances[0]
            .transform[3][0]
    };
    assert_eq!(x(&session, 0.), 0.);
    session
        .step(&[Event::Set(SlotId(0), Input::Int(8))])
        .unwrap();
    assert_eq!(x(&session, 0.), 0.);
    assert_eq!(x(&session, 0.1), 4.);
    session
        .step(&[Event::Set(SlotId(1), Input::Int(2))])
        .unwrap();
    assert_eq!(x(&session, 0.05), 6.);
    session
        .step(&[Event::Set(SlotId(0), Input::Int(2))])
        .unwrap();
    assert_eq!(x(&session, 0.), 6.);
    assert_eq!(x(&session, 0.1), 4.);
    assert_eq!(x(&session, 0.1), 2.);
    assert_eq!(x(&session, 0.01), 2.);
    session.step(&[Event::Set(SlotId(0), Input::Int(10))]).unwrap();
    assert!((x(&session, 0.) - 2.4).abs() < 1e-5);
}

#[test]
fn deformable_meshes_are_drawn_in_world_space_and_keep_their_simulation() {
    let document = compile(
        r#"Scene3D(seed: 9) {
            Group {
                Mesh(.plane).size([2, 1, 0.1]).body3d(.cloth, pinned: true, particles: 30)
                Mesh(.box).size([2, 0.1, 0.1]).body3d(.rope, pinned: true, particles: 14)
                Mesh(.sphere).size([1, 1, 1]).position([3, 2, 0]).body3d(.soft, particles: 24)
            }.position([0, 4, 0])
        }.frame(width: 96, height: 96)"#,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let sample = |scene: &mut DocumentScene, dt| {
        let frame = scene
            .frame_session(&session, 1, root, dt, [96.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        assert!(frame.lively);
        let items = &frame.picture.instances;
        assert_eq!(items.len(), 3);
        for item in items {
            assert_eq!(item.transform, loom_scene_3d::IDENTITY);
            assert!(item.mesh.vertices().iter().all(|v| v.position[1] > 3.));
        }
        let cloth = items[0].mesh.vertices();
        assert!(cloth.len() > 16 && cloth.len().is_multiple_of(2));
        let (front, back) = cloth.split_at(cloth.len() / 2);
        for (a, b) in front.iter().zip(back) {
            assert_eq!(a.position, b.position);
            assert_eq!(a.normal, b.normal.map(|n| -n));
        }
        assert_eq!(items[1].mesh.indices().len(), 13 * 4 * 6);
        items[2].mesh.vertices()[0].position[1]
    };
    let start = sample(&mut scene, 0.);
    let moved = sample(&mut scene, 1. / 60.);
    assert!(moved < start);
    assert_eq!(sample(&mut scene, 0.), moved);
    assert!(sample(&mut scene, 1. / 60.) < moved);
}

#[test]
fn scene_clock_drives_bodies_and_retires_their_old_handles() {
    let document = compile(
        r#"state visible = true
        Scene3D(gravity: [0, -10, 0]) {
            Mesh(.plane).size([16, 1, 16]).body3d(.static)
            if visible {
                Mesh(.sphere).size(1).position([0, 2, 0]).body3d(.dynamic, velocity: [1, 0, 0])
            }
        }.frame(width: 96, height: 96)"#,
    );
    let mut session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let mut point = |session: &Session<'_>, dt| {
        let frame = scene
            .frame_session(session, 1, root, dt, [96.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        let mut changed = frame.snapshot.changed.to_vec();
        changed.sort_unstable();
        changed.dedup();
        assert_eq!(changed.len(), frame.snapshot.changed.len());
        assert_eq!(frame.picture.instances[0].transform[3], [0., 0., 0., 1.]);
        frame.picture.instances.get(1).map(|instance| instance.transform[3])
    };
    assert_eq!(point(&session, 0.), Some([0., 2., 0., 1.]));
    let moved = point(&session, 1. / 30.).unwrap();
    assert!(moved[0] > 0. && moved[1] < 2.);
    assert_eq!(point(&session, 0.), Some(moved));
    for _ in 0..60 {
        let p = point(&session, 1. / 30.).unwrap();
        assert!(p[1] > 0.4);
    }
    session.step(&[Event::Set(SlotId(0), Input::Bool(false))]).unwrap();
    assert_eq!(point(&session, 0.), None);
    session.step(&[Event::Set(SlotId(0), Input::Bool(true))]).unwrap();
    assert_eq!(point(&session, 0.), Some([0., 2., 0., 1.]));
}

#[test]
fn a_motor_command_turns_joints_back_to_their_lower_limit() {
    use loom_scene_3d::GameAnswer;
    let document = compile(
        r#"state lift = "lift"
        state arm = "arm"
        state motorArm = "motorArm"
        state down = -1
        state back = -90
        state wall = "wall"
        Scene3D(camera: .ortho(size: 10), gravity: [0, 0, 0]) {
            Mesh(.box).size([1, 4, 1]).position([-3, 0, 0]).body3d(.static).id("rail")
            Mesh(.box).size(0.5).position([-3, 0, 0]).body3d(.dynamic).joint3d(to: "rail", kind: .slider, axis: [0, 1, 0], lower: -0.5, upper: 1.5, motor: 1, force: 500).id("lift")
            Mesh(.box).size([3, 0.2, 0.5]).position([3, 0, 0]).body3d(.dynamic).joint3d(kind: .hinge, axis: [0, 0, 1], lower: -30, upper: 45, motor: 90, force: 500).id("arm")
            Mesh(.box).size([3, 0.2, 0.5]).position([3, 4, 0]).body3d(.dynamic).joint3d(kind: .motor, axis: [0, 0, 1], lower: -30, upper: 45, motor: 90, force: 500).id("motorArm")
        }.frame(width: 96, height: 96)"#,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let args = session.state();
    let values = session.values();
    let run = |scene: &mut DocumentScene, frames: usize| {
        for _ in 0..frames {
            scene.frame_session(&session, 1, root, 1. / 60., [96.; 2], &mut NoPhysics, &mut Rest).unwrap();
        }
        let body = |scene: &mut DocumentScene, id: usize| {
            let Some(GameAnswer::Body(body)) = scene.world_query(values, "g3d.body", &args[id..=id]) else { panic!() };
            body
        };
        let angle = |body: loom_scene_3d::BodyState| 2. * body.rotation[2].atan2(body.rotation[3]);
        let lift = body(scene, 0).position[1];
        [lift, angle(body(scene, 1)), angle(body(scene, 2))]
    };
    let near = |found: [f32; 3], expected: [f32; 3]| {
        assert!(found.iter().zip(expected).all(|(a, b)| (a - b).abs() <= 0.05), "{found:?}");
    };
    let degrees = std::f32::consts::PI / 180.;
    run(&mut scene, 30);
    near(run(&mut scene, 120), [1.5, 45. * degrees, 45. * degrees]);
    assert!(scene.world_action(values, "g3d.motor", &[args[0], args[3]]));
    assert!(scene.world_action(values, "g3d.motor", &[args[1], args[4]]));
    assert!(scene.world_action(values, "g3d.motor", &[args[2], args[4]]));
    near(run(&mut scene, 180), [-0.5, -30. * degrees, -30. * degrees]);
    assert!(!scene.world_action(values, "g3d.motor", &args[..1]));
    assert!(!scene.world_action(values, "g3d.motor", &[args[5], args[3]]));
}

#[test]
fn suspension_uses_the_chassis_pose_and_releases_removed_wheels() {
    use loom_scene_3d::GameAnswer;
    let document = compile(
        r#"state car = "car"
        state throttle = 1
        state turn = 1
        state visible = true
        Scene3D(gravity: [0, 0, 0]) {
            Mesh(.plane).size([16, 1, 16]).body3d(.static)
            Mesh(.box).size([1, 0.2, 2]).position([0, 1, 0]).body3d(.vehicle, travel: 0.3).id("car")
            if visible {
                Mesh(.cylinder).size([0.6, 0.1, 0.6]).position([0.6, 0.8, -0.5]).body3d(.wheel, vehicle: "car")
            }
        }.frame(width: 96, height: 96)"#,
    );
    let mut session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let advance = |scene: &mut DocumentScene, session: &Session<'_>, dt| {
        let frame = scene
            .frame_session(session, 1, root, dt, [96.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        frame.picture.instances.get(2).map(|w| w.transform[3][1])
    };
    assert_eq!(advance(&mut scene, &session, 0.), Some(0.8));
    assert!(scene.world_action(session.values(), "g3d.drive", &session.state()[..3]));
    assert_eq!(advance(&mut scene, &session, 1. / 30.), Some(0.5));
    assert!(matches!(
        scene.world_query(session.values(), "g3d.vehicle", &session.state()[..1]),
        Some(GameAnswer::Vehicle { wheels: 1, contacts: 0, steer, .. }) if steer == 5.73
    ));
    session.step(&[Event::Set(SlotId(3), Input::Bool(false))]).unwrap();
    assert_eq!(advance(&mut scene, &session, 0.), None);
    assert!(matches!(
        scene.world_query(session.values(), "g3d.vehicle", &session.state()[..1]),
        Some(GameAnswer::Vehicle { wheels: 0, .. })
    ));
}

#[test]
fn page_drives_a_gear_and_pulley_and_reports_a_broken_link_once() {
    use loom_runtime::host::SceneEvent;
    use loom_scene_3d::GameAnswer;
    let document = compile(
        r#"state a = "driver"
        state b = "driven"
        state c = "left"
        state d = "right"
        Scene3D(gravity: [0, 0, 0]) {
            Mesh(.sphere).size(0.5).position([-2, 2, 0]).body3d(.dynamic).joint3d(kind: .wheel, axis: [0, 1, 0], motor: 60, force: 15, hertz: 5).id("driver")
            Mesh(.sphere).size(0.5).position([-1, 2, 0]).body3d(.dynamic).joint3d(kind: .hinge, axis: [0, 1, 0]).joint3d(to: "driver", kind: .gear, axis: [0, 1, 0], ratio: 2).id("driven")
            Mesh(.sphere).size(0.4).position([1, 2, 0]).body3d(.dynamic, velocity: [0, -0.3, 0]).id("left")
            Mesh(.sphere).size(0.4).position([3, 2, 0]).body3d(.dynamic).joint3d(to: "left", kind: .pulley, anchor: [1, 4, 0], pulleyAnchor: [3, 4, 0], ratio: 2).id("right")
            Mesh(.sphere).position([5, 2, 0]).body3d(.static).id("pin")
            Mesh(.sphere).position([7, 2, 0]).body3d(.dynamic, velocity: [0, -5, 0]).joint3d(to: "pin", kind: .pulley, breakImpulse: 0.0001).id("weight")
        }.frame(width: 96, height: 96)"#,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    ).unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let mut breaks = 0;
    for _ in 0..120 {
        scene.frame_session(&session, 1, root, 1. / 60., [96.; 2], &mut NoPhysics, &mut Rest).unwrap();
        for event in scene.take_events() {
            if let SceneEvent::Break(name, "joint", impulse) = event {
                assert_eq!(name, "weight");
                assert!(impulse >= 0.0001);
                breaks += 1;
            }
        }
    }
    assert_eq!(breaks, 1);
    let [a, b, c, d] = [0, 1, 2, 3].map(|i| {
        let args = &session.state()[i..=i];
        let Some(GameAnswer::Body(body)) = scene.world_query(session.values(), "g3d.body", args) else {
            panic!("missing coupled body {i}");
        };
        body
    });
    assert!(a.spin[1].abs() > 0.5);
    assert!((a.spin[1] + 2. * b.spin[1]).abs() <= 0.2);
    assert!(c.position[1] < 1.8);
    assert!((c.position[1] + 2. * d.position[1] - 6.).abs() <= 0.04);
}

#[test]
fn a_broken_mesh_leaves_the_picture_until_a_reset_and_the_parts_of_a_broken_group_stay() {
    let document = compile(
        r#"Scene3D(gravity: [0, -10, 0]) {
            Mesh(.box).size([5, 0.3, 5]).body3d(.static)
            Mesh(.sphere).size(0.6).position([-1.5, 1.5, 0]).body3d(.breakable, breakImpulse: 0.01).id("ball")
            Group {
                Mesh(.box).size(0.4)
                Mesh(.sphere).size(0.4).position([0, 0.4, 0])
            }.position([0, 1.5, 0]).body3d(.breakable, breakImpulse: 0.01).id("crate")
        }.frame(width: 96, height: 96)"#,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    ).unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let heights = |scene: &mut DocumentScene, frames: usize| -> Vec<f32> {
        (0..frames).map(|_| {
            let frame = scene.frame_session(&session, 1, root, 1. / 60., [96.; 2], &mut NoPhysics, &mut Rest).unwrap();
            frame.picture.instances.iter().map(|item| item.transform[3][1]).collect()
        }).last().unwrap()
    };
    for _ in 0..2 {
        assert!(matches!(heights(&mut scene, 1)[..], [_, ball, body, lid] if ball > 1.4 && body > 1.4 && lid > 1.8));
        assert!(matches!(heights(&mut scene, 90)[..], [_, body, lid] if body < 0.5 && (lid - body - 0.4).abs() < 1e-4));
        assert!(scene.world_action(session.values(), "g3d.reset", &[]));
    }
}

#[test]
fn joint_waits_for_its_named_body_and_releases_it_on_removal() {
    let document = compile(
        r#"state pinned = true
        Scene3D(gravity: [0, -10, 0]) {
            Mesh(.box).position([0, 1, 0]).body3d(.dynamic).joint3d(to: "pin", kind: .hinge, at: [0, 0.5, 0], axis: [1,0,0], lower: -30, upper: 45)
            if pinned {
                Mesh(.box).position([0, 2, 0]).body3d(.static).id("pin")
            }
        }.frame(width: 96, height: 96)"#,
    );
    let mut session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let mut height = |session: &Session<'_>| {
        let frame = scene
            .frame_session(session, 1, root, 1. / 30., [96.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        frame.picture.instances[0].transform[3][1]
    };
    for _ in 0..10 {
        assert!((height(&session) - 1.).abs() < 0.01);
    }
    session.step(&[Event::Set(SlotId(0), Input::Bool(false))]).unwrap();
    for _ in 0..5 {
        height(&session);
    }
    assert!(height(&session) < 0.9);
}

#[test]
fn picks_after_a_camera_command_see_the_new_view_without_a_step() {
    use loom_scene_3d::GameAnswer;
    let bytes = compile(
        r#"state eye = [20, 0, 10]
        state target = [20, 0, 0]
        state x = 48
        state y = 48
        Scene3D(camera: .perspective(fov: 45, position: [0, 0, 10], target: [0, 0, 0])) {
            Mesh(.box).id("start")
            Mesh(.box).position([20, 0, 0]).id("next")
        }.frame(width: 96, height: 96)"#,
    );
    let session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    ).unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    scene.frame_session(&session, 1, root, 0., [96.; 2], &mut NoPhysics, &mut Rest).unwrap();
    let args = session.state();
    let pick = |scene: &mut DocumentScene| scene.world_query(session.values(), "g3d.pick", &args[2..]);
    assert_eq!(pick(&mut scene), Some(GameAnswer::Node("start".into())));
    assert!(scene.world_action(session.values(), "g3d.setCamera", &args[..2]));
    for _ in 0..2 {
        assert_eq!(pick(&mut scene), Some(GameAnswer::Node("next".into())));
    }
    assert!(scene.world_action(session.values(), "g3d.setCamera", &[]));
    assert_eq!(pick(&mut scene), Some(GameAnswer::Node("start".into())));
}

#[test]
fn scene_camera_and_ray_queries_use_live_shapes_and_declared_layers() {
    use loom_scene_3d::GameAnswer;
    let document = compile(
        r#"state x = 0
        state y = 0
        state startZ = 5
        state x2 = 0
        state y2 = 0
        state endZ = -5
        state include = ["far"]
        state eye = [2, 1, 6]
        state target = [1, 0, 0]
        Scene3D(layers: ["far", "near"]) {
            Mesh(.box).size(2).position([0, 0, 2]).body3d(.static, layer: "near").id("front")
            Mesh(.box).size(2).position([0, 0, -2]).body3d(.static, layer: "far").id("back")
        }.frame(width: 96, height: 96)"#,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    scene.frame_session(&session, 1, root, 0., [96.; 2], &mut NoPhysics, &mut Rest).unwrap();
    let args = session.state();
    for (end, id, z) in [(6, "front", 3.), (7, "back", -1.)] {
        assert_eq!(
            scene.world_query(session.values(), "g3d.raycast", &args[..end]),
            Some(GameAnswer::Ray {
                id: id.to_owned(),
                fraction: None,
                point: [0., 0., z],
                normal: [0., 0., 1.],
            })
        );
    }
    assert_eq!(scene.world_query(session.values(), "g3d.raycast", &args[..5]), None);
    assert!(scene.world_action(session.values(), "g3d.setCamera", &args[7..]));
    let next = scene.frame_session(&session, 1, root, 1. / 60., [96.; 2], &mut NoPhysics, &mut Rest).unwrap();
    assert_eq!(next.picture.view.eye, [2., 1., 6.]);
    assert!(scene.world_action(session.values(), "g3d.setCamera", &[]));
    assert!(scene.driver.camera.override_view.is_none());
}

#[test]
fn a_character_walks_a_step_up_and_stops_at_the_wall() {
    use loom_scene_3d::GameAnswer;
    let document = compile(
        r#"state hero = "hero"
        state x = 3
        state z = 0
        state still = 0
        state box = "step"
        Scene3D(camera: .perspective(fov: 50, position: [0, 6, 10])) {
            Mesh(.plane).size([40, 1, 40]).body3d(.static).id("floor")
            Mesh(.box).size([2, 0.2, 4]).position([3, 0.1, 0]).body3d(.static).id("step")
            Mesh(.box).size([1, 3, 4]).position([9, 1.5, 0]).body3d(.static).id("wall")
            Mesh(.box).size([0.6, 1.8, 0.6]).position([0, 2, 0]).body3d(.character, step: 0.3, jump: 5).id("hero")
        }.frame(width: 96, height: 96)"#,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let values = session.values();
    let args = session.state();
    let run = |scene: &mut DocumentScene, frames: usize| {
        for _ in 0..frames {
            scene.frame_session(&session, 1, root, 1. / 60., [96.; 2], &mut NoPhysics, &mut Rest).unwrap();
        }
        let Some(GameAnswer::Body(b)) = scene.world_query(values, "g3d.body", &args[..1]) else { panic!() };
        b.position
    };
    let near = |a: f32, b: f32, accuracy: f32| (a - b).abs() <= accuracy;
    assert!(near(run(&mut scene, 90)[1], 0.9, 0.06));
    assert!(scene.world_action(values, "g3d.walk", &args[..3]));
    let step = run(&mut scene, 72);
    assert!(step[0] > 2.4 && near(step[1], 1.1, 0.08), "{step:?}");
    let wall = run(&mut scene, 180);
    assert!(wall[0] > 8. && wall[0] < 8.25 && near(wall[1], 0.9, 0.08), "{wall:?}");
    assert!(scene.world_action(values, "g3d.walk", &[args[0], args[2], args[1]]));
    assert!(run(&mut scene, 60)[2] > 2.4);
    assert!(scene.world_action(values, "g3d.walk", &[args[0], args[2], args[3]]));
    let still = run(&mut scene, 1);
    assert!(near(run(&mut scene, 30)[2], still[2], 0.01));
    assert!(!scene.world_action(values, "g3d.walk", &args[..2]));
    assert!(!scene.world_action(values, "g3d.walk", &[args[4], args[1], args[2]]));
}

#[test]
fn a_placed_character_drops_its_fall_speed() {
    use loom_scene_3d::GameAnswer;
    let document = compile(
        r#"state hero = "hero"
        state x = 0
        state y = 5
        state z = 0
        Scene3D(camera: .perspective(fov: 50, position: [0, 6, 10])) {
            Mesh(.box).size([0.6, 1.8, 0.6]).position([0, 5, 0]).body3d(.character).id("hero")
        }.frame(height: 300)"#,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::User);
    let (values, args) = (session.values(), session.state());
    let height = |scene: &mut DocumentScene, frames: usize| {
        for _ in 0..frames {
            scene.frame_session(&session, 1, root, 1. / 120., [400., 300.], &mut NoPhysics, &mut Rest).unwrap();
        }
        let Some(GameAnswer::Body(b)) = scene.world_query(values, "g3d.body", &args[..1]) else { panic!() };
        b.position[1]
    };
    assert!(height(&mut scene, 120) < 1.);
    assert!(scene.world_action(values, "g3d.place", &args[..4]));
    let placed = height(&mut scene, 12);
    assert!(placed > 4.8, "{placed}");
}

#[test]
fn scene_motion_queries_return_swept_hits_contacts_and_fixed_time() {
    use loom_scene_3d::GameAnswer;
    let document = compile(
        r#"state radius = 0.5
        state x = 0
        state y = 5
        state z = 0
        state x2 = 0
        state y2 = -5
        state z2 = 0
        state layers = ["floor"]
        state ball = "ball"
        state turn = [0, 2, 0]
        state kick = [1, 0, 0]
        Scene3D(layers: ["floor", "ball"]) {
            Mesh(.box).size([8, 1, 8]).position([0, -0.5, 0]).body3d(.static, layer: "floor").id("floor")
            Mesh(.sphere).size(1).position([0, 0.5, 0]).body3d(.custom, mass: 0.4, layer: "ball").id("ball")
        }.frame(width: 96, height: 96)"#,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let step = |scene: &mut DocumentScene, dt| {
        scene.frame_session(&session, 1, root, dt, [96.; 2], &mut NoPhysics, &mut Rest).unwrap();
    };
    step(&mut scene, 0.);
    let args = session.state();
    let values = session.values();
    assert_eq!(
        scene.world_query(values, "g3d.shapeCast", &args[..8]),
        Some(GameAnswer::Ray {
            id: "floor".into(),
            point: [0., 0.503, 0.],
            normal: [0., 1., 0.],
            fraction: Some(0.45),
        })
    );
    let ball = &args[8..9];
    assert!(scene.world_action(values, "g3d.setSpin", &args[8..10]));
    assert!(matches!(scene.world_query(values, "g3d.body", ball),
        Some(GameAnswer::Body(b)) if b.spin == [0., 2., 0.] && b.mass == 0.4));
    step(&mut scene, 1. / 30.);
    assert_eq!(scene.world_query(values, "g3d.fixedTime", &[]), Some(GameAnswer::Time(0.0333)));
    let Some(GameAnswer::Contacts(contacts)) = scene.world_query(values, "g3d.contacts", ball) else {
        panic!()
    };
    assert_eq!(contacts.len(), 1);
    assert_eq!(contacts[0].0, "floor");
    assert!(contacts[0].3 > 0.);
    assert!(scene.world_action(values, "g3d.applyImpulse", &[args[8], args[10]]));
    assert!(matches!(scene.world_query(values, "g3d.body", ball),
        Some(GameAnswer::Body(b)) if b.velocity[0] > 1.));
}

#[test]
fn a_body_turns_to_the_orientation_the_page_asks_for() {
    use loom_scene_3d::GameAnswer;
    let document = compile(
        r#"state cube = "cube"
        state x = 0
        state y = 0
        state z = 0
        state straight = [0, 0, 0, 1]
        state side = [0, 5, 0, 5]
        state nothing = [0, 0, 0, 0]
        state short = [0, 1, 0]
        Scene3D(gravity: [0, 0, 0]) {
            Mesh(.box).size([3, 0.4, 0.4]).position([2, 1, 0]).rotation([0, 0, 90]).body3d(.dynamic).id("cube")
        }.frame(width: 96, height: 96)"#,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let step = |scene: &mut DocumentScene| {
        let frame = scene
            .frame_session(&session, 1, root, 1. / 60., [96.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        frame.picture.instances[0].transform.map(|row| row.map(|n| (n * 100.).round() / 100.))
    };
    let args = session.state();
    let values = session.values();
    let orient = |scene: &mut DocumentScene, turn: usize| scene.world_action(values, "g3d.orient", &[args[0], args[turn]]);
    assert_eq!(step(&mut scene)[0], [0., 3., 0., 0.]);
    assert!(scene.world_action(values, "g3d.place", &args[..4]));
    assert!(orient(&mut scene, 4));
    assert_eq!(step(&mut scene), [[3., 0., 0., 0.], [0., 0.4, 0., 0.], [0., 0., 0.4, 0.], [0., 0., 0., 1.]]);
    assert!(orient(&mut scene, 5));
    assert!(matches!(scene.world_query(values, "g3d.body", &args[..1]),
        Some(GameAnswer::Body(b)) if (b.forward[0] + 1.).abs() < 1e-4 && b.position == [0.; 3]));
    assert!(!orient(&mut scene, 6) && !orient(&mut scene, 7));
    assert_eq!(step(&mut scene)[0], [0., 0., -3., 0.]);
}

#[test]
fn compiled_follow_camera_constrains_its_target_to_reversed_bounds() {
    let bytes = compile(r#"
Scene3D(camera: .follow("ball", offset: [0, 5, 7], bounds: [[8, 0, 8], [-8, 0, -8]])) {
    Mesh(.sphere).size(0.8).position([0, 1, 0]).id("ball")
}.frame(width: 128, height: 128)
"#);
    let session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let frame = scene
        .frame_session(&session, 1, root, 0., [128.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    assert_eq!(frame.picture.view.eye, [0., 5., 7.]);
    assert_eq!(scene.driver.camera.rig.bounds_min, Some([-8., 0., -8.]));
    assert_eq!(scene.driver.camera.rig.bounds_max, Some([8., 0., 8.]));
}

#[test]
fn inserted_mesh_draws_before_the_retained_sibling_that_follows_it() {
    let document = compile(r#"
state shown = false
Scene3D(background: "black") {
    if shown { Mesh(.box).position([1, 0, 0]) }
    Mesh(.box).position([2, 0, 0]).id("retained")
}
"#);
    let mut session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    ).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    for shown in [false, true, false, true] {
        session.step(&[Event::Set(SlotId(0), Input::Bool(shown))]).unwrap();
        let frame = scene.frame_session(&session, 1, root, 0., [80., 80.], &mut NoPhysics, &mut Rest).unwrap();
        let order: Vec<_> = frame.picture.instances.iter().map(|i| i.transform[3][0]).collect();
        assert_eq!(order, if shown { vec![1., 2.] } else { vec![2.] });
    }
}

#[test]
fn bodies_stand_on_the_ground_of_a_terrain() {
    use loom_scene_3d::GameAnswer;
    let document = compile(
        r#"state level = 1
        state tall = 2
        state depth = 0
        state ball = "ball"
        state x = 2
        state top = 10
        state z = -2
        state x2 = 2
        state low = -10
        state z2 = -2
        Scene3D(shadows: false) {
            Group { Terrain(size: [8, 8], height: .flat(level), style: .blocks).body3d().id("floor") }
                .position([20, depth, 0]).scale([1, tall, 1])
            Mesh(.sphere).size(1).position([20, 4, 0]).body3d(.dynamic).id("ball")
            Terrain(height: .grid([[0, 1], [0, 1]])).position([2, 3, -2]).scale([2, 3, 2]).body3d().id("bank")
        }.frame(width: 96, height: 96)"#,
    );
    let mut session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let mut rest = |session: &Session<'_>| {
        let mut lively = true;
        for _ in 0..210 {
            let frame = scene
                .frame_session(session, 1, root, 1. / 60., [96.; 2], &mut NoPhysics, &mut Rest)
                .unwrap();
            lively = frame.lively;
        }
        let Some(GameAnswer::Body(ball)) = scene.world_query(session.values(), "g3d.body", &session.state()[3..4]) else {
            panic!();
        };
        (ball.position[1], lively, scene.world_query(session.values(), "g3d.raycast", &session.state()[4..]))
    };
    let (height, lively, hit) = rest(&session);
    assert!((height - 2.5).abs() < 0.03 && !lively, "{height}");
    assert_eq!(
        hit,
        Some(GameAnswer::Ray {
            id: "bank".to_owned(),
            fraction: None,
            point: [2., 4.5, -2.],
            normal: [-0.832, 0.555, 0.],
        })
    );
    for (slot, value, expected) in [(1, 1., 1.5), (2, -0.5, 1.), (0, 0., 0.)] {
        session.step(&[Event::Set(SlotId(slot), Input::Double(value))]).unwrap();
        let (height, lively, _) = rest(&session);
        assert!((height - expected).abs() < 0.03 && !lively, "slot {slot}: {height}");
    }
}

#[test]
fn follow_camera_leads_a_moving_body_between_fixed_steps() {
    let bytes = compile(r#"
Scene3D(gravity: [0, 0, 0], camera: .follow("ball", offset: [0, 5, 7], smoothing: 0, lookAhead: 0.25)) {
    Mesh(.sphere).size(0.8).body3d(.dynamic, velocity: [4, 0, 0]).id("ball")
}.frame(width: 128, height: 128)
"#);
    let session = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let initial = scene.frame_session(&session, 1, root, 0., [128.; 2], &mut NoPhysics, &mut Rest).unwrap();
    assert_eq!(initial.picture.view.eye, [0., 5., 7.]);
    let dt = 1. / 240.;
    let mut expected = scene.driver.camera.rig.clone();
    expected.step([0.; 3], [4., 0., 0.], dt as f32);
    assert!(expected.position()[0] > 0.);
    let next = scene.frame_session(&session, 1, root, dt, [128.; 2], &mut NoPhysics, &mut Rest).unwrap();
    assert_eq!(next.picture.view.eye, [expected.position()[0], 5., 7.]);
}

#[test]
fn group_body_builds_shapes_from_descendant_meshes_and_answers_queries() {
    use loom_scene_3d::GameAnswer;
    let document = compile(
        r#"state name = "cube"
        Scene3D(gravity: [0, 0, 0]) {
            Group {
                Mesh(.box).size(0.64)
            }.position([0, 0.5, 0]).body3d(.dynamic, gravityScale: 0, angularDamping: 0).id("cube")
        }.frame(width: 96, height: 96)"#,
    );
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = session.instances().iter().position(|e| e.kind == 24).unwrap();
    let mut scene = DocumentScene::new(Trust::App);
    let _ = scene
        .frame_session(&session, 1, root, 0., [96.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let Some(GameAnswer::Body(body)) =
        scene.world_query(session.values(), "g3d.body", &session.state()[..1])
    else {
        panic!("missing group body");
    };
    assert_eq!(body.position, [0., 0.5, 0.]);
    assert_eq!(body.rotation, [0., 0., 0., 1.]);
    assert!(body.mass > 0.);
}

#[test]
fn document_fills_reuses_compiled_programs_and_invalidates_across_documents() {
    use loom_runtime::display::SceneShader;
    use loom_runtime::identity::InstanceId;
    use loom_scene_3d::{DocumentFills, FillPictures};

    let doc_a = compile(
        r##"
        shader glow """
        LOOM_FILL(glow) {
            float2 uv = position / max(u.targetSize, float2(1.0));
            float wave = 0.5 + 0.5 * sin(uv.x * 6.28318 + u.time);
            return half4(half(wave), 0.25h, 0.5h, 1.0h);
        }
        """
        MetalView("glow").frame(width: 16, height: 16)
        "##,
    );
    let doc_b = compile(
        r##"
        shader glow """
        LOOM_FILL(glow) {
            return half4(0.0h, 1.0h, 0.0h, 1.0h);
        }
        """
        MetalView("glow").frame(width: 16, height: 16)
        "##,
    );
    let session_a = Session::open(
        decode(&doc_a, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let session_b = Session::open(
        decode(&doc_b, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let make_shader = |seconds: f32, moving: bool| SceneShader {
        name: "glow".into(),
        arguments: Default::default(),
        seconds,
        moving,
        passes: Vec::new(),
        blurs: Vec::new(),
        starts: Vec::new(),
        columns: 0,
        textures: [None, None],
        instances: None,
        placed: None,
        glyph_atlas: None,
    };

    let mut fills = DocumentFills::default();
    let empty = FillPictures::default();
    fills.begin(&session_a);
    let first = fills
        .render_with_pictures(
            &session_a,
            Some(InstanceId(1)),
            &make_shader(0.0, false),
            [16., 16.],
            1.,
            None,
            &empty,
        )
        .unwrap();
    fills.begin(&session_a);
    let second = fills
        .render_with_pictures(
            &session_a,
            Some(InstanceId(1)),
            &make_shader(0.0, false),
            [16., 16.],
            1.,
            None,
            &empty,
        )
        .unwrap();
    assert!(std::sync::Arc::ptr_eq(&first.pixels, &second.pixels));

    fills.begin(&session_a);
    let moved = fills
        .render_with_pictures(
            &session_a,
            Some(InstanceId(1)),
            &make_shader(1.0, true),
            [16., 16.],
            1.,
            None,
            &empty,
        )
        .unwrap();
    let mut fresh = DocumentFills::default();
    fresh.begin(&session_a);
    let expected = fresh
        .render_with_pictures(
            &session_a,
            Some(InstanceId(1)),
            &make_shader(1.0, true),
            [16., 16.],
            1.,
            None,
            &empty,
        )
        .unwrap();
    assert_eq!(moved.pixels.as_ref(), expected.pixels.as_ref());

    fills.begin(&session_b);
    let switched = fills
        .render_with_pictures(
            &session_b,
            Some(InstanceId(2)),
            &make_shader(0.0, false),
            [16., 16.],
            1.,
            None,
            &empty,
        )
        .unwrap();
    assert_eq!(&switched.pixels[..4], &[0, 255, 0, 255]);
}

#[test]
fn a_fill_for_the_card_keeps_the_limits_of_the_processor() {
    use loom_runtime::{display::SceneShader, identity::InstanceId};
    use loom_scene_3d::{DocumentFills, FillPictures};

    let document = compile(
        r##"
        shader rings """
        LOOM_FILL(rings) {
            float2 uv = position / u.size;
            float sum = u.args[0].x;
            for (int i = 0; i < 200; i++) { sum += sin(uv.x * float(i) + u.time) * cos(uv.y * float(i)) * 0.01; }
            return half4(half3(sum, uv.x, uv.y), 0.75);
        }
        """
        shader slope """
        LOOM_FILL(slope) { return half4(half3(position.x / u.size.x), 1); }
        """
        VStack { MetalView("rings", 0.5).frame(width: 16, height: 16) MetalView("slope").frame(width: 16, height: 16) }
        "##,
    );
    let session = Session::open(decode(&document, DecodeProfile::Bundled).unwrap(), loom_runtime::model::Trust::App).unwrap();
    let frame = |runs_on_card: Option<fn(&str) -> bool>, name: &str, moving, size| {
        let mut fills = DocumentFills::default();
        fills.runs_on_card = runs_on_card;
        [0.5, 1.].map(|seconds| {
            fills.begin(&session);
            let shader = SceneShader {
                name: name.into(), arguments: [[seconds, 0., 0., 0.]; 8], seconds, moving, passes: Vec::new(), blurs: Vec::new(), starts: Vec::new(),
                columns: 0, textures: [None, None], instances: None, placed: None, glyph_atlas: None,
            };
            [0, 1, 2, 3, 4].map(|at| fills.render_with_pictures(&session, Some(InstanceId(at)), &shader, size, 2., None, &FillPictures::default()))
        })
    };
    let small = Some([12, 10]);
    let whole = Some([1000, 1000]);
    for (name, moving, size, sides) in [
        ("rings", true, [900., 700.], [Some([70, 54]), small, small, small, small]),
        ("rings", false, [900., 700.], [Some([221, 172]); 5]),
        ("rings", false, [40., 30.], [Some([80, 60]); 5]),
        ("slope", false, [500., 500.], [whole, whole, whole, whole, None]),
    ] {
        let [processor, refused, card] = [None, Some((|_| false) as fn(&str) -> bool), Some(|_| true)].map(|runs| frame(runs, name, moving, size));
        for images in processor.iter().chain(&refused).chain(&card) {
            assert_eq!(images.each_ref().map(|image| image.as_ref().map(|image| [image.width, image.height])), sides);
        }
        for turn in 0..2 {
            for ((processor, refused), card) in processor[turn].iter().zip(&refused[turn]).zip(&card[turn]).filter_map(|((a, b), c)| Some(((a.as_ref()?, b.as_ref()?), c.as_ref()?))) {
                assert!(processor.program.is_none() && refused.program.is_none() && refused.pixels == processor.pixels);
                assert_eq!(card.program.is_some(), moving || turn == 1, "{name}: a fill that never changes needs no pipeline");
                let still = card.program.as_ref().map(|program| program.draw().unwrap());
                assert!(still.as_ref().unwrap_or(card).pixels == processor.pixels);
            }
        }
    }
}

#[test]
fn the_trust_of_a_page_bounds_the_particles_of_its_scene() {
    let source = r#"
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0])) {
    for i in range(60) { Particles3D(count: 500, life: 60, size: 0.01, area: 1).position([0, 0, 0 - i * 0.1]) }
}.frame(width: 100, height: 100)
"#;
    for (trust, limit) in [(Trust::Untrusted, 3000), (Trust::User, 8000), (Trust::App, 20000)] {
        let document = compile(source);
        let session = match trust {
            Trust::Untrusted => Session::open_restricted(&document, loom_runtime::model::Trust::Untrusted, &[], &[]).unwrap(),
            Trust::User => Session::open_restricted(&document, loom_runtime::model::Trust::User, &[], &[]).unwrap(),
            Trust::App => Session::open(decode(&document, DecodeProfile::Bundled).unwrap(), loom_runtime::model::Trust::App).unwrap(),
        };
        let root = DocumentScene::containers(&session, 0, None, 1)[0];
        let mut scene = DocumentScene::new(trust);
        let frame = scene.frame_session(&session, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest).unwrap();
        assert_eq!(frame.picture.detail.particles.len(), limit);
    }
}

fn drawn<R>(nodes: &str, trust: Trust, read: impl FnOnce(&loom_raster_3d::Scene) -> R) -> R {
    let camera = "camera: .perspective(fov: 50, position: [0, 2, 10], target: [0, 1, 0])";
    let document = compile(&format!(
        "Scene3D({camera}) {{ {nodes} }}.frame(width: 100, height: 100)"
    ));
    let session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = DocumentScene::containers(&session, 0, None, 1)[0];
    let mut scene = DocumentScene::new(trust);
    read(
        scene
            .frame_session(&session, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
            .unwrap()
            .picture,
    )
}

#[test]
fn the_particles_nearest_to_the_camera_are_drawn_first_and_the_farthest_not_at_all() {
    let nodes = r#"Particles3D(count: 100, at: [0, 1, 400], area: 0.1, life: 60)
        for i in range(70) { Particles3D(count: 100, at: [0, 1, i - 69], area: 0.1, life: 60) }
        Particles3D(count: 50, follow: "camera", area: [10, 4, 1], life: 60)"#;
    let mut places = drawn(nodes, Trust::App, |scene| {
        scene
            .detail
            .particles
            .iter()
            .map(|card| card.centre[2].round())
            .collect::<Vec<_>>()
    });
    assert!(places[..50].iter().all(|&z| z.abs() < 6.), "{:?}", &places[..50]);
    places.drain(..50);
    assert_eq!(places.len(), 4700);
    places.dedup();
    assert_eq!(places, (0..47).map(|i| 0. - i as f32).collect::<Vec<_>>());
}

#[test]
fn a_letter_outside_ascii_has_one_code_in_all_nodes_of_a_scene() {
    let nodes = r##"Particles3D(count: 40, glyphs: "₿*$", collide: true, splash: "°.", life: 60)
        Mesh(.box).material(.glyphs("#fff", alphabet: "█▓₿"))
        GlyphGrass(area: [2, 2], glyphs: "↑/")"##;
    let sorted = |codes: &mut Vec<u8>| {
        codes.sort_unstable();
        codes.dedup();
    };
    drawn(nodes, Trust::App, |scene| {
        let mut codes: Vec<_> = scene
            .detail
            .particles
            .iter()
            .map(|card| card.code)
            .collect();
        sorted(&mut codes);
        assert_eq!(codes, [b'$', b'*', 128, 129]);
        assert_eq!(scene.detail.glyphs[0].codes, [130, 131, 128]);
        let mut codes: Vec<_> = scene.detail.grass[0]
            .blades
            .iter()
            .map(|blade| blade.glyph as u8)
            .collect();
        sorted(&mut codes);
        assert_eq!(codes, [b'/', 132]);
    });
    let letters: Vec<_> = ('\u{2800}'..'\u{2850}').collect();
    let boxes: String = letters
        .chunks(16)
        .map(|part| {
            format!(
                "Mesh(.box).material(.glyphs(\"#fff\", alphabet: \"{}\"))\n",
                part.iter().collect::<String>()
            )
        })
        .collect();
    drawn(&boxes, Trust::App, |scene| {
        let codes: Vec<_> = scene
            .detail
            .glyphs
            .iter()
            .map(|look| look.codes.clone())
            .collect();
        assert_eq!(codes[..4].concat(), (128..192).collect::<Vec<u8>>());
        assert_eq!(codes[4], loom_raster_3d::GlyphMaterial::default().codes);
    });
}

#[test]
fn grass_leaves_its_holes_and_paths_clear_and_keeps_to_the_budget_of_its_page() {
    let grass = |arguments: &str, trust| {
        drawn(&format!("GlyphGrass({arguments})"), trust, |scene| {
            let blades = scene.detail.grass.iter().flat_map(|field| &field.blades);
            blades
                .map(|blade| (blade.root, blade.glyph as u8))
                .collect::<Vec<_>>()
        })
    };
    let field = "area: [20, 20], density: 16, patches: 0, holes: [[4, 4, 2]], paths: [[-10, -5, 10, -5, 2]]";
    let blades = grass(field, Trust::App);
    assert!(blades.len() > 20 * 20 * 16 * 8 / 10, "{}", blades.len());
    for &([x, _, z], letter) in &blades {
        assert!(
            (x - 4.).hypot(z - 4.) > 2. * 0.85 - 1e-4 && (z + 5.).abs() > 0.85 - 1e-4,
            "{x} {z}"
        );
        assert!(br"/\|".contains(&letter));
    }
    assert!(blades == grass(field, Trust::App));
    let patchy = grass("area: [20, 20], density: 16, patches: 0.5", Trust::App).len();
    assert!(
        (blades.len() / 5..blades.len() * 3 / 4).contains(&patchy),
        "{patchy}"
    );
    assert_eq!(
        grass(
            "area: [100, 100], density: 16, patches: 0",
            Trust::Untrusted
        )
        .len(),
        20_000
    );
}

#[test]
fn a_tilt_shift_is_clamped_and_off_without_a_blur_or_a_blurred_edge() {
    let document = compile(
        "state lens = null\nScene3D(tiltShift: lens) { Mesh(.box) }.frame(width: 100, height: 100)",
    );
    let mut session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = DocumentScene::containers(&session, 0, None, 1)[0];
    let list = |values: &[f64]| {
        values
            .iter()
            .map(|&value| Input::Double(value))
            .collect::<Vec<_>>()
    };
    for (lens, shift) in [
        (
            Input::List(&list(&[0.55, 0.12, 6.])),
            Some([0.55, 0.12, 6., 2.]),
        ),
        (
            Input::List(&list(&[f64::NAN, f64::INFINITY, 5.])),
            Some([0.5, 0.1, 5., 2.]),
        ),
        (
            Input::List(&list(&[2., 0.9, 99.])),
            Some([1., 0.5, 24., 2.]),
        ),
        (Input::List(&list(&[-1., -1., 3.])), Some([0., 0., 3., 2.])),
        (Input::Null, None),
        (Input::Double(6.), None),
        (Input::List(&list(&[0.5, 0.1])), None),
        (Input::List(&list(&[0.5, 0.1, 0.])), None),
        (Input::List(&list(&[0.5, 0.5, 6.])), None),
    ] {
        session.step(&[Event::Set(SlotId(0), lens)]).unwrap();
        assert_eq!(
            DocumentScene::tilt_shift(&session, root, 2.),
            shift,
            "{lens:?}"
        );
    }
}

#[test]
fn one_look_of_letters_is_kept_once_for_all_its_nodes() {
    let nodes = r##"Mesh(.box).material(.glyphs("#a08060", alphabet: "stone"))
        Mesh(.sphere).position([2, 0, 0]).material(.glyphs("#405060", alphabet: "stone"))
        Mesh(.box).position([-2, 0, 0]).material(.glyphs("#a08060", alphabet: "wood", scale: 2))
        Mesh(.box).position([0, 2, 0]).color("#ffffff")"##;
    drawn(nodes, Trust::App, |scene| {
        let used: Vec<_> = scene
            .instances
            .iter()
            .map(|instance| instance.surface.glyph)
            .collect();
        assert_eq!(used, [Some(0), Some(0), Some(1), None]);
        let [stone, wood] = &scene.detail.glyphs[..] else {
            panic!("{}", scene.detail.glyphs.len())
        };
        assert_eq!(wood.cell, stone.cell.map(|side| side * 2.));
    });
    let custom = r##"for look in [["letters": "ab😀c", "fill": 3]] key look.letters {
            Mesh(.box).material(.glyphs("#fff", alphabet: look.letters, fill: look.fill))
        }"##;
    drawn(custom, Trust::App, |scene| {
        assert_eq!(
            (
                &scene.detail.glyphs[0].codes[..],
                scene.detail.glyphs[0].fill
            ),
            (&b"abc"[..], 1.)
        );
    });
}

#[test]
fn live_letters_take_their_shares_from_the_page() {
    for (live, shares) in [
        ("", [0.; 4]),
        (", live: false", [0.; 4]),
        (", live: true", [0.15, 1., 1., 0.]),
        (r#", live: ["rate": 2, "light": 3]"#, [2., 1., 1., 3.]),
    ] {
        drawn(
            &format!(r##"Mesh(.box).material(.glyphs("#ffffff"{live}))"##),
            Trust::App,
            |scene| {
                let found = scene.detail.glyphs[0].live;
                assert_eq!(
                    [found.rate, found.motion, found.wind, found.light],
                    shares,
                    "{live}"
                );
            },
        );
    }
}

#[test]
fn a_new_gust_is_eased_over_two_seconds() {
    let document = compile(
        "state gust = 1\nScene3D(camera: .ortho(size: 4), gust: gust) { Mesh(.box) }.frame(width: 100, height: 100)",
    );
    let mut session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = DocumentScene::containers(&session, 0, None, 1)[0];
    let mut scene = DocumentScene::new(Trust::App);
    let mut wind = |session: &Session<'_>, dt| {
        scene
            .frame_session(session, 1, root, dt, [100.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        scene.driver.phases
    };
    let start = wind(&session, 0.);
    let calm = wind(&session, 0.02);
    session
        .step(&[Event::Set(SlotId(0), Input::Double(2.5))])
        .unwrap();
    let next = wind(&session, 0.02);
    assert!(next.gust > 1. && next.gust < 1.2, "{}", next.gust);
    let (before, after) = (calm.turns - start.turns, next.turns - calm.turns);
    assert!(before > 0. && after < before * 1.2, "{before} {after}");
    let last = (0..40).map(|_| wind(&session, 0.1)).last().unwrap();
    assert!((last.gust - 2.5).abs() < 0.01, "{}", last.gust);
}

#[test]
fn camera_commands_bound_each_coordinate_and_refuse_nonfinite_vectors() {
    use loom_scene_3d::GameCommand;
    let document =
        compile("state eye = [0, 0, 0]\nstate target = [1, 2, 3]\nScene3D { Mesh(.box) }");
    let mut session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    for x in [f64::MAX, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let eye = [x, -x, 0.125].map(Input::Double);
        session
            .step(&[Event::Set(SlotId(0), Input::List(&eye))])
            .unwrap();
        let command =
            GameCommand::read("g3d.setCamera", session.state(), session.values(), |_| None);
        let Some(GameCommand::SetCamera(camera)) = command else {
            panic!()
        };
        if x.is_finite() {
            let camera = camera.unwrap();
            assert_eq!(camera.eye, [1e7, -1e7, 0.125]);
            assert_eq!(camera.target, [1., 2., 3.]);
        } else {
            assert!(camera.is_none());
        }
    }
}

#[test]
fn a_mesh_keeps_valid_indices_when_its_primitive_name_changes() {
    let document = compile(
        r#"state shape = "box"
Scene3D(camera: .ortho(size: 6)) {
    if shape == "box" { Mesh(.box) }
    if shape == "sphere" { Mesh(.sphere) }
    if shape == "plane" { Mesh(.plane) }
    if shape == "cylinder" { Mesh(.cylinder) }
}.frame(width: 40, height: 40)"#,
    );
    let mut session = Session::open(
        decode(&document, DecodeProfile::Bundled).unwrap(),
        loom_runtime::model::Trust::App,
    )
    .unwrap();
    let root = DocumentScene::containers(&session, 0, None, 1)[0];
    let mut scene = DocumentScene::new(Trust::App);
    let names = ["box", "sphere", "plane", "cylinder"];
    for name in names.into_iter().cycle().take(20_000) {
        session
            .step(&[Event::Set(SlotId(0), Input::Text(name))])
            .unwrap();
        let frame = scene
            .frame_session(&session, 1, root, 0., [40.; 2], &mut NoPhysics, &mut Rest)
            .unwrap();
        let [part] = &frame.picture.instances[..] else {
            panic!("{name}")
        };
        let mesh = &part.mesh;
        assert!(!mesh.indices().is_empty());
        assert!(
            mesh.indices()
                .iter()
                .all(|&i| (i as usize) < mesh.vertices().len())
        );
    }
}

#[test]
fn an_untrusted_page_keeps_five_hundred_boxes_and_drops_the_last_two_hundred() {
    let bytes = compile(
        "Scene3D(camera: .ortho(size: 8)) { for i in range(700) key i { Mesh(.box).position([i, 0, 0]) } }.frame(height: 100)",
    );
    let session =
        Session::open_restricted(&bytes, loom_runtime::model::Trust::Untrusted, &[], &[]).unwrap();
    let root = DocumentScene::containers(&session, 0, None, 1)[0];
    let mut scene = DocumentScene::new(Trust::Untrusted);
    let frame = scene
        .frame_session(&session, 1, root, 0., [100.; 2], &mut NoPhysics, &mut Rest)
        .unwrap();
    let nodes: Vec<_> = session
        .instances()
        .iter()
        .filter(|instance| {
            instance
                .properties
                .slice(session.properties())
                .unwrap()
                .iter()
                .any(|prop| prop.key == loom_runtime::layout::style::key::NODE3D)
        })
        .collect();
    assert_eq!(nodes.len(), 700);
    assert_eq!(frame.snapshot.added.len(), 500);
    for (i, node) in nodes.iter().enumerate() {
        assert_eq!(
            frame.snapshot.authored(node.identity.0).is_some(),
            i < 500,
            "{i}"
        );
    }
}
