#![forbid(unsafe_code)]

pub mod desktop_input;

use desktop_input::{Screen, Wheel, at};
use loom_runtime::{
    controls::{Point, wheel::Phase},
    model::Value,
    layout::box_model::Size,
    page::Surface,
    session::{Event, Input},
};

fn open(source: &str, width: f64, height: f64, right_to_left: bool) -> Screen {
    let mut surface = Surface { viewport: Size { width, height }, ..Surface::default() };
    surface.right_to_left = right_to_left;
    Screen::open(source, surface)
}

fn edge(screen: &mut Screen, name: &str) {
    screen.page.step(&[Event::Handler("edge", &[Input::Text(name)])], &[], screen.surface, &mut desktop_input::Host).unwrap();
    screen.frame();
}

fn put(screen: &mut Screen, values: &[(&str, Input<'_>)]) {
    for &(name, value) in values {
        screen.set(name, value);
    }
    screen.frame();
}

#[test]
fn a_horizontal_scroll_pages_at_its_own_trailing_end() {
    for right_to_left in [false, true] {
        let mut screen = open(
            r#"import scroll
state loads = 0
ScrollView {
    VStack(spacing: 0) {
        ScrollView(.horizontal) {
            HStack(spacing: 0) {
                Rect().fill("red").frame(width: 1000, height: 10)
            }.loadMore(id: "items", threshold: 50)
        }.frame(width: 100, height: 10)
        Rect().fill("blue").frame(width: 100, height: 1000)
    }
}.frame(width: 100, height: 60).id("page")
on edge(name) { scroll.to("page", name, false) }
on loadMore(id) { loads = loads + 1 }"#,
            100.,
            60.,
            right_to_left,
        );
        assert_eq!(screen.value("loads"), Value::Int(0), "at rest, rtl {right_to_left}");
        edge(&mut screen, "bottom");
        assert_eq!(screen.value("loads"), Value::Int(0), "page at the bottom, rtl {right_to_left}");
        edge(&mut screen, "top");
        screen.scroll(at(50., 5.), if right_to_left { 900. } else { -900. }, 0., true);
        screen.frame();
        assert_eq!(screen.value("loads"), Value::Int(1), "strip at the trailing end, rtl {right_to_left}");
    }
}

#[test]
fn vertical_content_inside_a_horizontal_scroll_pages_with_the_page() {
    let mut screen = open(
        r#"import scroll
state loads = 0
ScrollView {
    ScrollView(.horizontal) {
        VStack(spacing: 0) {
            Rect().fill("red").frame(width: 100, height: 1000)
        }.loadMore(id: "items", threshold: 50)
    }.frame(width: 100, height: 1000)
}.frame(width: 100, height: 60).id("page")
on edge(name) { scroll.to("page", name, false) }
on loadMore(id) { loads = loads + 1 }"#,
        100.,
        60.,
        false,
    );
    assert_eq!(screen.value("loads"), Value::Int(0));
    edge(&mut screen, "bottom");
    assert_eq!(screen.value("loads"), Value::Int(1));
}

#[test]
fn a_hidden_scroll_loads_no_page_until_it_is_shown() {
    let mut screen = open(include_str!("../../../Tests/Fixtures/hidden-scroll-load-more.loom"), 300., 240., false);
    assert_eq!(screen.value("loads"), Value::Int(0));
    put(&mut screen, &[("hidden", Input::Bool(false))]);
    assert_eq!(screen.value("loads"), Value::Int(1));
    put(&mut screen, &[("hidden", Input::Bool(true)), ("loading", Input::Bool(true))]);
    put(&mut screen, &[("loading", Input::Bool(false))]);
    assert_eq!(screen.value("loads"), Value::Int(1));
    put(&mut screen, &[("hidden", Input::Bool(false))]);
    assert_eq!(screen.value("loads"), Value::Int(2));
    put(&mut screen, &[("hidden", Input::Bool(true)), ("revision", Input::Int(1))]);
    assert_eq!(screen.value("loads"), Value::Int(2));
    put(&mut screen, &[("hidden", Input::Bool(false))]);
    assert_eq!(screen.value("loads"), Value::Int(3));
}

#[test]
fn lists_without_ids_in_one_scroll_view_load_together() {
    for second in ["rows", "rows + 100"] {
        let source = format!(
            r#"state rows = 1
state loads = 0
ScrollView {{
    VStack {{
        VStack {{ Text("First") }}.loadMore(token: rows)
        VStack {{ Text("Second") }}.loadMore(token: {second})
    }}
}}
on loadMore(id) {{ if id == "list" {{ loads = loads + 1 }} }}"#
        );
        let mut screen = open(&source, 300., 240., false);
        screen.frame();
        screen.frame();
        assert_eq!(screen.value("loads"), Value::Int(1), "{second}");
        put(&mut screen, &[("rows", Input::Int(2))]);
        screen.frame();
        assert_eq!(screen.value("loads"), Value::Int(2), "{second}");
    }
}

#[test]
fn a_list_keeps_its_page_when_the_one_before_it_leaves() {
    let mut screen = open(include_str!("../../../Tests/Fixtures/conditional-load-more.loom"), 300., 240., false);
    screen.frame();
    assert_eq!(screen.value("loads"), Value::Int(2));
    put(&mut screen, &[("first", Input::Bool(false))]);
    screen.frame();
    assert_eq!(screen.value("loads"), Value::Int(2));
}

#[test]
fn lists_without_ids_each_load_once() {
    let mut screen = open(include_str!("../../../Tests/Fixtures/two-pages-load-more.loom"), 300., 240., false);
    screen.frame();
    screen.frame();
    assert_eq!(screen.value("loads"), Value::Int(2));
}

const FEED: &str = r#"state phases = []
state inputs = []
on liveScroll(phase, y, id, t) { phases = phases + [[phase, y, id, t > 0]] }
on windowInput(kind, dx, dy, phase, precise, over, momentum) { inputs = inputs + [[kind, dy, phase, precise, over]] }
ScrollView {
    VStack(spacing: 0) {
        for i in range(60) { Text("Row \(i)").frame(height: 40).fillWidth() }
    }
}.id("feed")"#;

fn phases(screen: &Screen) -> Vec<Vec<String>> {
    let values = screen.page.session().values();
    let list = |value| {
        let Value::List(range) = value else { panic!("not a list") };
        values.list(range).unwrap()
    };
    list(screen.value("phases")).iter().map(|&row| list(row).iter().map(|&v| values.text(v).unwrap()).collect()).collect()
}

fn offset(report: &[String]) -> f64 {
    report[1].parse().unwrap()
}

fn gesture(screen: &mut Screen, point: Point, dy: f64, phase: Phase) {
    screen.turn(Wheel { point, delta: at(0., dy), precise: true, phase, momentum: Phase::None });
}

fn feed(source: &str) -> Screen {
    let mut screen = open(source, 300., 400., false);
    screen.now = 1000.;
    screen
}

#[test]
fn live_scroll_reports_the_users_gesture_with_its_offset() {
    let (mut screen, p) = (feed(FEED), at(100., 100.));
    gesture(&mut screen, p, 0., Phase::Began);
    gesture(&mut screen, p, -30., Phase::Changed);
    screen.frame();
    gesture(&mut screen, p, 0., Phase::Ended);
    screen.frame();
    let reports = phases(&screen);
    assert_eq!([&reports[0][0], &reports[0][2], &reports[0][3]], ["began", "feed", "true"]);
    let changed = reports.iter().rfind(|report| report[0] == "changed").expect("a changed report");
    assert!((offset(changed) - 30.).abs() < 0.5);
}

#[test]
fn a_pull_past_the_top_reports_negative_offsets_and_ends_after_the_spring_back() {
    let (mut screen, p) = (feed(FEED), at(100., 100.));
    gesture(&mut screen, p, 0., Phase::Began);
    gesture(&mut screen, p, 60., Phase::Changed);
    screen.frame();
    let reports = phases(&screen);
    assert!(offset(reports.iter().rfind(|report| report[0] == "changed").unwrap()) < -2.);
    gesture(&mut screen, p, 0., Phase::Ended);
    screen.frame();
    for _ in 0..240 {
        screen.frame_at(screen.now + 1. / 120.);
    }
    let last = phases(&screen).pop().unwrap();
    assert_eq!(last[0], "ended");
    assert!(offset(&last).abs() < 0.5);
}

#[test]
fn a_live_scroll_offset_starts_at_zero_under_a_top_content_inset() {
    let (mut screen, p) = (feed(&FEED.replace("}.id(", "}.contentInsets(top: 100).id(")), at(100., 200.));
    gesture(&mut screen, p, 0., Phase::Began);
    gesture(&mut screen, p, -30., Phase::Changed);
    screen.frame();
    let reports = phases(&screen);
    assert!(offset(&reports[0]).abs() < 0.5);
    let last = reports.last().unwrap();
    assert_eq!(last[0], "changed");
    assert!((offset(last) - 30.).abs() < 0.5);
}

#[test]
fn a_wheel_that_moves_to_another_scroll_view_ends_the_first_live_scroll() {
    let mut screen = feed(
        r#"state phases = []
on liveScroll(phase, y, id) { phases = phases + [[phase, id]] }
HStack(spacing: 0) {
    for name in ["left", "right"] key name {
        ScrollView { Rect().frame(height: 2000).fillWidth() }.frame(width: 150).fillHeight().id(name)
    }
}"#,
    );
    screen.scroll(at(50., 100.), 0., -40., false);
    screen.scroll(at(200., 100.), 0., -40., false);
    screen.frame();
    assert_eq!(phases(&screen), [["began", "left"], ["changed", "left"], ["ended", "left"], ["began", "right"], ["changed", "right"]]);
}
