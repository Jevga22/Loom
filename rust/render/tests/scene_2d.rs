#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::Trust,
    page::{Page, Surface},
    session::{Event, Input},
};

struct Host;
impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        panic!()
    }
    fn image(&mut self, _: &str) -> Size {
        panic!()
    }
}

fn compile(source: &str) -> Vec<u8> {
    loom_compiler::compile(
        source,
        &Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        },
    )
    .unwrap()
    .document
    .encoded()
    .unwrap()
}

#[test]
fn tile_edits_invalidate_paths_in_the_map_shown_by_the_page() {
    let source = r##"
import p2d
pixels atlas(palette: ["x": "#0077ee"], size: [1, 1], data: "x")
tilemap corridor(tileset: "atlas", tile: 1, legend: ["#": 0], collision: ["#": .solid], markers: ["@": "spawn"], data: "@..")
state route = []
state spawned = 0
state cameraWidth = 0
on read() {
    route = p2d.path(4, 4, 20, 4)
    spawned = count(p2d.objects("spawn"))
    cameraWidth = p2d.camera().w
}
on paint(gid) { p2d.setTile(12, 4, gid) }
Physics(bounds: false, camera: .fixed(at: [12, 4])) {
    Tilemap("corridor", scale: 8)
}.frame(width: 24, height: 8)
"##;
    let bytes = compile(source);
    let mut surface = Surface {
        viewport: Size {
            width: 24.,
            height: 8.,
        },
        ..Default::default()
    };
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    for gid in [0, 1, 0] {
        surface.now += 1. / 60.;
        page.step(
            &[Event::Handler("paint", &[Input::Int(gid)])],
            &[],
            surface,
            &mut Host,
        )
        .unwrap();
        let s = page
            .step(&[Event::Handler("read", &[])], &[], surface, &mut Host)
            .unwrap();
        let values = s.session.values();
        let slots = s.session.state();
        assert_eq!(values.integer(slots[1]), Some(1));
        assert_eq!(values.double(slots[2]), Some(24.));
        if gid == 1 {
            assert_eq!(slots[0], loom_runtime::model::Value::Null);
        } else {
            let loom_runtime::model::Value::List(route) = slots[0] else {
                panic!()
            };
            let points = values.list(route).unwrap();
            assert_eq!(points.len(), 2);
            for (&point, x) in points.iter().zip([4., 20.]) {
                let loom_runtime::model::Value::List(pair) = point else {
                    panic!()
                };
                let coords = values.list(pair).unwrap();
                assert_eq!(coords.len(), 2);
                assert_eq!(values.double(coords[0]), Some(x));
                assert_eq!(values.double(coords[1]), Some(4.));
            }
        }
    }
}

#[test]
fn unrelated_frames_do_not_step_a_sleeping_scene_and_an_impulse_wakes_it() {
    let bytes = compile(
        r#"
import p2d
state sleeps = 0
on settle() { sleeps += 1 }
on launch() { p2d.push("ball", 0, -200) }
Physics(gravity: [0, 900]) {
    Rect().frame(width: 10, height: 10).body(.dynamic).id("ball")
}.frame(width: 192, height: 160)
"#,
    );
    let mut surface = Surface {
        viewport: Size {
            width: 192.,
            height: 160.,
        },
        ..Default::default()
    };
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let mut at_rest = None;
    for i in 1..=300 {
        surface.now = i as f64 / 60.;
        let reply = page.step(&[], &[], surface, &mut Host).unwrap();
        let (_, _, steps, updates, _, running) =
            reply.display.drawing().unwrap().physics_stats().unwrap();
        if !reply.moves_on {
            assert!(!running);
            assert_eq!(
                reply.session.values().integer(reply.session.state()[0]),
                Some(1)
            );
            assert_eq!(*at_rest.get_or_insert((steps, updates)), (steps, updates));
        }
    }
    let (steps, _) = at_rest.unwrap();
    surface.now += 1. / 60.;
    page.step(&[Event::Handler("launch", &[])], &[], surface, &mut Host)
        .unwrap();
    surface.now += 1. / 60.;
    let reply = page.step(&[], &[], surface, &mut Host).unwrap();
    let (_, _, next, _, _, running) = reply.display.drawing().unwrap().physics_stats().unwrap();
    assert!(running && reply.moves_on);
    assert!((1..=4).contains(&(next - steps)));
}

fn surface(width: f64, height: f64) -> Surface {
    Surface {
        viewport: Size { width, height },
        ..Default::default()
    }
}

fn told(source: &str, plays: &[(f64, &str)]) -> Vec<String> {
    let bytes = compile(&format!("import p2d\nstate told = []\n{source}"));
    let mut s = surface(400., 300.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    page.step(&[], &[], s, &mut Host).unwrap();
    for &(seconds, handler) in plays {
        for _ in 0..(seconds * 60.).round() as usize {
            s.now += 1. / 60.;
            page.step(&[], &[], s, &mut Host).unwrap();
        }
        if !handler.is_empty() {
            page.step(&[Event::Handler(handler, &[])], &[], s, &mut Host).unwrap();
        }
    }
    let reply = page.snapshot().unwrap();
    let values = reply.session.values();
    let loom_runtime::model::Value::List(list) = reply.session.state()[0] else { panic!() };
    let text = |&value: &loom_runtime::model::Value| {
        let loom_runtime::model::Value::String(id) = value else { panic!() };
        values.string(id).unwrap().to_owned()
    };
    values.list(list).unwrap().iter().map(text).collect()
}

#[test]
fn page_chunks_show_normal_and_flipped_tiles_and_clip_the_edge() {
    let mut gids = [0_u32; 34];
    gids[0] = 1;
    gids[33] = 1 | (1 << 30);
    let bytes = compile(&format!(
        r##"
import p2d
pixels bands(palette: ["r": "#ff0000", "b": "#0000ff"], size: [4, 4], data: "rrrr rrrr bbbb bbbb")
tilemap board(tiled: """
{{"width":17,"height":2,"tilewidth":4,"tileheight":4,"orientation":"orthogonal",
 "tilesets":[{{"firstgid":1,"image":"bands","imagewidth":4,"imageheight":4,"tilewidth":4,"tileheight":4,"columns":1,"tilecount":1}}],
 "layers":[{{"type":"tilelayer","name":"ground","width":17,"height":2,"data":{gids:?}}}]}}
""")
Physics(bounds: false) {{ Tilemap("board", collide: false) }}.frame(width: 68, height: 8)
"##
    ));
    let s = surface(72., 8.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let reply = page.step(&[], &[], s, &mut Host).unwrap();
    let scene = reply.display.drawing().unwrap();
    assert_eq!(scene.game_picture_stats(), (2, 2, false));
    let drawing = loom_render::scene_drawing::SceneDrawing::new(
        scene,
        loom_render::Frame {
            x: 0.,
            y: 0.,
            width: 72.,
            height: 8.,
        },
        &(),
        reply.display,
    )
    .unwrap();
    let picture = loom_render::software::paint(
        loom_render::list::Surface {
            width: 72.,
            height: 8.,
            scale: 1.,
            effects: true,
        },
        drawing.list(),
        &drawing.content,
    )
    .unwrap();
    let pixel = |x: usize, y: usize| {
        let i = (y * 72 + x) * 4;
        &picture.bgra()[i..i + 4]
    };
    let red = [0, 0, 255, 255];
    let blue = [255, 0, 0, 255];
    assert_eq!(pixel(1, 0), red);
    assert_eq!(pixel(1, 3), blue);
    assert_eq!(pixel(65, 4), blue);
    assert_eq!(pixel(65, 7), red);
    assert_eq!(pixel(68, 7), [0; 4]);
}

fn board(width: usize, height: usize, options: &str, content: &str) -> Vec<u8> {
    let mut rows = vec!["#".repeat(80); 60];
    if width == 100 {
        for row in &mut rows[..48] {
            *row = ".".repeat(80);
        }
        for row in &mut rows[48..] {
            row.replace_range(..64, &".".repeat(64));
        }
    }
    let rows = rows.join("\n");
    compile(&format!(
        r##"
import p2d
pixels tiles(palette: ["r": "#ff0000"], size: [8,8], data: "rrrrrrrr rrrrrrrr rrrrrrrr rrrrrrrr rrrrrrrr rrrrrrrr rrrrrrrr rrrrrrrr")
tilemap board(tileset: "tiles", tile: 8, legend: ["#": 0], data: """
{rows}
""")
Physics({options}) {{ Tilemap("board") {content} }}.frame(width: {width}, height: {height})
"##
    ))
}

#[test]
fn still_pages_finish_all_twenty_visible_chunks_without_physics_steps() {
    for options in ["paused: true, bounds: false", "bounds: false"] {
        let bytes = board(640, 480, options, "");
        let mut s = surface(640., 480.);
        s.renders_frames = true;
        let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
        let mut drawn = 0;
        for i in 0..=3 {
            s.now = i as f64 / 60.;
            if i != 0 {
                page.step(&[], &[], s, &mut Host).unwrap();
            }
            let reply = page.snapshot().unwrap();
            let scene = reply.display.drawing().unwrap();
            let (count, next, pending) = scene.game_picture_stats();
            assert_eq!(count, 20);
            assert!(next - drawn <= 6, "frame {i} drew {next} after {drawn}");
            assert_eq!(pending, next < 20);
            assert_eq!(scene.physics_stats().unwrap().2, 0);
            if i == 3 {
                assert_eq!(next, 20);
                assert_eq!(scene.pixels.len(), 20);
                assert!(!reply.moves_on);
                assert!(scene.next_wake().is_none());
            }
            drawn = next;
        }
    }
}

#[test]
fn a_paused_camera_can_see_the_last_chunk() {
    let bytes = board(
        100,
        100,
        "paused: true, bounds: false, camera: .fixed(at: [600, 440])",
        "",
    );
    let s = surface(100., 100.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let reply = page.step(&[], &[], s, &mut Host).unwrap();
    let scene = reply.display.drawing().unwrap();
    assert_eq!(scene.physics_stats().unwrap().2, 0);
    assert!(!scene.pixels.is_empty());
    assert!(
        scene
            .pixels
            .iter()
            .any(|p| p.bgra.chunks_exact(4).any(|c| c == [0, 0, 255, 255]))
    );
}

#[test]
fn an_untrusted_camera_does_not_keep_a_new_raster_for_each_step() {
    let rows = (0..64)
        .map(|i| {
            if i % 7 == 0 {
                "#".repeat(256)
            } else {
                ".".repeat(256)
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let bytes = compile(&format!(
        r##"
import p2d
pixels t(palette: ["a": "#ff0000"], size: [8, 8], data: "aaaaaaaa aaaaaaaa aaaaaaaa aaaaaaaa aaaaaaaa aaaaaaaa aaaaaaaa aaaaaaaa")
tilemap big(tileset: "t", tile: 8, legend: ["#": 0], collision: ["#": .solid], data: """
{rows}
""")
on place(x) {{ p2d.place("hero", x, 60) }}
Physics(bounds: false, camera: .follow("hero", smoothing: 0)) {{
    Tilemap("big")
    Rectangle().frame(width: 8, height: 8).offset(x: 4, y: 20).body(.kinematic).id("hero")
}}.frame(width: 200, height: 100)
"##
    ));
    let mut s = surface(320., 160.);
    let mut page = Page::open_bytes(&bytes, Trust::Untrusted, &[], &[], s, &mut Host).unwrap();
    for k in 0..400 {
        s.now += 1. / 60.;
        let reply = page
            .step(
                &[Event::Handler("place", &[Input::Int(5 * k)])],
                &[],
                s,
                &mut Host,
            )
            .unwrap();
        let (count, _, _) = reply.display.drawing().unwrap().game_picture_stats();
        assert!((1..=48).contains(&count), "frame {k} kept {count} pictures");
    }
}

#[test]
fn playing_and_restarting_a_clip_drives_the_page_sprite() {
    let bytes = compile(
        r##"
import p2d
pixels art(palette: ["r": "#ff0000","b": "#0000ff"], size: [2,1], data: "rb")
spritesheet hero(image: "art", frame: 1, clips: [
    "idle": ["frames": [0], "fps": 0],
    "run": ["frames": [1, 0], "fps": 10, "events": ["0": "start"]]
])
state starts = 0
on spriteEvent(name, id, clip) { if name == "start" && id == "hero" && clip == "run" { starts += 1 } }
on play(restart) { p2d.play("hero", "run", restart) }
Physics(bounds: false) {
    Sprite("hero", clip: "idle").id("hero")
}.frame(width: 12, height: 12)
"##,
    );
    let mut s = surface(12., 12.);
    s.app_active = true;
    s.renders_frames = true;
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let red = [0, 0, 255, 255];
    let blue = [255, 0, 0, 255];
    for (now, play, color, starts) in [
        (0., None, red, 0),
        (0.02, Some(false), blue, 1),
        (0.14, None, red, 1),
        (0.15, Some(false), red, 1),
        (0.16, Some(true), blue, 2),
    ] {
        s.now = now;
        if let Some(restart) = play {
            page.step(
                &[Event::Handler("play", &[Input::Bool(restart)])],
                &[],
                s,
                &mut Host,
            )
            .unwrap();
        }
        s.now += 1. / 240.;
        let reply = page.step(&[], &[], s, &mut Host).unwrap();
        let scene = reply.display.drawing().unwrap();
        assert_eq!(&scene.pixels[0].bgra[..4], color, "at {now}");
        assert_eq!(
            reply.session.values().integer(reply.session.state()[0]),
            Some(starts),
            "at {now}"
        );
    }
}

#[test]
fn enlarged_chunks_keep_pixel_boundaries_and_do_not_animate() {
    let bytes = compile(
        r##"
import p2d
pixels tiles(palette: ["r": "#ff0000", "b": "#0000ff"], size: [2, 2], data: "rb br")
tilemap board(tileset: "tiles", tile: 2, legend: ["#": 0], data: "#")
Physics(paused: true, bounds: false) {
    Tilemap("board", scale: 4)
}.frame(width: 100, height: 100)
"##,
    );
    let mut s = surface(100., 100.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    for t in [0., 0.5, 1.] {
        s.now = t;
        let reply = page.step(&[], &[], s, &mut Host).unwrap();
        assert!(!reply.moves_on);
        let scene = reply.display.drawing().unwrap();
        assert!(scene.next_wake().is_none());
        assert_eq!(scene.game_picture_stats(), (1, 1, false));
        let p = &scene.pixels[0];
        assert!(p.width >= 8 && p.height >= 8);
        for y in 0..8 {
            for x in 0..8 {
                let start = 4 * (y * p.width as usize + x);
                let expected = if (x < 4) == (y < 4) {
                    [0, 0, 255, 255]
                } else {
                    [255, 0, 0, 255]
                };
                assert_eq!(&p.bgra[start..start + 4], expected);
            }
        }
    }
}

#[test]
fn tile_turns_and_layer_opacity_reach_the_page_in_order() {
    let gids: Vec<_> = (0..8u32)
        .map(|i| 1 | i.reverse_bits() & 0xe0000000)
        .collect();
    let bytes = compile(&format!(
        r##"
import p2d
pixels four(palette: ["r": "#ff0000", "g": "#00ff00", "b": "#0000ff", "w": "#ffffff"], size: [4, 2], data: "rgw. bw..")
tilemap board(tiled: """
{{"width":8,"height":1,"tilewidth":2,"tileheight":2,"orientation":"orthogonal",
"tilesets":[{{"firstgid":1,"image":"four","imagewidth":4,"imageheight":2,"tilewidth":2,"tileheight":2,"columns":2,"tilecount":2}}],
"layers":[{{"type":"tilelayer","name":"ground","width":8,"height":1,"data":{gids:?}}},{{"type":"tilelayer","name":"over","opacity":0.5,"width":8,"height":1,"data":[2,2,2,2,2,2,2,2]}}]}}
""")
Physics(bounds: false) {{ Tilemap("board").id("map") }}.frame(width: 100, height: 100)
"##
    ));
    let s = surface(100., 100.);
    let page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let reply = page.snapshot().unwrap();
    let picture = &reply.display.drawing().unwrap().pixels[0];
    assert_eq!([picture.width, picture.height], [32, 32]);
    let texel = |x: usize, y: usize| {
        let i = (y * 32 + x) * 4;
        &picture.bgra[i..i + 4]
    };
    let r = [0, 0, 255, 255];
    let g = [0, 255, 0, 255];
    let b = [255, 0, 0, 255];
    let w = [255; 4];
    for (i, [tl, tr, bl, br]) in [
        [r, g, b, w],
        [g, r, w, b],
        [b, w, r, g],
        [w, b, g, r],
        [r, b, g, w],
        [b, r, w, g],
        [g, w, r, b],
        [w, g, b, r],
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(texel(i * 2, 0), tl.map(|v| v.max(128)));
        assert_eq!(texel(i * 2 + 1, 0), tr);
        assert_eq!(texel(i * 2, 1), bl);
        assert_eq!(texel(i * 2 + 1, 1), br);
    }
    assert_eq!(texel(16, 0), [0; 4]);
    assert_eq!(texel(0, 2), [0; 4]);
}

#[test]
fn tiles_collide_report_named_sensors_and_wake_a_sleeping_body_on_edit() {
    let bytes = compile(
        r##"
import p2d
pixels tiles(palette: ["g": "#00ff00", "w": "#ffffff"], size: [4, 2], data: "gwww gggg")
tilemap level(tileset: "tiles", tile: 2, legend: ["#": 0, "^": 1], collision: ["#": .solid], triggers: ["^": "spikes"], markers: ["@": "spawn"], data: """
....................
@...................
.........^..........
########################################
""")
state contacts = 0
state y = 0
state ray = 0
state tile = 0
state markers = 0
state path = []
on sensor(a, b) { if a == "spikes" && b == "box" { contacts += 1 } }
on read() {
    y = p2d.body("box").y
    ray = p2d.raycast(15, 0, 15, 90).y
    tile = p2d.tile(95, 35)
    markers = count(p2d.objects("spawn"))
    path = p2d.path(5, 5, 150, 25)
}
on dig(x) { p2d.setTile(x, 35, 0) }
VStack {
    Physics(gravity: [0, 600], bounds: false) {
        Tilemap("level", scale: 5).id("map")
        Rect().frame(width: 8, height: 8).offset(x: 91, y: 0).body(.dynamic).id("box")
    }.frame(width: 200, height: 100)
}
"##,
    );
    let mut s = surface(200., 100.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    for i in 1..=90 {
        s.now = f64::from(i) / 60.;
        page.step(&[], &[], s, &mut Host).unwrap();
    }
    let reply = page
        .step(&[Event::Handler("read", &[])], &[], s, &mut Host)
        .unwrap();
    let v = reply.session.values();
    let slots = reply.session.state();
    assert_eq!(v.integer(slots[0]), Some(1));
    assert!((v.double(slots[1]).unwrap() - 26.).abs() <= 0.6);
    assert!((v.double(slots[2]).unwrap() - 30.).abs() <= 0.5);
    assert_eq!(v.integer(slots[3]), Some(1));
    assert_eq!(v.integer(slots[4]), Some(1));
    assert!(matches!(slots[5], loom_runtime::model::Value::List(_)));
    assert!(!reply.moves_on);
    let (_, mut draws, _) = reply.display.drawing().unwrap().game_picture_stats();
    for x in [85, 95, 105] {
        let reply = page
            .step(
                &[Event::Handler("dig", &[Input::Int(x)])],
                &[],
                s,
                &mut Host,
            )
            .unwrap();
        let (_, next, _) = reply.display.drawing().unwrap().game_picture_stats();
        assert_eq!(next, draws + 1);
        draws = next;
    }
    for _ in 0..30 {
        s.now += 1. / 60.;
        page.step(&[], &[], s, &mut Host).unwrap();
    }
    let reply = page
        .step(&[Event::Handler("read", &[])], &[], s, &mut Host)
        .unwrap();
    let v = reply.session.values();
    let slots = reply.session.state();
    assert_eq!(v.integer(slots[3]), Some(0));
    assert!(v.double(slots[1]).unwrap() > 60.);
}

#[test]
fn maps_release_their_bodies_and_picture_when_removed_or_replaced() {
    let bytes = compile(
        r##"
pixels t(palette: ["r": "#ff0000"], size: [1, 1], data: "r")
tilemap board(tileset: "t", tile: 1, legend: ["#": 0], collision: ["#": .solid], data: "#")
state on = true
state shown = true
on toggleMap() { shown = !shown }
on toggleWorld() { on = !on }
VStack {
    if on { Physics(bounds: false) { if shown { Tilemap("board").id("map") } }.frame(width: 100, height: 100) }
    Physics(bounds: false) { Rect().frame(width: 1, height: 1) }.frame(width: 1, height: 1)
}
"##,
    );
    let s = surface(100., 100.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let mut draws = 0;
    for name in ["toggleMap", "toggleWorld"] {
        let reply = page.step(&[], &[], s, &mut Host).unwrap();
        let scene = reply.display.drawing().unwrap();
        assert!(scene.physics_stats().unwrap().1 > 0);
        assert!(scene.game_picture_stats().1 > draws);
        draws = scene.game_picture_stats().1;
        let reply = page
            .step(&[Event::Handler(name, &[])], &[], s, &mut Host)
            .unwrap();
        let scene = reply.display.drawing().unwrap();
        let stats = scene.physics_stats().unwrap();
        assert_eq!(stats.0, if name == "toggleMap" { 2 } else { 1 });
        assert_eq!(stats.1, 0);
        assert_eq!(scene.game_picture_stats().0, 0);
        page.step(&[Event::Handler(name, &[])], &[], s, &mut Host)
            .unwrap();
    }
    let reply = page.step(&[], &[], s, &mut Host).unwrap();
    let scene = reply.display.drawing().unwrap();
    assert!(scene.physics_stats().unwrap().1 > 0);
    assert!(scene.game_picture_stats().1 > draws);
}

#[test]
fn a_tile_body_stops_a_falling_box_and_names_its_trigger() {
    let bytes = compile(
        r##"
import p2d
pixels art(palette: ["r": "#ff0000", "b": "#0000ff"], size: [2, 1], data: "rb")
tilemap board(tiled: """
{"width":16,"height":16,"tilewidth":8,"tileheight":16,"orientation":"orthogonal",
"tilesets":[{"firstgid":1,"image":"art","imagewidth":16,"imageheight":16,"tilewidth":8,"tileheight":16,"columns":2,"tilecount":2,
 "tiles":[{"id":0,"type":"solid"},{"id":1,"properties":[{"name":"trigger","type":"string","value":"door"}]}]}],
"layers":[{"type":"tilelayer","name":"floor","width":16,"height":3,"data":[
2,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1]}]}
""")
state door = ""
state y = 0
on sensor(a, b) { door = a }
on read() { y = p2d.body("box").y }
Physics(gravity: [0, 100], scale: 10, hz: 60, bounds: false) {
    Tilemap("board").offset(x: 0, y: 100)
    Rect().frame(width: 10, height: 10).offset(x: 55, y: 105).body(.dynamic).id("box")
    Rect().frame(width: 1, height: 1).offset(x: 4, y: 105).body(.dynamic).id("key")
}.frame(width: 128, height: 356)
"##,
    );
    let mut s = surface(128., 356.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    for i in 1..=240 {
        s.now = f64::from(i) / 60.;
        page.step(&[], &[], s, &mut Host).unwrap();
    }
    let reply = page
        .step(&[Event::Handler("read", &[])], &[], s, &mut Host)
        .unwrap();
    let v = reply.session.values();
    let slots = reply.session.state();
    let loom_runtime::model::Value::String(door) = slots[0] else {
        panic!()
    };
    assert_eq!(v.string(door).unwrap(), "door");
    assert!((v.double(slots[1]).unwrap() / 10. - 12.7).abs() <= 0.05);
}

#[test]
fn the_camera_follows_the_body_through_its_dead_zone_then_stops_after_shake() {
    let bytes = compile(
        r#"
import p2d
state x = 0
state y = 0
on placeHero(at) { p2d.place("hero", at, 150, 0) }
on shakeIt() { p2d.cameraShake(1) }
on read() { x = p2d.camera().x; y = p2d.camera().y }
Physics(gravity: [0, 0], bounds: false, world: [1000, 200], camera: .follow("hero", smoothing: 0, deadZone: [20, 20])) {
    Rectangle().frame(width: 10, height: 10).offset(x: 45, y: 45).body(.kinematic).id("hero")
    Rectangle().frame(width: 10, height: 10).offset(x: 595, y: 45).body(.static).id("far")
}.frame(width: 200, height: 100)
"#,
    );
    let mut s = surface(200., 100.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let mut run = |events: &[Event<'_>], frames: usize| {
        page.step(events, &[], s, &mut Host).unwrap();
        for _ in 0..frames {
            s.now += 1. / 60.;
            page.step(&[], &[], s, &mut Host).unwrap();
        }
        let reply = page
            .step(&[Event::Handler("read", &[])], &[], s, &mut Host)
            .unwrap();
        let v = reply.session.values();
        let slots = reply.session.state();
        (
            [v.double(slots[0]).unwrap(), v.double(slots[1]).unwrap()],
            reply.moves_on,
        )
    };
    assert_eq!(run(&[], 2).0, [0., 0.]);
    assert_eq!(
        run(&[Event::Handler("placeHero", &[Input::Int(600)])], 3).0,
        [490., 90.]
    );
    assert_eq!(
        run(&[Event::Handler("placeHero", &[Input::Int(990)])], 3).0,
        [800., 90.]
    );
    let (offset, active) = run(&[Event::Handler("shakeIt", &[])], 3);
    assert_ne!(offset, [800., 90.]);
    assert!(active);
    assert_eq!(run(&[], 180), ([800., 90.], false));
}

#[test]
fn a_world_wider_than_its_container_has_its_walls_at_its_own_edges() {
    let place = |world: &str| {
        let bytes = compile(&format!(
            r#"
import p2d
state at = []
on read() {{ let runner = p2d.body("runner"); let box = p2d.body("box"); at = [runner.x, runner.y, box.x, box.y] }}
Physics(gravity: [0, 900]{world}) {{
    Rectangle().frame(width: 20, height: 20).offset(x: 180, y: 40).body(.dynamic, velocity: [1500, 0], friction: 0).id("runner")
    Rectangle().frame(width: 20, height: 20).offset(x: 80, y: 40).body(.dynamic).id("box")
}}.frame(width: 400, height: 600)
"#
        ));
        let mut s = surface(400., 600.);
        let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
        for _ in 0..240 {
            s.now += 1. / 60.;
            page.step(&[], &[], s, &mut Host).unwrap();
        }
        let reply = page.step(&[Event::Handler("read", &[])], &[], s, &mut Host).unwrap();
        let loom_runtime::model::Value::List(list) = reply.session.state()[0] else { panic!() };
        let v = reply.session.values();
        v.list(list).unwrap().iter().map(|&x| v.double(x).unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(place(""), [262.7, 590., 90., 590.]);
    assert_eq!(place(", world: [1000, 200]"), [914.1, 190., 90., 190.]);
    assert_eq!(place(", world: [1000, 200], camera: .follow(\"box\")"), [914.1, 190., 90., 190.]);
}

#[test]
fn a_replacement_at_the_body_limit_gets_the_vacated_slot_on_the_next_draw() {
    let bytes = compile(
        r#"
state items = [1]
on replace() { items = [2] }
Physics(maxBodies: 1) {
    for i in items key i { Rect().frame(width: 20, height: 20).body(.dynamic).id("item\(i)") }
}.frame(width: 300, height: 200)
"#,
    );
    let s = surface(300., 200.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let old = page.step(&[], &[], s, &mut Host).unwrap();
    assert_eq!(old.display.drawing().unwrap().physics_stats().unwrap().1, 2);
    let replaced = page
        .step(&[Event::Handler("replace", &[])], &[], s, &mut Host)
        .unwrap();
    assert!(
        replaced
            .session
            .scene_call("p2d.body", &[Input::Text("item1")], false, |_, body| body
                == loom_runtime::model::Value::Null)
            .unwrap()
    );
    let reply = page.step(&[], &[], s, &mut Host).unwrap();
    assert_eq!(
        reply.display.drawing().unwrap().physics_stats().unwrap().1,
        2
    );
    assert!(
        reply
            .session
            .scene_call(
                "p2d.body",
                &[Input::Text("item2")],
                false,
                |_, body| matches!(body, loom_runtime::model::Value::Record(_))
            )
            .unwrap()
    );
}

#[test]
fn a_joint_that_breaks_tells_the_page_once_and_a_strong_one_is_silent() {
    let source = r#"
on physicsBreak(id, kind, amount) { told = told + ["\(id) \(kind) \(round(amount * 100000))"] }
Physics {
    Circle().frame(width: 20, height: 20).offset(x: 250, y: 100).body(.dynamic).joint(kind: .distance, anchor: [260, 60], breakImpulse: 100000).id("strong")
    Circle().frame(width: 20, height: 20).offset(x: 350, y: 100).body(.dynamic).joint(kind: .distance, anchor: [360, 60], breakImpulse: 0.0001).id("weak")
}.frame(width: 400, height: 300)
"#;
    assert_eq!(told(source, &[(2., "")]), ["weak joint 785"]);
}

#[test]
fn a_cloth_that_tears_tells_the_page_how_many_edges_broke() {
    let source = |tear: &str| {
        format!(r#"
on pull() {{ p2d.velocity("sail", 0, 4000) }}
on physicsBreak(id, kind, amount) {{ told = told + ["\(id) \(kind) \(amount)"] }}
Physics(gravity: [0, 0], bounds: false) {{
    Rect().frame(width: 60, height: 60).offset(x: 100, y: 20).body(.cloth, pinned: true{tear}).id("sail")
}}.frame(width: 400, height: 300)
"#)
    };
    assert_eq!(told(&source(", tear: 1.2"), &[(0.1, "pull"), (1., "")]), ["sail edge 6"]);
    assert!(told(&source(""), &[(0.1, "pull"), (1., "")]).is_empty());
}

#[test]
fn changing_the_step_rate_and_pausing_preserves_the_page_clock_and_body() {
    let bytes = compile(
        r#"
import p2d
state rate = 120
state scale = 1
state paused = false
on tune(hz, speed, stop) { rate = hz; scale = speed; paused = stop }
on launch() { p2d.velocity("ball", 50, 0) }
Physics(gravity: [0, 0], bounds: false, hz: rate, timeScale: scale, paused: paused) {
    Rect().frame(width: 10, height: 10).body(.dynamic).id("ball")
}.frame(width: 300, height: 200)
"#,
    );
    let mut s = surface(300., 200.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    page.step(&[], &[], s, &mut Host).unwrap();
    page.step(&[Event::Handler("launch", &[])], &[], s, &mut Host)
        .unwrap();
    for (hz, speed, stop, frames, steps, elapsed) in [
        (120., 1., false, 60, 120, 1.),
        (60., 1., false, 30, 150, 1.5),
        (120., 1., true, 30, 150, 1.5),
        (120., 0.5, false, 60, 210, 2.),
        (120., 0., false, 30, 210, 2.),
    ] {
        let settings = [Input::Double(hz), Input::Double(speed), Input::Bool(stop)];
        page.step(&[Event::Handler("tune", &settings)], &[], s, &mut Host)
            .unwrap();
        for _ in 0..frames {
            s.now += 1. / 60.;
            page.step(&[], &[], s, &mut Host).unwrap();
        }
        let r = page.step(&[], &[], s, &mut Host).unwrap();
        assert_eq!(
            r.display.drawing().unwrap().physics_stats().unwrap().2,
            steps
        );
        assert_eq!(
            r.session
                .scene_call("p2d.time", &[], false, |v, t| v.double(t))
                .unwrap(),
            Some(elapsed)
        );
        assert!(
            r.session
                .scene_call("p2d.body", &[Input::Text("ball")], false, |v, b| {
                    let loom_runtime::model::Value::Record(id) = b else {
                        return false;
                    };
                    v.record(id).is_ok_and(|(keys, values)| {
                        keys.iter().zip(values).any(|(k, n)| {
                            v.string(*k).ok() == Some("vx") && v.double(*n) == Some(50.)
                        })
                    })
                })
                .unwrap()
        );
    }
}

#[test]
fn a_stopped_sprite_needs_no_tick_and_the_clip_uses_half_the_atlas() {
    let bytes = compile(
        r##"
import p2d
pixels art(palette: ["r": "#e53935", "b": "#1e88e5"], size: [2,1], data: "rb")
spritesheet hero(image: "art", frame: 1, clips: [
    "run": ["frames": [0, 1], "fps": 10],
    "jump": ["frames": [1]]
])
state rate = 0
on speed(n) { rate = n }
on jump() { p2d.play("hero", "jump") }
Physics(bounds: false) {
    Sprite("hero", clip: "run", speed: rate).id("hero")
}.frame(width: 100, height: 100)
"##,
    );
    let mut s = surface(100., 100.);
    s.app_active = true;
    s.renders_frames = true;
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let red = [0x35, 0x39, 0xe5, 255];
    let blue = [0xe5, 0x88, 0x1e, 255];
    let mut check = |now, events: &[Event<'_>], moving, color| {
        s.now = now;
        let r = page.step(events, &[], s, &mut Host).unwrap();
        let scene = r.display.drawing().unwrap();
        assert_eq!(scene.next_wake().is_some(), moving, "at {now}");
        assert_eq!(scene.pixels.len(), 1);
        let picture = &scene.pixels[0];
        assert_eq!((picture.width, picture.height), (1, 1));
        assert_eq!(&picture.bgra[..], color, "at {now}");
    };
    check(0., &[], false, red);
    check(0.11, &[], false, red);
    check(
        0.11,
        &[Event::Handler("speed", &[Input::Int(1)])],
        true,
        red,
    );
    check(0.22, &[], true, blue);
    check(
        0.22,
        &[Event::Handler("speed", &[Input::Int(0)])],
        false,
        blue,
    );
    check(0.33, &[Event::Handler("jump", &[])], false, blue);
}

#[test]
fn soft_bodies_tell_the_page_when_they_fall_asleep_and_wake() {
    let source = r#"
on physicsSleep(id) { told = told + ["\(id) sleeps"] }
on physicsWake(id) { told = told + ["\(id) wakes"] }
on lift() { p2d.place("soft", 200, 100) }
on stir() { p2d.wake() }
Physics(gravity: [0, 900]) {
    Circle().frame(width: 60, height: 60).offset(x: 20, y: 20).body(.soft).id("soft")
}.frame(width: 400, height: 300)
"#;
    let whole = ["soft sleeps", "soft wakes", "soft sleeps", "soft wakes", "soft sleeps"];
    assert_eq!(told(source, &[(12., "")]), whole[..1]);
    assert_eq!(told(source, &[(12., "lift"), (0.1, "lift"), (0.1, "")]), whole[..2]);
    assert_eq!(told(source, &[(12., "lift"), (12., "stir"), (12., "")]), whole);
}

#[test]
fn a_kinematic_body_tells_the_page_when_a_glide_wakes_it() {
    let source = r#"
on physicsSleep(id) { told = told + ["\(id) sleeps"] }
on physicsWake(id) { told = told + ["\(id) wakes"] }
on arrive(id) { told = told + ["\(id) arrives"] }
on lift() { p2d.glide("lift", 300, 200, 0.5) }
Physics(gravity: [0, 0]) {
    Rect().frame(width: 40, height: 40).offset(x: 80, y: 80).body(.kinematic).id("lift")
    Rect().frame(width: 40, height: 40).offset(x: 180, y: 80).body(.static).id("wall")
}.frame(width: 400, height: 300)
"#;
    assert_eq!(told(source, &[(1., "lift"), (2., "")]), ["lift sleeps", "lift wakes", "lift arrives", "lift sleeps"]);
}

#[test]
fn controller_queries_see_velocity_changes_without_waiting_for_another_draw() {
    let bytes = compile(
        r#"
import p2d
state runners = range(3)
on remove() { runners = [0, 2] }
on add() { runners = [0, 2, 1] }
Physics(gravity: [0, 0], bounds: false) {
    for i in runners key i {
        Rect().frame(width: 8, height: 8).offset(x: 20 + i * 24, y: 20)
            .body(.platformer, keys: false).id("runner-\(i)")
    }
}.frame(width: 200, height: 100)
"#,
    );
    let s = surface(200., 100.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    page.step(&[], &[], s, &mut Host).unwrap();
    for (change, id, speed, expected) in [
        ("remove", "runner-2", 42., [Some(0.), None, Some(42.)]),
        ("add", "runner-1", -30., [Some(0.), Some(-30.), Some(42.)]),
    ] {
        let r = page
            .step(&[Event::Handler(change, &[])], &[], s, &mut Host)
            .unwrap();
        r.session
            .scene_call(
                "p2d.velocity",
                &[Input::Text(id), Input::Double(speed), Input::Int(0)],
                true,
                |_, _| (),
            )
            .unwrap();
        for (runner, vx) in ["runner-0", "runner-1", "runner-2"]
            .into_iter()
            .zip(expected)
        {
            let read = r
                .session
                .scene_call(
                    "p2d.controller",
                    &[Input::Text(runner)],
                    false,
                    |v, body| {
                        let loom_runtime::model::Value::Record(id) = body else {
                            return None;
                        };
                        let (names, values) = v.record(id).unwrap();
                        let i = names
                            .iter()
                            .position(|&name| v.string(name).unwrap() == "vx")
                            .unwrap();
                        v.double(values[i])
                    },
                )
                .unwrap();
            assert_eq!(read, vx, "{runner} after {change}");
        }
    }
}

#[test]
fn an_explicit_clip_draws_exactly_the_second_half_of_the_sprite_sheet() {
    let bytes = compile(
        r##"
import p2d
pixels art(palette: ["r": "#e53935", "b": "#1e88e5"], size: [16, 8], data: """
rrrrrrrr bbbbbbbb
rrrrrrrr bbbbbbbb
rrrrrrrr bbbbbbbb
rrrrrrrr bbbbbbbb
rrrrrrrr bbbbbbbb
rrrrrrrr bbbbbbbb
rrrrrrrr bbbbbbbb
rrrrrrrr bbbbbbbb
""")
spritesheet hero(image: "art", frame: 8, clips: [
    "idle": ["frames": [0]],
    "jump": ["frames": [1]]
])
state ended = ""
on spriteEnd(id, clip) { ended = clip }
Physics(bounds: false) {
    Sprite("hero", clip: "jump").id("s")
}.frame(width: 100, height: 100)
"##,
    );
    let mut s = surface(100., 100.);
    s.app_active = true;
    s.renders_frames = true;
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let r = page.step(&[], &[], s, &mut Host).unwrap();
    let scene = r.display.drawing().unwrap();
    assert_eq!(scene.pixels.len(), 1);
    let pic = &scene.pixels[0];
    assert_eq!((pic.width, pic.height), (8, 8));
    assert_eq!(&pic.bgra[..], &[0xe5, 0x88, 0x1e, 255].repeat(64));
}

#[test]
fn a_static_sprite_delivers_its_first_frame_event_then_sleeps() {
    let bytes = compile(
        r##"
import p2d
pixels art(palette: ["r": "#ff0000", "b": "#0000ff"], size: [2,1], data: "rb")
spritesheet hero(image: "art", frame: 1, clips: [
    "idle": ["frames": [0]],
    "jump": ["frames": [1], "fps": 0, "events": ["0": "air"]]
])
state count = 0
on spriteEvent(name, id, clip) { if name == "air" && id == "s" && clip == "jump" { count += 1 } }
Physics(bounds: false) {
    Sprite("hero", clip: "jump").id("s")
}.frame(width: 100, height: 100)
"##,
    );
    let mut s = surface(100., 100.);
    s.app_active = true;
    s.renders_frames = true;
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    for i in 0..3 {
        s.now = i as f64 / 60.;
        let r = page.step(&[], &[], s, &mut Host).unwrap();
        assert_eq!(r.display.drawing().unwrap().next_wake().is_some(), i == 0);
        assert_eq!(
            r.session.values().integer(r.session.state()[0]),
            Some(i.min(1))
        );
    }
}

fn budget() -> loom_runtime::display::physics_plans::Budget {
    loom_runtime::display::physics_plans::Budget {
        bodies: 300,
        joints: 100,
        particles: 300,
        containers: 4,
        seconds: 2.,
        fps: 60.,
        milliseconds: 4.,
        slow_frames: 8,
        steps: 4,
        hz: 120.,
        moving: 64,
        fixed: 256,
        game_fps: 60.,
        game_hz: 60.,
        game_steps: 2,
        cpu: 40.,
        over_seconds: 3,
        idle: 60.,
        sprites: 64,
        pixels: 256 * 256,
        frames: 64,
        games: false,
    }
}

fn input(actions: u64) -> loom_runtime::display::physics_plans::BudgetInput {
    loom_runtime::display::physics_plans::BudgetInput { actions, focused: true, visible: true }
}

#[test]
fn a_limited_surface_grants_a_new_run_only_after_direct_input() {
    let bytes = compile(r#"
import p2d
state shown = true
on launch() { p2d.push("ball", 0, -900) }
on hide() { shown = false }
on show() { shown = true }
if shown {
    Physics(gravity: [0, 300], hz: 240, substeps: 8, bounds: false) {
        Rect().frame(width: 10, height: 10).body(.dynamic).id("ball")
    }.frame(width: 192, height: 160)
}
"#);
    let mut surface = surface(192., 160.);
    surface.app_active = true;
    surface.renders_frames = true;
    let mut page = Page::open_bytes(&bytes, Trust::User, &[], &[], surface, &mut Host).unwrap();
    page.set_physics_budget(Some(budget()), input(0));
    page.step(&[], &[], surface, &mut Host).unwrap();
    for i in 1..=70 {
        surface.now = i as f64 / 30.;
        let s = page.step(&[], &[], surface, &mut Host).unwrap();
        let scene = s.display.drawing().unwrap();
        let stats = scene.physics_run(false).unwrap();
        assert_eq!(stats.runs, 1);
        assert!(stats.steps <= 240 && stats.seconds <= 2.04);
        if i == 30 { assert!(scene.physics_stats().unwrap().5); }
        if i >= 61 { assert!(!scene.physics_stats().unwrap().5); }
    }
    let stopped = page.snapshot().unwrap().display.drawing().unwrap().physics_stats().unwrap().2;
    assert_eq!(stopped, 240);
    for handler in ["launch", "hide", "show", "launch"] {
        surface.now += 1. / 30.;
        let s = page.step(&[Event::Handler(handler, &[])], &[], surface, &mut Host).unwrap();
        let scene = s.display.drawing().unwrap();
        assert!(!scene.physics_stats().unwrap().5);
        assert_eq!(scene.physics_run(false).unwrap().runs, 1);
    }
    page.set_physics_budget(Some(budget()), input(1));
    surface.now += 1. / 30.;
    let s = page.step(&[Event::Handler("launch", &[])], &[], surface, &mut Host).unwrap();
    let scene = s.display.drawing().unwrap();
    assert!(scene.physics_stats().unwrap().5);
    assert_eq!(scene.physics_run(false).unwrap().runs, 2);
}

#[test]
fn a_limited_surface_shares_room_across_worlds_and_caps_particles() {
    let bytes = compile(r#"
import p2d
on blast() { p2d.burst(40, 70, 5000) }
VStack {
    Physics(bounds: false) {
        Rect().frame(width: 10, height: 10).body(.dynamic).id("a")
        Rect().frame(width: 10, height: 10).body(.dynamic).id("b")
    }.frame(width: 192, height: 80)
    Physics(bounds: false) {
        Rect().frame(width: 10, height: 10).body(.dynamic).id("c")
        Rect().frame(width: 10, height: 10).body(.dynamic).id("d")
    }.frame(width: 192, height: 80)
}
"#);
    let mut surface = surface(192., 160.);
    surface.app_active = true;
    surface.renders_frames = true;
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut Host).unwrap();
    let mut limits = budget();
    limits.bodies = 3;
    limits.particles = 7;
    page.set_physics_budget(Some(limits), input(0));
    page.step(&[], &[], surface, &mut Host).unwrap();
    surface.now = 1. / 60.;
    let reply = page.step(&[Event::Handler("blast", &[])], &[], surface, &mut Host).unwrap();
    let scene = reply.display.drawing().unwrap();
    let (worlds, first, _, _, _, _) = scene.physics_stats().unwrap();
    assert_eq!((worlds, first), (2, 2));
    let stats = scene.physics_usage().unwrap();
    assert_eq!(stats.bodies, 3);
    assert_eq!(stats.particles, 7);
}

#[test]
fn changing_the_world_height_moves_the_floor_under_a_resting_body() {
    let bytes = compile(
        r#"
import p2d
state height = 200
state y = 0
on read() { y = p2d.body("box").y }
Physics(gravity: [0, 900], world: [400, height]) {
    Rectangle().frame(width: 20, height: 20).offset(x: 80, y: 40).body(.dynamic).id("box")
}.frame(width: 400, height: 600)
"#,
    );
    let mut s = surface(400., 600.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let mut read = |change: &[Event<'_>], frames: usize| {
        page.step(change, &[], s, &mut Host).unwrap();
        for _ in 0..frames {
            s.now += 1. / 60.;
            page.step(&[], &[], s, &mut Host).unwrap();
        }
        let reply = page.step(&[Event::Handler("read", &[])], &[], s, &mut Host).unwrap();
        reply.session.values().double(reply.session.state()[1]).unwrap()
    };
    assert_eq!(read(&[], 120), 190.);
    assert_eq!(read(&[Event::Set(loom_runtime::model::SlotId(0), Input::Int(300))], 0), 190.);
    assert_eq!(read(&[], 120), 290.);
}

#[test]
fn settings_and_the_size_change_while_the_bodies_go_on() {
    let bytes = compile(
        r#"
import p2d
state at = []
state down = 900
state wide = 200
state walls = true
state fine = 4
on read() { let runner = p2d.body("runner"); let box = p2d.body("box"); at = [runner.x, runner.y, box.x, box.y] }
VStack(alignment: .leading) {
    Physics(gravity: [0, down], bounds: walls, substeps: fine) {
        Rectangle().frame(width: 20, height: 20).offset(x: 180, y: 40).body(.dynamic, velocity: [1500, 0], friction: 0).id("runner")
        Rectangle().frame(width: 20, height: 20).offset(x: 80, y: 40).body(.dynamic).id("box")
    }.frame(width: wide, height: 200)
}.frame(width: 400, height: 300, alignment: .topLeading)
"#,
    );
    let mut s = surface(400., 300.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let mut run = |change: &[Event<'_>], frames: usize| {
        page.step(change, &[], s, &mut Host).unwrap();
        for _ in 0..frames {
            s.now += 1. / 60.;
            page.step(&[], &[], s, &mut Host).unwrap();
        }
        let reply = page.step(&[Event::Handler("read", &[])], &[], s, &mut Host).unwrap();
        let loom_runtime::model::Value::List(list) = reply.session.state()[0] else { panic!() };
        let v = reply.session.values();
        v.list(list).unwrap().iter().map(|&x| v.double(x).unwrap()).collect::<Vec<_>>()
    };
    let set = |slot, value| [Event::Set(loom_runtime::model::SlotId(slot), value)];
    assert_eq!(run(&[], 120), [176.4, 190., 90., 190.]);
    assert_eq!(run(&set(2, Input::Int(300)), 30), [172.9, 190., 90., 190.]);
    assert_eq!(run(&set(4, Input::Int(8)), 30), [169.5, 190., 90., 190.]);
    assert_eq!(run(&set(1, Input::Int(-300)), 30), [166.1, 152.4, 90., 152.4]);
    assert_eq!(run(&set(3, Input::Bool(false)), 60), [159.2, -147.7, 90., -147.7]);
}

#[test]
fn focused_game_caps_moving_and_static_bodies_and_refuses_background_steps() {
    let bytes = compile(r#"
state n = range(5)
Physics(gravity: [0, 10], hz: 240, bounds: false, continuous: true) {
    for i in n key i {
        Rect().frame(width: 5, height: 5).offset(x: i * 10, y: 0).body(.dynamic)
        Rect().frame(width: 5, height: 5).offset(x: i * 10, y: 100).body(.static)
    }
}.frame(width: 192, height: 160)
"#);
    let mut surface = surface(192., 160.);
    surface.app_active = true;
    surface.renders_frames = true;
    let mut page = Page::open_bytes(&bytes, Trust::User, &[], &[], surface, &mut Host).unwrap();
    let mut limits = budget();
    limits.games = true;
    limits.moving = 2;
    limits.fixed = 3;
    page.set_physics_budget(Some(limits), input(0));
    page.step(&[], &[], surface, &mut Host).unwrap();
    surface.now = 0.1;
    let reply = page.step(&[], &[], surface, &mut Host).unwrap();
    let scene = reply.display.drawing().unwrap();
    let used = scene.physics_usage().unwrap();
    assert_eq!((used.bodies, used.moving), (5, 2));
    let steps = scene.physics_stats().unwrap().2;
    assert_eq!(steps, 2);
    let mut background = input(0);
    background.focused = false;
    page.set_physics_budget(Some(limits), background);
    surface.now = 0.2;
    let reply = page.step(&[], &[], surface, &mut Host).unwrap();
    let scene = reply.display.drawing().unwrap();
    assert_eq!(scene.physics_stats().unwrap().2, steps);
    assert!(!scene.physics_stats().unwrap().5);
    page.set_physics_budget(Some(limits), input(0));
    surface.now = 0.3;
    let reply = page.step(&[], &[], surface, &mut Host).unwrap();
    let scene = reply.display.drawing().unwrap();
    assert_eq!(scene.physics_stats().unwrap().2, steps + 2);
    assert_eq!(scene.physics_run(true).unwrap().runs, 1);
}

#[test]
fn a_game_opened_in_the_background_runs_only_while_focused_and_visible() {
    let bytes = compile(r#"
Physics(continuous: true, gravity: [0, 0], bounds: true) {
    Circle().frame(width: 20, height: 20).offset(x: 40, y: 40).body(.dynamic, velocity: [60, 0]).id("ball")
}.frame(width: 320, height: 480)
"#);
    let mut s = surface(320., 480.);
    s.app_active = true;
    s.renders_frames = true;
    let mut page = Page::open_bytes(&bytes, Trust::User, &[], &[], s, &mut Host).unwrap();
    let mut limits = budget();
    limits.games = true;
    let mut state = input(0);
    let mut steps = 0;
    for (focused, visible) in [(false, true), (true, true), (false, true), (true, true), (false, true), (true, false), (true, true)] {
        state.focused = focused;
        state.visible = visible;
        page.set_physics_budget(Some(limits), state);
        for _ in 0..12 {
            s.now += 1. / 60.;
            page.step(&[], &[], s, &mut Host).unwrap();
        }
        let snapshot = page.snapshot().unwrap();
        let scene = snapshot.display.drawing().unwrap();
        let (_, _, next, _, _, running) = scene.physics_stats().unwrap();
        assert_eq!(running, focused && visible);
        assert_eq!(next > steps, focused && visible);
        steps = next;
    }
}

#[test]
fn a_scene_that_waits_for_a_place_starts_when_another_one_goes_away() {
    let bytes = compile(
        r#"
state first = true
VStack {
    if first { Physics { Rect().frame(width: 20, height: 20).body(.dynamic).id("old") }.frame(width: 90, height: 90) }
    else { Physics { Rect().frame(width: 20, height: 20).body(.dynamic).id("next") }.frame(width: 90, height: 90) }
    Physics { Rect().frame(width: 20, height: 20).body(.static).id("floor") }.frame(width: 90, height: 90)
}
"#,
    );
    let mut s = surface(400., 600.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let limits = loom_runtime::display::physics_plans::Budget { containers: 2, ..budget() };
    page.set_physics_budget(Some(limits), input(1));
    page.step(&[], &[], s, &mut Host).unwrap();
    let worlds = |page: &mut Page<'_>| page.snapshot().unwrap().display.drawing().unwrap().physics_stats().unwrap().0;
    assert_eq!(worlds(&mut page), 2);
    let swap = [Event::Set(loom_runtime::model::SlotId(0), Input::Bool(false))];
    let moves = page.step(&swap, &[], s, &mut Host).unwrap().moves_on;
    for _ in 0..30 {
        s.now += 1. / 60.;
        page.step(&[], &[], s, &mut Host).unwrap();
    }
    assert_eq!(worlds(&mut page), 2);
    let found = page
        .snapshot()
        .unwrap()
        .session
        .scene_call("p2d.body", &[Input::Text("next")], false, |_, body| {
            matches!(body, loom_runtime::model::Value::Record(_))
        })
        .unwrap();
    assert!(found && moves);
}

#[test]
fn plugin_sprites_are_limited_to_embedded_art_and_maps_are_disabled() {
    let bytes = compile(r##"
import p2d
pixels art(palette: ["r": "#e53935", "b": "#1e88e5"], size: [2,1], data: "rb")
spritesheet hero(image: "art", frame: 1, clips: ["run": ["frames": [0, 1], "fps": 10]])
spritesheet named(image: "hero.png", frame: 16, columns: 4, clips: ["idle": ["frames": [0]]])
tilemap path(tileset: "art", tile: 1, legend: ["#": 0], collision: ["#": .solid], data: "#")
state n = range(100)
state result = 1
on read() { result = p2d.tile(4, 4) }
Physics(continuous: true, bounds: false) {
    Tilemap("path", scale: 8)
    Sprite("named").frame(width: 16, height: 16)
    for i in n key i { Sprite("hero", clip: "run").frame(width: 4, height: 4).offset(x: (i % 20) * 5, y: (i / 20) * 5) }
}.frame(width: 400, height: 400)
"##);
    let mut s = surface(400., 400.);
    s.app_active = true;
    s.renders_frames = true;
    let mut page = Page::open_bytes(&bytes, Trust::User, &[], &[], s, &mut Host).unwrap();
    let mut limits = budget();
    limits.games = true;
    for (pixels, frames, count) in [(2, 2, 64), (1, 2, 0), (2, 1, 0), (2, 2, 64)] {
        limits.pixels = pixels;
        limits.frames = frames;
        page.set_physics_budget(Some(limits), input(0));
        s.now += 0.01;
        page.step(&[], &[], s, &mut Host).unwrap();
        s.now += 0.01;
        let r = page.step(&[Event::Handler("read", &[])], &[], s, &mut Host).unwrap();
        assert_eq!(r.session.values().integer(r.session.state()[1]), Some(0));
        let scene = r.display.drawing().unwrap();
        assert_eq!(scene.pixels.len(), count);
        assert!(scene.sprite_images.is_empty());
        assert_eq!(scene.physics_stats().unwrap().1, 0);
    }
}

fn places(page: &mut Page<'_>, ids: &[&str]) -> Vec<[f64; 2]> {
    let session = page.snapshot().unwrap().session;
    let place = |id: &&str| {
        session.scene_call("p2d.body", &[Input::Text(id)], false, |v, body| {
            let loom_runtime::model::Value::Record(body) = body else { panic!() };
            let (names, fields) = v.record(body).unwrap();
            ["x", "y"].map(|key| {
                let at = names.iter().position(|&name| v.string(name).unwrap() == key).unwrap();
                (v.double(fields[at]).unwrap() * 10.).round() / 10.
            })
        })
    };
    ids.iter().map(|id| place(id).unwrap()).collect()
}

fn play(page: &mut Page<'_>, s: &mut Surface, frames: usize) {
    for _ in 0..frames {
        s.now += 1. / 60.;
        page.step(&[], &[], *s, &mut Host).unwrap();
    }
}

#[test]
fn each_force_field_moves_bodies_to_the_places_of_swift() {
    for (gravity, fields, frames, wanted) in [
        (600, ".gravity(center: [90, 110], radius: 65, vector: [30, -180])", 30, [[93.8, 87.4], [215., 117.7]]),
        (600, ".wind(center: [90, 110], size: [85, 170], vector: [10, -890])", 30, [[91.3, 73.6], [215., 117.7]]),
        (600, ".wind(vector: [20, 5], strength: -3)", 30, [[82.5, 183.4], [207.5, 115.8]]),
        (0, ".magnet(center: [200, 60], radius: 150, strength: 600), .magnet(center: [330, 160], radius: 200, strength: -900, mask: 2)", 30, [[104.5, 103.4], [197.6, 23.7]]),
        (600, ".drag(center: [90, 250], size: [150, 100], strength: 9.5), .drag(strength: 200, mask: 2)", 150, [[90., 543.5], [195.5, 121.8]]),
        (600, ".buoyancy(center: [200, 250], size: [400, 100], strength: 1.35)", 150, [[90., 207.4], [253.8, 259.3]]),
        (0, ".vortex(center: [150, 110], radius: 100, strength: 700)", 30, [[93.1, 75.6], [217.2, 122.]]),
    ] {
        let bytes = compile(&format!(
            r#"
import p2d
Physics(gravity: [0, {gravity}], fields: [{fields}]) {{
    Rect().frame(width: 20, height: 20).offset(x: 80, y: 100).body(.dynamic).id("light")
    Rect().frame(width: 30, height: 20).offset(x: 180, y: 100).body(.dynamic, category: 2, gravityScale: 0.5, velocity: [40, -60]).id("half")
}}.frame(width: 400, height: 600)
"#
        ));
        let mut s = surface(400., 600.);
        let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
        page.step(&[], &[], s, &mut Host).unwrap();
        play(&mut page, &mut s, frames);
        assert_eq!(places(&mut page, &["light", "half"]), wanted, "{fields}");
    }
}

#[test]
fn a_wind_that_starts_moves_a_resting_body_from_where_it_lies() {
    let bytes = compile(
        r#"
import p2d
state wind = 0
Physics(gravity: [0, 600], fields: [.wind(vector: [wind, 0])]) {
    Rect().frame(width: 20, height: 20).offset(x: 80, y: 100).body(.dynamic).id("leaf")
}.frame(width: 400, height: 600)
"#,
    );
    let mut s = surface(400., 600.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    play(&mut page, &mut s, 180);
    assert_eq!(places(&mut page, &["leaf"]), [[90., 590.]]);
    page.step(&[Event::Set(loom_runtime::model::SlotId(0), Input::Int(500))], &[], s, &mut Host).unwrap();
    play(&mut page, &mut s, 12);
    assert_eq!(places(&mut page, &["leaf"]), [[92.8, 590.]]);
}

#[test]
fn force_fields_reach_soft_bodies_ropes_and_fluids() {
    let bytes = compile(
        r#"
import p2d
Physics(gravity: [0, 600], fields: [
    .buoyancy(center: [200, 250], size: [400, 100], strength: 1.35),
    .wind(center: [300, 100], radius: 80, vector: [-300, 0], mask: 1),
    .magnet(center: [150, 60], radius: 90, strength: 900)
]) {
    Circle().frame(width: 40, height: 40).offset(x: 20, y: 180).body(.soft).id("jelly")
    Rect().frame(width: 40, height: 40).offset(x: 280, y: 60).body(.fluid, particles: 12, gravityScale: 0.7).id("water")
    Rect().frame(width: 60, height: 8).offset(x: 120, y: 60).body(.rope, pinned: true).id("rope")
}.frame(width: 400, height: 600)
"#,
    );
    let mut s = surface(400., 600.);
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    page.step(&[], &[], s, &mut Host).unwrap();
    play(&mut page, &mut s, 60);
    let found = places(&mut page, &["jelly", "water", "rope"]);
    for (found, swift) in found.as_flattened().iter().zip([40., 214.5, 243.1, 160.7, 142.5, 64.7]) {
        assert!((found - swift).abs() < 1., "{found} is not {swift}");
    }
}

#[test]
fn an_animated_sprite_without_a_body_obeys_the_game_clock_and_idle_limit() {
    let bytes = compile(r##"
pixels art(palette: ["r": "#e53935", "b": "#1e88e5"], size: [2,1], data: "rb")
spritesheet hero(image: "art", frame: 1, clips: ["run": ["frames": [0, 1], "fps": 10]])
Physics(continuous: true, bounds: false) {
    Sprite("hero", clip: "run").frame(width: 8, height: 8)
}.frame(width: 80, height: 80)
"##);
    let mut s = surface(80., 80.);
    s.app_active = true;
    s.renders_frames = true;
    let mut page = Page::open_bytes(&bytes, Trust::User, &[], &[], s, &mut Host).unwrap();
    let mut limits = budget();
    limits.games = true;
    limits.game_fps = 30.;
    limits.idle = 0.19;
    page.set_physics_budget(Some(limits), input(0));
    for i in 0..=30 {
        s.now = i as f64 / 120.;
        let result = page.step(&[], &[], s, &mut Host).unwrap();
        let scene = result.display.drawing().unwrap();
        let used = scene.physics_run(true).unwrap();
        assert_eq!(used.frames, (i / 4).min(6));
        assert_eq!(scene.physics_stats().unwrap().5, i < 24);
        assert_eq!(scene.pixels.len(), 1);
    }
    page.set_physics_budget(Some(limits), input(1));
    s.now += 0.05;
    let result = page.step(&[], &[], s, &mut Host).unwrap();
    let scene = result.display.drawing().unwrap();
    assert!(scene.physics_stats().unwrap().5);
    assert_eq!(scene.physics_run(true).unwrap().runs, 2);
}

#[test]
fn a_soft_body_that_falls_through_a_sensor_enters_and_leaves_it_once() {
    let source = r#"
on physicsSensorEnter(sensor, visitor) { told = told + ["\(visitor) in \(sensor)"] }
on physicsSensorExit(sensor, visitor) { told = told + ["\(visitor) out of \(sensor)"] }
Physics(gravity: [0, 900]) {
    Rect().frame(width: 80, height: 20).offset(x: 10, y: 120).body(.sensor).id("gate")
    Rect().frame(width: 80, height: 20).offset(x: 310, y: 120).body(.sensor).id("far")
    Circle().frame(width: 40, height: 40).offset(x: 30, y: 20).body(.soft).id("soft")
}.frame(width: 400, height: 300)
"#;
    assert_eq!(told(source, &[(3., "")]), ["soft in gate", "soft out of gate"]);
}

#[test]
fn a_cloth_that_tears_in_a_sensor_enters_it_first() {
    let source = r#"
on pull() { p2d.velocity("sail", 0, 4000) }
on physicsBreak(id, kind, amount) { told = told + ["\(id) \(kind) \(amount)"] }
on physicsSensorEnter(sensor, visitor) { told = told + ["\(visitor) in \(sensor)"] }
Physics(gravity: [0, 0], bounds: false) {
    Rect().frame(width: 80, height: 20).offset(x: 90, y: 90).body(.sensor).id("gate")
    Rect().frame(width: 60, height: 60).offset(x: 100, y: 20).body(.cloth, pinned: true, tear: 1.2).id("sail")
}.frame(width: 400, height: 300)
"#;
    assert_eq!(told(source, &[(0.1, "pull"), (1., "")]), ["sail in gate", "sail edge 6"]);
}

#[test]
fn a_steered_pixel_sprite_walks_faces_the_target_and_returns_to_idle() {
    let bytes = compile(r##"
import p2d
pixels cowArt(palette: ["w": "#ffffff", "k": "#222222", "g": "#00ff00"], size: [8,4], data: """
gkkw gwww
wwww wkkw
kwwk kwwk
.ww. .ww.
""")
spritesheet cow(image: "cowArt", frame: 4, clips: [
    "idle": ["frames": [0], "events": ["0": "idle"]],
    "walk": ["frames": [0, 1], "fps": 8, "events": ["0": "walk"]]
])
state mode = 0
on spriteEvent(name, id, clip) {
    if id == "cow" && clip == "walk" { mode = 1 }
    if id == "cow" && clip == "idle" { mode = 2 }
}
on go() { p2d.steer("cow", 20, 40, 60) }
Physics(continuous: true, gravity: [0, 0]) {
    Sprite("cow").frame(width: 16, height: 16).offset(x: 40, y: 40).body(.dynamic, fixedRotation: true).id("cow")
}.frame(width: 400, height: 400)
"##);
    let mut s = surface(400., 400.);
    s.app_active = true;
    s.renders_frames = true;
    let mut page = Page::open_bytes(&bytes, Trust::User, &[], &[], s, &mut Host).unwrap();
    let mut limits = budget();
    limits.games = true;
    page.set_physics_budget(Some(limits), input(0));
    let first = page.step(&[], &[], s, &mut Host).unwrap();
    let sprites = &first.display.drawing().unwrap().pixels;
    assert_eq!(sprites.len(), 1);
    assert_eq!(&sprites[0].bgra[..4], [0, 255, 0, 255]);
    page.step(&[Event::Handler("go", &[])], &[], s, &mut Host).unwrap();
    for i in 1..=69 {
        s.now = i as f64 / 30.;
        let reply = page.step(&[], &[], s, &mut Host).unwrap();
        if i == 9 || i == 69 {
            let clip = reply.session.values().integer(reply.session.state()[0]);
            assert_eq!(clip, Some(if i == 9 { 1 } else { 2 }), "frame {i}");
            let sprites = &reply.display.drawing().unwrap().pixels;
            assert_eq!(sprites.len(), 1);
            let end = sprites[0].width as usize * 4;
            assert_eq!(&sprites[0].bgra[end - 4..end], [0, 255, 0, 255], "frame {i}");
        }
    }
}

fn confetti_fills(scene: &loom_runtime::display::Scene) -> Vec<[f64; 4]> {
    use loom_runtime::display::Step;
    scene.commands.iter().filter_map(|cmd| match cmd.step {
        Step::Fill { shell, color } if shell.frame.width == 2. && shell.frame.height == 2. => Some(color),
        _ => None,
    }).collect()
}

#[test]
fn a_new_burst_replaces_the_previous_fill_colors_then_fades() {
    let bytes = compile(r##"
import p2d
on red() { p2d.burst(50, 50, 2, 0, ["#ff0000"]) }
on clear() { p2d.reset() }
on blue() { p2d.burst(50, 50, 1, 0, ["#0000ff"]) }
Physics(gravity: [0,0], seed: 1, bounds: false) { Rect().frame(width: 1, height: 1) }.frame(width: 100, height: 100)
"##);
    let mut s = surface(100., 100.);
    s.renders_frames = true;
    s.app_active = true;
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let mut frame = |i: u32, events: &[Event<'_>]| {
        s.now = f64::from(i) / 60.;
        let reply = page.step(events, &[], s, &mut Host).unwrap();
        confetti_fills(reply.display.drawing().unwrap())
    };
    assert_eq!(frame(1, &[Event::Handler("red", &[])]), vec![[1., 0., 0., 1.]; 2]);
    assert!(frame(2, &[Event::Handler("clear", &[])]).is_empty());
    assert_eq!(frame(3, &[Event::Handler("blue", &[])]), [[0., 0., 1., 1.]]);
    for i in 4..129 { frame(i, &[]); }
    let faded = frame(129, &[]);
    assert_eq!(faded.len(), 1);
    assert_eq!(&faded[0][..3], [0., 0., 1.]);
    assert!(faded[0][3] > 0. && faded[0][3] < 1.);
}

#[test]
fn an_untrusted_burst_flies_up_releases_its_draw_commands_and_stops() {
    use loom_runtime::display::{Effect, Step};
    struct Labels;
    impl AccessHost for Labels {}
    impl TextHost for Labels {
        fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
            TextAnswer { size: Size { width: 50., height: 16. }, reusable: true }
        }
        fn image(&mut self, _: &str) -> Size { panic!() }
    }
    let bytes = compile(r#"
import p2d
state n = 0
on settle() { n += 1 }
on blast() { p2d.burst(200, 300, 5000) }
on rain() { p2d.confetti() }
on invalid(x) { p2d.burst(x, 1) }
Physics { VStack { Text("Settings"); Button("Go") { p2d.burst(200, 300, 120) } } }.frame(width: 400, height: 600)
"#);
    let mut s = surface(400., 600.);
    s.app_active = true;
    s.renders_frames = true;
    let mut page = Page::open_bytes(&bytes, Trust::Untrusted, &[], &[], s, &mut Labels).unwrap();
    let reply = page.step(&[Event::Handler("blast", &[])], &[], s, &mut Labels).unwrap();
    let scene = reply.display.drawing().unwrap();
    assert_eq!(scene.physics_usage().unwrap().particles, 300);
    assert_eq!(confetti_fills(scene).len(), 300);
    assert!(scene.physics_stats().unwrap().5);
    for frame in 1..=330 {
        s.now = f64::from(frame) / 60.;
        let reply = page.step(&[], &[], s, &mut Labels).unwrap();
        let scene = reply.display.drawing().unwrap();
        if frame == 30 {
            assert_eq!(confetti_fills(scene).len(), 300);
            assert!(scene.commands.iter().any(|cmd| matches!(cmd.step, Step::Group {
                effect: Effect::Transform(t), ..
            } if t.ty > 0. && t.ty < 300.)));
        }
        if frame == 330 {
            assert_eq!(scene.physics_usage().unwrap().particles, 0);
            assert!(confetti_fills(scene).is_empty());
            assert!(!scene.physics_stats().unwrap().5);
        }
    }
    for event in [Event::Handler("rain", &[]), Event::Handler("invalid", &[Input::Double(f64::NAN)])] {
        s.now += 1. / 60.;
        let reply = page.step(&[event], &[], s, &mut Labels).unwrap();
        assert_eq!(reply.display.drawing().unwrap().physics_usage().unwrap().particles, 150);
    }
}

#[test]
fn a_slow_particle_drawable_never_charges_the_untrusted_world() {
    let bytes = compile(r#"
import p2d
on blast() { p2d.burst(150, 150, 40) }
Physics { Rect().frame(width: 1, height: 1) }.frame(width: 300, height: 300)
"#);
    let mut s = surface(300., 300.);
    s.app_active = true;
    s.renders_frames = true;
    let mut page = Page::open_bytes(&bytes, Trust::Untrusted, &[], &[], s, &mut Host).unwrap();
    page.step(&[Event::Handler("blast", &[])], &[], s, &mut Host).unwrap();
    for frame in 1..=35 {
        s.now = f64::from(frame) / 60.;
        let reply = page.step(&[], &[], s, &mut Host).unwrap();
        let scene = reply.display.drawing().unwrap();
        let usage = scene.physics_usage().unwrap();
        assert!(usage.running);
        assert!(!usage.paused);
        assert_eq!(usage.particles, 40);
        assert!(!confetti_fills(scene).is_empty());
        std::thread::sleep(std::time::Duration::from_millis(6));
    }
}

#[path = "scene_2d/effects.rs"]
mod effects;

#[path = "scene_2d/host.rs"]
mod host;
