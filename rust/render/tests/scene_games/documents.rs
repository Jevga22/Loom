use super::*;

#[test]
fn a_ball_reports_the_sensor_and_the_floor_sleeps_and_starts_over_on_reset() {
    let bytes = compile(
        r#"
import g3d
state events = []
on sensor3d(sensor, other) { events = events + ["entered " + sensor + " " + other] }
on collide3d(a, b, speed) { events = events + ["hit " + a + " " + b] }
on settle3d() { events = events + ["settled"] }
on key(code) { if code == "r" { g3d.reset() } }
Scene3D(camera: .ortho(size: 6, position: [0, 2, 10], target: [0, 2, 0]), shadows: false) {
    Mesh(.plane).size([10, 1, 10]).body3d(.static).id("floor")
    Mesh(.box).size([2, 0.2, 2]).position([0, 1.5, 0]).body3d(.static, sensor: true).visible(false).id("gate")
    Mesh(.sphere).position([0, 4, 0]).body3d(.dynamic).id("ball")
}.frame(width: 96, height: 96)
"#,
    );
    let mut game = Game::sized(&bytes, Trust::App, 96., 96.);
    let initial = (game.scenes.lists()[0].draw.bytes().to_vec(), game.at("ball"));
    assert!(game.moving());
    game.run(300);
    let events: Vec<String> = game.state("events").list().iter().map(|event| event.text().to_owned()).collect();
    assert_eq!(events.first().unwrap(), "entered gate ball");
    assert!(events.iter().any(|event| event == "hit ball floor" || event == "hit floor ball"), "{events:?}");
    assert_eq!(events.last().unwrap(), "settled");
    assert_eq!(events.iter().filter(|event| *event == "settled").count(), 1);
    assert!(!game.moving());
    assert_ne!(game.scenes.lists()[0].draw.bytes().to_vec(), initial.0);
    game.send("key", &[Input::Text("r")]);
    assert_eq!(game.at("ball"), initial.1);
    assert!(game.moving());
}

#[test]
fn the_document_gets_its_fixed_ticks_once_with_both_kinds_of_physics() {
    let bytes = compile(
        r#"
import g3d
state elapsed = 0.0
state paused2d = false
on fixedTick(dt) { elapsed += dt }
VStack(spacing: 0) {
    Physics(paused: paused2d) {
        Circle().frame(width: 8, height: 8).body(.dynamic)
    }.frame(width: 96, height: 48)
    Scene3D(shadows: false) { Mesh(.box) }.frame(width: 96, height: 48)
}
"#,
    );
    let mut game = Game::sized(&bytes, Trust::App, 96., 96.);
    for (second, paused) in [(1., false), (2., true), (3., false)] {
        game.set("paused2d", Input::Bool(paused));
        game.run(60);
        near(game.state("elapsed").number(), second, 0.02);
    }
}

#[test]
fn space_throws_a_pebble_in_the_pebble_mill_and_r_starts_over() {
    let bytes = compile(include_str!("../../../../Tests/Fixtures/demos/games/pebblemill.loom"));
    let mut game = Game::sized(&bytes, Trust::App, 640., 600.);
    assert!(game.page.takes_key("space", 0, game.surface, &mut Host).unwrap());
    assert_eq!(game.state("next"), Whole(1));
    for _ in 0..120 {
        game.run(1);
        if game.state("bumps").number() > 0. {
            break;
        }
    }
    assert!(game.state("bumps").number() > 0.);
    game.send("key", &[Input::Text("r")]);
    assert_eq!(game.state("bumps"), Whole(0));
    assert!(game.state("shots").list().is_empty());
}

#[test]
fn particles_move_until_their_scene_is_paused() {
    let bytes = plain(
        r##"state held = false
Scene3D(camera: .ortho(size: 4, position: [0, 0, 10], target: [0, 0, 0]), background: "#000000", paused: held) {
    Particles3D(count: 40, area: 4, velocity: [0, -2, 0], life: 3, size: 0.4, lit: false)
}.frame(width: 200, height: 200)"##,
    );
    let mut game = Game::sized(&bytes, Trust::App, 200., 200.);
    let first = game.scenes.lists()[0].draw.bytes().to_vec();
    assert!(game.moving());
    for step in 1..=4 {
        game.surface.now = f64::from(step) / 30.;
        game.step(&[]);
    }
    assert_ne!(game.scenes.lists()[0].draw.bytes(), first);
    game.set("held", Input::Bool(true));
    game.run(2);
    assert!(!game.moving());
}

#[test]
fn wind_wakes_cloud_shadows_and_a_pause_stops_their_frames() {
    let bytes = plain(
        r#"state gust = 0
state paused = false
Scene3D(camera: .ortho(size: 12, position: [0, 10, 0]), shadows: false, paused: paused,
        fields: [.wind(vector: [2, 0, 1])], gust: gust, cloudShadows: true) {
    Mesh(.plane).size([16, 1, 16])
}"#,
    );
    let mut game = Game::sized(&bytes, Trust::App, 96., 96.);
    assert!(!game.moving());
    game.surface.now = 0.1;
    game.set("gust", Input::Int(1));
    assert!(game.moving());
    game.surface.now = 0.2;
    game.set("paused", Input::Bool(true));
    assert!(!game.moving());
}
