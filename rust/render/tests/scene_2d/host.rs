use super::*;
use loom_runtime::{
    display::{Scene, physics_plans::Usage},
    model::{SlotId, Value},
    session::Session,
    values::Values,
};

fn physics_surface() -> Surface {
    Surface {
        renders_frames: true,
        app_active: true,
        ..surface(400., 600.)
    }
}

struct Lab<'a> {
    page: Page<'a>,
    surface: Surface,
}
impl<'a> Lab<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self::open(bytes, Trust::App)
    }
    fn open(bytes: &'a [u8], trust: Trust) -> Self {
        let surface = physics_surface();
        let page = Page::open_bytes(bytes, trust, &[], &[], surface, &mut Host).unwrap();
        Self { page, surface }
    }
    fn session(&self) -> &Session<'a> {
        self.page.snapshot().unwrap().session
    }
    fn scene(&self) -> &Scene {
        self.page.snapshot().unwrap().display.drawing().unwrap()
    }
    fn usage(&self) -> Usage {
        self.scene().physics_usage().unwrap()
    }
    fn update(&mut self, events: &[Event<'_>]) {
        self.page
            .step(events, &[], self.surface, &mut Host)
            .unwrap();
    }
    fn run(&mut self, frames: u32) {
        for _ in 0..frames {
            self.surface.now += 1. / 60.;
            self.update(&[]);
        }
    }
    fn set(&mut self, slot: u32, value: Input<'_>) {
        self.update(&[Event::Set(SlotId(slot), value)]);
    }
    fn act(&self, name: &str, args: &[Input<'_>]) {
        self.session()
            .scene_call(name, args, true, |_, _| ())
            .unwrap()
    }
    fn body(&self, name: &str, key: &str) -> f64 {
        self.session()
            .scene_call("p2d.body", &[Input::Text(name)], false, |v, b| {
                v.double(field(v, b, key)).unwrap()
            })
            .unwrap()
    }
    fn place(&self, name: &str) -> [f64; 2] {
        ["x", "y"].map(|k| self.body(name, k))
    }
}
fn field(v: Values<'_>, record: Value, key: &str) -> Value {
    let Value::Record(id) = record else {
        panic!("no record for {key}")
    };
    let (keys, values) = v.record(id).unwrap();
    values[keys
        .iter()
        .position(|k| v.string(*k).unwrap() == key)
        .unwrap()]
}
fn text(v: Values<'_>, value: Value) -> String {
    let Value::String(id) = value else {
        panic!("expected text")
    };
    v.string(id).unwrap().to_owned()
}
fn list<'a>(v: Values<'a>, value: Value) -> &'a [Value] {
    let Value::List(id) = value else {
        panic!("expected a list")
    };
    v.list(id).unwrap()
}

#[test]
fn the_clock_steps_at_its_rate_and_drops_what_is_late() {
    let bytes = compile(
        r#"Physics(gravity: [0, 0], hz: 60) { Rect().frame(width: 20, height: 20).offset(x: 50, y: 50).body(.dynamic, velocity: [60, 0]).id("a") }.frame(width: 400, height: 600)"#,
    );
    let mut lab = Lab::new(&bytes);
    for (dt, steps) in [(1. / 120., 0), (1. / 120., 1), (5., 5)] {
        lab.surface.now += dt;
        lab.update(&[]);
        assert_eq!(lab.usage().steps, steps);
    }
    for dt in [f64::NAN, -1.] {
        let s = Surface {
            now: lab.surface.now + dt,
            ..lab.surface
        };
        let _ = lab.page.step(&[], &[], s, &mut Host);
        assert_eq!(lab.usage().steps, 5);
    }
    let bytes = compile(
        r#"Physics(gravity: [0, 0], hz: 60, timeScale: 0.5) { Rect().frame(width: 20, height: 20).body(.dynamic, velocity: [60, 0]) }.frame(width: 400, height: 600)"#,
    );
    let mut slow = Lab::new(&bytes);
    slow.run(60);
    assert_eq!(slow.usage().steps, 30);
}

#[test]
fn events_are_capped_and_keep_their_order() {
    let bytes = compile(
        r#"
state notes = []
on collide(a,b,speed) { notes = notes + ["collide"] }
on physicsContactBegin(a,b,impulse) { notes = notes + ["physicsContactBegin"] }
on settle() { notes = notes + ["settle"] }
on physicsSleep(id) { notes = notes + ["physicsSleep"] }
Physics(bounds: false) {
    for i in range(20) key i { Rect().frame(width: 10, height: 10).offset(x: i * 20, y: 80).body(.dynamic).id("r\(i)") }
    Rect().frame(width: 400, height: 20).offset(x: 0, y: 100).body(.static).id("floor")
}.frame(width: 400, height: 600)
"#,
    );
    let mut lab = Lab::new(&bytes);
    let notes = |lab: &Lab| {
        let s = lab.session();
        let v = s.values();
        list(v, s.state()[0])
            .iter()
            .map(|&n| text(v, n))
            .collect::<Vec<_>>()
    };
    while notes(&lab).is_empty() && lab.surface.now < 2. {
        lab.run(1);
    }
    let first = notes(&lab);
    assert_eq!(first.iter().filter(|n| *n == "collide").count(), 16);
    assert_eq!(
        first.iter().filter(|n| *n == "physicsContactBegin").count(),
        16
    );
    assert!(first[..16].iter().all(|n| n == "collide"));
    lab.set(0, Input::List(&[]));
    lab.run(180);
    assert_eq!(notes(&lab).last().unwrap(), "settle");
    assert!(!lab.usage().running && !lab.page.snapshot().unwrap().moves_on);
}

#[test]
fn the_pointer_drags_throws_and_reports() {
    let bytes = compile(
        r#"
on drag(id,x,y) {}
on drop(id,x,y,vx,vy) {}
Physics(gravity: [0,0]) {
    Rect().frame(width: 40,height: 40).offset(x: 80,y: 80).body(.dynamic,drag: true).id("card")
    Rect().frame(width: 40,height: 40).offset(x: 300,y: 80).body(.dynamic).id("other")
}.frame(width: 400, height: 600)
"#,
    );
    let mut lab = Lab::new(&bytes);
    assert!(lab.page.physics_pointer(4, [100., 96.]).is_some());
    assert!(lab.page.holds_body());
    for i in 1..=12 {
        let x = (100 + i * 8) as f64;
        let (event, id, data) = lab.page.physics_pointer(5, [x, 96.]).unwrap();
        assert_eq!(
            (event, id.as_str(), data[0], data[1]),
            ("drag", "card", x, 96.)
        );
        lab.run(1);
    }
    assert!(lab.place("card")[0] > 150.);
    let (event, id, data) = lab.page.physics_pointer(6, [196., 96.]).unwrap();
    assert_eq!(
        (event, id.as_str(), data[0], data[1]),
        ("drop", "card", 196., 96.)
    );
    assert!(!lab.page.holds_body());
    let x = lab.place("card")[0];
    lab.run(12);
    assert!(lab.place("card")[0] > x + 30.);
    assert!(lab.page.physics_pointer(5, [0., 0.]).is_none());
    assert!(lab.page.physics_pointer(6, [0., 0.]).is_none());
    assert!(lab.page.physics_pointer(4, [500., 100.]).is_none());
}

#[test]
fn an_untrusted_document_gets_its_limits() {
    let bytes = compile(
        r#"
Physics(gravity: [0,0]) {
    for i in range(300) key i { Rect().frame(width: 4,height: 4).offset(x: (i % 60)*6,y: (i / 60)*6).body(.dynamic).joint(kind: .spring) }
}.frame(width: 400,height: 600)
"#,
    );
    let lab = Lab::open(&bytes, Trust::Untrusted);
    let used = lab.usage();
    assert_eq!((used.bodies, used.joints), (200, 100));
    assert!(!used.paused);
}

#[test]
fn a_budget_is_shared_by_the_containers() {
    let bytes = compile(
        r#"
VStack { for i in range(3) key i {
    Physics {
        Rect().frame(width: 9, height: 9).body(.dynamic)
        Rect().frame(width: 9, height: 9).body(.dynamic)
    }.frame(width: 90, height: 90)
} }
"#,
    );
    let mut limits = budget();
    limits.bodies = 3;
    limits.containers = 2;
    let mut lab = Lab::new(&bytes);
    lab.page.set_physics_budget(Some(limits), input(0));
    lab.update(&[]);
    let used = lab.usage();
    assert_eq!((used.worlds, used.bodies, used.refused), (2, 3, 1));
    assert_eq!(lab.scene().physics_stats().unwrap().1, 3);
}

#[test]
fn the_same_steps_give_the_same_places() {
    let bytes = compile(
        r#"
Physics(seed: 7) {
    for i in range(12) key i { Rect().frame(width: 20, height: 14).offset(x: 40 + i * 9, y: i * 24).rotation(i * 11).body(.dynamic, restitution: 0.4).id("b\(i)") }
}.frame(width: 300, height: 400)
"#,
    );
    let places = || {
        let mut lab = Lab::new(&bytes);
        lab.run(30);
        lab.act("p2d.shake", &[Input::Int(900)]);
        lab.act("p2d.toss", &[Input::Text("b3")]);
        lab.run(60);
        (0..12)
            .map(|i| lab.place(&format!("b{i}")))
            .collect::<Vec<_>>()
    };
    assert_eq!(places(), places());
}

#[test]
fn actions_queries_and_sources() {
    use Input::{Double, Int, Null, Text};
    let bytes = compile(
        r#"
import p2d
state at = [0, 0] from p2d.position("a", 0)
state tilt = 0 from p2d.angle("a", 0)
state all = [:] from p2d.positions(0)
state notes = []
on arrive(id) { notes = notes + ["arrive " + id] }
Physics(gravity: [0, 0]) {
    Rect().frame(width: 40, height: 40).offset(x: 80, y: 80).body(.dynamic).id("a")
    Rect().frame(width: 40, height: 40).offset(x: 280, y: 80).body(.kinematic).id("lift")
}.frame(width: 400, height: 600)
"#,
    );
    let mut lab = Lab::new(&bytes);
    lab.act("p2d.velocity", &[Text("a"), Int(120), Int(0)]);
    lab.act("p2d.spin", &[Text("a"), Int(90)]);
    lab.act(
        "p2d.glide",
        &[Text("lift"), Int(300), Int(200), Double(0.5)],
    );
    lab.run(30);
    assert!((lab.place("a")[0] - 160.).abs() <= 1.);
    assert_eq!(lab.place("lift"), [300., 200.]);
    let s = lab.session();
    let v = s.values();
    let states = s.state();
    assert_eq!(
        list(v, states[3])
            .iter()
            .map(|&s| text(v, s))
            .collect::<Vec<_>>(),
        ["arrive lift"]
    );
    assert!((v.double(list(v, states[0])[0]).unwrap() - 160.).abs() <= 1.);
    assert!((v.double(states[1]).unwrap() - 44.).abs() <= 1.5);
    assert_eq!(list(v, field(v, states[2], "lift")).len(), 3);
    s.scene_call(
        "p2d.pointQuery",
        &[Int(300), Int(200)],
        false,
        |v, result| assert_eq!(text(v, result), "lift"),
    )
    .unwrap();
    s.scene_call(
        "p2d.pointQuery",
        &[Int(20), Int(500)],
        false,
        |_, result| assert_eq!(result, Value::Null),
    )
    .unwrap();
    s.scene_call(
        "p2d.raycast",
        &[Int(300), Int(400), Int(300), Int(100)],
        false,
        |v, ray| {
            assert_eq!(text(v, field(v, ray, "id")), "lift");
            assert!((v.double(field(v, ray, "y")).unwrap() - 220.).abs() <= 0.5);
        },
    )
    .unwrap();
    s.scene_call(
        "p2d.regionQuery",
        &[Int(0), Int(0), Int(400), Int(600)],
        false,
        |v, region| {
            assert_eq!(
                list(v, region)
                    .iter()
                    .map(|&k| text(v, k))
                    .collect::<Vec<_>>(),
                ["a", "lift"]
            );
        },
    )
    .unwrap();
    lab.act("p2d.place", &[Text("a"), Int(60), Int(70), Int(30)]);
    assert_eq!(lab.place("a"), [60., 70.]);
    lab.act("p2d.reset", &[]);
    lab.update(&[]);
    assert_eq!(lab.place("a"), [100., 100.]);
    let libraries = Libraries::standard();
    for bad in [
        &[][..],
        &[Text("a")],
        &[Text("a"), Double(f64::NAN), Double(f64::NAN)],
        &[Text("nobody"), Int(1), Int(1)],
        &[Null, Null, Null],
    ] {
        for function in &libraries.library("p2d").unwrap().functions {
            if function.name != "p2d.reset" {
                for action in [true, false] {
                    let _ = lab
                        .session()
                        .scene_call(&function.name, bad, action, |_, _| ());
                }
            }
        }
    }
    lab.run(12);
    assert!(lab.place("lift")[0].is_finite());
}

#[test]
fn joints_hold_follow_and_break() {
    use loom_runtime::display::Step;
    let bytes = compile(
        r#"
state x = 100
state broken = []
on physicsBreak(id, kind, amount) { broken = broken + [id + " " + kind] }
Physics {
    HStack(spacing: 0) {
        Rect().frame(width: x, height: 20)
        Circle().frame(width: 20, height: 20).body(.dynamic, gravityScale: 0).joint(kind: .spring, hertz: 4).id("held")
    }
    Circle().frame(width: 20, height: 20).offset(x: 250, y: 100).body(.dynamic).joint(kind: .rope, anchor: [260, 40], max: 80, links: 6).id("chain")
    Circle().frame(width: 20, height: 20).offset(x: 350, y: 100).body(.dynamic).joint(kind: .distance, anchor: [360, 60], breakImpulse: 0.0001).id("weak")
}.frame(width: 400, height: 600)
"#,
    );
    let mut lab = Lab::new(&bytes);
    assert_eq!(lab.usage().joints, 10);
    lab.run(60);
    let s = lab.session();
    let v = s.values();
    assert!(
        list(v, s.state()[1])
            .iter()
            .any(|&e| text(v, e) == "weak joint")
    );
    assert_eq!(lab.usage().joints, 9);
    assert!(lab.place("chain")[1] < 135.);
    let scene = lab.scene();
    let chain = scene
        .commands
        .iter()
        .find_map(|c| match c.step {
            Step::Path {
                path,
                stroke: Some(_),
                ..
            } => scene.outline(path),
            _ => None,
        })
        .unwrap();
    assert_eq!(chain.with_prefix(|_, points, _| points.len()), Some(7));
    lab.set(0, Input::Int(160));
    lab.run(120);
    assert!((lab.place("held")[0] - 170.).abs() <= 2.);
}

#[test]
fn a_joint_with_one_limit_is_held_on_that_side_only() {
    let bytes = compile(
        r#"
Physics {
    Rect().frame(width: 20, height: 20).offset(x: 50, y: 100).body(.dynamic).joint(kind: .prismatic, anchor: [60, 110], axis: [0, 1], upper: 60).id("lift")
    Rect().frame(width: 20, height: 20).offset(x: 150, y: 100).body(.dynamic, gravityScale: -1).joint(kind: .prismatic, anchor: [160, 110], axis: [0, 1], lower: -40).id("float")
    Rect().frame(width: 80, height: 10).offset(x: 250, y: 100).body(.dynamic).joint(kind: .revolute, anchor: [250, 105], at: [-40, 0], upper: 30).id("flap")
    Rect().frame(width: 20, height: 20).offset(x: 200, y: 100).body(.dynamic).joint(kind: .prismatic, anchor: [210, 110], axis: [0, 1], lower: -40).id("sink")
    Rect().frame(width: 20, height: 20).offset(x: 350, y: 100).body(.dynamic, gravityScale: -1).joint(kind: .prismatic, anchor: [360, 110], axis: [0, 1], upper: 60).id("rise")
}.frame(width: 400, height: 600)
"#,
    );
    let mut lab = Lab::new(&bytes);
    assert_eq!(lab.usage().joints, 5);
    lab.run(180);
    for (name, y) in [
        ("lift", 170.),
        ("float", 70.),
        ("flap", 125.),
        ("sink", 590.),
        ("rise", 10.),
    ] {
        assert!((lab.place(name)[1] - y).abs() <= 2., "{name}");
    }
}

fn turn(degrees: f64) -> f64 {
    (degrees + 180.).rem_euclid(360.) - 180.
}

#[test]
fn a_joint_with_one_limit_turns_freely_past_half_a_turn() {
    for joint in [
        "motor: 90, lower: -40",
        "motor: -90, upper: 40",
        "motor: 90, lower: -40, upper: 720",
    ] {
        let bytes = compile(&format!(
            r#"
Physics(gravity: [0, 0]) {{
    Rect().frame(width: 80, height: 10).offset(x: 150, y: 200).body(.dynamic).joint(kind: .revolute, {joint}).id("wheel")
}}.frame(width: 400, height: 600)
"#
        ));
        let mut lab = Lab::new(&bytes);
        let mut last = 0.;
        for _ in 0..360 {
            lab.run(1);
            let angle = lab.body("wheel", "angle");
            assert!(turn(angle - last).abs() < 2., "{joint}");
            last = angle;
        }
    }
}

#[test]
fn placing_a_body_at_an_angle_starts_its_turns_anew() {
    for (limits, motor, seconds, angle, then, expected, base) in [
        ("lower: -40, upper: 2000", 90, 5, 0., -90, -40., 0),
        ("lower: -40", 90, 9, 0., -90, -40., 0),
        ("upper: 400", 90, 3, 0., 90, 400., 0),
        ("lower: -40, upper: 2000", 90, 5, -20., 0, 0., 0),
        ("lower: 0, upper: 270", 0, 0, 200., 0, 0., 0),
        ("lower: -90, upper: 30", 0, 0, 60., 0, -30., 0),
        ("lower: -40, upper: 2000", -90, 6, -43.7, -90, 0., 0),
        ("lower: -40, upper: 2000", 0, 0, -60., 0, 20., 0),
        ("upper: 90", 0, 0, 90.5, 90, 0., 0),
        ("lower: 18", 0, 0, 18., -90, 0., 0),
        ("lower: 0, upper: 355", -90, 3, -3.7, -90, 0., 0),
        ("lower: 0, upper: 270", 0, 0, 740., 0, 0., 0),
        ("lower: 0, upper: 270", 90, 6, -86.3, 90, 0., 0),
        ("lower: -40, upper: 2000", 0, 0, 360., -90, -40., 0),
        ("lower: -40, upper: 2000", 0, 0, 200., -90, -40., 200),
        ("lower: -40, upper: 2000", 0, 0, 170., -90, -20., -170),
        ("lower: 0, upper: 360", 0, 0, 540., -90, -180., 0),
        ("lower: -360, upper: 0", 0, 0, -540., 90, 180., 0),
    ] {
        let bytes = compile(&format!(
            r#"
Physics(gravity: [0, 0]) {{
    Rect().frame(width: 20, height: 20).offset(x: 180, y: 195).rotation({base}).body(.static).id("base")
    Rect().frame(width: 80, height: 10).offset(x: 150, y: 200).rotation({base}).body(.dynamic).joint(kind: .revolute, to: "base", motor: {motor}, {limits}).id("wheel")
}}.frame(width: 400, height: 600)
"#
        ));
        let mut lab = Lab::new(&bytes);
        assert_eq!(lab.usage().joints, 1);
        lab.run(60 * seconds);
        let [x, y] = lab.place("wheel");
        lab.act(
            "p2d.place",
            &[
                Input::Text("wheel"),
                Input::Double(x),
                Input::Double(y),
                Input::Double(angle),
            ],
        );
        lab.act("p2d.motor", &[Input::Text("wheel"), Input::Int(then)]);
        let (mut last, mut turned) = (angle, 0.);
        for _ in 0..480 {
            lab.run(1);
            let now = lab.body("wheel", "angle");
            turned += turn(now - last);
            last = now;
        }
        assert!(
            (turned - expected).abs() <= 7.,
            "{limits} at {angle}, turned {turned} expected {expected}"
        );
    }
}

impl Lab<'_> {
    fn id(&self, name: &str) -> loom_runtime::identity::InstanceId {
        let index = self.page.named_instance(name).unwrap();
        self.session().instances()[index as usize].identity
    }
    fn frame(&mut self, name: &str) -> loom_runtime::model::Frame {
        self.page
            .unposed_frame(self.page.named_instance(name).unwrap())
            .unwrap()
    }
}

#[test]
fn the_camera_follows_its_target_and_moves_the_pointer() {
    let bytes = compile(
        r#"
import p2d
state on = true
state camera = true
VStack { if on {
    Physics(gravity: [0, 0], bounds: false, camera: camera ? .follow("hero", zoom: 2, smoothing: 0) : null) {
        Rect().frame(width: 10, height: 10).offset(x: 295, y: 195).body(.dynamic, drag: true).id("hero")
    }.frame(width: 100, height: 80).id("world")
} }
"#,
    );
    let mut lab = Lab::new(&bytes);
    let world = lab.id("world");
    assert_eq!(lab.scene().body_camera(world), Some([-550., -360., 2.]));
    assert_eq!(
        lab.scene()
            .body_camera(lab.session().instances()[0].identity),
        None
    );
    lab.session()
        .scene_call("p2d.camera", &[], false, |v, r| {
            assert_eq!(
                ["x", "y", "w", "h"].map(|k| v.double(field(v, r, k)).unwrap()),
                [275., 180., 50., 40.]
            );
        })
        .unwrap();
    let frame = lab.frame("world");
    assert!(
        lab.page
            .physics_pointer(4, [frame.x + 50., frame.y + 40.])
            .is_some()
    );
    assert!(lab.page.holds_body());
    lab.page.physics_pointer(7, [0., 0.]);
    assert!(!lab.page.holds_body());
    lab.act(
        "p2d.velocity",
        &[Input::Text("hero"), Input::Int(60), Input::Int(0)],
    );
    lab.run(30);
    let x = lab.place("hero")[0];
    assert!((x - 330.).abs() <= 1.5);
    assert!((lab.scene().body_camera(world).unwrap()[0] - (50. - x * 2.)).abs() <= 3.);
    lab.set(0, Input::Bool(false));
    lab.set(0, Input::Bool(true));
    assert!(lab.scene().body_camera(lab.id("world")).is_some());
    lab.set(1, Input::Bool(false));
    assert_eq!(lab.scene().body_camera(lab.id("world")), None);
    lab.session()
        .scene_call("p2d.camera", &[], false, |_, v| assert_eq!(v, Value::Null))
        .unwrap();
}

#[test]
fn a_still_camera_moves_with_its_point_and_lets_the_clock_rest() {
    let bytes = compile(
        r#"
import p2d
state x = 100
VStack { Physics(bounds: false, paused: true, camera: .fixed(at: [x, 50])) { Rect().frame(width: 10, height: 10).body(.dynamic) }.frame(width: 100, height: 100).id("world") }
"#,
    );
    let mut lab = Lab::new(&bytes);
    let world = lab.id("world");
    assert_eq!(lab.scene().body_camera(world), Some([-50., 0., 1.]));
    lab.set(0, Input::Int(300));
    assert_eq!(lab.scene().body_camera(world), Some([-250., 0., 1.]));
    assert!(!lab.page.snapshot().unwrap().moves_on);
}

#[test]
fn removing_the_container_empties_the_world() {
    let bytes = compile(
        r#"state on = true
VStack { if on { Physics { Rect().frame(width: 10, height: 10).body(.dynamic) }.frame(width: 90, height: 90) } }"#,
    );
    let mut lab = Lab::new(&bytes);
    for show in [true, false, true] {
        lab.set(0, Input::Bool(show));
        let (worlds, bodies, _, _, _, running) = lab
            .page
            .snapshot()
            .unwrap()
            .display
            .drawing()
            .and_then(|s| s.physics_stats())
            .unwrap_or_default();
        assert_eq!((worlds, bodies), (usize::from(show), 2 * usize::from(show)));
        assert_eq!(running, show);
        assert_eq!(lab.page.snapshot().unwrap().moves_on, show);
    }
}

#[test]
fn bodies_move_with_their_views_when_the_direction_changes() {
    let bytes = compile(
        r#"
VStack {
    Physics(gravity: [0, 0], alignment: .top) {
        Rectangle().frame(width: 100, height: 20).offset(x: 60, y: 200).body(.static).id("wall")
        Rectangle().frame(width: 100, height: 20).offset(x: 60, y: 240).body(.kinematic).id("lift")
    }.frame(width: 300, height: 300)
}
"#,
    );
    let mut lab = Lab::new(&bytes);
    for (rtl, x) in [(false, 210.), (true, 90.)] {
        lab.surface.right_to_left = rtl;
        lab.update(&[]);
        for name in ["wall", "lift"] {
            assert_eq!(lab.place(name)[0], x, "{name} right to left {rtl}");
            assert_eq!(lab.scene().body_displacement(lab.id(name)), Some([0., 0.]));
        }
        assert_eq!(lab.usage().bodies, 2);
    }
}

fn paths(lab: &Lab) -> Vec<(Vec<[f64; 2]>, Option<f64>)> {
    use loom_runtime::display::Step;
    lab.scene()
        .commands
        .iter()
        .filter_map(|c| {
            let Step::Path { path, stroke, .. } = c.step else {
                return None;
            };
            lab.scene()
                .outline(path)?
                .with_prefix(|_, points, _| (points.to_vec(), stroke.map(|s| s.width)))
        })
        .collect()
}

#[test]
fn every_soft_kind_falls_keeps_its_shape_and_rests() {
    let bytes = compile(
        r#"
import p2d
state sleeps = []
on physicsSleep(id) { sleeps = sleeps + [id] }
Physics(gravity: [0, 900]) {
    Circle().frame(width: 60, height: 60).offset(x: 20, y: 20).body(.soft).id("soft")
    Rect().frame(width: 60, height: 8).offset(x: 120, y: 20).body(.rope).id("rope")
    Rect().frame(width: 60, height: 60).offset(x: 200, y: 20).body(.cloth, pinned: true).id("cloth")
    Rect().frame(width: 40, height: 40).offset(x: 300, y: 20).body(.fluid, particles: 12).id("fluid")
}.frame(width: 400, height: 300)
"#,
    );
    let mut lab = Lab::new(&bytes);
    assert_eq!(lab.usage().bodies, 0);
    for name in ["soft", "rope", "cloth", "fluid"] {
        assert!(lab.scene().body_pose(lab.id(name)).is_some());
    }
    let start = lab.place("soft")[1];
    lab.run(60);
    assert!(lab.place("soft")[1] > start + 100.);
    let forms = paths(&lab);
    let [
        (fluid, None),
        (threads, Some(cloth)),
        (_, Some(rope)),
        (outline, None),
    ] = forms.as_slice()
    else {
        panic!("unexpected forms")
    };
    assert!(outline.len() > 7 && threads.len() > 8);
    assert_eq!(*cloth, 2.);
    assert!(*rope > 0.);
    assert_eq!(fluid.len(), 12 * 17);
    let drops = fluid.chunks_exact(17).map(|p| {
        let r = p[4][0] - p[0][0];
        assert!(r > 0.);
        [p[0][0], p[0][1] + r]
    });
    for [x, y] in outline.iter().copied().chain(drops) {
        assert!((0.0..=400.).contains(&x) && (0.0..=300.).contains(&y));
    }
    lab.run(1200);
    assert!(!lab.page.snapshot().unwrap().moves_on);
    let s = lab.session();
    let v = s.values();
    assert!(list(v, s.state()[0]).iter().any(|&x| text(v, x) == "soft"));
    let pose = lab.scene().body_pose(lab.id("soft")).unwrap();
    let place = lab.place("soft");
    let frame = lab.frame("soft");
    assert!((frame.x + frame.width / 2. + pose[0] - place[0]).abs() <= 0.01);
    assert!((frame.y + frame.height / 2. + pose[1] - place[1]).abs() <= 0.01);
}

#[test]
fn a_soft_body_is_found_pushed_and_dragged_where_it_is() {
    let bytes = compile(
        r#"
import p2d
state wakes = []
on physicsWake(id) { wakes = wakes + [id] }
Physics(gravity: [0, 0]) {
    Circle().frame(width: 60, height: 60).offset(x: 20, y: 20).body(.soft, drag: true).id("soft")
}.frame(width: 400, height: 300)
"#,
    );
    let mut lab = Lab::new(&bytes);
    let hit = |lab: &Lab, x, y| {
        lab.session()
            .scene_call(
                "p2d.pointQuery",
                &[Input::Int(x), Input::Int(y)],
                false,
                |v, a| matches!(a, Value::String(_)) && text(v, a) == "soft",
            )
            .unwrap()
    };
    lab.run(480);
    assert!(!lab.page.snapshot().unwrap().moves_on);
    assert!(hit(&lab, 50, 50));
    assert!(!hit(&lab, 200, 200));
    lab.act(
        "p2d.place",
        &[Input::Text("soft"), Input::Int(200), Input::Int(150)],
    );
    lab.run(6);
    let s = lab.session();
    let v = s.values();
    assert!(list(v, s.state()[0]).iter().any(|&x| text(v, x) == "soft"));
    assert!((lab.place("soft")[0] - 200.).abs() <= 2.);
    assert!(hit(&lab, 200, 150));
    assert!(lab.page.physics_pointer(4, [200., 150.]).is_some());
    assert!(lab.page.physics_pointer(5, [300., 150.]).is_some());
    lab.run(60);
    assert!(lab.place("soft")[0] > 260.);
    assert!(lab.page.physics_pointer(6, [300., 150.]).is_some());
    lab.run(60);
    let left = lab.place("soft")[0];
    assert!(lab.page.physics_pointer(5, [50., 50.]).is_none());
    lab.run(60);
    assert!((lab.place("soft")[0] - left).abs() <= 1.);
}

#[test]
fn an_untrusted_document_gets_fewer_particles() {
    let bytes = compile(
        r#"
import p2d
Physics {
    Rect().frame(width: 60, height: 60).body(.fluid, particles: 90).id("a")
    Rect().frame(width: 60, height: 60).body(.fluid, particles: 90).id("b")
}.frame(width: 400, height: 300)
"#,
    );
    let lab = Lab::new(&bytes);
    let counts = |lab: &Lab| {
        paths(lab)
            .iter()
            .map(|(path, _)| path.len() / 17)
            .collect::<Vec<_>>()
    };
    assert_eq!(counts(&lab), [90, 90]);
    let limited = Lab::open(&bytes, Trust::Untrusted);
    assert!(counts(&limited).iter().sum::<usize>() <= 96);
}

#[test]
fn removing_a_soft_body_removes_its_shape() {
    let bytes = compile(
        r#"
import p2d
state on = true
Physics(gravity: [0, 900]) {
    if on { Circle().frame(width: 60, height: 60).body(.soft).id("soft") }
}.frame(width: 400, height: 300)
"#,
    );
    let mut lab = Lab::new(&bytes);
    let id = lab.id("soft");
    assert!(lab.scene().body_pose(id).is_some());
    assert_eq!(paths(&lab).len(), 1);
    lab.set(0, Input::Bool(false));
    assert!(lab.scene().body_pose(id).is_none());
    assert!(paths(&lab).is_empty());
    lab.run(30);
    assert!(!lab.page.snapshot().unwrap().moves_on);
}

const RED: [u8; 4] = [0, 0, 255, 255];
const BLUE: [u8; 4] = [255, 0, 0, 255];

fn pictures(lab: &Lab) -> Vec<Vec<u8>> {
    use loom_runtime::display::Step;
    let scene = lab.scene();
    scene
        .commands
        .iter()
        .filter_map(|cmd| {
            let Step::Pixels { picture, .. } = cmd.step else {
                return None;
            };
            let sprite = &scene.pixels[picture as usize];
            let size = sprite.width as usize;
            assert_eq!(sprite.width, sprite.height);
            assert!(matches!(size, 2 | 6));
            let scale = size / 2;
            let mut texels = Vec::new();
            for y in 0..2 {
                for x in 0..2 {
                    let k = (y * size + x) * scale * 4;
                    let color = &sprite.bgra[k..k + 4];
                    for row in 0..scale {
                        let from = k + row * size * 4;
                        assert_eq!(sprite.bgra[from..from + scale * 4], color.repeat(scale));
                    }
                    texels.extend_from_slice(color);
                }
            }
            Some(texels)
        })
        .collect()
}

#[test]
fn sprites_play_their_clips_and_let_the_clock_rest() {
    let source = r##"
import p2d
pixels heroArt(palette: ["r": "#ff0000", "b": "#0000ff"], size: [4, 2], data: "rrbb rrbb")
pixels tiles(palette: ["g": "#00ff00", "w": "#ffffff"], size: [4, 2], data: "gwww gggg")
spritesheet hero(image: "heroArt", frame: 2, clips: [
    "idle": ["frames": [0], "fps": 0],
    "walk": ["frames": [0, 1], "fps": 10, "events": ["1": "step"]],
    "hop": ["frames": [1], "fps": 10, "loop": false]
])
state clip = "idle"
state shown = true
state events = []
on spriteEvent(name, id, clip) { events = events + ["spriteEvent " + name + " " + id + " " + clip] }
on spriteEnd(id, clip) { events = events + ["spriteEnd " + id + " " + clip] }
VStack {
    if shown { Sprite("hero", clip: clip, scale: 3).id("free") }
    Physics(gravity: [0, 0], bounds: false) { Sprite("hero", flip: true).id("still") }.frame(width: 100, height: 100)
}
"##;
    let bytes = compile(source);
    let mut lab = Lab::new(&bytes);
    let frame = lab.frame("free");
    assert_eq!([frame.width, frame.height], [6., 6.]);
    let events = |lab: &Lab| {
        let s = lab.session();
        let v = s.values();
        list(v, s.state()[2])
            .iter()
            .map(|&v0| text(v, v0))
            .collect::<Vec<_>>()
    };
    assert!(lab.scene().next_wake().is_none());
    assert_eq!(pictures(&lab), [RED.repeat(4), RED.repeat(4)]);
    lab.set(0, Input::Text("walk"));
    assert!(lab.scene().next_wake().is_some());
    lab.run(9);
    assert_eq!(pictures(&lab)[0], BLUE.repeat(4));
    assert_eq!(events(&lab), ["spriteEvent step free walk"]);
    lab.run(6);
    assert_eq!(pictures(&lab)[0], RED.repeat(4));
    lab.set(0, Input::Text("idle"));
    lab.run(6);
    assert!(lab.scene().next_wake().is_none());
    lab.set(2, Input::List(&[]));
    lab.act("p2d.play", &[Input::Text("free"), Input::Text("hop")]);
    lab.update(&[]);
    assert_eq!(pictures(&lab), [BLUE.repeat(4), RED.repeat(4)]);
    lab.run(18);
    assert_eq!(events(&lab), ["spriteEnd free hop"]);
    assert!(lab.scene().next_wake().is_none());
    lab.set(1, Input::Bool(false));
    assert!(lab.page.named_instance("free").is_none());
    assert!(lab.page.named_instance("still").is_some());
    assert_eq!(pictures(&lab), [RED.repeat(4)]);
    let bytes = compile(&source.replace("rrbb rrbb", "rbrb rbrb"));
    let flipped = Lab::new(&bytes);
    assert_eq!(
        pictures(&flipped),
        [
            [RED, BLUE].concat().repeat(2),
            [BLUE, RED].concat().repeat(2)
        ]
    );
}

#[test]
fn a_sprite_faces_the_way_its_body_walks() {
    let source = r##"
import p2d
pixels heroArt(palette: ["r": "#ff0000", "b": "#0000ff"], size: [4, 2], data: "rrbb rrbb")
pixels tiles(palette: ["g": "#00ff00", "w": "#ffffff"], size: [4, 2], data: "gwww gggg")
spritesheet hero(image: "heroArt", frame: 2, clips: [
    "idle": ["frames": [0], "fps": 0],
    "walk": ["frames": [0, 1], "fps": 10, "events": ["1": "step"]],
    "hop": ["frames": [1], "fps": 10, "loop": false]
])
Physics(gravity: [0, 0], bounds: false) { Sprite("hero").offset(x: 80, y: 40).body(.dynamic).id("cow") }.frame(width: 100, height: 100)
"##;
    for (art, first, last) in [
        ("rrbb rrbb", [RED, RED], [BLUE, BLUE]),
        ("rbrb rbrb", [RED, BLUE], [BLUE, RED]),
    ] {
        let bytes = compile(&source.replace("rrbb rrbb", art));
        let mut lab = Lab::new(&bytes);
        assert_eq!(pictures(&lab), [first.concat().repeat(2)]);
        lab.act(
            "p2d.steer",
            &[
                Input::Text("cow"),
                Input::Int(20),
                Input::Int(40),
                Input::Int(60),
            ],
        );
        lab.run(9);
        assert_eq!(pictures(&lab), [last.concat().repeat(2)]);
    }
}

use loom_runtime::display::physics_plans::BodyState;

impl Lab<'_> {
    fn rigid(&self, name: &str) -> BodyState {
        self.scene()
            .body_state(self.id(name))
            .unwrap_or_else(|| panic!("missing body {name}"))
    }
}

#[test]
fn bodies_follow_every_change_of_the_page() {
    let bytes = compile(
        r#"
state n = 12
state shift = 0
state wide = 20
state pick = 0
state hide = -1
state kind = 0
state group = 1
state pad = 0
state deep = false
state link = false
state first = 0
state soft = false
VStack(spacing: 0) {
    Rectangle().frame(width: 10, height: 10 + pad)
    Physics(gravity: [0, 900], bounds: true) {
        for i in range(n) key i + first {
            if i % 5 == 4 && deep {
                ZStack { Rectangle().frame(width: wide, height: 18).body(.dynamic).id("b\(i)") }.frame(width: 60, height: 40).offset(x: 20 + i * 22, y: 30)
            } else {
                Rectangle().frame(width: i == pick ? wide : 20, height: 18 + i % 4 * 5)
                    .offset(x: 20 + i * 22 + (i == pick ? shift : 0), y: 40 + (i % 3) * 50 + pad)
                    .body(i % 4 == 0 ? (kind == 1 ? .dynamic : .static) : i % 4 == 1 ? (kind == 2 ? .static : .kinematic) : .dynamic, category: i == pick ? group : 1)
                    .hidden(i == hide).id("b\(i)")
            }
        }
        if link { Rectangle().frame(width: 12, height: 12).offset(x: 200, y: 20).body(.dynamic).joint(.rope, to: "b2", length: 80).id("tail") }
    }.frame(width: 390, height: 320 + pad).id("room")
}
"#,
    );
    let mut lab = Lab::new(&bytes);
    let mut seed = 5u64;
    let mut pick = |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) % n) as i64
    };
    let mut state = [12i64, 0, 20, 0, -1, 0, 1, 0, 0, 0, 0];
    for step in 0..400 {
        let slot = pick(11) as usize;
        let next = match slot {
            0 => pick(17),
            1 => pick(60) - 30,
            2 => 8 + pick(40),
            3 => pick(14),
            4 => pick(16) - 2,
            5 => pick(3),
            6 => 1 + pick(3),
            7 => pick(3) * 7,
            8 | 9 => i64::from(pick(2) == 0),
            _ => pick(4),
        };
        state[slot] = next;
        let value = if matches!(slot, 8 | 9) {
            Input::Bool(next != 0)
        } else {
            Input::Int(next)
        };
        if pick(3) == 0 {
            lab.act(
                "p2d.place",
                &[
                    Input::Text(&format!("b{}", pick(12))),
                    Input::Int(pick(300)),
                    Input::Int(pick(300)),
                ],
            );
        }
        if pick(4) == 0 {
            lab.surface.now += 1. / 60.;
        }
        lab.set(slot as u32, value);
        let [
            n,
            shift,
            wide,
            picked,
            hide,
            kind,
            group,
            pad,
            deep,
            link,
            _,
        ] = state;
        let room = lab.frame("room");
        let mut ids = std::collections::BTreeSet::new();
        for i in 0..n + link {
            let tail = i == n;
            let nested = !tail && i % 5 == 4 && deep != 0;
            let name = if tail {
                "tail".to_owned()
            } else {
                format!("b{i}")
            };
            if !tail && !nested && i == hide {
                if let Some(at) = lab.page.named_instance(&name) {
                    assert!(
                        lab.scene()
                            .body_state(lab.session().instances()[at as usize].identity)
                            .is_none()
                    );
                }
                continue;
            }
            let frame = lab.frame(&name);
            let b = lab.rigid(&name);
            assert!(ids.insert(b.id), "{step} {name}");
            assert_eq!(b.world, lab.id("room"));
            let expected = if tail {
                [12., 12.]
            } else if nested {
                [wide as f64, 18.]
            } else {
                [
                    if i == picked { wide as f64 } else { 20. },
                    (18 + i % 4 * 5) as f64,
                ]
            };
            assert_eq!(b.size, [frame.width, frame.height], "{step} {name}");
            assert_eq!(b.size, expected, "{step} {name}");
            let class = if tail || nested {
                "Dynamic"
            } else {
                match i % 4 {
                    0 if kind != 1 => "Static",
                    1 if kind == 2 => "Static",
                    1 => "Kinematic",
                    _ => "Dynamic",
                }
            };
            assert_eq!(format!("{:?}", b.kind), class, "{step} {name}");
            assert_eq!(
                b.category,
                if !tail && !nested && i == picked {
                    group as u32
                } else {
                    1
                }
            );
            assert_eq!(b.links, usize::from(tail));
            let base = [
                frame.x + frame.width / 2. - room.x,
                frame.y + frame.height / 2. - room.y,
            ];
            assert_eq!(b.layout, base, "{step} {name}");
            let offset = if tail {
                [200., 20.]
            } else if nested {
                [0., 0.]
            } else {
                [
                    (20 + i * 22 + if i == picked { shift } else { 0 }) as f64,
                    (40 + i % 3 * 50 + pad) as f64,
                ]
            };
            let place = [0, 1].map(|j| (base[j] + offset[j]) as f32 / b.scale);
            assert_eq!(b.start, place.map(|v| v * b.scale), "{step} {name}");
            if class == "Static" {
                assert_eq!(b.position, place, "{step} {name}");
            }
        }
        assert_eq!(lab.usage().bodies, ids.len(), "step {step}, slot {slot}");
    }
}

#[test]
fn a_body_gets_the_new_size_that_its_parent_gives_it() {
    let bytes = compile(
        r#"
state inset = 0
Physics(gravity: [0, 0]) {
    ZStack { Rectangle().frame(maxWidth: 1000, height: 20).body(.static).id("bar") }.padding(horizontal: inset).frame(width: 200, height: 40)
}.frame(width: 400, height: 300)
"#,
    );
    let mut lab = Lab::new(&bytes);
    let at = lab.place("bar");
    assert_eq!(lab.rigid("bar").size, [200., 20.]);
    lab.set(0, Input::Int(30));
    assert_eq!(lab.rigid("bar").size, [140., 20.]);
    assert_eq!(lab.place("bar"), at);
}

#[test]
fn an_unchanged_body_survives_a_sibling_edit() {
    let bytes = compile(
        r#"
state tail = 0
Physics(gravity: [0, 0]) {
    Rectangle().frame(width: 10, height: 10).offset(x: 20, y: 20).body(.dynamic).id("still")
    Rectangle().frame(width: 10, height: 10).offset(x: 60 + tail, y: 20).body(.dynamic).id("other")
}.frame(width: 400, height: 300)
"#,
    );
    let mut lab = Lab::new(&bytes);
    let before = lab.rigid("still");
    let moved = lab.rigid("other");
    lab.set(0, Input::Int(5));
    let after = lab.rigid("still");
    assert_eq!(
        (after.id, after.order, after.start, after.links),
        (before.id, before.order, before.start, before.links)
    );
    assert_eq!(lab.rigid("other").start[0], moved.start[0] + 5.);
}

#[test]
fn a_kinematic_body_and_a_joint_follow_their_views() {
    let bytes = compile(
        r#"
state x = 0
state holder = "lift"
Physics(gravity: [0, 0]) {
    Rectangle().frame(width: 20, height: 20).offset(x: 40 + x, y: 100).body(.kinematic).id("lift")
    Rectangle().frame(width: 20, height: 20).offset(x: 40, y: 200).body(.static).id("floor")
    Rectangle().frame(width: 10, height: 10).offset(x: 200, y: 100).body(.dynamic).joint(.rope, to: holder, length: 60).id("load")
}.frame(width: 400, height: 300)
"#,
    );
    let mut lab = Lab::new(&bytes);
    let bodies = |lab: &Lab| ["lift", "floor", "load"].map(|key| lab.rigid(key).id);
    let before = bodies(&lab);
    assert_eq!(lab.rigid("load").target, Some(before[0]));
    lab.set(0, Input::Int(70));
    assert_eq!(lab.place("lift"), [120., 110.]);
    lab.set(1, Input::Text("floor"));
    assert_eq!(bodies(&lab), before);
    assert_eq!(lab.rigid("load").target, Some(before[1]));
}

#[test]
fn the_first_of_two_bodies_with_one_id_answers_also_after_a_rename() {
    let bytes = compile(
        r#"
state name = "one"
Physics(gravity: [0, 0]) {
    Rectangle().frame(width: 10, height: 10).offset(x: 20, y: 20).body(.dynamic).id(name)
    Rectangle().frame(width: 10, height: 10).offset(x: 120, y: 20).body(.dynamic).id("two")
    Rectangle().frame(width: 10, height: 10).offset(x: 220, y: 20).body(.dynamic).id("two")
}.frame(width: 400, height: 300)
"#,
    );
    let mut lab = Lab::new(&bytes);
    let missing = |lab: &Lab, name: &str| {
        lab.session()
            .scene_call("p2d.body", &[Input::Text(name)], false, |_, a| {
                a == Value::Null
            })
            .unwrap()
    };
    assert_eq!(lab.place("two"), [125., 25.]);
    assert!(missing(&lab, "three"));
    lab.set(0, Input::Text("two"));
    assert_eq!(lab.place("two"), [25., 25.]);
    assert!(missing(&lab, "one"));
    lab.act(
        "p2d.velocity",
        &[Input::Text("two"), Input::Int(60), Input::Int(0)],
    );
    lab.run(30);
    let mut bodies = lab
        .session()
        .instances()
        .iter()
        .filter_map(|e| lab.scene().body_state(e.identity))
        .collect::<Vec<_>>();
    bodies.sort_by_key(|b| b.order);
    assert_eq!(
        bodies
            .iter()
            .map(|b| b.velocity[0] > 0.)
            .collect::<Vec<_>>(),
        [true, false, false]
    );
}

#[test]
fn a_broken_body_is_whole_again_in_another_world() {
    let bytes = compile(
        r#"
state front = false
state first = true
VStack {
    if front { Physics { Rect().frame(width: 9, height: 9).body(.dynamic).id("new") }.frame(width: 90, height: 90) }
    if first { Physics { Rect().frame(width: 9, height: 9).body(.dynamic).id("old") }.frame(width: 90, height: 90) }
    Physics {
        Rect().frame(width: 9, height: 9).body(.breakable, breakImpulse: 0.00001).id("cup")
        Rect().frame(width: 9, height: 9).offset(x: 40).body(.dynamic).id("lid")
    }.frame(width: 90, height: 90)
}
"#,
    );
    let mut lab = Lab::new(&bytes);
    let mut limits = budget();
    limits.containers = 2;
    lab.page.set_physics_budget(Some(limits), input(0));
    lab.update(&[]);
    let cup = lab.id("cup");
    let lid = lab.id("lid");
    assert!(lab.scene().body_pose(cup).is_some());
    assert_eq!(lab.rigid("cup").world, lab.rigid("lid").world);
    assert_ne!(lab.rigid("cup").world, lab.rigid("old").world);
    lab.run(60);
    assert!(lab.scene().broken_body(cup));
    assert!(lab.scene().body_pose(cup).is_none());
    assert!(lab.scene().body_pose(lid).is_some());
    lab.set(0, Input::Bool(true));
    for key in [cup, lid] {
        assert!(!lab.scene().broken_body(key));
        assert!(lab.scene().body_pose(key).is_none());
    }
    assert_eq!(lab.usage().worlds, 2);
    assert_ne!(lab.rigid("new").world, lab.rigid("old").world);
    lab.set(1, Input::Bool(false));
    assert_eq!(lab.id("cup"), cup);
    assert_eq!(lab.id("lid"), lid);
    assert_eq!(lab.usage().worlds, 2);
    assert_ne!(lab.rigid("new").world, lab.rigid("cup").world);
    assert_eq!(lab.rigid("cup").world, lab.rigid("lid").world);
    for key in [lab.id("new"), cup, lid] {
        assert!(!lab.scene().broken_body(key));
        assert!(lab.scene().body_pose(key).is_some());
    }
}

#[test]
fn every_body_is_found_in_its_own_world_among_many() {
    let bytes = compile(
        r#"
state shown = range(20)
VStack {
    for w in shown key w {
        Physics(gravity: [0, 100 + w * 40]) {
            Rect().frame(width: 8, height: 8).offset(x: w).body(.dynamic, velocity: [w * 3, 0]).id("box\(w)")
            Rect().frame(width: 8, height: 8).offset(x: 20).body(.breakable, breakImpulse: 0.00001).id("cup\(w)")
            Circle().frame(width: 20, height: 20).offset(x: 40).body(.soft, particles: 8).id("soft\(w)")
            Rect().frame(width: 8, height: 8).id("plain\(w)")
        }.frame(width: 90, height: 60)
    }
}
"#,
    );
    let mut lab = Lab::new(&bytes);
    let collect = |lab: &Lab, shown: &[i64]| {
        let mut all = Vec::new();
        for &w in shown {
            for kind in ["box", "cup", "soft", "plain"] {
                all.push((lab.id(&format!("{kind}{w}")), w, kind));
            }
        }
        all
    };
    let mut elements = collect(&lab, &(0..20).collect::<Vec<_>>());
    assert_eq!(elements.len(), 80);
    assert_eq!(lab.usage().worlds, 16);
    for shown in [
        (0..20).collect::<Vec<_>>(),
        (3..20).collect(),
        vec![19, 0, 5, 18, 7],
        vec![7],
        (0..20).rev().collect(),
    ] {
        lab.set(
            0,
            Input::List(&shown.iter().copied().map(Input::Int).collect::<Vec<_>>()),
        );
        let current = collect(&lab, &shown);
        elements.extend_from_slice(&current);
        for _ in 0..4 {
            lab.run(5);
            let mut worlds = std::collections::BTreeSet::new();
            let mut poses = 0;
            let mut broken = 0;
            let active = &current[..shown.len().min(16) * 4];
            for &(id, world, kind) in elements.iter().chain(elements.iter().rev()) {
                let posed = lab.scene().body_pose(id).is_some();
                let gone = lab.scene().broken_body(id);
                assert!(!gone || kind == "cup");
                assert!(!gone || !posed);
                assert_eq!(
                    posed || gone,
                    kind != "plain" && active.contains(&(id, world, kind)),
                    "{world} {kind} {shown:?}"
                );
                if posed && kind != "soft" {
                    let expected = lab.rigid(&format!("box{world}")).world;
                    assert_eq!(lab.scene().body_state(id).unwrap().world, expected);
                } else {
                    assert!(lab.scene().body_state(id).is_none());
                }
            }
            for &(id, _, kind) in active {
                poses += usize::from(lab.scene().body_pose(id).is_some());
                broken += usize::from(lab.scene().broken_body(id));
                if kind == "box" {
                    assert!(worlds.insert(lab.scene().body_state(id).unwrap().world.0));
                }
            }
            assert_eq!(worlds.len(), shown.len().min(16));
            assert_eq!(poses + broken, worlds.len() * 3);
        }
    }
    let shown = collect(&lab, &(0..20).rev().collect::<Vec<_>>());
    let poses = shown
        .iter()
        .filter(|(id, _, _)| lab.scene().body_pose(*id).is_some())
        .count();
    let broken = shown
        .iter()
        .filter(|(id, _, _)| lab.scene().broken_body(*id))
        .count();
    assert_eq!(poses + broken, 48);
    assert!(broken > 0);
}

#[test]
fn letters_stay_views_without_a_body_on_a_portable_host() {
    struct PlainText;
    impl AccessHost for PlainText {}
    impl TextHost for PlainText {
        fn text(&mut self, item: TextItem<'_>, _: f64) -> TextAnswer {
            TextAnswer {
                size: Size {
                    width: 10. * item.text.chars().count() as f64,
                    height: 16.,
                },
                reusable: true,
            }
        }
        fn image(&mut self, _: &str) -> Size {
            Size {
                width: 0.,
                height: 0.,
            }
        }
    }
    let bytes = compile(
        r#"
import p2d
Physics {
    Text("hop").letters().id("word")
    Rect().frame(width: 10, height: 10).body(.dynamic).id("box")
}.frame(width: 200, height: 200)
"#,
    );
    let mut s = physics_surface();
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut PlainText).unwrap();
    let mut limits = budget();
    limits.particles = 0;
    limits.seconds = 60.;
    page.set_physics_budget(Some(limits), input(0));
    page.step(&[], &[], s, &mut PlainText).unwrap();
    let snap = page.snapshot().unwrap();
    let scene = snap.display.drawing().unwrap();
    let id = |name| snap.session.instances()[page.named_instance(name).unwrap() as usize].identity;
    assert_eq!(scene.physics_usage().unwrap().bodies, 1);
    assert!(scene.body_pose(id("box")).is_some());
    assert!(scene.body_pose(id("word")).is_none());
    snap.session
        .scene_call("p2d.jump", &[Input::Text("word")], true, |_, _| ())
        .unwrap();
    snap.session
        .scene_call(
            "p2d.burst",
            &[Input::Int(1), Input::Int(1)],
            true,
            |_, _| (),
        )
        .unwrap();
    for i in 1..=120 {
        s.now = f64::from(i) / 60.;
        page.step(&[], &[], s, &mut PlainText).unwrap();
    }
    assert!(!page.snapshot().unwrap().moves_on);
}

#[test]
fn unchanged_bodies_still_follow_offsets_and_joint_edits() {
    let bytes = compile(
        r#"
state x = 20
state speed = 0
Physics(gravity: [0, 0]) {
    Rect().frame(width: 20, height: 20).offset(x: x, y: 120).body(.static).id("pad")
    Rect().frame(width: 20, height: 20).offset(x: x, y: 220).body(.kinematic).id("lift")
    Circle().frame(width: 30, height: 30).offset(x: 180, y: 50).body(.dynamic).joint(kind: .revolute, motor: speed).id("wheel")
}.frame(width: 400, height: 300)
"#,
    );
    let mut lab = Lab::new(&bytes);

    let pad = lab.rigid("pad");
    let lift = lab.rigid("lift");
    let wheel = lab.rigid("wheel");
    let speed = i64::from(wheel.scale as i32);
    lab.act(
        "p2d.velocity",
        &[
            Input::Text("wheel"),
            Input::Int(speed),
            Input::Int(2 * speed),
        ],
    );
    lab.update(&[
        Event::Set(SlotId(0), Input::Int(100)),
        Event::Set(SlotId(1), Input::Int(90)),
    ]);
    lab.update(&[]);
    assert_eq!(lab.rigid("pad").id, pad.id);
    assert_eq!(lab.rigid("wheel").id, wheel.id);
    for (name, old) in [("lift", lift), ("pad", pad)] {
        assert!((lab.rigid(name).position[0] - old.position[0] - 80. / old.scale).abs() <= 0.0001);
    }
    assert_eq!(lab.rigid("wheel").velocity, [1., 2.]);
    assert_eq!(lab.usage().joints, 1);
    lab.run(15);
    assert!(lab.rigid("wheel").spin.abs() > 0.5);
}

#[test]
fn a_missing_or_removed_joint_target_keeps_the_bodys_other_joints() {
    let bytes = compile(
        r#"
state hasHook = true
Physics(gravity: [0, 0]) {
    if hasHook { Rect().frame(width: 20, height: 20).offset(x: 40, y: 40).body(.static).id("hook") }
    Rect().frame(width: 20, height: 20).offset(x: 200, y: 40).body(.static).id("post")
    Rect().frame(width: 20, height: 20).offset(x: 120, y: 200).body(.dynamic)
        .joint(to: "nobody", kind: .distance)
        .joint(to: "hook", kind: .distance)
        .joint(to: "post", kind: .distance)
        .id("bob")
}.frame(width: 400, height: 600)
"#,
    );
    let mut lab = Lab::new(&bytes);

    let post = lab.rigid("post").id;
    assert_eq!(lab.usage().joints, 2);
    assert_eq!(lab.rigid("bob").links, 3);
    lab.set(0, Input::Bool(false));
    assert_eq!(lab.usage().joints, 1);
    assert_eq!(lab.rigid("bob").target, Some(post));
    lab.set(0, Input::Bool(true));
    assert_eq!(lab.usage().joints, 2);
}

#[test]
fn rope_with_links_is_a_chain_drawn_by_one_layer() {
    let bytes = compile(
        r#"
Physics(gravity: [0, 1000], bounds: false) {
    Rect().frame(width: 10, height: 10).offset(x: 100, y: 20).body(.static).id("hook")
    Circle().frame(width: 30, height: 30).offset(x: 300, y: 20).body(.dynamic).joint(to: "hook", kind: .rope, links: 12, width: 3).id("ball")
}.frame(width: 400, height: 600)
"#,
    );
    let mut lab = Lab::new(&bytes);

    let bodies = lab.scene().physics_stats().unwrap().1;
    assert_eq!(bodies, 14);
    assert_eq!(lab.usage().joints, 14);
    let chain = |lab: &Lab| {
        paths(lab)
            .into_iter()
            .filter(|(_, stroke)| *stroke == Some(3.))
            .collect::<Vec<_>>()
    };
    assert_eq!(chain(&lab).len(), 1);
    let swing = |lab: &Lab| {
        let hook = lab.rigid("hook");
        let ball = lab.rigid("ball");
        let [x, y] = std::array::from_fn(|i| (ball.position[i] - hook.position[i]) * ball.scale);
        (x.hypot(y), y)
    };
    let start = swing(&lab).0;
    let mut lowest = 0_f32;
    for _ in 0..120 {
        lab.run(1);
        let (length, dy) = swing(&lab);
        lowest = lowest.max(dy);
        assert!(length < start * 1.03);
        assert_eq!(chain(&lab).len(), 1);
    }
    assert!(lowest > 150.);
    lab.act("p2d.reset", &[]);
    lab.update(&[]);
    assert_eq!(lab.scene().physics_stats().unwrap().1, bodies);
    assert_eq!(chain(&lab).len(), 1);
}

#[test]
fn gear_and_pulley_ratios_are_constrained() {
    let bytes = compile(
        r#"
Physics(gravity: [0, 0], bounds: false) {
    Circle().frame(width: 30, height: 30).offset(x: 30, y: 90).body(.dynamic).joint(kind: .revolute, motor: 90).id("a")
    Circle().frame(width: 30, height: 30).offset(x: 90, y: 90).body(.dynamic).joint(kind: .revolute).joint(to: "a", kind: .gear, ratio: 2).id("b")
    Circle().frame(width: 24, height: 24).offset(x: 172, y: 170).body(.dynamic, velocity: [0, 35]).id("c")
    Circle().frame(width: 24, height: 24).offset(x: 228, y: 190).body(.dynamic)
        .joint(to: "c", kind: .pulley, anchor: [184, 30], pulleyAnchor: [240, 30], ratio: 2).id("d")
}.frame(width: 330, height: 350)
"#,
    );
    let mut lab = Lab::new(&bytes);

    lab.run(120);
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|name| lab.rigid(name));
    assert!(a.spin.abs() > 0.5);
    assert!((a.spin + 2. * b.spin).abs() <= 0.1);
    let y = (c.position[1] + 2. * d.position[1]) * c.scale;
    assert!((y - (182. + 2. * 202.)).abs() <= 1.);
}

#[test]
fn sensors_track_only_the_soft_bodies_allowed_by_their_masks() {
    let bytes = compile(
        r#"
import p2d
state crossings = []
on physicsSensorEnter(sensor, id) { crossings = crossings + [sensor + ":" + id] }
on physicsSensorExit(sensor, id) { crossings = crossings + ["left:" + id] }
Physics(gravity: [0, 0], bounds: false) {
    Rect().frame(width: 56, height: 56).offset(x: 95, y: 74).body(.sensor, mask: 2).id("gate")
    Circle().frame(width: 30, height: 30).offset(x: 28, y: 86).body(.soft, category: 2, particles: 14).id("visitor")
    Circle().frame(width: 20, height: 20).offset(x: 110, y: 81).body(.soft, category: 4, particles: 12).id("ignored")
}.frame(width: 330, height: 240)
"#,
    );
    let mut lab = Lab::new(&bytes);
    for x in [124, 240] {
        lab.act("p2d.place", &[Input::Text("visitor"), Input::Int(x), Input::Int(101)]);
        lab.run(4);
    }
    let s = lab.session();
    let v = s.values();
    let crossings: Vec<_> = list(v, s.state()[0]).iter().map(|&n| text(v, n)).collect();
    assert_eq!(crossings, ["gate:visitor", "left:visitor"]);
}

#[test]
fn an_empty_world_runs_ticks_at_the_rate_for_its_trust() {
    let bytes = compile(
        r#"
state n = 0
state total = 0
on tick(dt) { n += 1; total += dt }
Physics { }.frame(width: 100, height: 100)
"#,
    );
    for (trust, rate) in [(Trust::Untrusted, 15.), (Trust::User, 30.), (Trust::App, 60.)] {
        let mut lab = Lab::open(&bytes, trust);
        for _ in 0..240 {
            lab.surface.now += 1. / 120.;
            lab.update(&[]);
        }
        let s = lab.session();
        let n = s.values().double(s.state()[0]).unwrap();
        assert!((n - 2. * rate).abs() <= 2., "{trust:?} {n}");
        assert!((s.values().double(s.state()[1]).unwrap() - 2.).abs() <= 0.1);
        assert!(lab.usage().running);
    }
}

#[test]
fn a_changed_subscription_takes_the_place_of_a_removed_one_during_delivery() {
    let bytes = compile(
        r#"
import p2d
state observing = true
state switched = false
state delivered = []
state first = [] from p2d.position(observing ? "ball" : "", 0)
state second = [] from p2d.position(observing && !switched ? "ball" : "", 0)
state third = [] from p2d.position(observing ? "ball" : "", 0)
state fourth = [] from p2d.position(observing && switched ? "ball" : "", 0)
Physics(gravity: [0, 0], bounds: false) {
    Circle().frame(width: 20, height: 20).body(.dynamic).id("ball")
}.frame(width: 80, height: 80)
.onChange(of: first) {
    delivered = delivered + [1]
    switched = true
}
.onChange(of: second) { delivered = delivered + [2] }
.onChange(of: third) { delivered = delivered + [3] }
.onChange(of: fourth) { delivered = delivered + [4] }
"#,
    );
    let mut lab = Lab::new(&bytes);
    let delivered = |lab: &Lab| {
        let s = lab.session();
        list(s.values(), s.state()[2]).to_vec()
    };
    lab.run(1);
    assert_eq!(delivered(&lab), [Value::Int(1), Value::Int(4), Value::Int(3)]);
    lab.act("p2d.velocity", &[Input::Text("ball"), Input::Int(60), Input::Int(0)]);
    lab.run(1);
    assert_eq!(&delivered(&lab)[3..], &[Value::Int(1), Value::Int(3), Value::Int(4)]);
    lab.set(0, Input::Bool(false));
    lab.run(1);
    assert_eq!(delivered(&lab).len(), 6);
}

#[test]
fn gravity_and_wind_reach_rigid_and_soft_bodies_in_point_units() {
    let bytes = compile(
        r#"
import p2d
Physics(gravity: [0, 180], bounds: false, fields: [
    .gravity(vector: [0, 0], mask: 2),
    .wind(center: [120, 70], size: [240, 140], vector: [200, 0], strength: 2, mask: 2)
]) {
    Circle().frame(width: 16, height: 16).offset(x: 12, y: 22).body(.dynamic, category: 2, gravityScale: 2).id("rigid")
    Circle().frame(width: 24, height: 24).offset(x: 58, y: 60).body(.soft, category: 2, particles: 14, gravityScale: 2).id("soft")
    Circle().frame(width: 12, height: 12).offset(x: 86, y: 12).body(.dynamic, category: 4).id("other")
    Circle().frame(width: 12, height: 12).offset(x: 300, y: 32).body(.dynamic, category: 2).id("outside")
}.frame(width: 400, height: 300)
"#,
    );
    let mut lab = Lab::new(&bytes);
    let [x, y] = lab.place("soft");
    lab.run(24);
    assert!(lab.body("rigid", "vx") > 140.);
    assert_eq!(lab.body("rigid", "vy"), 0.);
    assert!(lab.body("soft", "x") > x + 10.);
    assert!((lab.body("soft", "y") - y).abs() < 0.5);
    assert_eq!(lab.body("other", "vx"), 0.);
    assert!(lab.body("other", "vy") > 60.);
    assert_eq!(lab.body("outside", "vx"), 0.);
    assert_eq!(lab.body("outside", "vy"), 0.);
}

#[test]
fn magnets_drag_buoyancy_and_vortices_act_on_the_page() {
    let bytes = compile(
        r#"
import p2d
Physics(gravity: [0, 120], bounds: false, fields: [
    .magnet(center: [80, 50], radius: 50, strength: 800, mask: 1),
    .drag(strength: 20, mask: 2),
    .buoyancy(strength: 2, mask: 4),
    .vortex(center: [300, 50], radius: 60, strength: 400, mask: 8)
]) {
    Circle().frame(width: 10, height: 10).offset(x: 55, y: 45).body(.dynamic, category: 1).id("metal")
    Circle().frame(width: 10, height: 10).offset(x: 120, y: 45).body(.dynamic, category: 2, velocity: [100, 0]).id("braked")
    Circle().frame(width: 10, height: 10).offset(x: 190, y: 45).body(.dynamic, category: 4).id("cork")
    Circle().frame(width: 10, height: 10).offset(x: 325, y: 45).body(.dynamic, category: 8).id("leaf")
}.frame(width: 400, height: 200)
"#,
    );
    let mut lab = Lab::new(&bytes);
    lab.run(6);
    assert!(lab.body("metal", "vx") > 40.);
    assert!(lab.body("braked", "vx") < 20.);
    assert!(lab.body("cork", "vy") < -8.);
    assert!(lab.body("leaf", "vy") > 25.);
}

#[test]
fn changing_a_field_keeps_the_live_world() {
    let bytes = compile(
        r#"
state strength = 1
Physics(gravity: [0, 0], bounds: false, fields: [.wind(vector: [300, 0], strength: strength)]) {
    Circle().frame(width: 12, height: 12).offset(x: 50, y: 60).body(.dynamic).id("ball")
}.frame(width: 400, height: 200)
"#,
    );
    let mut lab = Lab::new(&bytes);
    lab.run(15);
    let at = lab.place("ball");
    assert!(at[0] > 62.);
    lab.set(0, Input::Int(-1));
    assert_eq!(lab.place("ball"), at);
    lab.run(30);
    assert!(lab.body("ball", "vx") < -60.);
}
