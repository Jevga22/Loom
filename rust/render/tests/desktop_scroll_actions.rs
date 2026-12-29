#![forbid(unsafe_code)]

pub mod desktop_input;

use desktop_input::{Screen, at, near};
use loom_runtime::{
    controls::{Point, batch::Input as Touch},
    layout::{box_model::Size, tree::Kind},
    page::Surface,
};

const SPRING: [(f64, f64); 6] = [
    (0., 0.),
    (0.05, 0.3797),
    (0.1, 0.7397),
    (0.2, 0.9679),
    (0.34, 0.9987),
    (0.36, 1.),
];
const HEIGHT: f64 = 100.;

fn surface() -> Surface {
    Surface {
        viewport: Size {
            width: 180.,
            height: HEIGHT,
        },
        ..Surface::default()
    }
}

fn open(source: &str) -> Screen {
    Screen::open(&format!("import scroll\n{source}"), surface())
}

fn mirrored(source: &str) -> Screen {
    Screen::open(
        &format!("import scroll\n{source}"),
        Surface {
            right_to_left: true,
            ..surface()
        },
    )
}

impl Screen {
    fn act(&mut self, name: &str, now: f64) {
        self.send(name, &[]);
        self.frame_at(now);
    }

    fn key(&mut self, key: &str) {
        self.input(&[Touch::Key(key)]);
    }

    fn list(&self) -> f64 {
        self.offset("list").y
    }

    fn strip(&self) -> f64 {
        self.offset("strip").x
    }

    fn sticks(&self) -> bool {
        self.page
            .snapshot()
            .unwrap()
            .layout
            .layout
            .tree
            .sticks_to_bottom(self.element("list"))
    }

    fn flies(
        &mut self,
        action: &str,
        start: f64,
        (from, to): (f64, f64),
        samples: &[(f64, f64)],
        offset: impl Fn(&Self) -> f64,
    ) {
        self.send(action, &[]);
        for (elapsed, progress) in samples {
            self.frame_at(start + elapsed);
            let shown = offset(self);
            assert!(
                near(shown, from + (to - from) * progress, 0.05),
                "{action} after {elapsed} s: {shown}"
            );
        }
    }
}

#[test]
fn scrolls_spring_like_mac_os_and_start_no_further_than_a_viewport_away() {
    let mut screen = open(
        r#"ScrollView { VStack(spacing: 0) {
    Rect().frame(height: 300)
    Rect().frame(height: 20).id("target")
    Rect().frame(height: 300)
} }.id("list")
on near() { scroll.toOffset("list", 80) }
on show() { scroll.reveal("target", 10) }
on bottom() { scroll.to("list", "bottom") }
on top() { scroll.to("list", "top") }"#,
    );
    screen.flies("near", 1., (0., 80.), &SPRING, Screen::list);
    screen.flies("show", 2., (190., 290.), &SPRING, Screen::list);
    screen.flies("bottom", 3., (420., 520.), &SPRING, Screen::list);
    screen.flies("top", 4., (100., 0.), &SPRING, Screen::list);
}

#[test]
fn an_animated_scroll_to_the_bottom_sticks_to_it_during_the_flight() {
    let mut screen = open(
        r#"ScrollView(anchor: .bottom) { VStack(spacing: 0) {
    Rect().frame(height: 600)
} }.id("list")
on bottom() { scroll.to("list", "bottom", true) }
on top() { scroll.to("list", "top", false) }"#,
    );
    screen.act("top", 1.);
    assert!(!screen.sticks());
    screen.act("bottom", 2.);
    assert!(screen.list() < screen.end("list"));
    assert!(screen.sticks());
    screen.frame_at(2.05);
    assert!(screen.list() < screen.end("list"));
    assert!(screen.sticks());
    screen.frame_at(2.36);
    assert!(near(screen.list(), screen.end("list"), 0.5));
    assert!(screen.sticks());
}

#[test]
fn strips_spring_across_the_whole_distance() {
    let mut screen = open(
        r#"ScrollView(.horizontal) { HStack { Rect().frame(width: 1000, height: 30) } }.id("strip")
on move() { scroll.toOffset("strip", 600) }"#,
    );
    screen.flies(
        "move",
        1.,
        (0., 600.),
        &[(0., 0.), (0.1, 0.7342), (0.2, 0.9663), (0.36, 1.)],
        Screen::strip,
    );
}

#[test]
fn a_flight_follows_a_target_that_moves() {
    let source = r#"state tall = false
ScrollView { VStack(spacing: 0) {
    Rect().frame(height: tall ? 400 : 300)
    Rect().frame(height: 20).id("target")
    Rect().frame(height: 300)
} }.id("list")
on go() { scroll.to("target", "top") }
on show() { scroll.reveal("target", 10) }
on grow() { tall = true }"#;
    for (action, end) in [("go", 300.), ("show", 290.)] {
        let mut screen = open(source);
        screen.flies(
            action,
            1.,
            (end - 100., end),
            &[(0., 0.), (0.1, 0.7397)],
            Screen::list,
        );
        screen.flies(
            "grow",
            1.,
            (end, end + 100.),
            &[(0.2, 0.9679), (0.34, 0.9987), (0.36, 1.)],
            Screen::list,
        );
    }
}

#[test]
fn a_far_scroll_of_a_lazy_list_never_shows_its_end_before_it_lands() {
    for rows in [
        "for i in range(1000) key i { Rect().frame(height: i < 1 ? 60 : 30) }",
        "for i in range(7) key i { Rect().frame(height: i < 4 ? 40 : 5) }",
    ] {
        let mut screen = open(&format!(
            "ScrollView {{ List(spacing: 0) {{ {rows} }} }}.id(\"list\")\non go() {{ scroll.to(\"list\", \"bottom\") }}"
        ));
        screen.send("go", &[]);
        let offsets: Vec<_> = [0., 0.02, 0.05, 0.1, 0.2, 0.36]
            .map(|elapsed| {
                screen.frame_at(1. + elapsed);
                screen.list()
            })
            .into();
        let end = screen.end("list");
        assert!(
            near(offsets[0], (end - HEIGHT).max(0.), 0.5),
            "{rows}: {offsets:?} of {end}"
        );
        assert!(offsets.is_sorted(), "{rows}: {offsets:?}");
        assert!(near(offsets[5], end, 0.5), "{rows}: {offsets:?} of {end}");
    }
}

const STEPS: [f64; 5] = [0.02, 0.05, 0.1, 0.2, 0.36];

fn shown_while_rows_arrive(action: &str, arrival: Option<(usize, [i64; 2])>) -> ([f64; 5], f64) {
    let mut screen = open(
        r#"state rows = range(100, 200)
on arrive(first, last) { rows = range(first, last + 1) }
on by() { scroll.by("list", -90) }
on to() { scroll.toOffset("list", 1410) }
on end() { scroll.toOffset("list", 9999) }
on bottom() { scroll.to("list", "bottom") }
ScrollView { List(spacing: 0) { for row in rows key row { Rect().frame(height: 20) } } }.id("list")"#,
    );
    screen.scroll(at(90., 50.), 0., -1500., true);
    screen.frame_at(1.);
    assert_eq!(screen.list(), 1500.);
    screen.now = 2.;
    if action == "pageup" {
        screen.key(action)
    } else {
        screen.send(action, &[])
    }
    screen.frame();
    let shown = std::array::from_fn(|step| {
        if let Some((_, rows)) = arrival.filter(|arrival| arrival.0 == step) {
            screen.send("arrive", &rows);
        }
        screen.frame_at(2. + STEPS[step]);
        screen.list()
    });
    (shown, screen.end("list"))
}

#[test]
fn rows_that_arrive_during_a_glide_do_not_move_it() {
    for action in ["by", "to", "pageup"] {
        let still = shown_while_rows_arrive(action, None).0;
        assert!(still[4] < 1440., "{action}: {still:?}");
        for arrives in 1..STEPS.len() {
            let shown = shown_while_rows_arrive(action, Some((arrives, [50, 199]))).0;
            for step in 0..STEPS.len() {
                let above = if step < arrives { 0. } else { 1000. };
                assert!(
                    near(shown[step], still[step] + above, 1e-6),
                    "{action} {arrives} {step}: {shown:?} {still:?}"
                );
            }
        }
    }
    for action in ["end", "bottom"] {
        let (shown, furthest) = shown_while_rows_arrive(action, Some((2, [100, 204])));
        assert_eq!((furthest, shown[4]), (2000., 2000.), "{action}");
        assert!(shown[2] - shown[1] < 60., "{action}: {shown:?}");
    }
}

#[test]
fn a_far_scroll_keeps_the_row_it_aims_at() {
    let mut screen = open(
        r#"ScrollView { List(spacing: 0) { for i in range(100) key i { Rect().frame(height: 30).id("row-\(i)") } } }.id("list")
on go() { scroll.to("row-5", "top", true, 400) }"#,
    );
    screen.flies(
        "go",
        1.,
        (450., 550.),
        &[(0., 0.), (0.1, 0.7397), (0.36, 1.)],
        Screen::list,
    );
}

#[test]
fn hiding_the_target_stops_an_animated_scroll() {
    let mut screen = open(
        r#"state gone = false
ScrollView { VStack(spacing: 0) {
    Rect().frame(height: 300)
    Rect().frame(height: 20).id("target").hidden(gone)
    Rect().frame(height: 300)
} }.id("list")
on go() { scroll.to("target", "center") }
on hide() { gone = true }"#,
    );
    screen.act("go", 1.);
    screen.frame_at(1.1);
    let offset = screen.list();
    assert!(offset > 0.);
    screen.act("hide", 1.4);
    assert!(
        near(screen.list(), offset, 1.),
        "{offset} {}",
        screen.list()
    );
}

#[test]
fn a_scroll_ignores_a_target_inside_a_hidden_container() {
    let mut screen = open(
        r#"ScrollView { VStack(spacing: 0) {
    Rect().frame(height: 300)
    VStack { Rect().frame(height: 20).id("target") }.hidden(true)
    Rect().frame(height: 300)
} }.id("list")
on go() { scroll.to("target", "center", false) }"#,
    );
    assert!(screen.page.named_instance("target").is_some());
    screen.act("go", 1.);
    assert_eq!(screen.list(), 0.);
}

#[test]
fn a_scroll_reaches_an_unselected_page() {
    let mut screen = open(
        r#"state page = 0
Pager(selection: $page) {
    Rect()
    Rect().id("second")
}.id("pager")
on go() { scroll.to("second", "center", false) }"#,
    );
    screen.act("go", 1.);
    assert!(
        near(screen.offset("pager").x, 180., 1.),
        "{:?}",
        screen.offset("pager")
    );
}

fn moving() -> (Screen, f64) {
    let mut screen = open(
        "ScrollView { Rect().frame(height: 800) }.id(\"list\")\non go() { scroll.toOffset(\"list\", 400, true) }",
    );
    screen.act("go", 1.);
    screen.frame_at(1.1);
    let offset = screen.list();
    assert!(offset > 0.);
    (screen, offset)
}

#[test]
fn grabbing_the_thumb_stops_a_programmatic_scroll_without_a_drag() {
    let (mut screen, offset) = moving();
    let length = HEIGHT * HEIGHT / 800.;
    let knob = (HEIGHT - length.max(24.)) * offset / 700. + 12.;
    let point = at(176., knob);
    screen.input(&[Touch::ClickPress { point, clicks: 1 }]);
    assert!(screen.page.holds_scroll_thumb());
    assert_eq!(
        screen.page.pressed_scroll_bar(),
        screen.page.named_instance("list")
    );
    screen.input(&[Touch::Release {
        point,
        window_local: None,
        cancelled: false,
    }]);
    screen.frame_at(1.4);
    assert!(
        near(screen.list(), offset, 1.),
        "{offset} {}",
        screen.list()
    );
}

#[test]
fn a_programmatic_scroll_leaves_the_bar_hidden() {
    let (screen, _) = moving();
    let instance = screen.page.named_instance("list").unwrap();
    let id = screen.page.session().instances()[instance as usize].identity;
    assert_eq!(screen.page.indicator_strength(id), Some(0.));
}

#[test]
fn navigation_keys_interrupt_a_programmatic_scroll() {
    let page = 76.;
    let ends = [
        ("home", 0.),
        ("end", 700.),
        ("up", 360.),
        ("down", 440.),
        ("pageup", 400. - page),
        ("pagedown", 400. + page),
    ];
    for (key, end) in ends {
        let (mut screen, _) = moving();
        screen.key(key);
        for now in [1.4, 2.4, 3.4] {
            screen.frame_at(now);
        }
        assert!(near(screen.list(), end, 1.), "{key}: {}", screen.list());
    }
}

#[test]
fn a_scroll_builds_and_centres_a_lazy_row() {
    let mut screen = open(
        r#"ScrollView {
    List(spacing: 0) { for i in range(100) key i {
        Text("Row \(i)").frame(height: 30).id("row-\(i)")
    } }
}.id("list")
on go() { scroll.to("row-60", "center") }"#,
    );
    assert_eq!(screen.page.named_instance("row-60"), None);
    screen.act("go", 1.);
    screen.frame_at(1.15);
    assert!(
        screen.list() > 0. && screen.list() < 1765.,
        "{}",
        screen.list()
    );
    screen.frame_at(1.4);
    let row = screen.place("row-60");
    assert!(near(row.y + row.height / 2., 50., 1.), "{row:?}");
}

#[test]
fn the_centre_survives_the_measuring_of_taller_rows_near_the_target() {
    for animated in [true, false] {
        let mut screen = open(&format!(
            r#"ScrollView {{
    List(spacing: 0) {{ for i in range(100) key i {{
        Text("Row \(i)").frame(height: i < 10 ? 24 : 70).id("row-\(i)")
    }} }}
}}.id("list")
on go() {{ scroll.to("row-60", "center", {animated}) }}"#
        ));
        screen.act("go", 1.);
        if animated {
            screen.frame_at(1.15);
            screen.frame_at(1.4);
        }
        screen.frame_at(2.);
        let row = screen.place("row-60");
        assert!(
            near(row.y + row.height / 2., HEIGHT / 2., 1.),
            "animated {animated}: {row:?}"
        );
    }
}

#[test]
fn an_action_scrolls_the_shown_alternative_of_a_view_that_fits() {
    for container in ["VStack", "List"] {
        let feed = format!(
            "ScrollView {{ {container}(spacing: 0) {{ for i in range(40) key i {{ Rect().frame(height: 30).id(\"row-\\(i)\") }} }} }}"
        );
        for width in [180., 600.] {
            let mut screen = open(&format!(
                r#"ViewThatFits {{
    {feed}.frame(minWidth: 400).id("feed")
    {feed}.id("feed")
}}
on move() {{ scroll.toOffset("feed", 60, false) }}
on last() {{ scroll.to("row-39", "bottom", false) }}"#
            ));
            screen.surface.viewport.width = width;
            screen.frame_at(0.5);
            let shown = screen.page.snapshot().unwrap();
            let count = shown.session.instances().len() as u32;
            let feeds = (0..count).filter(|&i| {
                shown
                    .layout
                    .instance_has_id(shown.session, i, "feed")
                    .unwrap()
            });
            assert_eq!(feeds.count(), 2);
            for (now, (action, end)) in [(1., ("move", 60.)), (2., ("last", 1100.))] {
                screen.act(action, now);
                let tree = &screen.page.snapshot().unwrap().layout.layout.tree;
                let fits = (0..tree.nodes.len() as u32)
                    .find(|&e| tree.is_live(e) && tree.n(e).kind == Kind::Fits);
                let offset = tree.offset(tree.chosen(fits.unwrap())).y;
                assert!(
                    near(offset, end, 1.),
                    "{action} of {container} in {width} points: {offset}"
                );
            }
        }
    }
}

#[test]
fn offsets_a_reveal_and_the_edges_move_the_list_at_once() {
    let mut screen = open(
        r#"ScrollView { VStack(spacing: 0) {
    Rect().frame(height: 300)
    Rect().frame(height: 20).id("target")
    Rect().frame(height: 300)
} }.id("list")
on shift() { scroll.toOffset("list", 100, false); scroll.by("list", 30, false) }
on show() { scroll.reveal("target", 10, false) }
on bottom() { scroll.to("list", "bottom", false) }"#,
    );
    for (now, (action, end)) in [
        (1., ("shift", 130.)),
        (2., ("show", 290.)),
        (3., ("show", 290.)),
        (4., ("bottom", 520.)),
    ] {
        screen.act(action, now);
        assert!(near(screen.list(), end, 1.), "{action}: {}", screen.list());
    }
}

#[test]
fn every_step_of_a_repeated_scroll_counts() {
    let mut screen = open(
        r#"ScrollView { Rect().frame(height: 2000) }.id("list")
on down() { scroll.by("list", 100) }
on back() { scroll.by("list", -50, false) }"#,
    );
    for step in 0..4 {
        let now = 1. + f64::from(step) / 5.;
        screen.act("down", now);
        screen.frame_at(now + 0.1);
    }
    assert!(screen.list() < 399., "{}", screen.list());
    screen.frame_at(2.);
    assert!(near(screen.list(), 400., 1.), "{}", screen.list());
    screen.act("down", 3.);
    screen.frame_at(3.1);
    screen.act("back", 3.2);
    assert!(near(screen.list(), 450., 1.), "{}", screen.list());
}

#[test]
fn every_step_of_a_repeated_scroll_counts_from_the_leading_edge() {
    let mut screen = mirrored(
        r#"ScrollView(.horizontal) { HStack { Rect().frame(width: 1000, height: 30) } }.id("strip")
on next() { scroll.by("strip", 100) }"#,
    );
    for now in [1., 1.1] {
        screen.act("next", now);
    }
    screen.frame_at(2.);
    assert!(near(screen.strip(), 620., 1.), "{}", screen.strip());
}

#[test]
fn horizontal_offsets_are_measured_from_the_leading_edge() {
    let mut screen = mirrored(
        r#"ScrollView(.horizontal) { HStack { Rect().frame(width: 1000, height: 30) } }.id("strip")
on move() { scroll.toOffset("strip", 80, false); scroll.by("strip", 30, false) }"#,
    );
    screen.act("move", 1.);
    assert!(near(screen.strip(), 710., 1.), "{}", screen.strip());
}

#[test]
fn horizontal_offsets_interrupt_a_flight_and_stop_at_the_edge() {
    let mut screen = open(
        r#"ScrollView(.horizontal) { HStack { Rect().frame(width: 1000, height: 30) } }.id("strip")
on move() { scroll.toOffset("strip", 600) }
on stop() { scroll.toOffset("strip", 30, false); scroll.by("strip", -50, false) }"#,
    );
    screen.act("move", 1.);
    screen.frame_at(1.1);
    assert!(screen.strip() > 0.);
    screen.act("stop", 1.2);
    screen.frame_at(2.);
    assert_eq!(screen.strip(), 0.);
}

#[test]
fn nested_scroll_containers_anchor_and_reveal() {
    let mut screen = open(
        r#"ScrollView {
    VStack(alignment: .leading, spacing: 0) {
        Rect().frame(width: 180, height: 150)
        ScrollView(.horizontal) {
            HStack(spacing: 0) {
                Rect().frame(width: 150, height: 40)
                Rect().frame(width: 60, height: 40).id("cell")
                Rect().frame(width: 390, height: 40)
            }
        }.frame(width: 180, height: 40).id("strip")
        Rect().frame(width: 180, height: 400)
    }
}.fillWidth().fillHeight().id("outer")
on centerCell() { scroll.to("cell", "center", false) }
on revealCell() { scroll.reveal("cell", 10, false) }"#,
    );
    screen.scroll(at(90., 50.), 0., -40., true);
    assert_eq!(screen.offset("outer").y, 40.);
    screen.act("centerCell", 1.);
    assert!(near(screen.strip(), 90., 1.), "{}", screen.strip());
    assert!(
        near(screen.offset("outer").y, 40., 1.),
        "{:?}",
        screen.offset("outer")
    );
    screen.act("revealCell", 2.);
    assert!(
        near(screen.offset("outer").y, 140., 1.),
        "{:?}",
        screen.offset("outer")
    );
    assert!(near(screen.strip(), 90., 1.), "{}", screen.strip());

    let mut nested = open(
        r#"ScrollView {
    VStack(spacing: 0) {
        Rect().frame(height: 120)
        ScrollView {
            VStack(spacing: 0) {
                Rect().frame(height: 200)
                Rect().frame(height: 20).id("innerTarget")
                Rect().frame(height: 200)
            }
        }.frame(height: 80).id("inner")
        Rect().frame(height: 300)
    }
}.fillWidth().fillHeight().id("outer")
on moveInner() { scroll.to("innerTarget", "top", false, 5) }"#,
    );
    nested.scroll(at(90., 50.), 0., -60., true);
    assert_eq!(nested.offset("outer").y, 60.);
    nested.act("moveInner", 1.);
    assert!(
        near(nested.offset("inner").y, 205., 1.),
        "{:?}",
        nested.offset("inner")
    );
    assert!(
        near(nested.offset("outer").y, 60., 1.),
        "{:?}",
        nested.offset("outer")
    );
}

#[test]
fn horizontal_anchors_and_offsets_from_right_to_left() {
    let mut screen = mirrored(
        r#"ScrollView(.horizontal) {
    HStack(spacing: 0) {
        Rect().frame(width: 200, height: 30)
        Rect().frame(width: 100, height: 30).id("item")
        Rect().frame(width: 300, height: 30)
    }
}.frame(width: 180, height: 30).id("strip")
on toEnd() { scroll.to("strip", "end", false) }
on toStart() { scroll.to("strip", "start", false) }
on step() { scroll.by("strip", 50, false) }
on itemEnd() { scroll.to("item", "end", false) }"#,
    );
    for (now, (action, end)) in [
        (1., ("toEnd", 0.)),
        (2., ("toStart", 420.)),
        (3., ("step", 370.)),
        (4., ("itemEnd", 300.)),
    ] {
        screen.act(action, now);
        assert!(
            near(screen.strip(), end, 1.),
            "{action}: {}",
            screen.strip()
        );
    }
}

#[test]
fn a_scroll_uses_the_layout_and_not_the_transforms_of_its_target() {
    let mut screen = open(
        r#"ScrollView {
    VStack(spacing: 0) {
        Rect().frame(height: 200)
        Rect().frame(height: 20).offset(y: 60).scale(0.5).id("target")
        Rect().frame(height: 300)
    }
}.id("list")
on go() { scroll.to("target", "top", false) }"#,
    );
    screen.act("go", 1.);
    assert!(near(screen.list(), 200., 1.), "{}", screen.list());
}

#[test]
fn a_scroll_in_a_closed_page_lands_before_the_page_opens() {
    let calls = [
        ("to(\"row-30\", \"top\"", "row-30"),
        ("to(\"list\", \"bottom\"", "row-98"),
        ("toOffset(\"list\", 240", "row-10"),
        ("by(\"list\", 240", "row-10"),
    ];
    for (call, first) in calls {
        for animated in [true, false] {
            let mut screen = open(&format!(
                r#"state page = 0
Pager(selection: $page) {{
    Rect()
    ScrollView {{ List(spacing: 0) {{ for i in range(100) key i {{ Rect().frame(height: i < 10 ? 24 : 50).id("row-\(i)") }} }} }}.id("list")
}}
on go() {{ scroll.{call}, {animated}) }}
on turn() {{ page = 1 }}"#
            ));
            for (now, action) in [(1., Some("go")), (2., Some("turn")), (3., None)] {
                if let Some(action) = action {
                    screen.send(action, &[]);
                }
                screen.frame_at(now);
                let row = screen.place(first);
                assert!(
                    near(row.y, 0., 1.),
                    "{call} animated {animated} in frame {now}: {row:?}"
                );
            }
        }
    }
}

#[test]
fn a_scroll_to_a_built_row_of_a_closed_page_lands_below_new_rows() {
    let mut screen = open(
        r#"state page = 1
state first = 0
Pager(selection: $page) {
    Rect()
    ScrollView { List(spacing: 0) { for i in range(first, 100) key i { Rect().frame(height: 50).id("row-\(i)") } } }
}
on turn(p) { page = p }
on go() { first = -40; scroll.to("row-1", "top", false) }"#,
    );
    let run = |screen: &mut Screen, action: &str, arguments: &[i64]| {
        screen.send(action, arguments);
        for _ in 0..3 {
            screen.frame_at(screen.now + 1.);
        }
    };
    run(&mut screen, "turn", &[0]);
    assert!(screen.page.named_instance("row-1").is_some());
    run(&mut screen, "go", &[]);
    run(&mut screen, "turn", &[1]);
    assert_eq!(screen.place("row-1").y, 0.);
}

#[test]
fn a_wheel_takes_a_list_out_of_a_programmatic_scroll() {
    let mut screen = open(
        "ScrollView { VStack { Rect().frame(height: 1000) } }.id(\"list\")\non move() { scroll.to(\"list\", \"bottom\") }",
    );
    screen.act("move", 1.);
    assert_eq!(screen.list(), 800.);
    screen.scroll(Point { x: 90., y: 50. }, 0., 768., true);
    screen.frame_at(2.);
    assert_eq!(screen.list(), 32.);
}

#[test]
fn an_unanimated_scroll_to_an_edge_does_not_end_a_pull() {
    let mut screen = open(
        r#"ScrollView { VStack { Rect().frame(height: 1000) } }.anchor(.bottom).id("list")
on top() { scroll.to("list", "top", false) }
on bottom() { scroll.to("list", "bottom", false) }"#,
    );
    let point = at(90., 50.);
    screen.scroll(point, 0., 900., true);
    screen.scroll(point, 0., 60., true);
    let pulled = screen.list();
    assert!(pulled < 0., "{pulled}");
    screen.act("top", screen.now);
    assert_eq!(screen.list(), pulled);
    for dy in [-1000., -1000., -60.] {
        screen.scroll(point, 0., dy, true);
    }
    let pulled = screen.list();
    assert!(pulled > screen.end("list"), "{pulled}");
    screen.act("bottom", screen.now);
    assert_eq!(screen.list(), pulled);
    assert!(screen.sticks());
}
