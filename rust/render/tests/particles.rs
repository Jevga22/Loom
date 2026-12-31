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
use std::{collections::HashSet, f64::consts::PI};

struct Blank;

impl AccessHost for Blank {}
impl TextHost for Blank {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

const SLOW: Option<f64> = Some(1. / 30.);
const FAST: Option<f64> = Some(1. / 60.);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Spark {
    cell: usize,
    x: f64,
    y: f64,
    scale: f64,
    turn: f64,
    ink: [f64; 4],
}

#[derive(Debug)]
struct Emission {
    id: u64,
    runs: usize,
    sources: usize,
    additive: bool,
    names: Vec<String>,
    sides: Vec<f64>,
    sparks: Vec<Spark>,
}

struct Screen {
    page: Page<'static>,
    inactive: bool,
}

impl Screen {
    fn open(source: &str, trust: Trust) -> Self {
        Self::open_in(source, trust, false)
    }

    fn open_in(source: &str, trust: Trust, inactive: bool) -> Self {
        let options = Options {
            trust: loom_compiler::Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let bytes = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap();
        let page = Page::open_owned(&bytes, trust, &[], &[], surface(0., inactive), &mut Blank).unwrap();
        Self { page, inactive }
    }

    fn play(&mut self, time: f64, events: &[Event<'_>]) {
        self.page.step(events, &[], surface(time, self.inactive), &mut Blank).unwrap();
    }

    fn found(&self) -> Option<Emission> {
        let snapshot = self.page.snapshot().unwrap();
        let (at, item) = snapshot.session.instances().iter().enumerate()
            .find(|(at, _)| snapshot.layout.element(*at).is_some_and(|e| snapshot.layout.draws_particles(e)))?;
        let element = snapshot.layout.element(at)?;
        let scene = snapshot.display.drawing()?;
        let (runs, sources, sparks) = scene.particles(snapshot.layout, element)?;
        let (additive, textures) = scene.particle_textures(snapshot.layout, element)?;
        let sparks = sparks.into_iter()
            .map(|[cell, x, y, scale, turn, r, g, b, a]| Spark { cell: cell as usize, x, y, scale, turn, ink: [r, g, b, a] })
            .collect();
        let (names, sides) = textures.into_iter().map(|(name, side)| (name.to_owned(), side)).unzip();
        Some(Emission { id: item.identity.0, runs, sources, additive, names, sides, sparks })
    }

    fn has_layer(&self) -> bool {
        let snapshot = self.page.snapshot().unwrap();
        snapshot.display.drawing().is_some_and(|scene| {
            (0..snapshot.session.instances().len()).filter_map(|at| snapshot.layout.element(at))
                .any(|e| snapshot.layout.draws_particles(e) && scene.has_particles(snapshot.layout, e))
        })
    }

    fn step(&mut self, time: f64) -> Emission {
        self.play(time, &[]);
        self.found().unwrap()
    }

    fn sparks(&mut self, time: f64) -> Vec<Spark> {
        self.step(time).sparks
    }

    fn send(&mut self, time: f64, name: &str, arguments: &[Input<'_>]) -> Emission {
        self.play(time, &[Event::Handler(name, arguments)]);
        self.found().unwrap()
    }

    fn wake(&self) -> Option<f64> {
        self.page.snapshot().unwrap().display.drawing()?.wake
    }

    fn wakes(&mut self, time: f64) -> bool {
        self.play(time, &[]);
        self.wake().is_some()
    }
}

fn surface(now: f64, inactive: bool) -> Surface {
    Surface { viewport: Size { width: 100., height: 100. }, now, inactive, renders_frames: true, ..Surface::default() }
}

fn source(arguments: &str) -> String {
    format!(
        "state on = true\non halt(v) {{ on = !v }}\nVStack(spacing: 0) {{\n    Particles(playing: on, {arguments}).frame(width: 100, height: 100)\n}}"
    )
}

fn open(arguments: &str) -> Screen {
    Screen::open(&source(arguments), Trust::App)
}

fn page(source: &str) -> Screen {
    Screen::open(source, Trust::App)
}

fn first(sparks: &[Spark]) -> Spark {
    sparks[0]
}

fn xs(sparks: &[Spark]) -> Vec<f64> {
    sparks.iter().map(|spark| spark.x).collect()
}

fn ys(sparks: &[Spark]) -> Vec<f64> {
    sparks.iter().map(|spark| spark.y).collect()
}

fn inks(sparks: &[Spark]) -> Vec<[f64; 4]> {
    sparks.iter().map(|spark| spark.ink).collect()
}

fn different(values: impl Iterator<Item = f64>) -> usize {
    values.map(f64::to_bits).collect::<HashSet<_>>().len()
}

#[track_caller]
fn near(value: f64, expected: f64, accuracy: f64) {
    assert!((value - expected).abs() <= accuracy, "{value} is not {expected}");
}

fn particle_wake(screen: &Screen, burst: bool) -> Option<f64> {
    let scene = screen.page.snapshot().unwrap().display.drawing().unwrap();
    let wake = scene.next_wake();
    assert_eq!(scene.wake, if burst { wake } else { None });
    wake
}

fn paced(arguments: &str, x: i32) -> Option<f64> {
    let mut screen = page(&format!("ZStack {{ Particles({arguments}).frame(width: 40, height: 40).offset(x: {x}, y: 0) }}"));
    screen.play(0.5, &[]);
    particle_wake(&screen, false)
}

#[test]
fn slow_particles_ask_for_fewer_frames_than_fast_ones() {
    assert_eq!(paced("birthRate: 6, lifetime: 1.5, velocity: 0.1, scale: 0.05, scaleRange: 0.02", 0), SLOW);
    assert_eq!(paced("birthRate: 6, lifetime: 1.5, velocity: 60", 0), FAST);
    assert_eq!(paced("birthRate: 6, lifetime: 1.5, velocity: 0, yAcceleration: 200", 0), FAST);
    assert_eq!(paced("birthRate: 6, lifetime: 0.3, velocity: 0", 0), FAST);
}

#[test]
fn particles_outside_the_window_ask_for_no_frames() {
    assert_eq!(paced("birthRate: 6, lifetime: 1.5, velocity: 0.1, scale: 0.05", 110), None);
}

#[test]
fn particles_that_fly_in_from_outside_keep_moving() {
    assert_eq!(paced("birthRate: 6, lifetime: 20, velocity: 200, direction: 180", 110), FAST);
    assert_eq!(paced("x: -2, birthRate: 6, lifetime: 1.5, velocity: 0.1, scale: 0.05", 110), SLOW);
}

#[test]
fn particles_that_come_back_move_at_once_and_a_finished_burst_stays_over() {
    for (burst, away) in [(true, 110), (true, 2000), (false, 110), (false, 2000)] {
        let mut screen = page(&format!(
            "state x = 0\non move(to) {{ x = to }}\nZStack {{ Particles({}birthRate: 10, lifetime: 1, velocity: 1, scale: 0.05).frame(width: 40, height: 40).offset(x: x, y: 0) }}",
            if burst { "duration: 0.5, " } else { "" }
        ));
        assert_eq!(particle_wake(&screen, burst), SLOW);
        for (time, x) in [(0.1, away), (3., 0)] {
            screen.play(time, &[Event::Handler("move", &[Input::Int(x)])]);
            assert_eq!(particle_wake(&screen, burst), if x == 0 && !burst { SLOW } else { None }, "{burst} {away} {time}");
        }
        assert_eq!(screen.found().unwrap().sparks.is_empty(), burst);
    }
}

#[test]
fn particles_are_born_and_die_with_the_clock() {
    let mut screen = open("birthRate: 10, lifetime: 1, velocity: 0");
    assert_eq!(screen.sparks(0.).len(), 1);
    assert_eq!(screen.sparks(0.55).len(), 6);
    assert_eq!(screen.sparks(3.).len(), 10);
}

#[test]
fn the_same_clock_gives_the_same_particles() {
    let arguments = "birthRate: 20, lifetime: 1.5, lifetimeRange: 0.5, velocity: 30, velocityRange: 10, emissionRange: 360, spin: 90, scaleRange: 0.3, colorRange: 0.2, alphaRange: 0.2";
    let (mut walked, mut jumped) = (open(arguments), open(arguments));
    for frame in 0..=180 {
        walked.play(f64::from(frame) / 60., &[]);
    }
    let sparks = jumped.sparks(3.);
    assert!(!sparks.is_empty());
    assert_eq!(walked.sparks(3.), sparks);
}

#[test]
fn particles_fly_along_their_direction() {
    let right = open("birthRate: 1, lifetime: 2, velocity: 100, direction: 0").sparks(0.5);
    assert_eq!(right.len(), 1);
    near(right[0].x, 100., 1e-9);
    near(right[0].y, 50., 1e-9);
    let up = first(&open("birthRate: 1, lifetime: 2, velocity: 100").sparks(0.5));
    near(up.x, 50., 1e-9);
    near(up.y, 0., 1e-9);
    let falling = first(&open("birthRate: 1, lifetime: 2, velocity: 0, yAcceleration: 100, scaleSpeed: -1").sparks(0.5));
    near(falling.y, 62.5, 1e-9);
    near(falling.scale, 0.5, 1e-9);
}

#[test]
fn colours_and_alpha_follow_the_lifetime() {
    let blend = first(&open(r##"birthRate: 1, lifetime: 2, colors: ["#ff0000", "#0000ff"]"##).sparks(1.));
    near(blend.ink[0], 0.5, 0.01);
    near(blend.ink[2], 0.5, 0.01);
    let fading = first(&open("birthRate: 1, lifetime: 2, alphaSpeed: -1").sparks(0.25));
    near(fading.ink[3], 0.75, 1e-9);
}

#[test]
fn a_new_foreground_recolours_live_particles_and_keeps_the_emission() {
    let mut screen = page(r##"
state changed = false
on recolour() { changed = true }
VStack(spacing: 0) {
    Particles(birthRate: 2, lifetime: 1, duration: 0.75, velocity: 100, direction: 0,
        cells: [["size": 8], ["color": "#00ff00"]])
        .foreground(changed ? "#0000ff" : "#ff0000").frame(width: 100, height: 100)
}
"##);
    let particles = screen.step(0.625);
    let original = particles.sparks;
    assert_eq!(original.iter().map(|spark| spark.cell).collect::<Vec<_>>(), [0, 0, 1, 1]);
    let [red, green] = [[1., 0., 0., 1.], [0., 1., 0., 1.]];
    assert_eq!(inks(&original), [red, red, green, green]);
    let mut expected = original;
    for spark in expected.iter_mut().filter(|spark| spark.cell == 0) {
        spark.ink = [0., 0., 1., 1.];
    }
    let updated = screen.send(0.625, "recolour", &[]);
    assert_eq!(updated.id, particles.id);
    assert_eq!(updated.sparks, expected);
    assert_eq!(xs(&screen.sparks(1.125)), [112.5, 112.5]);
    assert!(screen.sparks(1.5).is_empty());
}

#[test]
fn a_new_palette_reaches_the_colour_keys_of_particles() {
    let mut screen = page(r##"
meta tokensState = "palette"
state palette = ["spark": "#ff0000"]
on recolour() { palette = ["spark": "#0000ff"] }
VStack(spacing: 0) {
    Particles(birthRate: 1, lifetime: 2, color: "#00ff00", colors: ["spark", "#ffffff"])
        .foreground("#000000").frame(width: 100, height: 100)
}
"##);
    let mut expected = first(&screen.sparks(0.5));
    assert_eq!(expected.ink, [1., 0.25, 0.25, 1.]);
    expected.ink = [0.25, 0.25, 1., 1.];
    assert_eq!(screen.send(0.5, "recolour", &[]).sparks, [expected]);
}

#[test]
fn a_new_palette_keeps_what_differs_between_particles() {
    let scene = |tint: &str, accent: &str| {
        page(&format!(
            r##"
meta tokensState = "palette"
state palette = ["spark": "{tint}", "accent": "{accent}"]
on recolour() {{ palette = ["spark": "#3366aa", "accent": "#44aa33"] }}
VStack(spacing: 0) {{
    Particles(birthRate: 4, lifetime: 2, velocityRange: 25, colorRange: 0.1,
        cells: [["size": 6], ["color": "accent"], ["color": "#112233"]])
        .foreground("spark").frame(width: 100, height: 100)
}}
"##
        ))
    };
    let mut screen = scene("#aa6633", "#aa3344");
    let before = screen.sparks(0.75);
    let expected = scene("#3366aa", "#44aa33").sparks(0.75);
    assert_eq!(before.len(), 12);
    assert_ne!(before[..4], expected[..4]);
    assert_ne!(before[4..8], expected[4..8]);
    assert_eq!(before[8..], expected[8..]);
    assert_eq!(screen.send(0.75, "recolour", &[]).sparks, expected);
}

#[test]
fn the_area_of_an_emitter_shapes_where_particles_start() {
    let line = open(r#"birthRate: 50, lifetime: 1, velocity: 0, shape: "line", width: 0.5"#).sparks(0.9);
    assert!(line.len() > 20);
    assert!(line.iter().all(|spark| spark.y == 50. && (25. ..=75.).contains(&spark.x)));
    assert!(different(line.iter().map(|spark| spark.x)) > 10);
    let outline = open(r#"birthRate: 50, lifetime: 1, velocity: 0, shape: "rectangle", mode: "outline""#).sparks(0.9);
    assert!(!outline.is_empty());
    assert!(outline.iter().all(|spark| [0., 100.].contains(&spark.x) || [0., 100.].contains(&spark.y)));
}

#[test]
fn a_circular_emitter_uses_its_width_for_both_axes() {
    let options = |height, mode| {
        format!(r#"birthRate: 50, lifetime: 1, velocity: 0, shape: "circle", width: 0.1, height: {height}, mode: "{mode}""#)
    };
    let rim = open(&options(0.05, "outline")).sparks(0.9);
    assert!(rim.len() > 20);
    for spark in rim {
        near((spark.x - 50.).hypot(spark.y - 50.), 5., 1e-9);
    }
    assert_eq!(open(&options(0.05, "surface")).sparks(0.9), open(&options(0.1, "surface")).sparks(0.9));
}

#[test]
fn moving_the_playhead_only_moves_new_sparks() {
    let mut screen = page(r#"
state x = 0.1
on move(v) { x = v }
VStack {
    Particles(x: x, y: x, direction: 0, velocity: 10, lifetime: 1,
              cells: [["birthRate": 4], ["birthRate": 2]]).frame(width: 100, height: 100)
}
"#);
    screen.send(0.375, "move", &[Input::Double(0.5)]);
    let sparks = screen.send(0.75, "move", &[Input::Double(0.75)]).sparks;
    assert_eq!(xs(&sparks), [17.5, 15., 52.5, 75., 17.5, 52.5]);
    assert_eq!(ys(&sparks), [10., 10., 50., 75., 10., 50.]);
    let later = screen.sparks(2.);
    assert!(!later.is_empty() && later.iter().all(|spark| spark.y == 75.));
}

#[test]
fn a_new_source_between_bursts_keeps_the_first_burst() {
    let mut screen = page(r#"
state on = true
state small = false
on stop() { on = false; small = true }
on start() { on = true }
VStack {
    Particles(playing: on, birthRate: 4, duration: 0.5, lifetime: 3, velocity: 0,
              shape: "rectangle", width: small ? 0 : 1, height: small ? 0 : 1).frame(width: 100, height: 100)
}
"#);
    let first = screen.sparks(0.5);
    assert_eq!(first.len(), 2);
    assert_eq!(screen.send(1., "stop", &[]).sparks, first);
    screen.send(1.5, "start", &[]);
    let both = screen.sparks(2.);
    assert_eq!(both[..2], first);
    assert_eq!(xs(&both[2..]), [50., 50.]);
    assert_eq!(ys(&both[2..]), [50., 50.]);
}

#[test]
fn quick_restarts_and_moves_keep_a_short_history() {
    let mut screen = page(r#"
state on = true
state x = 0
on toggle(v) { on = !on; x = v }
VStack { Particles(playing: on, x: x, birthRate: 4, duration: 0.5, lifetime: 600, lifetimeRange: 600, velocity: 0).frame(width: 100, height: 100) }
"#);
    for turn in 1..=3300 {
        let turn = f64::from(turn);
        screen.play(turn / 2., &[Event::Handler("toggle", &[Input::Double(turn / 3300.)])]);
    }
    let particles = screen.step(1650.);
    assert_eq!(particles.runs, 64);
    assert!(particles.sources <= 1500);
    assert!(!particles.sparks.is_empty());
}

#[test]
fn frames_are_requested_only_while_particles_live_or_are_born() {
    let mut screen = open("birthRate: 10, lifetime: 1, velocity: 0, duration: 0.5");
    assert!(screen.wakes(0.4));
    assert!(screen.wakes(1.));
    assert!(!screen.wakes(1.6));
    assert!(screen.sparks(1.6).is_empty());
    assert!(!open("birthRate: 0, lifetime: 1").wakes(0.));
}

#[test]
fn a_burst_pauses_in_an_inactive_window_and_resumes_without_catching_up() {
    let options = "birthRate: 8, duration: 0.5, lifetime: 1, velocity: 20, spin: 90, alphaSpeed: -1";
    let mut screen = open(options);
    let before = screen.sparks(0.25);
    assert!(!before.is_empty() && screen.wake().is_some());
    screen.inactive = true;
    assert_eq!(screen.sparks(2.), before);
    assert_eq!(screen.wake(), None);
    screen.inactive = false;
    assert_eq!(screen.sparks(10.), before);
    assert!(screen.wake().is_some());
    assert_eq!(screen.sparks(10.25), open(options).sparks(0.5));
    assert!(screen.sparks(12.).is_empty());
    assert_eq!(screen.wake(), None);
}

#[test]
fn a_page_opened_in_an_inactive_window_starts_its_particles_when_it_becomes_active() {
    let options = "birthRate: 8, lifetime: 2, velocity: 10, colors: [\"#ff000000\", \"#ff0000\", \"#ff000000\"], times: [0, 0.5, 1]";
    let mut screen = Screen::open_in(&source(options), Trust::App, true);
    let shows = |sparks: &[Spark]| sparks.iter().any(|spark| spark.ink[3] > 0.);
    for time in [0., 0.5, 0.75] {
        assert!(!shows(&screen.sparks(time)), "{time}");
        assert_eq!(screen.wake(), None);
    }
    screen.inactive = false;
    assert!(!shows(&screen.sparks(1.)));
    let started = screen.sparks(1.75);
    assert!(shows(&started));
    assert_eq!(started, open(options).sparks(0.75));
}

#[test]
fn pausing_stops_births_and_resuming_continues() {
    let mut screen = open("birthRate: 10, lifetime: 1, velocity: 0");
    assert_eq!(screen.sparks(0.55).len(), 6);
    assert_eq!(screen.send(0.55, "halt", &[Input::Bool(true)]).sparks.len(), 6);
    assert!(screen.wakes(0.8));
    assert!(!screen.wakes(5.));
    assert!(screen.sparks(5.).is_empty());
    assert!(screen.send(5., "halt", &[Input::Bool(false)]).sparks.is_empty());
    assert_eq!(screen.sparks(5.2).len(), 2);
}

#[test]
fn the_count_of_live_particles_is_bounded() {
    let count = open("birthRate: 100000, lifetime: 10").sparks(20.).len();
    assert!(count > 0 && count <= 1500, "{count}");
}

#[test]
fn faded_sparks_leave_room_for_the_next_burst() {
    let mut screen = page(r#"
state on = true
on play(v) { on = v }
VStack { Particles(playing: on, birthRate: 3000, duration: 0.5, lifetime: 10, velocity: 0, alphaSpeed: -2).frame(width: 100, height: 100) }
"#);
    assert!(!screen.sparks(0.4).is_empty());
    assert!(screen.send(1.5, "play", &[Input::Bool(false)]).sparks.is_empty());
    assert!(screen.wake().is_some());
    screen.send(1.5, "play", &[Input::Bool(true)]);
    assert!(screen.sparks(2.).len() > 1000);
}

#[test]
fn recolouring_a_paused_emitter_keeps_the_live_sparks() {
    let mut screen = page(r##"
state on = true
state blue = false
on pause() { on = false }
on recolour() { blue = true }
VStack {
    Particles(playing: on, birthRate: 4, lifetime: 1, velocity: 10, direction: 0)
        .foreground(blue ? "#0000ff" : "#ff0000").frame(width: 100, height: 100)
}
"##);
    screen.step(0.25);
    let before = screen.send(0.375, "pause", &[]).sparks;
    assert_eq!(inks(&before), [[1., 0., 0., 1.]; 2]);
    let after = screen.send(0.5, "recolour", &[]).sparks;
    assert_eq!(inks(&after), [[0., 0., 1., 1.]; 2]);
    assert_eq!(xs(&after), [55., 52.5]);
    assert!(screen.sparks(1.5).is_empty());
}

#[test]
fn the_modifier_draws_its_particles_when_it_asks_for_sprite_kit() {
    let mut screen = page(r#"
VStack(spacing: 0) {
    Rect().frame(width: 100, height: 100).particles(birthRate: 10, lifetime: 1, velocity: 0, engine: "spritekit")
}
"#);
    assert_eq!(screen.sparks(0.55).len(), 6);
}

#[test]
fn a_sprite_burst_moves_in_screen_coordinates_and_stops_at_its_last_death() {
    let mut screen = open(r#"engine: "spritekit", count: 2, birthRate: 2, lifetime: 1, velocity: 20, xAcceleration: 8, yAcceleration: 4, spin: 180"#);
    let sparks = screen.sparks(0.5);
    assert_eq!(sparks.len(), 2);
    let first = sparks[0];
    near(first.x, 51., 1e-8);
    near(first.y, 40.5, 1e-8);
    near(first.turn, -PI / 2., 1e-8);
    assert_eq!(screen.sparks(1.), [first]);
    assert_eq!(screen.wake(), FAST);
    assert!(screen.sparks(1.5).is_empty());
    assert_eq!(screen.wake(), None);
}

#[test]
fn a_sprite_pause_drains_the_live_set_and_only_finite_bursts_restart() {
    for count in [0, 2] {
        let mut screen = open(&format!(r#"engine: "spritekit", count: {count}, birthRate: 2, lifetime: 2, velocity: 10, direction: 0"#));
        screen.step(0.25);
        assert_eq!(screen.send(0.25, "halt", &[Input::Bool(true)]).sparks.len(), 1);
        assert_eq!(xs(&screen.sparks(0.75)), [57.5]);
        let resumed = screen.send(0.75, "halt", &[Input::Bool(false)]).sparks;
        assert_eq!(xs(&resumed), [if count == 0 { 57.5 } else { 50. }]);
        assert_eq!(xs(&screen.sparks(1.)), if count == 0 { vec![60., 50.] } else { vec![52.5] });
        screen.send(1., "halt", &[Input::Bool(true)]);
        assert!(screen.sparks(4.).is_empty());
        assert_eq!(screen.wake(), None);
    }
}

#[test]
fn sprite_fields_change_trajectories_whatever_the_frame_rate() {
    let sample = |field: &str, strength: f64, walked: bool| {
        let mut screen = open(&format!(r#"engine: "spritekit", count: 1, velocity: 20, direction: 0, field: "{field}", strength: {strength:?}"#));
        for frame in 1..=if walked { 75 } else { 0 } {
            screen.step(f64::from(frame) / 76.);
        }
        first(&screen.sparks(1.))
    };
    let straight = sample("unknown", 1., false);
    near(sample("gravity", 2., false).y, 59.8, 1e-8);
    near(sample("drag", 1., false).x, 50. + 20. * (1. - (-1f64).exp()), 1e-6);
    assert!(sample("radialGravity", 1., false).x < straight.x);
    assert!(sample("radialGravity", -1., false).x > straight.x);
    assert!(sample("vortex", 1., false).y < straight.y);
    assert!(sample("vortex", -1., false).y > straight.y);
    assert_ne!(sample("noise", 1., false), sample("turbulence", 1., false));
    for name in ["gravity", "drag", "radialGravity", "vortex", "noise", "turbulence"] {
        let spark = sample(name, 1., false);
        assert_ne!(spark, straight, "{name}");
        assert_eq!(sample(name, 0., false), straight, "{name}");
        assert_eq!(sample(name, 1., true), spark, "{name}");
    }
}

#[test]
fn sprite_tracks_replace_speed_and_combine_colour_with_the_alpha_of_a_particle() {
    let mut screen = open(
        r##"engine: "spritekit", lifetime: 4, count: 1, size: 27, image: "spark", scales: [1, 3, 2], alphas: [1, 0], times: [0, 0.25, 1], colors: ["#ff0000", "#00ff0080", "#0000ff"], scaleSpeed: -10, alphaSpeed: -5"##,
    );
    let particles = screen.step(1.);
    assert_eq!(particles.sides, [27.]);
    assert_eq!(particles.names, ["spark"]);
    let key = first(&particles.sparks);
    assert_eq!(key.scale, 3.);
    assert_eq!(key.ink, [0., 1., 0., 0.75 * 128. / 255.]);
    let between = first(&screen.sparks(2.5));
    assert_eq!(between.scale, 2.5);
    assert_eq!(between.ink[1..3], [0.5, 0.5]);
    near(between.ink[3], 0.375 * (0.5 + 64. / 255.), 1e-9);
}

#[test]
fn sprite_ranges_vary_at_birth_within_their_full_widths() {
    let source = r#"engine: "spritekit", birthRate: 64, count: 32, lifetime: 2, lifetimeRange: 1, velocity: 0, rangeX: 12, rangeY: 8, spinRange: 90, alphaRange: 0.6, scaleRange: 0.8"#;
    let mut screen = open(source);
    let sparks = screen.sparks(0.5);
    let sample = first(&sparks);
    near(sample.x, 44.75235367404169, 1e-12);
    near(sample.y, 48.64888258637046, 1e-12);
    near(sample.turn, -0.7359846478202573, 1e-12);
    near(sample.scale, 0.9546382851612678, 1e-12);
    near(sample.ink[3], 0.9383489602666696, 1e-12);
    assert_eq!(sparks.len(), 32);
    for spark in &sparks {
        assert!((44. ..=56.).contains(&spark.x) && (46. ..=54.).contains(&spark.y) && spark.turn.abs() <= PI / 4.);
        assert!((0.6..=1.4).contains(&spark.scale) && (0.7..=1.).contains(&spark.ink[3]));
    }
    let values = |read: fn(&Spark) -> f64| different(sparks.iter().map(read));
    for count in [values(|s| s.x), values(|s| s.y), values(|s| s.scale), values(|s| s.turn), values(|s| s.ink[3])] {
        assert!(count > 4);
    }
    assert_eq!(open(source).sparks(1.49), sparks);
    let survivors = screen.sparks(2.25).len();
    assert!(survivors > 0 && survivors < sparks.len());
    assert!(screen.sparks(3.).is_empty());
}

#[test]
fn a_sprite_clock_freezes_when_inactive_hidden_or_culled_and_ends_with_its_view() {
    let mut screen = page(r#"
state hide = false
state away = false
state exists = true
on toggle() { hide = !hide }
on move() { away = !away }
on remove() { exists = false }
ZStack {
    if exists {
        Particles(engine: "spritekit", count: 1, lifetime: 3, velocity: 20, direction: 0)
            .frame(width: 100, height: 100).hidden(hide).offset(x: away ? 110 : 0)
    }
}
"#);
    let start = screen.step(0.5);
    assert_eq!(start.sparks[0].x, 60.);
    screen.inactive = true;
    assert_eq!(screen.sparks(4.)[0].x, 60.);
    assert_eq!(screen.wake(), None);
    screen.inactive = false;
    screen.step(5.);
    let mut time = 5.;
    for action in ["toggle", "move"] {
        screen.play(time + 3., &[Event::Handler(action, &[])]);
        assert_eq!(screen.wake(), None);
        time += 7.;
        let resumed = screen.send(time, action, &[]);
        assert_eq!(resumed.id, start.id);
        assert_eq!(resumed.sparks[0].x, 60., "{action}");
    }
    assert_eq!(screen.sparks(time + 0.5)[0].x, 70.);
    assert!(screen.has_layer());
    screen.play(time + 1.5, &[Event::Handler("remove", &[])]);
    assert_eq!(screen.wake(), None);
    assert!(screen.found().is_none());
    assert!(!screen.has_layer());
}

#[test]
fn moving_a_sprite_emitter_only_affects_later_births_and_only_a_seen_colour_restarts_it() {
    let mut screen = page(r##"
meta tokensState = "palette"
state palette = ["dot": "#0000ff"]
state moved = false
on move() {
    moved = true
    palette = ["dot": "#0000ff", "unused": "#abcdef"]
}
on recolor() { palette = ["dot": "#ff0000"] }
ZStack {
    Particles(engine: "spritekit", birthRate: 2, x: moved ? 0.75 : 0.25, y: 0.25,
        color: "dot", velocity: 0).frame(width: moved ? 200 : 100, height: 100)
}
"##);
    assert_eq!(xs(&screen.sparks(0.25)), [25.]);
    let moved = screen.send(1., "move", &[]).sparks;
    assert_eq!(xs(&moved), [25., 25., 150.]);
    assert_eq!(inks(&moved), [[0., 0., 1., 1.]; 3]);
    let restarted = Spark { cell: 0, x: 150., y: 25., scale: 1., turn: 0., ink: [1., 0., 0., 1.] };
    assert_eq!(screen.send(1.25, "recolor", &[]).sparks, [restarted]);
}

#[test]
fn sprite_limits_drop_expired_births_and_refuse_malformed_input() {
    let options = r#"engine: "spritekit", birthRate: 9999999, lifetime: 1, velocity: 0, count: 9999999"#;
    for (trust, sample, end, count) in [(Trust::Untrusted, 50., 102., 300), (Trust::App, 600., f64::MAX, 1500)] {
        let mut screen = Screen::open(&source(options), trust);
        assert!(screen.wakes(0.));
        assert!(screen.wakes(sample));
        assert_eq!(screen.found().unwrap().sparks.len(), count);
        assert!(!screen.wakes(end));
        assert!(screen.found().unwrap().sparks.is_empty());
    }
    let samples = open(r#"engine: "spritekit", size: "inf", birthRate: 1, scales: ["nan", 2], alphas: [1, 1], times: ["nan", "inf"], field: "noise", strength: "nan""#).sparks(0.5);
    assert_eq!(samples.len(), 1);
    assert!([samples[0].x, samples[0].y, samples[0].scale, samples[0].ink[3]].iter().all(|value| value.is_finite()));
    for archive in [r#""Fire.sks""#, r#"engine: "spritekit", image: "Fire.sks""#] {
        let mut archived = open(archive);
        archived.play(1., &[]);
        assert!(!archived.has_layer());
        assert!(archived.found().is_none());
        assert_eq!(archived.wake(), None);
    }
}

#[test]
fn a_sprite_pause_between_frames_keeps_the_births_before_it() {
    let mut screen = open(r#"engine: "spritekit", birthRate: 4, velocity: 20, direction: 0"#);
    assert_eq!(xs(&screen.send(0.625, "halt", &[Input::Bool(true)]).sparks), [62.5, 57.5, 52.5]);
    assert_eq!(xs(&screen.send(1.625, "halt", &[Input::Bool(false)]).sparks), [82.5, 77.5, 72.5]);
    assert_eq!(xs(&screen.sparks(1.75)), [85., 80., 75., 50.]);
}

#[test]
fn a_sprite_key_restarts_an_unseen_birth_and_a_changing_clock_does_not_revive_it() {
    let mut screen = page(r##"
state generation = 0
on restart() { generation = generation + 1 }
ZStack {
    Particles(engine: "spritekit", key: generation, lifetime: 1, count: 1, alphas: [0, 1, 0],
        velocity: 30, direction: 0, velocityRange: 20, emissionRange: 40)
        .foreground("#800080").frame(width: 100, height: 100)
}
"##);
    assert!(screen.sparks(0.).is_empty());
    assert_eq!(screen.wake(), FAST);
    let spark = first(&screen.sparks(0.5));
    assert_eq!(spark.ink, [128. / 255., 0., 128. / 255., 1.]);
    assert!((10. ..=20.).contains(&(spark.x - 50.).hypot(spark.y - 50.)));
    assert!((spark.y - 50.).atan2(spark.x - 50.).abs() <= PI / 9.);
    assert!(screen.sparks(2.).is_empty());
    assert_eq!(screen.wake(), None);
    assert!(screen.sparks(12.).is_empty());
    assert!(screen.send(12., "restart", &[]).sparks.is_empty());
    assert_eq!(screen.wake(), FAST);
    assert_eq!(screen.sparks(12.5), [spark]);
    assert!(screen.sparks(0.).is_empty());
    assert_eq!(screen.sparks(0.5), [spark]);
}

#[test]
fn moving_a_field_does_not_advance_its_particles_twice_within_a_frame() {
    let mut screen = page(r#"
state px = 0.3
on move() { px = 0.7 }
ZStack {
    Particles(engine: "spritekit", x: px, velocity: 20, count: 1, field: "vortex")
        .frame(width: 100, height: 100)
}
"#);
    let first = first(&screen.send(0.125, "move", &[]).sparks);
    assert_eq!(screen.sparks(0.125), [first]);
}

#[test]
fn moving_a_field_keeps_the_elapsed_fraction_of_a_long_step() {
    let mut screen = page(r#"
state px = 0.5
on move() { px = 0.8 }
ZStack {
    Particles(engine: "spritekit", x: px, velocity: 0, count: 1, lifetime: 600, field: "vortex", strength: 8)
        .frame(width: 100, height: 100)
}
"#);
    assert_eq!(screen.send(1., "move", &[]).sparks[0].y, 50.);
    near(screen.sparks(1.0001)[0].y, 50.000000392, 1e-10);
    near(screen.sparks(1.1)[0].y, 50.392, 1e-9);
    near(screen.sparks(2.5)[0].y, 138.2, 1e-9);
}

#[test]
fn a_full_sprite_emitter_has_the_same_births_when_walking_and_jumping() {
    for (trust, limit) in [(Trust::Untrusted, 300), (Trust::App, 1500)] {
        let options = source(&format!(r#"engine: "spritekit", birthRate: {limit}, lifetime: 1, velocity: 20, direction: 0"#));
        let [mut walked, mut jumped] = [(); 2].map(|_| Screen::open(&options, trust));
        for frame in 0..=180 {
            let time = f64::from(frame) / 60.;
            let live = walked.sparks(time);
            assert!(walked.wake().is_some());
            if frame < 60 {
                continue;
            }
            assert!(jumped.wakes(0.));
            assert!(live == jumped.sparks(time), "limit {limit}, frame {frame}");
            assert!(jumped.wake().is_some());
            if frame == 61 {
                assert_eq!(live.len(), limit);
                assert_eq!(live.last().unwrap().x, 50.);
            }
        }
    }
}

#[test]
fn additive_particles_short_bursts_and_untrusted_limits() {
    let burst = open(r#"renderMode: "additive", duration: 0.005, birthRate: 100, lifetime: 1, velocity: 0"#).step(0.015);
    assert!(burst.additive);
    assert_eq!(burst.sparks.len(), 2);
    let mut standard = Screen::open(&source("birthRate: 1000, lifetime: 30, duration: 20"), Trust::Untrusted);
    let limited = standard.sparks(5.).len();
    assert!(limited > 0 && limited <= 300, "{limited}");
    assert!(standard.sparks(21.).is_empty());
    let mut sprite = Screen::open(&source(r#"engine: "spritekit", count: 1, birthRate: 1, lifetime: 30, velocity: 0"#), Trust::Untrusted);
    assert_eq!(sprite.sparks(5.).len(), 1);
    assert!(sprite.sparks(11.).is_empty());
}

#[test]
fn a_cell_takes_what_it_leaves_out_from_the_particles_around_it() {
    let mut screen = open(r#""dot", birthRate: 30, direction: 90, image: "star", cells: [["birthRate": 5], ["image": "", "size": 3]]"#);
    let particles = screen.step(0.51);
    assert_eq!(particles.names, ["star", ""]);
    assert_eq!(particles.sides, [8., 3.]);
    let live = |sparks: &[Spark]| [0, 1].map(|cell| sparks.iter().filter(|spark| spark.cell == cell).count());
    assert_eq!(live(&particles.sparks), [3, 16]);
    near(particles.sparks[0].x, 50., 1e-9);
    near(particles.sparks[0].y, 50. + 40. * 0.51, 1e-9);
    let later = screen.sparks(3.01);
    assert_eq!(live(&later), [10, 60]);
}

#[test]
fn particles_without_cells_are_one_cell_with_their_own_image() {
    for options in [r#""dot""#, r#""dot", cells: []"#] {
        let particles = open(options).step(0.5);
        assert_eq!((particles.names, particles.sides), (vec!["dot".to_owned()], vec![8.]), "{options}");
        near(particles.sparks[0].x, 50., 1e-9);
        near(particles.sparks[0].y, 30., 1e-9);
    }
}

#[test]
fn placement_and_cell_numbers_keep_the_coordinate_limit() {
    for large in ["1.7976931348623157e308", "inf"] {
        let placed = first(&open(&format!(r#"x: "-{large}", y: "nan""#)).sparks(0.));
        assert_eq!([placed.x, placed.y], [-1e9, 50.], "{large}");
        let particles = open(&format!(
            r#"size: "{large}", cells: [["birthRate": "{large}", "velocity": "-{large}", "direction": "{large}", "lifetime": "nan", "size": "nan"]]"#
        )).step(0.5);
        assert_eq!(particles.sides, [1e7], "{large}");
        assert_eq!(particles.sparks.len(), 375, "{large}");
        let angle = 1e7 * PI / 180.;
        let spark = first(&particles.sparks);
        near(spark.x, 50. - angle.cos() * 5e6, 1e-5);
        near(spark.y, 50. - angle.sin() * 5e6, 1e-5);
    }
    for (size, side) in [("nan", 8.), ("inf", 1e7), ("-1e300", -1e7)] {
        assert_eq!(open(&format!(r#"size: "{size}""#)).step(0.).sides, [side]);
    }
}

#[test]
fn moving_or_pausing_particles_does_not_change_what_they_are() {
    let mut screen = page(r#"
state on = true
state moved = false
state shape = "point"
on move() { on = false; moved = true }
on reshape() { on = true; shape = "line" }
VStack {
    Particles(birthRate: 4, velocity: 0, playing: on, x: moved ? 1 : 0.5, y: moved ? 1 : 0.5, width: moved ? 0 : 1, height: moved ? 0 : 1, shape: shape)
        .frame(width: 100, height: 100)
}
"#);
    let before = screen.sparks(0.625);
    assert_eq!(before.len(), 3);
    assert_eq!(screen.send(0.625, "move", &[]).sparks, before);
    assert_eq!(screen.send(0.625, "reshape", &[]).sparks.len(), 1);
    assert_eq!(page("VStack { Particles(birthRate: 4).frame(width: 100, height: 100) }").sparks(0.625).len(), 3);
    assert!(page("VStack { Particles(birthRate: 4, playing: false).frame(width: 100, height: 100) }").sparks(0.625).is_empty());
}

#[test]
fn a_sprite_emitter_without_options_keeps_the_defaults() {
    let mut screen = page(r#"VStack { Particles("dot", engine: "spritekit").foreground("accent").frame(width: 100, height: 100) }"#);
    let particles = screen.step(0.55);
    assert_eq!((particles.names, particles.sides, particles.additive), (vec!["dot".to_owned()], vec![8.], false));
    assert_eq!(particles.sparks.len(), 6);
    let accent = particles.sparks[0].ink;
    near(accent[2], 204. / 255., 0.002);
    for (number, spark) in particles.sparks.iter().enumerate() {
        near(spark.x, 50., 1e-9);
        near(spark.y, 50. - 40. * (0.55 - number as f64 / 10.), 1e-9);
        assert_eq!((spark.scale, spark.turn, spark.ink), (1., 0., accent));
    }
    assert_eq!(screen.sparks(3.05).len(), 20);
    assert!(screen.wakes(100_000.));
}

#[test]
fn sprite_angles_are_degrees_and_ranges_are_full_widths() {
    let left = first(&open(r#"engine: "spritekit", direction: 180"#).sparks(0.5));
    near(left.x, 30., 1e-9);
    near(left.y, 50., 1e-9);
    let falling = first(&open(r#"engine: "spritekit", velocity: 0, spin: -180, xAcceleration: 3, yAcceleration: 5"#).sparks(0.5));
    near(falling.x, 50.375, 1e-9);
    near(falling.y, 50.625, 1e-9);
    near(falling.turn, PI / 2., 1e-9);
    let widest = |options: &str, read: &dyn Fn(&Spark) -> f64| {
        let sparks = open(&format!(r#"engine: "spritekit", birthRate: 400, {options}"#)).sparks(1.);
        sparks[..400].iter().map(read).fold(0., |widest: f64, value| widest.max(value.abs()))
    };
    for (options, limit, read) in [
        ("direction: 0, emissionRange: 90", PI / 4., &(|s: &Spark| (s.y - 50.).atan2(s.x - 50.)) as &dyn Fn(&Spark) -> f64),
        ("velocity: 0, spinRange: 360", PI, &|s| s.turn),
        ("velocity: 0, rangeX: 7", 3.5, &|s| s.x - 50.),
        ("velocity: 0, rangeY: 9", 4.5, &|s| s.y - 50.),
    ] {
        let found = widest(options, read);
        assert!(found <= limit + 1e-9 && found > limit * 0.97, "{options}: {found}");
    }
}

#[test]
fn a_sprite_count_ends_a_burst_only_above_zero_and_stays_bounded() {
    let mut twelve = open(r#"engine: "spritekit", count: 12, lifetime: 100"#);
    assert_eq!(twelve.sparks(1.05).len(), 11);
    assert_eq!(twelve.sparks(50.).len(), 12);
    for count in [r#""nan""#, "-4", "0"] {
        let mut endless = open(&format!(r#"engine: "spritekit", count: {count}"#));
        assert_eq!(endless.sparks(3.05).len(), 20, "{count}");
        assert!(endless.wakes(100_000.), "{count}");
    }
    let mut most = open(r#"engine: "spritekit", count: 5000000000, birthRate: 1000, lifetime: 1"#);
    assert!(most.wakes(999.5));
    assert!(most.wakes(1000.5));
    assert!(!most.wakes(1001.));
}

#[test]
fn sprite_colours_fall_back_to_the_tint_and_a_ramp_replaces_it() {
    let ink = |options: &str, foreground: &str, time| {
        let view = format!(r#"VStack {{ Particles(engine: "spritekit", count: 1, {options}).foreground("{foreground}").frame(width: 100, height: 100) }}"#);
        first(&page(&view).sparks(time)).ink
    };
    let plain = |name| ink("lifetime: 2", name, 0.);
    let [danger, text, accent, card] = ["danger", "text", "accent", "card"].map(plain);
    assert!(danger != text && accent != card && danger != accent);
    assert_eq!(ink(r#"color: "danger""#, "text", 0.), danger);
    let ramp = |time| ink(r#"color: "danger", colors: ["accent", "card"]"#, "text", time);
    assert_eq!(ramp(0.), accent);
    let half = ramp(1.);
    for channel in 0..4 {
        near(half[channel], (accent[channel] + card[channel]) / 2., 1e-9);
    }
}

#[test]
fn sprite_keyframes_are_spread_evenly_unless_each_has_a_time() {
    let at = |options: &str, time| first(&open(&format!(r#"engine: "spritekit", count: 1, lifetime: 1, {options}"#)).sparks(time));
    let timed = "times: [0, 0.2, 1], scales: [1, null, 3], alphas: [1, 0]";
    for (time, scale) in [(0., 1.), (0.1, 0.5), (0.6, 1.5), (0.8, 2.25)] {
        near(at(timed, time).scale, scale, 1e-9);
        near(at(timed, time).ink[3], 1. - time, 1e-9);
    }
    let even = "times: [0, 0.2, 1], scales: [1, 2, 4, 8, 16]";
    for (time, scale) in [(0., 1.), (0.25, 2.), (0.5, 4.), (0.75, 8.), (0.875, 12.)] {
        near(at(even, time).scale, scale, 1e-9);
    }
    assert_eq!(at("scales: [3]", 0.5).scale, 3.);
    assert_eq!(at("scales: 2", 0.5).scale, 1.);
}

#[test]
fn the_page_draws_sprite_options_and_releases_them_when_hidden() {
    let mut screen = page(r##"
state sprite = true
on hide() { sprite = false }
ZStack(alignment: .topLeading) {
    if sprite { Particles(engine: "spritekit", birthRate: 20, yAcceleration: 5, colors: ["#ff0000", "#0000ff"], scales: [1, 0.2], field: "vortex").frame(width: 80, height: 80) }
}
"##);
    let mut shown = screen.sparks(1.);
    shown.sort_by(|a, b| a.scale.total_cmp(&b.scale));
    let [old, young] = [shown[0], shown[shown.len() - 1]];
    assert!(shown.len() > 5);
    assert!(old.scale < 0.8);
    assert!(young.ink[0] - young.ink[2] > old.ink[0] - old.ink[2]);
    assert!(old.y < 40., "particles rise unless told otherwise");
    assert!((old.x - 40.).abs() > 0.5, "the vortex turns them");
    screen.play(1., &[Event::Handler("hide", &[])]);
    assert!(screen.found().is_none());
}

#[test]
fn sprite_particles_follow_the_frame_and_playing_without_restarting() {
    let mut screen = page(r#"
state w = 80
state px = 0.5
state on = true
on width(v) { w = v }
on place(v) { px = v }
on play(v) { on = v }
ZStack(alignment: .topLeading) {
    Particles(engine: "spritekit", birthRate: 20, velocity: 0, x: px, y: 0.25, playing: on).frame(width: w, height: 80)
}
"#);
    let mut now = 0.;
    let mut places = |name: &str, value, seconds| {
        screen.send(now, name, &[value]);
        now += seconds;
        let mut found: Vec<_> = screen.sparks(now).iter().map(|spark| [spark.x, spark.y]).collect();
        found.sort_by(|a, b| a[0].total_cmp(&b[0]));
        found.dedup();
        found
    };
    assert_eq!(places("width", Input::Int(80), 0.5), [[40., 20.]]);
    assert_eq!(places("width", Input::Int(200), 0.5), [[40., 20.], [100., 20.]]);
    assert_eq!(places("place", Input::Double(0.25), 0.5), [[40., 20.], [50., 20.], [100., 20.]]);
    assert!(!places("play", Input::Bool(false), 0.25).is_empty());
    assert!(places("play", Input::Bool(false), 3.).is_empty());
    assert_eq!(places("play", Input::Bool(true), 0.5), [[50., 20.]]);
}

#[test]
fn sprite_particles_follow_the_foreground_colour() {
    let mut screen = page(r##"
state blue = false
on recolour() { blue = true }
ZStack(alignment: .topLeading) {
    Particles(engine: "spritekit", birthRate: 20, yAcceleration: 5, scales: [1, 0.5]).color(blue ? "#0000ff" : "#ff0000").frame(width: 80, height: 80)
}
"##);
    let red = screen.sparks(0.5);
    let age = (1. - red[0].scale) / 0.25;
    assert!(age > 0.4);
    near(red[0].y, 40. - 40. * age + 2.5 * age * age, 1e-6);
    assert_eq!(red.last().unwrap().ink, [1., 0., 0., 1.]);
    screen.send(0.5, "recolour", &[]);
    assert_eq!(screen.sparks(1.).last().unwrap().ink, [0., 0., 1., 1.]);
}

#[test]
fn a_page_under_an_effect_budget_leaves_its_emitters_to_the_host() {
    let live = |now| Surface { renders_frames: false, ..surface(now, false) };
    let budget = loom_runtime::display::EmitterBudget { seconds: 0.5, lifetime: 2., particles: 300. };
    let sources = [
        source("birthRate: 40, lifetime: 1"),
        "Rect().frame(width: 100, height: 100).particles(birthRate: 40, lifetime: 1)".to_owned(),
    ];
    for source in sources {
        let mut screen = page(&source);
        screen.page.set_native_loops();
        screen.page.step(&[], &[], live(1.), &mut Blank).unwrap();
        assert!(screen.has_layer(), "{source}");
        screen.page.set_hosts_emitters(Some(budget));
        screen.page.step(&[], &[], live(2.), &mut Blank).unwrap();
        assert!(!screen.has_layer(), "{source}");
        screen.page.set_hosts_emitters(None);
        screen.page.step(&[], &[], live(3.), &mut Blank).unwrap();
        assert!(screen.has_layer(), "{source}");
    }
}
