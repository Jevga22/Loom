#![forbid(unsafe_code)]
use loom_runtime::{
    access::AccessHost,
    controls::{
        Point,
        actions::Tap,
        batch::{Input as Touch, TimedInput},
        scroll::PageDirection,
        wheel::Phase,
    },
    host::Effect,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
        tree::Kind,
    },
    model::Trust,
    page::{Page, Scroll, Snapshot, Surface},
    session::Event,
};

const FIXTURES: &str = include_str!("fixtures/live-scroll-and-window-input.txt");

struct Host;

impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size::default(), reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn fixture(name: &str) -> Vec<u8> {
    let line = FIXTURES
        .lines()
        .find(|line| line.split(' ').next() == Some(name))
        .unwrap();
    let hex = &line[name.len() + 1..];
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn emitted(snapshot: &Snapshot<'_, '_>) -> Vec<String> {
    let values = snapshot.session.values();
    let mut out = Vec::new();
    for effect in snapshot.session.effects() {
        if let Effect::Emit { name, args, .. } = effect {
            let label = values.string(*name).unwrap();
            let mut parts = Vec::new();
            if label != "live" && label != "input" {
                parts.push(label.to_string());
            }
            for &arg in args {
                parts.push(values.text(arg).unwrap());
            }
            out.push(parts.join(" "));
        }
    }
    out
}

struct Window<'a> {
    page: Page<'a>,
    surface: Surface,
    events: Vec<String>,
}

impl<'a> Window<'a> {
    fn open(data: &'a [u8], trust: Trust, viewport: Size, right_to_left: bool) -> Self {
        let surface = Surface {
            viewport,
            now: 0.,
            right_to_left,
            ..Surface::default()
        };
        let mut page = Page::open_bytes(data, trust, &[], &[], surface, &mut Host).unwrap();
        page.step(&[], &[], surface, &mut Host).unwrap();
        Self {
            page,
            surface,
            events: Vec::new(),
        }
    }

    fn send(&mut self, inputs: &[Touch<'_>]) {
        let time = self.surface.now;
        let batch: Vec<_> = inputs
            .iter()
            .map(|&event| TimedInput { time, event })
            .collect();
        let (snapshot, _) = self
            .page
            .step_inputs(&[], &batch, self.surface, &mut Host, |_, _, _| Tap::default())
            .unwrap();
        self.events.extend(emitted(&snapshot));
    }

    fn step_at(&mut self, time: f64, events: &[Event<'_>], scrolls: &[Scroll]) {
        self.surface.now = time;
        let snapshot = self
            .page
            .step(events, scrolls, self.surface, &mut Host)
            .unwrap();
        self.events.extend(emitted(&snapshot));
    }

    fn wheel_at(
        &mut self,
        point: Point,
        dx: f64,
        dy: f64,
        phase: Phase,
        momentum: Phase,
        precise: bool,
    ) {
        self.send(&[Touch::Wheel {
            point,
            dx,
            dy,
            phase,
            momentum,
            precise,
            modifiers: 0,
            inverted: false,
        }]);
    }

    fn scroll_offset_y(&self, id: &str) -> f64 {
        let snap = self.page.snapshot().unwrap();
        for index in 0..snap.session.instances().len() {
            let Some(e) = snap.layout.element(index) else {
                continue;
            };
            if snap.layout.layout.tree.n(e).kind == Kind::Scroll
                && snap.layout.id(snap.session, e) == id
            {
                return snap.layout.layout.tree.offset(e).y;
            }
        }
        panic!("missing scroll view {id}");
    }

    fn scroll_offset_x(&self, id: &str) -> f64 {
        let snap = self.page.snapshot().unwrap();
        for index in 0..snap.session.instances().len() {
            let Some(e) = snap.layout.element(index) else {
                continue;
            };
            if snap.layout.layout.tree.n(e).kind == Kind::HScroll
                && snap.layout.id(snap.session, e) == id
            {
                return snap.layout.layout.tree.offset(e).x;
            }
        }
        panic!("missing hscroll view {id}");
    }

    fn first_scroll_instance(&self) -> u32 {
        let snap = self.page.snapshot().unwrap();
        (0..snap.session.instances().len())
            .find(|&index| {
                snap.layout
                    .element(index)
                    .is_some_and(|e| snap.layout.layout.tree.n(e).kind == Kind::Scroll)
            })
            .unwrap() as u32
    }
}

#[test]
fn live_scroll_precise_gesture_reports_began_changed_ended_with_clean_schedule() {
    let bytes = fixture("live_scroll_basic");
    let mut win = Window::open(&bytes, Trust::App, Size { width: 200., height: 200. }, false);
    let p = at(100., 100.);

    win.wheel_at(p, 0., -30., Phase::None, Phase::None, true);
    win.surface.now = 0.125;
    win.wheel_at(p, 0., -20., Phase::None, Phase::None, true);
    assert_eq!(
        win.events,
        vec![
            "began 0 feed 0",
            "changed 30 feed 0",
            "changed 50 feed 0.125",
        ]
    );
    let (immediate, due) = win.page.motion_schedule();
    assert!(!immediate);
    assert!((due - 0.375).abs() < 1e-9);

    win.step_at(0.25, &[], &[]);
    assert_eq!(win.events.len(), 3);

    win.step_at(0.5, &[], &[]);
    assert_eq!(
        win.events,
        vec![
            "began 0 feed 0",
            "changed 30 feed 0",
            "changed 50 feed 0.125",
            "ended 50 feed 0.5",
        ]
    );
    let (immediate_after, due_after) = win.page.motion_schedule();
    assert!(!immediate_after);
    assert!(due_after.is_infinite());
}

#[test]
fn live_scroll_discrete_wheel_uses_wheel_rest_and_ignores_top_noop() {
    let bytes = fixture("live_scroll_basic");
    let mut win = Window::open(&bytes, Trust::App, Size { width: 200., height: 200. }, false);
    let p = at(100., 100.);

    win.wheel_at(p, 0., 1., Phase::None, Phase::None, false);
    assert!(win.events.is_empty());
    assert!(win.page.motion_schedule().1.is_infinite());

    win.wheel_at(p, 0., -1., Phase::None, Phase::None, false);
    assert_eq!(win.events, vec!["began 0 feed 0", "changed 40 feed 0"]);
    let (immediate, due) = win.page.motion_schedule();
    assert!(!immediate);
    assert!((due - 0.1).abs() < 1e-9);

    win.step_at(0.125, &[], &[]);
    assert_eq!(
        win.events,
        vec!["began 0 feed 0", "changed 40 feed 0", "ended 40 feed 0.125"]
    );
    let (immediate_after, due_after) = win.page.motion_schedule();
    assert!(!immediate_after);
    assert!(due_after.is_infinite());
}

#[test]
fn live_scroll_continues_during_glide_and_ends_at_boundary() {
    let bytes = fixture("live_scroll_glide");
    let mut win = Window::open(&bytes, Trust::App, Size { width: 200., height: 200. }, false);
    let p = at(100., 100.);

    win.wheel_at(p, 0., -30., Phase::None, Phase::None, true);
    win.wheel_at(p, 0., 0., Phase::Ended, Phase::None, true);
    for step in 1..=3 {
        win.surface.now = f64::from(step) * 0.125;
        win.wheel_at(p, 0., -40., Phase::None, Phase::Changed, true);
    }
    assert_eq!(
        win.events,
        vec![
            "began 0 feed 0",
            "changed 30 feed 0",
            "changed 70 feed 0.125",
            "changed 100 feed 0.25",
            "ended 100 feed 0.25",
        ]
    );
    assert!(win.page.motion_schedule().1.is_infinite());
}

#[test]
fn live_scroll_switches_scroll_container_and_precise_mode_cleanly() {
    let bytes = fixture("live_scroll_two");
    let mut win = Window::open(&bytes, Trust::App, Size { width: 200., height: 200. }, false);

    win.wheel_at(at(50., 100.), 0., -1., Phase::None, Phase::None, false);
    win.surface.now = 0.05;
    win.wheel_at(at(150., 100.), 0., -1., Phase::None, Phase::None, false);
    assert_eq!(
        win.events,
        vec![
            "began 0 left 0",
            "changed 40 left 0",
            "ended 40 left 0.05",
            "began 0 right 0.05",
            "changed 40 right 0.05",
        ]
    );

    win.surface.now = 0.08;
    win.wheel_at(at(150., 100.), 0., -15., Phase::None, Phase::None, true);
    assert_eq!(
        win.events,
        vec![
            "began 0 left 0",
            "changed 40 left 0",
            "ended 40 left 0.05",
            "began 0 right 0.05",
            "changed 40 right 0.05",
            "ended 40 right 0.08",
            "began 40 right 0.08",
            "changed 55 right 0.08",
        ]
    );

    win.surface.now = 0.1;
    win.send(&[Touch::CancelScroll]);
    assert_eq!(win.events.last().unwrap(), "ended 55 right 0.1");
    assert!(win.page.motion_schedule().1.is_infinite());
}

#[test]
fn live_scroll_ignores_horizontal_and_programmatic_scrolls() {
    let basic = fixture("live_scroll_basic");
    let mut win = Window::open(&basic, Trust::App, Size { width: 200., height: 200. }, false);
    let instance = win.first_scroll_instance();

    win.step_at(0.1, &[Event::Handler("jump", &[])], &[]);
    assert_eq!(win.scroll_offset_y("feed"), 300.);
    assert!(win.events.is_empty());

    win.surface.now = 0.2;
    win.send(&[Touch::ScrollBy { instance, distance: 40. }]);
    win.send(&[Touch::TurnPage {
        instance,
        direction: PageDirection::Down,
    }]);
    win.step_at(0.3, &[], &[Scroll { instance, distance: 25. }]);
    assert!(win.events.is_empty());

    let combo = fixture("live_scroll_unnamed_and_hscroll");
    let mut combo_win = Window::open(&combo, Trust::App, Size { width: 200., height: 200. }, false);
    combo_win.wheel_at(at(100., 150.), -30., 0., Phase::None, Phase::None, true);
    combo_win.wheel_at(at(100., 150.), 0., -20., Phase::None, Phase::None, true);
    assert!(combo_win.scroll_offset_x("strip") > 0.);
    assert!(combo_win.events.is_empty());

    combo_win.surface.now = 1.0;
    combo_win.wheel_at(at(100., 50.), 0., -25., Phase::None, Phase::None, true);
    assert_eq!(combo_win.events, vec!["began 0 none 1", "changed 25 none 1"]);
    combo_win.step_at(1.5, &[], &[]);
    assert_eq!(
        combo_win.events,
        vec!["began 0 none 1", "changed 25 none 1", "ended 25 none 1.5"]
    );
    assert!(combo_win.page.motion_schedule().1.is_infinite());
}

fn press(y: f64) -> Touch<'static> {
    Touch::ClickPress { point: at(195., y), clicks: 1 }
}

fn drag(y: f64) -> Touch<'static> {
    Touch::MovePress { point: at(195., y), threshold: 3. }
}

fn release(y: f64, cancelled: bool) -> Touch<'static> {
    Touch::Release { point: at(195., y), window_local: None, cancelled }
}

fn with_bar(bytes: &[u8]) -> Window<'_> {
    let mut win = Window::open(bytes, Trust::App, Size { width: 200., height: 200. }, false);
    win.send(&[Touch::Hover { point: at(195., 10.), leave_local: None, content_changed: false }]);
    win
}

#[test]
fn live_scroll_follows_a_dragged_bar_until_it_is_released() {
    let bytes = fixture("live_scroll_with_bar");
    let mut win = with_bar(&bytes);
    win.send(&[press(10.)]);
    win.step_at(0.5, &[], &[]);
    win.send(&[release(10., false)]);
    assert!(win.events.is_empty());

    win.surface.now = 1.;
    win.send(&[press(10.)]);
    win.surface.now = 1.25;
    win.send(&[drag(50.)]);
    let first = win.scroll_offset_y("feed");
    assert!(first > 0.);
    win.step_at(8., &[], &[]);
    assert!(win.page.motion_schedule().1.is_infinite());
    win.send(&[drag(90.)]);
    let second = win.scroll_offset_y("feed");
    win.send(&[drag(90.)]);
    win.surface.now = 8.5;
    win.send(&[release(90., false)]);
    assert_eq!(
        win.events,
        [
            "began 0 feed 1.25".to_owned(),
            format!("changed {first} feed 1.25"),
            format!("changed {second} feed 8"),
            format!("ended {second} feed 8.5"),
        ]
    );
    win.step_at(9., &[], &[]);
    assert_eq!(win.events.len(), 4);
    assert!(win.page.motion_schedule().1.is_infinite());
}

#[test]
fn live_scroll_hears_the_pages_a_held_bar_turns() {
    let bytes = fixture("live_scroll_with_bar");
    let mut win = with_bar(&bytes);
    win.send(&[press(190.), release(190., false)]);
    let page = win.scroll_offset_y("feed");
    assert!(page > 0.);
    assert_eq!(win.events, ["began 0 feed 0".to_owned(), format!("changed {page} feed 0"), format!("ended {page} feed 0")]);

    win.events.clear();
    win.surface.now = 1.;
    win.send(&[press(190.)]);
    for _ in 0..3 {
        let due = win.page.motion_schedule().1;
        win.step_at(due, &[], &[]);
    }
    let end = win.scroll_offset_y("feed");
    win.send(&[Touch::CancelPress]);
    let phases = win.events.iter().map(|event| event.split(' ').next().unwrap()).collect::<Vec<_>>();
    assert_eq!(phases, ["began", "changed", "changed", "changed", "changed", "ended"]);
    assert!(win.events[0].starts_with(&format!("began {page} ")) && win.events[5].starts_with(&format!("ended {end} ")));
}

#[test]
fn live_scroll_keeps_a_wheel_and_a_bar_apart() {
    let bytes = fixture("live_scroll_with_bar");
    let mut win = with_bar(&bytes);
    win.wheel_at(at(100., 100.), 0., -1., Phase::None, Phase::None, false);
    win.surface.now = 0.05;
    let y = 10. + win.scroll_offset_y("feed") * 0.05;
    win.send(&[press(y)]);
    win.send(&[drag(y + 40.)]);
    win.send(&[release(y + 40., false)]);
    win.surface.now = 0.06;
    win.wheel_at(at(100., 100.), 0., -1., Phase::None, Phase::None, false);
    win.step_at(1., &[], &[]);
    let phases = win.events.iter().map(|event| event.split(' ').next().unwrap()).collect::<Vec<_>>();
    assert_eq!(phases, ["began", "changed", "ended"].repeat(3));
}

#[test]
fn live_scroll_respects_layout_changes_from_began_and_end_handlers() {
    let shrink_began = fixture("live_scroll_shrink_on_began");
    let mut win_began = Window::open(
        &shrink_began,
        Trust::App,
        Size { width: 200., height: 80. },
        false,
    );
    win_began.wheel_at(at(100., 40.), 0., -50., Phase::None, Phase::None, true);
    assert_eq!(win_began.events, vec!["began 0", "changed 20"]);

    let shrink_end = fixture("live_scroll_shrink_on_end");
    let mut win_end = Window::open(
        &shrink_end,
        Trust::App,
        Size { width: 200., height: 80. },
        false,
    );
    win_end.wheel_at(at(100., 40.), 0., -20., Phase::None, Phase::None, true);
    win_end.step_at(0.1, &[Event::Handler("jump", &[])], &[]);
    win_end.step_at(1.0, &[], &[]);
    assert_eq!(
        win_end.events,
        vec!["began 0", "changed 20", "changed 300", "changed 40", "ended 40"]
    );
}

#[test]
fn window_input_fires_before_delivery_never_consumes_and_handles_phases_and_rtl() {
    let bytes = fixture("window_input_basic");
    let mut win = Window::open(&bytes, Trust::App, Size { width: 200., height: 200. }, false);

    win.send(&[
        Touch::ClickPress { point: at(50., 50.), clicks: 1 },
        Touch::Release {
            point: at(50., 50.),
            window_local: None,
            cancelled: false,
        },
    ]);
    win.send(&[Touch::ContextMenu {
        point: at(50., 50.),
        segments: None,
    }]);
    win.send(&[Touch::Press { point: at(250., 50.) }]);
    assert_eq!(
        win.events,
        vec![
            "press 0 0  false true false",
            "tap",
            "menu 0 0  false true false",
            "menu",
            "press 0 0  false false false",
        ]
    );
    win.events.clear();
    win.step_at(1.0, &[], &[]);

    win.wheel_at(at(50., 50.), 0., -20., Phase::None, Phase::None, true);
    win.surface.now = 1.05;
    win.wheel_at(at(50., 50.), 0., -10., Phase::None, Phase::None, true);
    win.wheel_at(at(50., 50.), 0., -1., Phase::None, Phase::None, false);
    win.wheel_at(at(50., 50.), 0., -10., Phase::None, Phase::Changed, true);
    assert_eq!(
        win.events,
        vec![
            "scroll 0 -20 began true true false",
            "scroll 0 -10 changed true true false",
            "scroll 0 -1  false true false",
            "scroll 0 -10  true true true",
        ]
    );
    assert_eq!(win.scroll_offset_y("feed"), 80.);

    let (immediate, due) = win.page.motion_schedule();
    assert!(!immediate);
    assert!((due - 1.30).abs() < 1e-9);
    win.step_at(1.30, &[], &[]);
    assert_eq!(
        win.events.last().unwrap(),
        "scroll 0 0 ended true true false"
    );
    assert!(win.page.motion_schedule().1.is_infinite());

    win.events.clear();
    win.surface.now = 2.0;
    win.wheel_at(at(50., 50.), 7., -15., Phase::None, Phase::None, true);
    win.surface.now = 2.05;
    win.send(&[Touch::ClickPress { point: at(50., 50.), clicks: 1 }]);
    assert_eq!(
        win.events,
        vec![
            "scroll 7 -15 began true true false",
            "scroll 0 0 ended true true false",
            "press 0 0  false true false",
        ]
    );
    assert!(win.page.motion_schedule().1.is_infinite());

    win.events.clear();
    win.surface.now = 3.0;
    win.wheel_at(at(50., 50.), 0., -10., Phase::None, Phase::None, true);
    win.surface.now = 3.05;
    win.send(&[Touch::Hover {
        point: at(60., 50.),
        leave_local: None,
        content_changed: false,
    }]);
    assert_eq!(
        win.events,
        vec![
            "scroll 0 -10 began true true false",
            "scroll 0 0 ended true true false",
        ]
    );
    assert!(win.page.motion_schedule().1.is_infinite());

    win.events.clear();
    win.surface.now = 4.0;
    win.wheel_at(at(50., 50.), 0., -10., Phase::None, Phase::None, true);
    win.surface.now = 4.05;
    win.send(&[Touch::CancelScroll]);
    assert_eq!(
        win.events,
        vec![
            "scroll 0 -10 began true true false",
            "scroll 0 0 cancelled true true false",
        ]
    );
    assert!(win.page.motion_schedule().1.is_infinite());

    win.events.clear();
    win.surface.now = 5.0;
    win.wheel_at(at(50., 50.), 1., -5., Phase::Began, Phase::None, true);
    win.surface.now = 5.05;
    win.wheel_at(at(50., 50.), 2., -6., Phase::Changed, Phase::None, true);
    win.surface.now = 5.1;
    win.wheel_at(at(50., 50.), 0., 0., Phase::Ended, Phase::None, true);
    assert_eq!(
        win.events,
        vec![
            "scroll 1 -5 began true true false",
            "scroll 2 -6 changed true true false",
            "scroll 0 0 ended true true false",
        ]
    );
    assert!(win.page.motion_schedule().1.is_infinite());

    let mut rtl = Window::open(&bytes, Trust::App, Size { width: 200., height: 200. }, true);
    rtl.wheel_at(at(50., 50.), 7., 3., Phase::None, Phase::None, true);
    assert_eq!(rtl.events, vec!["scroll -7 3 began true true false"]);
}

#[test]
fn window_input_is_blocked_for_non_app_trust_and_ordered_before_live_scroll() {
    let bytes = fixture("window_input_basic");
    for trust in [Trust::User, Trust::Untrusted] {
        let mut win = Window::open(&bytes, trust, Size { width: 200., height: 200. }, false);
        win.send(&[
            Touch::ClickPress { point: at(50., 50.), clicks: 1 },
            Touch::Release {
                point: at(50., 50.),
                window_local: None,
                cancelled: false,
            },
        ]);
        win.send(&[Touch::ContextMenu {
            point: at(50., 50.),
            segments: None,
        }]);
        win.wheel_at(at(50., 50.), 0., -20., Phase::None, Phase::None, true);
        assert_eq!(win.events, vec!["tap", "menu"]);
        assert_eq!(win.scroll_offset_y("feed"), 20.);
        assert!(win.page.motion_schedule().1.is_infinite());
    }

    let both = fixture("window_input_and_live_scroll");
    let mut win = Window::open(&both, Trust::App, Size { width: 200., height: 200. }, false);
    win.wheel_at(at(50., 50.), 0., -25., Phase::None, Phase::None, true);
    assert_eq!(
        win.events,
        vec![
            "scroll 0 -25 began true true false",
            "began 0 feed 0",
            "changed 25 feed 0",
        ]
    );
    win.step_at(0.25, &[], &[]);
    assert_eq!(
        win.events,
        vec![
            "scroll 0 -25 began true true false",
            "began 0 feed 0",
            "changed 25 feed 0",
            "scroll 0 0 ended true true false",
            "ended 25 feed 0.25",
        ]
    );
    assert!(win.page.motion_schedule().1.is_infinite());

    let plain = fixture("no_handlers");
    let mut plain_win = Window::open(&plain, Trust::App, Size { width: 200., height: 200. }, false);
    plain_win.wheel_at(at(50., 50.), 0., -25., Phase::None, Phase::None, true);
    assert!(plain_win.page.motion_schedule().1.is_infinite());
}

#[test]
fn live_scroll_elastic_pull_reports_negative_offset_and_ends_after_spring_back() {
    let bytes = fixture("live_scroll_basic");
    let mut win = Window::open(&bytes, Trust::App, Size { width: 200., height: 200. }, false);
    let p = at(100., 100.);

    win.wheel_at(p, 0., 60., Phase::Began, Phase::None, true);
    assert_eq!(win.events.first().map(String::as_str), Some("began 0 feed 0"));
    let pulled_y: f64 = win
        .events
        .iter()
        .filter(|e| e.starts_with("changed "))
        .last()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    assert!(pulled_y < -2.);

    win.surface.now = 0.05;
    win.wheel_at(p, 0., 0., Phase::Ended, Phase::None, true);
    for frame in 1..=120 {
        win.step_at(0.05 + f64::from(frame) / 60., &[], &[]);
    }
    let last = win.events.last().unwrap();
    let parts: Vec<_> = last.split(' ').collect();
    assert_eq!(parts[0], "ended");
    assert_eq!(parts[2], "feed");
    let final_y: f64 = parts[1].parse().unwrap();
    assert!(final_y.abs() < 0.5);
    assert!(win.page.motion_schedule().1.is_infinite());
}

#[test]
fn host_window_input_suppresses_runtime_window_input_without_affecting_live_scroll() {
    let both = fixture("window_input_and_live_scroll");
    let mut win = Window::open(&both, Trust::App, Size { width: 200., height: 200. }, false);
    win.surface.host_window_input = true;

    win.send(&[
        Touch::ClickPress { point: at(50., 50.), clicks: 1 },
        Touch::Release { point: at(50., 50.), window_local: None, cancelled: false },
    ]);
    win.send(&[Touch::ContextMenu { point: at(50., 50.), segments: None }]);
    win.wheel_at(at(50., 50.), 0., -25., Phase::None, Phase::None, true);
    win.surface.now = 0.05;
    win.send(&[Touch::Hover { point: at(60., 50.), leave_local: None, content_changed: false }]);
    win.surface.now = 0.25;
    win.step_at(0.25, &[], &[]);
    assert_eq!(
        win.events,
        vec![
            "began 0 feed 0",
            "changed 25 feed 0",
            "ended 25 feed 0.25",
        ]
    );
    assert!(win.page.motion_schedule().1.is_infinite());

    win.events.clear();
    win.surface.now = 1.0;
    win.wheel_at(at(50., 50.), 0., -15., Phase::None, Phase::None, true);
    win.send(&[Touch::CancelScroll]);
    assert_eq!(
        win.events,
        vec![
            "began 25 feed 1",
            "changed 40 feed 1",
            "ended 40 feed 1",
        ]
    );
    assert!(win.page.motion_schedule().1.is_infinite());
}

#[test]
fn live_scroll_offset_drift_arms_due_immediately() {
    let basic = fixture("live_scroll_basic");
    let mut win = Window::open(&basic, Trust::App, Size { width: 200., height: 200. }, false);
    let instance = win.first_scroll_instance();

    win.wheel_at(at(100., 100.), 0., -20., Phase::None, Phase::None, true);
    assert_eq!(win.events, vec!["began 0 feed 0", "changed 20 feed 0"]);
    assert!((win.page.motion_schedule().1 - 0.25).abs() < 1e-9);

    win.send(&[Touch::ScrollBy { instance, distance: 100. }]);
    assert!((win.page.motion_schedule().1 - 0.0).abs() < 1e-9);

    win.step_at(0.125, &[], &[]);
    assert_eq!(
        win.events,
        vec!["began 0 feed 0", "changed 20 feed 0", "changed 120 feed 0.125"]
    );
    assert!((win.page.motion_schedule().1 - 0.25).abs() < 1e-9);
}
