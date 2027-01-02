#![forbid(unsafe_code)]

pub mod desktop_input;

use desktop_input::{Screen, at, near, square};
use loom_runtime::{
    controls::{batch::Input as Touch, scroll::Indicator},
    display::Step,
    session::Input,
};

const ROWS: &str = r#"VStack(spacing: 0) {
    for row in range(25) key row {
        Rect().frame(width: 200, height: 40).onTap { emit("tap", row) }.onHover { emit("hover", row, hovering) }.onPress { emit("press", row) }.onDrag { emit("drag", row) }
    }.onMove { emit("move", from, to) }
}"#;

const RIGHT: f64 = 195.;

fn list(modifiers: &str) -> String {
    format!("ScrollView {{ {ROWS} }}.fillWidth().fillHeight(){modifiers}.id(\"list\")")
}

fn open(source: &str) -> Screen {
    Screen::open(source, square(200.))
}

fn skin(width: f64, expanded: f64) -> Indicator {
    Indicator {
        width,
        expanded,
        radius: 2.,
        inset: 4.,
        top: None,
        bottom: None,
        hold: 1.,
        fade: 0.3,
        color: None,
        track: None,
        over: [None; 2],
    }
}

impl Screen {
    fn hover(&mut self, x: f64, y: f64) {
        self.input(&[Touch::Hover {
            point: at(x, y),
            leave_local: None,
            content_changed: false,
        }]);
    }

    fn press(&mut self, x: f64, y: f64) {
        self.input(&[Touch::ClickPress {
            point: at(x, y),
            clicks: 1,
        }]);
    }

    fn drag(&mut self, x: f64, y: f64) {
        self.input(&[
            Touch::MovePress {
                point: at(x, y),
                threshold: 3.,
            },
            Touch::Hover {
                point: at(x, y),
                leave_local: None,
                content_changed: false,
            },
        ]);
    }

    fn release(&mut self, x: f64, y: f64) {
        self.input(&[Touch::Release {
            point: at(x, y),
            window_local: None,
            cancelled: false,
        }]);
    }

    fn click(&mut self, x: f64, y: f64) {
        self.press(x, y);
        self.release(x, y);
    }

    fn wait(&mut self, seconds: f64) {
        self.now += seconds;
        self.frame();
    }

    fn y(&self) -> f64 {
        self.offset("list").y
    }

    fn bar(&self) -> Option<[f64; 4]> {
        let shown = self.page.snapshot().unwrap();
        let commands = shown
            .display
            .drawing()
            .map_or(&[][..], |scene| &scene.commands);
        let mut bars = commands.iter().filter_map(|command| match command.step {
            Step::Fill { shell, .. } if shell.radii[0] > 0. => {
                let frame = shell.frame;
                Some([frame.x, frame.y, frame.width, frame.height])
            }
            _ => None,
        });
        let bar = bars.next();
        assert_eq!(bars.next(), None);
        bar
    }

    fn is_wide(&self) -> bool {
        self.bar().is_some_and(|[_, _, width, _]| width == 7.)
    }

    fn is_scrolled(&self) -> bool {
        let tree = &self.page.snapshot().unwrap().layout.layout.tree;
        (0..tree.nodes.len() as u32).any(|e| tree.offset(e).y != 0.)
    }

    fn strength(&self) -> f64 {
        let at = self.page.named_instance("list").unwrap();
        let id = self.page.session().instances()[at as usize].identity;
        self.page.indicator_strength(id).unwrap()
    }
}

#[test]
fn the_bar_shows_while_the_pointer_is_at_the_edge() {
    let mut screen = open(&list(""));
    screen.hover(187., 100.);
    assert_eq!(screen.bar(), None);
    assert_eq!(screen.events, ["hover 2 true"]);
    screen.hover(189., 100.);
    screen.wait(10.);
    assert!(screen.is_wide());
    assert_eq!(screen.events, ["hover 2 true", "hover 2 false"]);
    screen.hover(100., 100.);
    assert!(!screen.is_wide());
    screen.hover(RIGHT, 100.);
    assert!(screen.is_wide());
    screen.input(&[Touch::Leave]);
    assert!(!screen.is_wide());
}

#[test]
fn the_knob_scrolls_in_proportion_also_outside_the_track() {
    let mut screen = open(&list(""));
    screen.press(RIGHT, 10.);
    assert_eq!(screen.bar(), Some([191., 0., 7., 40.]));
    assert_eq!(screen.y(), 0.);
    screen.drag(RIGHT, 90.);
    assert!(near(screen.y(), 400., 0.01), "{}", screen.y());
    screen.wait(1.);
    assert!(near(screen.y(), 400., 0.01), "{}", screen.y());
    screen.drag(20., 50.);
    assert!(near(screen.y(), 200., 0.01), "{}", screen.y());
    screen.input(&[Touch::Leave]);
    screen.drag(400., 900.);
    assert!(near(screen.y(), 800., 0.01), "{}", screen.y());
    assert!(screen.is_wide());
    screen.drag(100., 90.);
    screen.release(100., 90.);
    screen.hover(100., 90.);
    assert_eq!(screen.bar(), Some([195., 80., 3., 40.]));
    assert_eq!(screen.events, ["hover 12 true"]);
    screen.drag(100., 160.);
    screen.wait(1.);
    assert!(near(screen.y(), 400., 0.01), "{}", screen.y());
}

#[test]
fn a_click_on_the_track_pages_towards_the_pointer() {
    let mut screen = open(&list(""));
    for offset in [176., 352.] {
        screen.press(RIGHT, 190.);
        screen.drag(RIGHT, 100.);
        screen.release(RIGHT, 190.);
        screen.wait(1.);
        assert_eq!(screen.y(), offset);
    }
    for offset in [176., 0., 0.] {
        screen.click(RIGHT, 1.);
        screen.wait(1.);
        assert_eq!(screen.y(), offset);
    }
    screen.input(&[
        Touch::HoldShift,
        Touch::ClickPress {
            point: at(RIGHT, 100.),
            clicks: 1,
        },
    ]);
    assert!(near(screen.y(), 400., 0.01), "{}", screen.y());
    assert_eq!(screen.events, [""; 0]);
}

#[test]
fn a_hidden_bar_leaves_the_whole_width_to_the_rows() {
    let short = "ScrollView { Rect().frame(width: 200, height: 40).onTap { emit(\"tap\", 0) } }.fillWidth().fillHeight()";
    for source in [&list(".scrollIndicators(false)"), short] {
        let mut screen = open(source);
        screen.hover(RIGHT, 20.);
        assert_eq!(screen.bar(), None);
        screen.click(RIGHT, 20.);
        assert_eq!(screen.events.last().unwrap(), "tap 0");
    }
}

#[test]
fn insets_shorten_the_track() {
    let mut screen = open(&list(".scrollerInsets(top: 60, bottom: 36)"));
    screen.click(RIGHT, 20.);
    assert_eq!(screen.events.last().unwrap(), "tap 0");
    screen.press(RIGHT, 72.);
    assert_eq!(screen.bar(), Some([191., 60., 7., 24.]));
    screen.drag(RIGHT, 112.);
    assert!(near(screen.y(), 400., 0.01), "{}", screen.y());
    screen.release(RIGHT, 112.);
    screen.hover(100., 100.);
    assert_eq!(screen.bar(), Some([195., 100., 3., 24.]));
}

#[test]
fn the_bar_stays_on_the_right_in_a_right_to_left_screen() {
    let mut screen = Screen::open(
        &list(""),
        loom_runtime::page::Surface {
            right_to_left: true,
            ..square(200.)
        },
    );
    screen.click(5., 20.);
    assert_eq!(screen.events.last().unwrap(), "tap 0");
    screen.press(RIGHT, 10.);
    screen.drag(RIGHT, 90.);
    assert!(near(screen.y(), 400., 0.01), "{}", screen.y());
}

#[test]
fn the_knob_stays_under_the_pointer_while_a_lazy_list_grows() {
    let mut screen = open(
        r#"ScrollView { List(spacing: 0) { for row in range(400) key row { Rect().frame(width: 200, height: row < 40 ? 20 : 20 + row % 7 * 15) } } }.fillWidth().fillHeight().id("list")"#,
    );
    let before = screen.end("list");
    screen.press(RIGHT, 8.);
    let [_, top, _, height] = screen.bar().unwrap();
    let grab = (8. - top) / height;
    for step in 1..=9 {
        let y = f64::from(step) * 20.;
        screen.drag(RIGHT, y);
        for _ in 0..4 {
            screen.wait(0.02);
        }
        let [_, top, _, height] = screen.bar().unwrap();
        assert!(
            near(top + height * grab, y, 0.5),
            "{y}: {top} {height} {grab}"
        );
    }
    assert_ne!(screen.end("list"), before);
    screen.drag(RIGHT, 300.);
    for _ in 0..4 {
        screen.wait(0.02);
    }
    assert!(near(screen.y(), screen.end("list"), 0.5), "{}", screen.y());
}

#[test]
fn a_lost_button_or_a_missing_view_ends_the_drag() {
    let mut screen = open(&format!(
        "state shown = true\nif shown {{ {} }} else {{ Rect().fillWidth().fillHeight().onTap {{ emit(\"below\") }} }}",
        list("")
    ));
    screen.press(RIGHT, 10.);
    screen.drag(RIGHT, 90.);
    screen.hover(100., 90.);
    assert_eq!(screen.page.pressed_scroll_bar(), None);
    screen.drag(RIGHT, 160.);
    assert!(near(screen.y(), 400., 0.01), "{}", screen.y());
    assert!(screen.is_scrolled());
    screen.release(RIGHT, 160.);
    screen.press(RIGHT, 90.);
    assert!(screen.page.holds_scroll_thumb());
    screen.set("shown", Input::Bool(false));
    screen.wait(1.);
    assert!(!screen.page.holds_scroll_thumb());
    screen.drag(RIGHT, 20.);
    screen.release(RIGHT, 20.);
    assert_eq!(screen.page.named_instance("list"), None);
    assert!(!screen.is_scrolled());
    assert!(!screen.events.iter().any(|event| event == "below"));
    screen.click(RIGHT, 20.);
    assert_eq!(screen.events.last().unwrap(), "below");
}

#[test]
fn a_scroll_after_a_pause_shows_the_indicator() {
    let mut screen = open(&list(""));
    assert_eq!(screen.strength(), 0.);
    for key in [None, Some("pagedown")] {
        screen.now += 5.;
        match key {
            Some(key) => {
                screen.input(&[Touch::Key(key)]);
            }
            None => screen.scroll(at(100., 100.), 0., -20., false),
        }
        screen.frame();
        assert_eq!(screen.strength(), 1.);
        screen.wait(1.15);
        assert!(near(screen.strength(), 0.5, 0.001), "{}", screen.strength());
        screen.wait(1.);
        assert_eq!(screen.strength(), 0.);
    }
}

#[test]
fn the_knob_shrinks_while_the_edge_is_stretched() {
    let mut screen = open(&list(""));
    screen.scroll(at(100., 100.), 0., 40., true);
    let pulled = screen.y();
    assert!(pulled < 0., "{pulled}");
    let [_, top, _, height] = screen.bar().unwrap();
    assert_eq!(top, 0.);
    assert!(near(height, 40. + pulled, 0.01), "{height} {pulled}");
}

#[test]
fn the_skin_shapes_the_track_and_keeps_dragging_on_it() {
    let mut screen = open(&list(
        ".scrollerInsets(top: 10, bottom: 40).contentInsets(top: 30, bottom: 20)",
    ));
    screen.surface.indicator = Some(Indicator {
        top: Some(6.),
        bottom: Some(7.),
        ..skin(8., 10.)
    });
    screen.scroll(at(100., 100.), 0., -1., true);
    screen.scroll(at(100., 100.), 0., 1., true);
    let [x, top, width, height] = screen.bar().unwrap();
    assert_eq!((x, top, width), (188., 36., 8.));
    let length = 117.;
    screen.press(187., top + height / 2.);
    let [x, _, width, _] = screen.bar().unwrap();
    assert_eq!((x, width), (186., 10.));
    let end = screen.end("list");
    screen.drag(187., top + length / 2.);
    assert!(near(screen.y(), end / 2., 0.01), "{} of {end}", screen.y());
    screen.drag(187., top + length + 20.);
    assert!(near(screen.y(), end, 0.01), "{} of {end}", screen.y());
    let [_, top, _, height] = screen.bar().unwrap();
    assert_eq!(top + height, 153.);
    screen.release(187., 190.);
    screen.hover(100., 100.);
    screen.surface.indicator = None;
    screen.frame();
    let [x, top, width, height] = screen.bar().unwrap();
    assert_eq!((x, width), (195., 3.));
    assert!(near(top + height, 160., 0.000001), "{top} {height}");
    screen.press(RIGHT, top + height / 2.);
    screen.drag(RIGHT, -200.);
    assert_eq!(screen.bar().unwrap()[1], 10.);
    screen.release(RIGHT, -200.);
    screen.hover(100., 100.);
    screen.surface.indicator = Some(skin(14., 5.));
    screen.wait(5.);
    assert_eq!(screen.bar(), None);
    screen.hover(181., 20.);
    assert_eq!(screen.bar(), None);
    screen.hover(183., 20.);
    assert!(screen.bar().is_some());
}

#[test]
fn the_skin_sets_the_indicator_clock() {
    let mut screen = open(&list(""));
    screen.surface.indicator = Some(Indicator {
        hold: 0.4,
        fade: 0.6,
        ..skin(8., 8.)
    });
    screen.frame_at(10.);
    screen.scroll(at(100., 100.), 0., -20., false);
    screen.frame_at(10.);
    assert_eq!(screen.strength(), 1.);
    screen.frame_at(10.3);
    assert_eq!(screen.strength(), 1.);
    screen.frame_at(10.7);
    assert!(near(screen.strength(), 0.5, 0.001), "{}", screen.strength());
    screen.frame_at(11.1);
    assert_eq!(screen.strength(), 0.);
    screen.hover(RIGHT, 100.);
    screen.frame_at(15.);
    assert_eq!(screen.strength(), 1.);
}

#[test]
fn a_view_above_the_bar_keeps_the_press() {
    let mut screen = open(&format!(
        "ZStack(alignment: .topLeading) {{\n{}\nVStack(spacing: 0) {{ Rect().frame(width: 200, height: 40).onTap {{ emit(\"above\") }}; Spacer() }}.fillWidth().fillHeight()\n}}",
        list("")
    ));
    screen.click(RIGHT, 12.);
    assert_eq!(screen.events.last().unwrap(), "above");
    screen.press(RIGHT, 150.);
    assert_eq!(screen.y(), 176.);
}
