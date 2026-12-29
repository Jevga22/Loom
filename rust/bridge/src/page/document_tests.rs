use super::motion_tests::test_document;
use loom_runtime::{
    access::AccessHost,
    controls::{Point, actions::Tap, batch::{Change, Input as Touch, TimedInput}},
    layout::{box_model::Size, engine::TextAnswer, page::{TextHost, TextItem}},
    model::{Frame, SlotId, Trust},
    page::{Page, Scroll, Surface},
    session::{Event, Input},
};

struct Host;

impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer { size: Size { width: 40., height: 10. }, reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn frame(x: f64, y: f64, width: f64, height: f64) -> Frame {
    Frame { x, y, width, height }
}

struct Shown {
    page: Page<'static>,
    surface: Surface,
}

fn open(source: &str) -> Shown {
    let surface = Surface { viewport: Size { width: 200., height: 200. }, ..Surface::default() };
    let page = Page::open_bytes(test_document(source).leak(), Trust::App, &[], &[], surface, &mut Host).unwrap();
    Shown { page, surface }
}

impl Shown {
    fn set(&mut self, slot: u32, value: Input<'_>) {
        self.page.step(&[Event::Set(SlotId(slot), value)], &[], self.surface, &mut Host).unwrap();
    }

    fn scroll(&mut self, name: &str, distance: f64) {
        let instance = self.named(name);
        self.page.step(&[], &[Scroll { instance, distance }], self.surface, &mut Host).unwrap();
    }

    fn named(&self, name: &str) -> u32 {
        self.page.named_instance(name).unwrap()
    }

    fn placed(&mut self, name: &str) -> Frame {
        self.page.unposed_frame(self.named(name)).unwrap()
    }

    fn hits(&mut self, x: f64, y: f64) -> Vec<(String, Point)> {
        let hits = self.page.transformed_hits_at(Point { x, y }, &[]).unwrap();
        let shown = self.page.snapshot().unwrap();
        hits.iter().map(|hit| {
            let element = shown.layout.element(hit.instance as usize).unwrap();
            (shown.layout.id(shown.session, element).to_string(), hit.point)
        }).filter(|(name, _)| !name.is_empty()).collect()
    }

    fn named_hits(&mut self, x: f64, y: f64) -> Vec<String> {
        self.hits(x, y).into_iter().map(|(name, _)| name).collect()
    }

    fn hit(&mut self, x: f64, y: f64) -> String {
        self.hits(x, y).first().map_or(String::new(), |(name, point)| format!("{name} {},{}", point.x, point.y))
    }

    fn click(&mut self, x: f64, y: f64) -> bool {
        let point = Point { x, y };
        let events = [Touch::ClickPress { point, clicks: 1 }, Touch::Release { point, window_local: None, cancelled: false }];
        let inputs = events.map(|event| TimedInput { time: 1., event });
        let tap = |_, local: Option<Point>, _| Tap { local: local.unwrap_or_default(), window: point, modifiers: 0 };
        let (_, changes) = self.page.step_inputs(&[], &inputs, self.surface, &mut Host, tap).unwrap();
        changes.iter().any(|change| matches!(change, Change::Activate { .. }))
    }

    fn state(&self) -> Vec<String> {
        let session = self.page.snapshot().unwrap().session;
        session.state().iter().map(|&value| session.values().text(value).unwrap()).collect()
    }

    fn follow(&mut self, offset: Option<f64>) {
        self.page.follow_other_page(Some(offset)).unwrap();
        self.page.step(&[], &[], self.surface, &mut Host).unwrap();
    }

    fn drawn(&mut self, name: &str) -> Frame {
        self.page.scroll_frame(self.named(name), None).unwrap().unwrap()
    }

    fn path_opacity(&self, name: &str) -> Option<f64> {
        let shown = self.page.snapshot().unwrap();
        let element = shown.layout.element(self.named(name) as usize).unwrap();
        shown.layout.mounted_scroll_path(element).and_then(|path| path.1)
    }
}

#[test]
fn frames_count_every_parent_and_its_scroll_offset() {
    let mut page = open(r#"
        ZStack(alignment: .topLeading) {
            ScrollView {
                VStack(spacing: 0) {
                    Rect().frame(width: 40, height: 60)
                    Rect().frame(width: 40, height: 300).id("row")
                }
            }.frame(width: 100, height: 100).margin(leading: 30, top: 20).id("scroll")
        }.frame(width: 200, height: 200).id("root")
    "#);
    let start = page.placed("row");
    assert_eq!(start.y, 80.);
    page.scroll("scroll", 25.);
    assert_eq!(page.placed("row"), Frame { y: 55., ..start });
    let middle = start.x + start.width / 2.;
    assert_eq!(page.named("root"), 0);
    assert_eq!(page.page.named_instance("missing"), None);
    assert_eq!(page.named_hits(middle, 60.), ["row", "scroll", "root"]);
    assert_eq!(page.named_hits(middle, 40.), ["scroll", "root"]);
}

#[test]
fn a_toggle_flips_its_binding_or_reports_the_new_value() {
    let mut page = open(r#"
        state on = false
        state wanted = false
        state taps = 0
        VStack(alignment: .leading, spacing: 0) {
            Toggle(isOn: $on).frame(width: 40, height: 40).onTap { taps += 1 }.id("own")
            Toggle(value: wanted).frame(width: 40, height: 40).onChange { wanted = newValue }.id("reports")
        }.frame(width: 200, height: 200, alignment: .topLeading)
    "#);
    for (name, state) in [("own", 0), ("reports", 1)] {
        let place = page.placed(name);
        for expected in ["true", "false"] {
            page.click(place.x + place.width / 2., place.y + place.height / 2.);
            assert_eq!(page.state()[state], expected, "{name}");
        }
    }
    assert_eq!(page.state()[2], "2");
}

#[test]
fn a_click_reports_its_point_in_the_element_and_the_document() {
    let mut page = open(r#"
        state points = ""
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 40, height: 40).margin(leading: 30, top: 50).onTap { points = "\(x) \(y) \(rootX) \(rootY)" }
        }.frame(width: 200, height: 200)
    "#);
    assert!(page.click(35., 62.));
    assert_eq!(page.state(), ["5 12 35 62"]);
}

#[test]
fn poses_shapes_and_escaping_children_decide_what_is_hit() {
    let mut page = open(r#"
        state down = 0
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 40, height: 40).hitShape("circle").id("round")
            ZStack(alignment: .topLeading) { Rect().frame(width: 20, height: 20).offset(x: 0, y: down).id("inner") }
                .frame(width: 20, height: 20).margin(leading: 60).id("box")
        }.frame(width: 200, height: 200)
    "#);
    assert_eq!(page.hit(20., 20.), "round 20,20");
    assert_eq!(page.hit(2., 2.), "");
    assert_eq!(page.hit(70., 10.), "inner 10,10");
    page.set(0, Input::Int(100));
    assert_eq!(page.hit(70., 110.), "inner 10,10");
    assert_eq!(page.hit(70., 60.), "");
    assert_eq!(page.hit(70., 10.), "box 10,10");
}

#[test]
fn a_header_that_stays_at_the_top_takes_the_click_and_not_the_row_behind_it() {
    let mut page = open(r#"
        state taps = ""
        ScrollView {
            List(spacing: 0) {
                for i in range(12) key i { Rect().frame(width: 200, height: 40).sticky(i % 6 == 0).onTap { taps = taps + "\(i) " }.id("r\(i)") }
            }
        }.frame(width: 200, height: 200).id("list")
    "#);
    let mut scrolled = 0.;
    for (offset, expected) in [
        (0., ["r0", "r1", "r2"]), (90., ["r0", "r3", "r5"]), (210., ["r0", "r6", "r8"]), (250., ["r6", "r7", "r9"]), (0., ["r0", "r1", "r2"]),
    ] {
        page.scroll("list", offset - scrolled);
        scrolled = offset;
        let points = if offset == 0. { [10., 50., 110.] } else { [5., 50., 110.] };
        assert_eq!(points.map(|y| page.named_hits(10., y).swap_remove(0)), expected, "{offset}");
    }
    page.scroll("list", 90.);
    assert!(page.click(10., 20.));
    assert!(page.click(10., 45.));
    assert_eq!(page.state(), ["0 3 "]);
}

#[test]
fn a_busy_element_takes_the_click_without_acting() {
    let mut page = open(r#"
        state loading = true
        state taps = 0
        state behind = 0
        state on = false
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 200, height: 200).onTap { behind += 1 }
            VStack(spacing: 0) {
                Rect().frame(width: 40, height: 40).onTap { taps += 1 }
                Toggle(isOn: $on).id("toggle")
            }.busy(loading)
            Rect().frame(width: 40, height: 40).margin(leading: 160).onTap { loading = false }
        }.frame(width: 200, height: 200)
    "#);
    let toggle = page.placed("toggle");
    let points = [(20., 20.), (toggle.x + toggle.width / 2., toggle.y + toggle.height / 2.)];
    for (x, y) in points {
        page.click(x, y);
    }
    assert_eq!(page.state(), ["true", "0", "0", "false"]);
    assert!(page.click(180., 20.));
    for (x, y) in points {
        page.click(x, y);
    }
    assert_eq!(page.state(), ["false", "1", "0", "true"]);
}

#[test]
fn an_element_hidden_by_its_own_click_takes_no_other() {
    let mut page = open(r#"
        state gone = false
        ZStack { Rect().fillWidth().fillHeight().onTap { gone = true } }.hidden(gone).frame(width: 200, height: 200)
    "#);
    assert!(page.click(20., 20.));
    assert_eq!(page.state(), ["true"]);
    assert!(!page.click(20., 20.));
}

#[test]
fn a_scroll_path_carries_the_view_and_everything_in_it() {
    let mut page = open(r#"
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) { Rect().frame(width: 20, height: 10).margin(leading: 10, top: 10).id("child") }.frame(width: 40, height: 40)
                .offset(x: 10, y: 100).scrollPath(offset: 0, at: [0, 200], x: [10, 50], y: [100, 0], scale: [1, 0.5], opacity: [1, 0.2]).id("view")
        }.frame(width: 200, height: 200)
    "#);
    for (offset, place, opacity) in [
        (None, frame(20., 110., 20., 10.), 1.), (Some(0.), frame(20., 110., 20., 10.), 1.), (Some(200.), frame(55., 5., 10., 5.), 0.2),
    ] {
        page.follow(offset);
        assert_eq!(page.drawn("child"), place, "{offset:?}");
        assert_eq!(page.path_opacity("view").unwrap_or(1.), opacity, "{offset:?}");
        assert_eq!(page.path_opacity("child"), None);
    }
}

#[test]
fn a_path_scales_before_the_own_pose_of_the_view_and_moves_after_it() {
    let mut page = open(r#"
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) { Rect().frame(width: 10, height: 10).id("child") }.frame(width: 40, height: 40)
                .scale(x: -1, y: 1).scrollPath(offset: 0, at: [0, 100], x: [0, 30], scale: [1, 0.5]).id("view")
        }.frame(width: 200, height: 200)
    "#);
    page.follow(Some(100.));
    assert_eq!(page.drawn("child"), frame(65., 0., 5., 5.));
}

fn hosted(source: &str) -> Vec<String> {
    let page = open(source);
    let shown = page.page.snapshot().unwrap();
    let name = |&instance: &u32| {
        let element = shown.layout.element(instance as usize).unwrap();
        shown.layout.id(shown.session, element).to_string()
    };
    shown.layout.platform_paint_order().iter().map(name).collect()
}

#[test]
fn hosted_views_follow_the_tree_and_their_depth() {
    let column = r#"VStack { Media("a").id("a"); HStack { Media("b").id("b") }; Media("c").id("c") }"#;
    assert_eq!(hosted(column), ["a", "b", "c"]);
    let depths = r#"
        ZStack {
            HStack { Media("a").id("a"); Media("b").id("b").zIndex(-1) }.zIndex(2)
            Media("c").id("c").zIndex(1)
            Media("d").id("d").zIndex(1)
            Media("e").id("e").zIndex(-3)
        }
    "#;
    assert_eq!(hosted(depths), ["e", "c", "d", "b", "a"]);
    assert!(hosted(r#"VStack { Text("nothing hosted") }"#).is_empty());
}

#[test]
fn the_depth_of_a_hosted_view_reaches_across_rows_that_draw_nothing() {
    let rows = r#"ZStack { for i in range(0, 3) key i { Media("m").id("m\(i)").zIndex([5, 0, 1][i]) }; Media("top").id("top").zIndex(2) }"#;
    assert_eq!(hosted(rows), ["m1", "m2", "top", "m0"]);
}
