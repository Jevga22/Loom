use super::*;
use loom_runtime::{
    display::{Effect, Step, physics_plans::RunPause},
    layout::page::{ShownLetter, ShownText, TextSpot},
    model::Frame,
    session::Session,
};

fn visible() -> Surface {
    Surface {
        app_active: true,
        renders_frames: true,
        ..surface(400., 600.)
    }
}

#[test]
fn portable_confetti_reproducible_limits_and_settle_once() {
    let bytes = compile(
        r##"
import p2d
state rests = 0
on settle() { rests += 1 }
on blast() { p2d.burst(100, 100, 12, 600, ["#ff0000", "#0000ff"]) }
on rain() { p2d.confetti(100) }
Physics(gravity: [0, 1200]) {
    Rect().frame(width: 20, height: 20).opacity(0)
}.frame(width: 320, height: 240).id("world")
"##,
    );
    let mut s = visible();
    let mut pages =
        [(); 2].map(|_| Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap());
    let pieces = pages.each_mut().map(|p| {
        let id = p.named_instance("world").unwrap();
        let answer = p
            .step(&[Event::Handler("blast", &[])], &[], s, &mut Host)
            .unwrap();
        assert!(answer.moves_on);
        let scene = answer.display.drawing().unwrap();
        let identity = answer.session.instances()[id as usize].identity;
        assert_eq!(scene.confetti(identity).unwrap().0, 12);
        let rows: Vec<_> = scene
            .commands
            .windows(2)
            .filter_map(|pair| {
                let Step::Group {
                    effect: Effect::Transform(t),
                    ..
                } = pair[0].step
                else {
                    return None;
                };
                let Step::Fill { shell, color } = pair[1].step else {
                    return None;
                };
                if shell.frame.width != 2. {
                    return None;
                }
                assert!(color == [1., 0., 0., 1.] || color == [0., 0., 1., 1.]);
                Some(([t.tx, t.ty, t.a, t.b, t.c, t.d], color, shell.radii))
            })
            .collect();
        assert_eq!(rows.len(), 12);
        rows
    });
    assert_eq!(pieces[0], pieces[1]);
    let mut rest = None;
    for i in 1..=330 {
        s.now = i as f64 / 60.;
        let answer = pages[0].step(&[], &[], s, &mut Host).unwrap();
        if i < 300 {
            continue;
        }
        let scene = answer.display.drawing().unwrap();
        let usage = scene.physics_usage().unwrap();
        assert!(!answer.moves_on && !usage.running);
        assert!(scene.next_wake().is_none());
        assert_eq!(usage.particles, 0);
        assert_eq!(
            answer.session.values().integer(answer.session.state()[0]),
            Some(1)
        );
        assert_eq!(usage.steps, *rest.get_or_insert(usage.steps));
    }
    let mut limits = budget();
    limits.particles = 5;
    let mut capped = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    capped.set_physics_budget(Some(limits), input(0));
    capped.step(&[], &[], s, &mut Host).unwrap();
    let answer = capped
        .step(&[Event::Handler("rain", &[])], &[], s, &mut Host)
        .unwrap();
    assert_eq!(confetti_fills(answer.display.drawing().unwrap()).len(), 5);
}

struct Letters;
impl AccessHost for Letters {}
impl TextHost for Letters {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size {
                width: 50.,
                height: 16.,
            },
            reusable: true,
        }
    }
    fn image(&mut self, _: &str) -> Size {
        panic!()
    }
    fn shown_text(&mut self, _: TextSpot, _: &Session<'_>) -> Option<ShownText> {
        Some(ShownText {
            text: "Hi ya".into(),
            letters: (0..5)
                .map(|i| ShownLetter {
                    units: i..i + 1,
                    line: 0,
                    frame: Frame {
                        x: (i - usize::from(i > 2)) as f64 * 12.,
                        y: 0.,
                        width: 10.,
                        height: 16.,
                    },
                })
                .collect(),
        })
    }
}

#[test]
fn portable_letter_actions_lifecycle_and_single_settle() {
    let bytes = compile(
        r#"
import p2d
state rests = 0
on settle() { rests += 1 }
on start() { p2d.jump("msg") }
on move() {
    p2d.push("msg", 10, -20)
    p2d.velocity("msg", 0, -80)
    p2d.spin("msg", 90)
    p2d.toss("msg")
    p2d.wake()
}
Physics(gravity: [0, 1500]) {
    Text("Hi ya").letters().id("msg")
}.frame(width: 320, height: 240).id("world")
"#,
    );
    let mut s = visible();
    let mut p = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Letters).unwrap();
    assert_eq!(
        p.snapshot()
            .unwrap()
            .display
            .drawing()
            .unwrap()
            .letter_stats(),
        Some((0, 0))
    );
    let first = p
        .step(&[Event::Handler("start", &[])], &[], s, &mut Letters)
        .unwrap();
    assert_eq!(
        first.display.drawing().unwrap().letter_stats(),
        Some((1, 4))
    );
    for i in 1..=6 {
        s.now = i as f64 / 60.;
        let answer = p.step(&[], &[], s, &mut Letters).unwrap();
        let scene = answer.display.drawing().unwrap();
        assert_eq!(scene.letter_stats(), Some((1, 4)));
        if i == 6 {
            assert!(scene.commands.iter().any(|c|matches!(c.step,Step::Group{effect:Effect::Transform(t),..} if t.tx!=0. || t.ty!=0.)));
        }
    }
    p.step(&[Event::Handler("move", &[])], &[], s, &mut Letters)
        .unwrap();
    let mut active = true;
    let mut ends = 0;
    for i in 1..=450 {
        s.now = (i + 6) as f64 / 60.;
        let answer = p.step(&[], &[], s, &mut Letters).unwrap();
        let scene = answer.display.drawing().unwrap();
        let stats = scene.letter_stats().unwrap();
        let running = stats.0 != 0;
        ends += usize::from(active && !running);
        active = running;
        if i >= 420 {
            assert_eq!(stats, (0, 0));
            assert!(!answer.moves_on && !scene.physics_usage().unwrap().running);
            assert_eq!(ends, 1);
            assert_eq!(
                answer.session.values().integer(answer.session.state()[0]),
                Some(1)
            );
        }
    }
}

#[test]
fn particle_budget_is_shared_across_containers() {
    let bytes = compile(
        r#"
import p2d
on go() { p2d.confetti(5, "a"); p2d.confetti(5, "b") }
VStack {
    Physics { Rect().frame(width: 10, height: 10) }.frame(width: 100, height: 100).id("a")
    Physics { Rect().frame(width: 10, height: 10) }.frame(width: 100, height: 100).id("b")
}
"#,
    );
    let s = visible();
    let mut p = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
    let mut limits = budget();
    limits.particles = 5;
    limits.containers = 2;
    p.set_physics_budget(Some(limits), input(0));
    p.step(&[], &[], s, &mut Host).unwrap();
    let answer = p
        .step(&[Event::Handler("go", &[])], &[], s, &mut Host)
        .unwrap();
    let scene = answer.display.drawing().unwrap();
    let usage = scene.physics_usage().unwrap();
    assert_eq!((usage.worlds, usage.particles), (2, 5));
    assert_eq!(confetti_fills(scene).len(), 5);
}

#[test]
fn portable_bounded_run_freezes_releases_particles_and_resumes_on_user_action() {
    let bytes = compile(
        r#"
import p2d
state attached = true
on go() { }
on launch() { p2d.burst(100, 100, 10) }
on detach() { attached = false }
if attached {
    Physics(gravity: [0, 300], hz: 240, substeps: 8) {
        Rect().frame(width: 20, height: 20).offset(x: 100, y: 0).body(.dynamic).id("a")
    }.frame(width: 400, height: 6000).id("world")
}
"#,
    );
    let mut s = visible();
    let mut p = Page::open_bytes(&bytes, Trust::User, &[], &[], s, &mut Host).unwrap();
    p.set_physics_budget(Some(budget()), input(0));
    let start = p.step(&[], &[], s, &mut Host).unwrap();
    let scene = start.display.drawing().unwrap();
    assert!(scene.physics_usage().unwrap().running);
    assert_eq!(scene.physics_run(false).unwrap().runs, 1);
    let id = p.named_instance("world").unwrap();
    let launch = Event::Handler("launch", &[]);
    let answer = p.step(&[launch], &[], s, &mut Host).unwrap();
    let identity = answer.session.instances()[id as usize].identity;
    let scene = answer.display.drawing().unwrap();
    assert_eq!(scene.confetti(identity).unwrap().1.len(), 10);
    assert_eq!(confetti_fills(scene).len(), 10);
    for i in 1..=66 {
        s.now = i as f64 / 30.;
        p.step(&[], &[], s, &mut Host).unwrap();
    }
    let answer = p.snapshot().unwrap();
    let scene = answer.display.drawing().unwrap();
    assert_eq!(scene.physics_run(false).unwrap().pause, RunPause::Limit);
    assert!(!scene.physics_usage().unwrap().running);
    assert_eq!(scene.confetti(identity).unwrap().0, 0);
    assert!(confetti_fills(scene).is_empty());
    let denied = p
        .step(&[Event::Handler("launch", &[])], &[], s, &mut Host)
        .unwrap();
    let scene = denied.display.drawing().unwrap();
    assert_eq!(scene.physics_usage().unwrap().particles, 0);
    assert!(scene.physics_run(false).unwrap().refused > 0);
    p.set_physics_budget(Some(budget()), input(1));
    let answer = p
        .step(
            &[Event::Handler("go", &[]), Event::Handler("launch", &[])],
            &[],
            s,
            &mut Host,
        )
        .unwrap();
    let scene = answer.display.drawing().unwrap();
    assert_eq!(scene.physics_usage().unwrap().particles, 10);
    assert!(scene.physics_usage().unwrap().running);
    let run = scene.physics_run(false).unwrap();
    assert_eq!((run.pause, run.runs), (RunPause::None, 2));
    let answer = p
        .step(&[Event::Handler("detach", &[])], &[], s, &mut Host)
        .unwrap();
    let scene = answer.display.drawing().unwrap();
    assert_eq!(scene.physics_usage().unwrap().particles, 0);
    assert!(scene.confetti(identity).is_none());
    assert!(confetti_fills(scene).is_empty());
}

#[test]
fn portable_continuous_run_tracks_focus_and_idle_pause() {
    let bytes = compile(
        r#"
import p2d
on go() { }
on walk() { p2d.velocity("cow", 20, 0) }
Physics(continuous: true, gravity: [0,0], bounds: true) {
    Rect().frame(width: 20, height: 20).offset(x: 40, y: 190).body(.dynamic, fixedRotation: true).id("cow")
}.frame(width: 400,height: 400)
"#,
    );
    let mut limits = budget();
    limits.games = true;
    limits.idle = 0.5;
    let mut s = visible();
    s.now = 1.;
    let mut p = Page::open_bytes(&bytes, Trust::User, &[], &[], s, &mut Host).unwrap();
    p.set_physics_budget(Some(limits), input(0));
    p.step(&[], &[], s, &mut Host).unwrap();
    let walk = [Event::Handler("walk", &[])];
    let mut check = |index, focused, actions, events: &[Event<'_>], pause| {
        let mut user = input(actions);
        user.focused = focused;
        p.set_physics_budget(Some(limits), user);
        s.now = 1. + f64::from(index) / 30.;
        let reply = p.step(events, &[], s, &mut Host).unwrap();
        let scene = reply.display.drawing().unwrap();
        let usage = scene.physics_usage().unwrap();
        assert!(usage.continuous);
        assert_eq!(scene.physics_run(true).unwrap().pause, pause, "frame {index}");
        assert_eq!(usage.running, pause == RunPause::None);
    };
    check(0, true, 0, &walk, RunPause::None);
    for i in 1..=6 {
        check(i, true, 0, &[], RunPause::None);
    }
    check(7, false, 0, &[], RunPause::Focus);
    check(7, true, 0, &walk, RunPause::None);
    for i in 8..=21 {
        check(i, true, 0, &[], RunPause::None);
    }
    for i in 22..=25 {
        check(i, true, 0, &[], RunPause::Idle);
    }
    check(25, true, 0, &walk, RunPause::Idle);
    check(
        25,
        true,
        1,
        &[Event::Handler("go", &[]), Event::Handler("walk", &[])],
        RunPause::None,
    );
}

#[test]
fn burst_arguments_use_page_number_conversion_and_finite_defaults() {
    let bytes = compile(
        r#"
import p2d
on rain(n) { p2d.confetti(n) }
on launch(x, power) { p2d.burst(x, -3.5, 7, power) }
Physics { Rect().frame(width: 2, height: 2) }.frame(width: 400, height: 600)
"#,
    );
    let rain = |n: Input<'_>| {
        let s = visible();
        let mut p = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
        let reply = p
            .step(&[Event::Handler("rain", &[n])], &[], s, &mut Host)
            .unwrap();
        reply
            .display
            .drawing()
            .unwrap()
            .physics_usage()
            .unwrap()
            .particles
    };
    for (n, count) in [
        (Input::Bool(true), 1),
        (Input::Text("7"), 7),
        (Input::Text("x"), 150),
        (Input::Null, 150),
        (Input::Double(f64::NAN), 150),
        (Input::Double(f64::INFINITY), 150),
    ] {
        assert_eq!(rain(n), count);
    }
    let launch = |x: Input<'_>, power: Input<'_>| {
        let mut s = visible();
        let mut p = Page::open_bytes(&bytes, Trust::App, &[], &[], s, &mut Host).unwrap();
        p.step(&[Event::Handler("launch", &[x, power])], &[], s, &mut Host)
            .unwrap();
        s.now = 1. / 30.;
        let reply = p.step(&[], &[], s, &mut Host).unwrap();
        let scene = reply.display.drawing().unwrap();
        let transforms: Vec<_> = scene
            .commands
            .iter()
            .filter_map(|c| match c.step {
                Step::Group {
                    effect: Effect::Transform(t),
                    ..
                } => Some(t),
                _ => None,
            })
            .collect();
        (scene.physics_usage().unwrap().particles, transforms)
    };
    for x in [
        Input::Null,
        Input::Text("x"),
        Input::Double(f64::NAN),
        Input::Double(f64::INFINITY),
    ] {
        assert_eq!(launch(x, Input::Int(900)).0, 0);
    }
    let reference = launch(Input::Int(12), Input::Int(900));
    assert_eq!(reference.0, 7);
    assert!(reference.1.len() >= 7);
    for power in [Input::Null, Input::Text("x"), Input::Double(f64::NAN)] {
        assert_eq!(launch(Input::Int(12), power), reference);
    }
    let high = launch(Input::Int(12), Input::Text("3000"));
    assert_eq!(high, launch(Input::Int(12), Input::Int(3000)));
    assert_ne!(high, reference);
}
