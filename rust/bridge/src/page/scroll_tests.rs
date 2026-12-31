use super::{motion_tests::test_document, pointer_tests::{Host, Pointer, at}};
use loom_runtime::{
    controls::{Point, batch::{Input as Touch, PagerInput}, wheel::Phase},
    layout::{box_model::Size, page::PageLayout, request::{Aim, ScrollRequest}, style::flag, tree::{Kind, Tree}},
    model::{Frame, SlotId, Trust},
    page::Scroll,
    session::{Event, Input},
};

const ON_TAP: u16 = 35;

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!("../../../../Tests/Fixtures/", $name, ".loom"))
    };
}

impl Pointer {
    fn sized(source: &str, width: f64, height: f64) -> Self {
        Self::load(test_document(source), Trust::App, width, height)
    }

    fn step(&mut self, events: &[Event<'_>], scrolls: &[Scroll]) {
        self.page.step(events, scrolls, self.surface, &mut Host).unwrap();
    }

    fn slot(&self, name: &str) -> usize {
        let document = self.page.snapshot().unwrap().session.document();
        document.slots.iter().position(|slot| document.constants.string(slot.name) == Some(name)).unwrap()
    }

    fn write(&mut self, values: &[(&str, Input<'_>)]) {
        let events: Vec<_> = values.iter().map(|&(name, value)| Event::Set(SlotId(self.slot(name) as u32), value)).collect();
        self.step(&events, &[]);
    }

    fn write_rows(&mut self, lists: &[(&str, std::ops::Range<i64>)]) {
        let rows: Vec<_> = lists.iter().map(|(name, range)| (*name, range.clone().map(Input::Int).collect::<Vec<_>>())).collect();
        self.write(&rows.iter().map(|(name, rows)| (*name, Input::List(rows))).collect::<Vec<_>>());
    }

    fn read(&self, name: &str) -> String {
        self.state().swap_remove(self.slot(name))
    }

    fn numbers(&self, name: &str) -> Vec<i64> {
        let text = self.read(name);
        text.trim_matches(['[', ']']).split(", ").filter(|item| !item.is_empty()).map(|item| item.parse().unwrap()).collect()
    }

    fn resize(&mut self, width: f64, height: f64) {
        self.surface.viewport = Size { width, height };
        self.step(&[], &[]);
    }

    fn view(&self, instance: u32) -> (&Tree, u32) {
        let layout = self.page.snapshot().unwrap().layout;
        (&layout.layout.tree, layout.element(instance as usize).unwrap())
    }

    fn offset(&self, name: &str) -> Point {
        let (tree, element) = self.view(self.named(name));
        let offset = tree.offset(element);
        at(offset.x, offset.y)
    }

    fn insets(&self, name: &str) -> [f64; 2] {
        let (tree, element) = self.view(self.named(name));
        tree.scroll(element).map_or([0.; 2], |scroll| [scroll.inset_top, scroll.inset_bottom])
    }

    fn content_height(&self, name: &str) -> f64 {
        let (tree, element) = self.view(self.named(name));
        tree.content(element).height
    }

    fn move_to(&mut self, name: &str, y: f64) {
        let distance = y - self.offset(name).y;
        self.step(&[], &[Scroll { instance: self.named(name), distance }]);
    }

    fn ask(&mut self, id: &str, y: f64) -> bool {
        let request = ScrollRequest { id: id.to_owned(), aim: Aim::Offset(y), animated: false, duration: None };
        let found = self.page.scroll_moved_by(&request).is_some();
        self.page.request_scroll(request);
        self.step(&[], &[]);
        found
    }

    fn held(&self, scroll: u32) -> (usize, f64) {
        let layout = self.page.snapshot().unwrap().layout;
        let (_, index, y) = layout.held_row_in_view(layout.element(scroll as usize).unwrap(), 0.).unwrap();
        (index, y)
    }

    fn hold_at(&mut self, scroll: u32, key: i64, offset: f64) {
        self.page.hold_row(Some(scroll), Some(Input::Int(key)), offset, false).unwrap();
    }

    fn turns_page(&mut self, point: Point) -> bool {
        let pager = self.named("pager");
        let paging = PagerInput { owner: None, locked: false, precise: true };
        let turn = self.page.wheel_targets(point, -60., 0., Some(paging)).unwrap().pager;
        let steps = turn.map(|turn| turn.steps.iter().map(|step| (step.instance, step.offset)).collect::<Vec<_>>());
        assert!(steps.is_none() || steps == Some(vec![(pager, 60.)]), "{steps:?}");
        steps.is_some()
    }

    fn roll(&mut self, point: Point) {
        let start = self.surface.now;
        let turn = |after| (after, -40., Phase::Changed);
        for (after, dy, phase) in [(0., -40., Phase::Began), turn(0.016), turn(0.032), turn(0.048), turn(0.064), (0.1, 0., Phase::Ended)] {
            self.surface.now = start + after;
            self.send(&[Touch::Wheel { point, dx: 0., dy, phase, momentum: Phase::None, precise: true, modifiers: 0, inverted: false }]);
        }
        self.surface.now = start + 10.;
        self.step(&[Event::Clock(self.surface.now)], &[]);
    }
}

fn two_lists() -> Pointer {
    let mut view = Pointer::sized(fixture!("held-two-scrolls"), 200., 300.);
    view.write_rows(&[("rowsA", 1..31), ("rowsB", 101..131)]);
    view
}

#[test]
fn a_scroll_view_is_found_by_its_id_and_the_first_one_without_it() {
    let view = two_lists();
    let find = |name| view.page.scroll_instance(name);
    let (a, b) = (view.named("a"), view.named("b"));
    assert_ne!(a, b);
    assert_eq!([None, Some("a"), Some("b"), Some("missing"), Some("a1")].map(find), [Some(a), Some(a), Some(b), None, None]);

    let mut view = Pointer::sized(r#"
        state tab = "inbox"
        ScrollView { Rect().frame(height: 900) }.frame(width: 100, height: 100).id(tab)
    "#, 200., 300.);
    for (name, other) in [("inbox", "archive"), ("archive", "inbox")] {
        view.write(&[("tab", Input::Text(name))]);
        assert!(view.page.scroll_instance(Some(name)).is_some());
        assert_eq!(view.page.scroll_instance(Some(other)), None);
    }
}

#[test]
fn only_the_scroll_view_that_fits_is_found() {
    let view = Pointer::sized(fixture!("scroll-target-choices"), 200., 300.);
    for (name, found) in [("nothing", false), ("wideScroll", true), ("narrowScroll", false)] {
        assert_eq!(view.page.scroll_instance(Some(name)).is_some(), found, "{name}");
    }

    let mut view = Pointer::sized(fixture!("scroll-target-width"), 400., 300.);
    for (width, shown, other) in [(400., "narrow", "wide"), (600., "wide", "narrow")] {
        view.resize(width, 300.);
        assert_eq!(view.page.scroll_instance(Some(other)), None);
        let shown = view.page.scroll_instance(Some(shown));
        assert!(shown.is_some());
        assert_eq!(view.page.scroll_instance(None), shown);
    }
}

#[test]
fn scrolling_one_scroll_view_leaves_the_other_alone() {
    let mut view = two_lists();
    for (name, y, found, places) in [("b", 120., true, [0., 120.]), ("a", 60., true, [60., 120.]), ("missing", 10., false, [60., 120.]), ("a", 0., true, [0., 120.])] {
        assert_eq!(view.ask(name, y), found, "{name}");
        assert_eq!(["a", "b"].map(|name| view.offset(name).y), places);
    }
    view.move_to("b", 40.);
    assert_eq!(["a", "b"].map(|name| view.offset(name).y), [0., 40.]);
}

#[test]
fn content_insets_belong_to_their_scroll_view_and_follow_state() {
    let mut view = two_lists();
    for inset in [50, 90] {
        view.write(&[("inset", Input::Int(inset))]);
        let top = inset as f64;
        assert_eq!(["a", "b"].map(|name| view.insets(name)), [[top, 10.], [0., 0.]]);
        assert_eq!(["a1", "b101"].map(|name| view.drawn(name).y), [top, 0.]);
        assert_eq!(["a", "b"].map(|name| view.content_height(name)), [top + 1210., 1200.]);
    }
}

#[test]
fn host_insets_reach_the_first_scroll_view_without_its_own() {
    let mut view = Pointer::sized(r#"
        state rows = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
        ScrollView { List(spacing: 0) { for r in rows key r { Rect().frame(height: 40).fillWidth().id("r\(r)") } } }.fillWidth().fillHeight().id("only")
    "#, 200., 300.);
    view.page.set_host_insets(Some([30., 20.])).unwrap();
    view.step(&[], &[]);
    assert_eq!(view.insets("only"), [30., 20.]);
    assert_eq!(view.drawn("r1").y, 30.);

    let mut view = two_lists();
    for insets in [[5., 5.], [12., 4.]] {
        view.page.set_host_insets(Some(insets)).unwrap();
        view.step(&[], &[]);
        assert_eq!(["a", "b"].map(|name| view.insets(name)), [[50., 10.], [0., 0.]]);
    }
}

#[test]
fn insets_that_are_not_finite_are_ignored() {
    let mut view = Pointer::sized(fixture!("scroll-target-insets"), 200., 300.);
    assert_eq!(view.insets("s"), [40., 40.]);
    for undefined in [false, true] {
        view.step(&[Event::Handler("grow", &[Input::Bool(undefined)])], &[]);
        assert_eq!(view.insets("s"), [0., 0.]);
        assert_eq!(view.content_height("s"), 800.);
        let scroll = view.named("s");
        let bars = view.page.hit_target(at(10., 10.), |instance, target| instance == scroll && target.scroller_insets == [0., 0.]).unwrap();
        assert_eq!(bars.map(|hit| hit.instance), Some(scroll));
    }
}

#[test]
fn each_scroll_view_keeps_the_row_it_holds() {
    let mut view = two_lists();
    let (a, b) = (view.named("a"), view.named("b"));
    assert_eq!([a, b].map(|scroll| view.held(scroll)), [(0, 50.), (0, 0.)]);
    view.hold_at(a, 1, 50.);
    view.hold_at(b, 101, 0.);
    view.write_rows(&[("rowsA", -9..31), ("rowsB", 91..131)]);
    assert_eq!(["a1", "b101"].map(|name| view.drawn(name).y), [50., 0.]);
    assert_eq!(["a", "b"].map(|name| view.offset(name).y), [400., 400.]);

    let mut view = two_lists();
    view.write_rows(&[("rowsA", -9..31)]);
    assert_eq!(view.offset("a").y, 0.);

    let mut view = two_lists();
    let first = view.page.scroll_instance(None).unwrap();
    assert_eq!(first, a);
    view.hold_at(first, 1, 50.);
    view.write_rows(&[("rowsA", -9..31)]);
    assert_eq!((view.drawn("a1").y, view.offset("a").y), (50., 400.));
}

#[test]
fn a_hold_on_one_scroll_view_leaves_the_other_free() {
    let mut view = two_lists();
    let (a, b) = (view.named("a"), view.named("b"));
    let holds = |view: &Pointer| {
        let layout = view.page.snapshot().unwrap().layout;
        [a, b].map(|scroll| layout.holds_row(layout.element(scroll as usize).unwrap()))
    };
    assert_eq!(holds(&view), [false, false]);
    view.hold_at(b, 101, 0.);
    assert_eq!(holds(&view), [false, true]);
    view.page.hold_row(Some(b), None, 0., false).unwrap();
    assert_eq!(holds(&view), [false, false]);
    view.hold_at(view.page.scroll_instance(None).unwrap(), 1, 50.);
    assert_eq!(holds(&view), [true, false]);
}

#[test]
fn a_bound_offset_is_followed_in_the_same_update() {
    let mut view = Pointer::sized(r#"
        state y = 0
        state rows = map(range(60), i => ["id": i + 1])
        func p(v) = clamp(v / 140, 0, 1)
        VStack(spacing: 0) {
            Rect().frame(height: 200 - 144 * p(y)).fillWidth().id("header")
            ScrollView(offset: $y) {
                List { for r in rows key r.id { Text("Row \(r.id)").frame(height: 40).fillWidth().id("r-\(r.id)") } }
            }.grow().id("s")
        }
    "#, 400., 600.);
    assert_eq!((view.read("y").as_str(), view.drawn("header").height), ("0", 200.));
    for (y, header) in [(70., 128.), (500., 56.)] {
        view.move_to("s", y);
        assert_eq!((view.read("y"), view.drawn("header").height), (y.to_string(), header));
    }

    let mut view = Pointer::sized(r#"
        state y = 0
        state seen = []
        ScrollView(offset: $y) { VStack { for i in range(40) { Text("\(i)").frame(height: 40) } } }.onChange { seen.append(newValue) }.id("s")
    "#, 400., 600.);
    [120., 120., 200.].into_iter().for_each(|y| view.move_to("s", y));
    view.step(&[], &[]);
    assert_eq!(view.numbers("seen"), [120, 200]);
}

#[test]
fn a_watched_offset_leaves_the_elements_alone() {
    for (watched, last, passed) in [("y", 90, [1000, 1001, 1000]), ("y > 1000 ? 1 : 0", 0, [0, 1, 0])] {
        let mut view = Pointer::sized(&format!(r#"
            state y = 0
            state noted = 0
            ScrollView(offset: $y) {{ List(spacing: 0) {{ for i in range(200) key i {{ Rect().frame(height: 40).fillWidth() }} }} }}
                .onChange(of: {watched}) {{ noted = newValue }}.id("s")
        "#), 400., 600.);
        view.move_to("s", 60.);
        view.step(&[], &[]);
        let shown = |view: &Pointer| {
            let session = view.page.snapshot().unwrap().session;
            (session.revision(), session.evaluations())
        };
        let (since, before) = shown(&view);
        for y in [70., 80., 90.] {
            view.move_to("s", y);
            assert_eq!(view.read("y"), y.to_string());
        }
        assert_eq!(view.numbers("noted"), [last]);
        assert!(view.page.snapshot().unwrap().session.elements_unchanged_since(since), "{watched}");
        assert!(shown(&view).1 - before < 30, "{watched}: {}", shown(&view).1 - before);
        for (y, noted) in [1000., 1001., 1000.].into_iter().zip(passed) {
            view.move_to("s", y);
            assert_eq!(view.numbers("noted"), [noted], "{watched} at {y}");
        }
    }
}

#[test]
fn an_offset_and_a_geometry_need_a_binding() {
    let options = loom_compiler::Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &loom_compiler::libraries::Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    for (source, accepted) in [
        (r#"ScrollView(offset: 3) { Text("a") }"#, false),
        (r#"ScrollView(offset: $bound) { Text("a") }"#, true),
        (r#"Text("a").geometry(3)"#, false),
        (r#"Text("a").geometry($bound)"#, true),
        (r#"Text("a").scrollBinding(0)"#, false),
    ] {
        assert_eq!(loom_compiler::compile(&format!("state bound = 0\n{source}"), &options).is_ok(), accepted, "{source}");
    }
}

#[test]
fn geometry_picks_the_columns_of_the_first_render_and_follows_a_resize() {
    for (width, columns) in [(400., 3), (600., 4), (900., 5)] {
        let mut view = Pointer::sized(r#"
            state items = map(range(300), i => ["id": i + 1])
            state size = ["width": 0, "height": 0]
            func columns(w) = w >= 800 ? 5 : (w >= 500 ? 4 : 3)
            ScrollView {
                LazyGrid(columns: columns(size.width), spacing: 2, rowSpacing: 2) {
                    for it in items key it.id { Rect().frame(width: "100%").aspect(1).id("t-\(it.id)") }
                }.fillWidth()
            }.geometry($size).id("s")
        "#, width, 600.);
        let [first, last, next] = [1, columns, columns + 1].map(|tile| view.drawn(&format!("t-{tile}")).y);
        assert_eq!(last, first, "{width}");
        assert!(next > first, "{width}");
        assert_eq!(view.page.named_instance("t-300"), None, "{width}");
        assert!(view.read("size").contains(&format!("width: {width},")), "{}", view.read("size"));
    }

    let mut view = Pointer::sized(r#"
        state size = ["width": 0, "height": 0]
        VStack { Text(size.width >= 500 ? "wide" : "narrow").id("label") }.fillWidth().fillHeight().geometry($size)
    "#, 400., 600.);
    for (width, label) in [(400., "narrow"), (700., "wide")] {
        view.resize(width, 600.);
        let shown = view.page.snapshot().unwrap();
        assert_eq!(shown.layout.content(shown.session, view.named("label")).unwrap().0, label);
    }
}

#[test]
fn geometry_reports_the_frame_and_how_far_a_scroll_view_has_moved() {
    let mut view = Pointer::sized(r#"
        state size = nil
        state seen = []
        VStack(alignment: .leading) {
            Rect().frame(width: 83, height: 27).geometry($size).onChange { seen.append(newValue) }
        }.padding(leading: 13, top: 19).fillWidth().fillHeight()
    "#, 96., 46.);
    let placed = "{height: 27, rootX: 13, rootY: 19, width: 83}";
    assert_eq!(view.read("size"), placed);
    view.step(&[], &[]);
    assert_eq!(view.read("seen"), format!("[{placed}]"));

    let mut view = Pointer::sized(r#"
        state strip = nil
        ScrollView(.horizontal) {
            HStack(spacing: 0) { for i in range(5) { Rect().frame(width: 75, height: 36) } }
        }.frame(width: 180, height: 36).geometry($strip).id("strip")
    "#, 180., 36.);
    view.move_to("strip", 24.5);
    assert_eq!(view.read("strip"), "{contentHeight: 36, contentWidth: 375, fromBottom: 0, fromTrailing: 170.5, height: 36, rootX: 0, rootY: 0, width: 180, x: 24.5, y: 0}");

    let mut view = Pointer::sized(r#"
        state g = ["fromBottom": 0]
        ScrollView(anchor: .bottom) {
            List { for i in range(100) key i { Text("Row \(i)").frame(height: 30).id("r-\(i)") } }
        }.geometry($g).id("s")
    "#, 400., 600.);
    assert!(view.read("g").contains("fromBottom: 0,"), "{}", view.read("g"));
    view.move_to("s", 2100.);
    assert!(view.read("g").starts_with("{contentHeight: 3000,") && view.read("g").contains("fromBottom: 300,"), "{}", view.read("g"));
}

type Accepts = fn(Kind, bool) -> bool;

fn scan(layout: &PageLayout, taps: &[bool], e: u32, point: Point, accepts: Accepts) -> Option<(u32, Point)> {
    let tree = &layout.layout.tree;
    if tree.style(e).has(flag::HIDDEN) {
        return None;
    }
    let (kind, f) = (tree.n(e).kind, tree.n(e).frame);
    let inside = |point| tree.children(e).iter().rev().find_map(|&child| scan(layout, taps, child, point, accepts));
    if kind.transparent() {
        return inside(point);
    }
    let local = at(point.x - f.x, point.y - f.y);
    if !(0. ..f.width).contains(&local.x) || !(0. ..f.height).contains(&local.y) {
        return None;
    }
    let moved = tree.offset(e);
    let instance = layout.instance(e).unwrap();
    inside(at(local.x + moved.x, local.y + moved.y)).or_else(|| accepts(kind, taps[instance as usize]).then_some((instance, local)))
}

fn check_hits(view: &mut Pointer) {
    let shown = view.page.snapshot().unwrap();
    let (session, layout) = (shown.session, shown.layout);
    let taps: Vec<_> = session.instances().iter().map(|instance| {
        instance.properties.slice(session.properties()).unwrap().iter().any(|property| property.key == ON_TAP)
    }).collect();
    let kinds: Vec<_> = (0..taps.len()).map(|at| layout.element(at).map(|e| layout.layout.tree.n(e).kind)).collect();
    let all: [Accepts; 4] = [|_, tap| tap, |kind, _| kind == Kind::Text, |_, _| true, |kind, _| kind == Kind::Rect];
    let mut checked = 0;
    for x in 0..55 {
        for y in 0..97 {
            let point = at(0.5 + f64::from(x) * 7.3, 0.5 + f64::from(y) * 3.1);
            for accepts in all {
                let hit = view.page.hit_target(point, |at, _| kinds[at as usize].is_some_and(|kind| accepts(kind, taps[at as usize]))).unwrap();
                let layout = view.page.snapshot().unwrap().layout;
                let expected = scan(layout, &taps, layout.root(), point, accepts);
                assert_eq!(hit.map(|hit| (hit.instance, hit.point)), expected, "{point:?}");
                checked += usize::from(expected.is_some());
            }
        }
    }
    assert!(checked > 100);
}

#[test]
fn a_hit_in_a_lazy_list_matches_a_linear_scan() {
    let mut view = Pointer::sized(fixture!("lazy-list-hit-window"), 400., 300.);
    let scroll = view.page.scroll_instance(None).unwrap();
    for distance in [0., 517., 2900., 40000., -1200.] {
        view.step(&[], &[Scroll { instance: scroll, distance }]);
        check_hits(&mut view);
    }

    let strip = |view: &mut Pointer| view.page.wheel_hit(Some(at(100., 15.)), true, false, None).unwrap().unwrap();
    let mut view = Pointer::sized(fixture!("lazy-horizontal-hit-window"), 400., 300.);
    check_hits(&mut view);
    let instance = strip(&mut view);
    view.step(&[], &[Scroll { instance, distance: 900. }]);
    check_hits(&mut view);

    let mut view = Pointer::sized(fixture!("lazy-rtl-hit-window"), 400., 300.);
    view.surface.right_to_left = true;
    view.step(&[], &[]);
    let instance = strip(&mut view);
    let (tree, e) = view.view(instance);
    let start = tree.offset(e).x;
    for turn in 1..=40 {
        view.step(&[], &[Scroll { instance, distance: -100. }]);
        let shown = view.page.snapshot().unwrap();
        let (tree, e) = view.view(instance);
        let x = tree.offset(e).x;
        assert_eq!(x, (start - 100. * f64::from(turn)).max(0.));
        let drawn: std::collections::HashSet<_> = shown.display.layers.iter().map(|layer| layer.element).collect();
        let columns: Vec<_> = (0..tree.nodes.len() as u32).filter(|&e| {
            let Frame { x: left, width, .. } = tree.n(e).frame;
            tree.is_live(e) && tree.n(e).kind == Kind::VStack && left + width > x && left < x + 400.
        }).collect();
        assert!(columns.len() > 3);
        for column in columns {
            assert!(tree.children(column).iter().any(|child| drawn.contains(child)), "{turn} {column}");
        }
    }
    check_hits(&mut view);
}

fn pages(overlay: &str) -> Pointer {
    Pointer::sized(&format!(r#"
        state page = 0
        ZStack(alignment: .top) {{
            Pager(selection: $page) {{
                ScrollView {{ VStack(spacing: 0) {{ for i in range(30) {{ Text("a\(i)").frame(height: 40) }} }} }}.id("p0")
                ScrollView {{ VStack(spacing: 0) {{ for i in range(30) {{ Text("b\(i)").frame(height: 40) }} }} }}.id("p1")
            }}.fillWidth().fillHeight().id("pager")
            {overlay}
        }}.fillWidth().fillHeight()
    "#), 400., 330.)
}

#[test]
fn a_swipe_pages_unless_the_view_under_it_blocks_paging() {
    let (strip, below) = (at(200., 20.), at(200., 200.));
    for (overlay, swipes) in [
        (r#"Rect().frame(height: 40).fillWidth().blocksPaging().id("strip")"#, [(strip, false), (below, true)]),
        (r#"ZStack { Rect().frame(height: 40).fillWidth().id("inner") }.frame(height: 40).fillWidth().blocksPaging().id("strip")"#, [(strip, false), (below, true)]),
        (r#"Rect().frame(height: 40).fillWidth().id("strip")"#, [(strip, true), (below, true)]),
        (r#"Rect().frame(height: 40).fillWidth().blocksPaging(false).id("strip")"#, [(strip, true), (below, true)]),
        (r#"ZStack { Rect().frame(width: 100, height: 40).blocksPaging().id("pill") }.fillWidth().frame(height: 40).id("strip")"#, [(strip, false), (at(20., 20.), true)]),
    ] {
        let mut view = pages(overlay);
        for (point, turns) in swipes {
            assert_eq!(view.turns_page(point), turns, "{overlay} {point:?}");
            assert_eq!(view.page.paging_blocked(point, None).unwrap(), !turns, "{overlay} {point:?}");
        }
    }

    let mut view = Pointer::sized(r#"
        state page = 0
        ZStack(alignment: .top) {
            Rect().frame(height: 40).fillWidth().blocksPaging().id("under")
            Pager(selection: $page) {
                Rect().id("p0")
                Rect().id("p1")
            }.fillWidth().fillHeight().id("pager")
        }.fillWidth().fillHeight()
    "#, 400., 330.);
    assert!(view.turns_page(strip) && !view.page.paging_blocked(strip, None).unwrap());
}

fn covered(overlay: &str) -> Pointer {
    Pointer::sized(&format!(r#"
        state shown = true
        ZStack(alignment: .top) {{
            ScrollView {{ VStack(spacing: 0) {{ for i in range(60) {{ Text("Row \(i)").frame(height: 40).fillWidth() }} }} }}.id("list")
            {overlay}
        }}.fillWidth().fillHeight()
    "#), 400., 330.)
}

#[test]
fn the_wheel_scrolls_unless_the_view_under_it_swallows_it() {
    for (overlay, moves) in [
        (r#"Rect().frame(height: 100).fillWidth().onTap {}.swallowsScroll().id("cover")"#, false),
        (r#"ZStack { Text("x").frame(height: 100).fillWidth().id("inner") }.frame(height: 100).fillWidth().swallowsScroll().id("cover")"#, false),
        (r#"Rect().frame(height: 100).fillWidth().onTap {}.id("cover")"#, true),
        (r#"Rect().frame(height: 100).fillWidth().onTap {}.swallowsScroll(false).id("cover")"#, true),
        (r#"ZStack { Rect().onTap {}.id("material"); VStack(spacing: 0) { Spacer() }.fillWidth().fillHeight().id("content") }.frame(height: 100).fillWidth().swallowsScroll().id("premium")"#, false),
        (r#"ZStack { Rect().onTap {}.swallowsScroll().id("material"); VStack(spacing: 0) { Spacer() }.fillWidth().fillHeight().id("content") }.frame(height: 100).fillWidth().id("premium")"#, true),
    ] {
        let mut view = covered(overlay);
        view.roll(at(200., 50.));
        if moves {
            assert!(view.offset("list").y > 0., "{overlay}");
        } else {
            assert_eq!(view.offset("list").y, 0., "{overlay}");
        }
        let before = view.offset("list").y;
        view.roll(at(200., 250.));
        assert!(view.offset("list").y > before, "{overlay}");
    }

    let mut view = covered(r#"if shown { Rect().frame(height: 100).fillWidth().onTap {}.swallowsScroll().id("cover") }"#);
    for (shown, moves) in [(true, false), (false, true)] {
        view.write(&[("shown", Input::Bool(shown))]);
        view.roll(at(200., 50.));
        if moves {
            assert!(view.offset("list").y > 0.);
        } else {
            assert_eq!(view.offset("list").y, 0.);
        }
    }
}

fn revealing() -> Pointer {
    let mut view = Pointer::sized(r#"
        import scroll
        state rows = range(200)
        ScrollView { List(spacing: 0) { for r in rows key r { Rect().frame(height: 40).fillWidth().id("r-\(r)") } } }.id("s")
        on reveal(id) { scroll.reveal(id, 16, false) }
        on add(n) { rows.append(n); scroll.reveal("r-\(n)", 16, false) }
    "#, 200., 300.);
    view.page.set_host_insets(Some([50., 60.])).unwrap();
    view.step(&[], &[]);
    view
}

#[test]
fn a_revealed_row_starts_the_gap_under_the_top_inset() {
    let mut view = revealing();
    let reveal = |view: &mut Pointer, id: &str| {
        view.step(&[Event::Handler("reveal", &[Input::Text(id)])], &[]);
        view.offset("s").y
    };
    for (row, y) in [(100, 3984.), (3, 104.), (140, 5584.), (60, 2384.), (0, 0.)] {
        assert_eq!(reveal(&mut view, &format!("r-{row}")), y, "{row}");
        assert_eq!(view.drawn(&format!("r-{row}")).y, if row == 0 { 50. } else { 66. });
    }

    let rows = |view: &mut Pointer| -> Vec<(i64, Frame)> {
        view.move_to("s", 405.);
        (0..200).filter_map(|row| view.page.named_instance(&format!("r-{row}")).map(|at| (row, view.page.inspected_frame(at).unwrap()))).collect()
    };
    let shown = rows(&mut view);
    let whole: Vec<_> = shown.iter().filter(|(_, f)| f.y >= 50. && f.y + f.height <= 240.).map(|r| r.0).collect();
    assert!(whole.len() > 1);
    for row in whole {
        assert_eq!(reveal(&mut view, &format!("r-{row}")), 405., "{row}");
    }
    for edge in [50., 240.] {
        let row = rows(&mut view).iter().find(|(_, f)| f.y < edge && f.y + f.height > edge).unwrap().0;
        assert_eq!(reveal(&mut view, &format!("r-{row}")), row as f64 * 40. - 16., "{row}");
    }

    let mut view = revealing();
    view.step(&[Event::Handler("add", &[Input::Int(900)])], &[]);
    assert!(view.page.named_instance("r-900").is_some());
    let end = view.content_height("s") - 300.;
    assert!(end > 7000.);
    assert_eq!(view.offset("s").y, end);
    assert_eq!(reveal(&mut view, "missing"), end);
}

#[test]
fn far_rows_are_let_go_except_the_nearest_ones_with_a_scrolled_strip() {
    for moves_strips in [false, true] {
        let mut view = Pointer::sized(r#"
            state rows = range(300)
            ScrollView { List(spacing: 0) { for r in rows key r {
                ScrollView(.horizontal) { HStack(spacing: 0) { Rect().frame(width: 900, height: 20) } }.frame(width: 200, height: 20).id("r-\(r)")
            } } }.id("s")
        "#, 200., 200.);
        let built = |view: &Pointer| (0..300).filter(|row| view.page.named_instance(&format!("r-{row}")).is_some()).collect::<Vec<i64>>();
        for step in 0..=58 {
            view.move_to("s", f64::from(step) * 100.);
            for row in built(&view) {
                let name = format!("r-{row}");
                if moves_strips && view.offset(&name).x == 0. {
                    view.step(&[], &[Scroll { instance: view.named(&name), distance: 40. }]);
                }
            }
        }
        assert_eq!(view.offset("s").y, 5800.);
        view.step(&[], &[]);
        assert_eq!(built(&view), (if moves_strips { 211 } else { 275 }..300).collect::<Vec<_>>());
        if moves_strips {
            assert!(built(&view).iter().all(|row| view.offset(&format!("r-{row}")).x == 40.));
            let rows: Vec<_> = (1000..1200).chain([250]).map(Input::Int).collect();
            view.write(&[("rows", Input::List(&rows))]);
            view.move_to("s", 3820.);
            assert_eq!((view.offset("r-250").x, view.offset("r-1199").x), (40., 0.));
        }
    }
}

#[test]
fn a_lazy_row_appears_once_while_it_is_built() {
    let mut view = Pointer::sized(fixture!("platform-scroll-appearance"), 300., 300.);
    let built = |view: &Pointer| (0..300).filter(|it| view.page.named_instance(&format!("tile-{it}")).is_some()).collect::<Vec<i64>>();
    let first = view.numbers("appeared");
    assert!(!first.is_empty() && !first.contains(&299));
    assert_eq!(first, built(&view));
    assert_eq!(view.read("disappeared"), "[]");
    for tick in [1, 2] {
        view.write(&[("tick", Input::Int(tick))]);
        assert_eq!((view.numbers("appeared"), view.read("disappeared").as_str()), (first.clone(), "[]"));
    }
    view.write_rows(&[("items", 2..300)]);
    assert_eq!(view.numbers("disappeared"), [0, 1]);
    let mut appeared = view.numbers("appeared");
    appeared.sort_unstable();
    appeared.dedup();
    assert_eq!(appeared, [vec![0, 1], built(&view)].concat());
}

#[test]
fn a_conditional_view_appears_and_disappears_once() {
    for (source, copies) in [(fixture!("lazy-conditional-row-appearance"), 2), (fixture!("lazy-conditional-appearance"), 1)] {
        let mut view = Pointer::sized(source, 300., 300.);
        assert_eq!(view.read("log"), "[]");
        view.write(&[("open", Input::Bool(true))]);
        if copies == 1 {
            view.write(&[("tick", Input::Int(1))]);
        }
        let log = |events: &[&str]| format!("[{}]", events.iter().flat_map(|&event| std::iter::repeat_n(event, copies)).collect::<Vec<_>>().join(", "));
        assert_eq!(view.read("log"), log(&["in"]));
        view.write(&[("open", Input::Bool(false))]);
        assert_eq!(view.read("log"), log(&["in", "out"]));
    }
}

#[test]
fn an_appearance_runs_before_the_size_and_a_change_after_it() {
    let mut view = Pointer::sized(r#"
        state size = nil
        state open = true
        state log = []
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 30, height: 10).geometry($size).onChange { log = log + ["size \(size.width)"] }
            if open { Rect().frame(width: 10, height: 10).onAppear { log = log + ["in \(size == nil)"] }.onDisappear { log = log + ["out"] } }
        }
    "#, 100., 100.);
    for _ in 0..2 {
        view.step(&[], &[]);
        assert_eq!(view.read("log"), "[in true, size 30]");
    }
    view.write(&[("open", Input::Bool(false))]);
    assert_eq!(view.read("log"), "[in true, size 30, out]");
}

#[test]
fn only_the_alternative_that_fits_appears() {
    let mut view = Pointer::sized(fixture!("lazy-fitted-appearance"), 300., 200.);
    assert_eq!(view.read("log"), "[narrow in]");
    view.resize(600., 200.);
    assert_eq!(view.read("log"), "[narrow in, narrow out, wide in]");

    let mut view = Pointer::sized(fixture!("lazy-hide-fitted-appearance"), 300., 200.);
    assert_eq!(view.read("log"), "[first in]");
    view.write(&[("skip", Input::Bool(true))]);
    assert_eq!(view.read("log"), "[first in, first out, second in]");
}

#[test]
fn an_instant_scroll_puts_an_unbuilt_row_where_it_was_asked() {
    use loom_runtime::layout::request::Anchor;
    let source = |sticky| format!(r#"
        ScrollView {{ List(spacing: 0) {{ for i in range(240) key i {{
            if {sticky} && i % 9 == 0 {{ Rect().frame(height: 24).sticky(true) }}
            Rect().frame(height: 20 + (i * 37 % 61) * (i % 5 == 0 ? 5 : 1)).id("r\(i)")
        }} }} }}.fillWidth().fillHeight().id("s")
    "#);
    let nearest = Aim::Anchor(Anchor::Nearest, 0.);
    for (sticky, from, to, aim, y) in [
        (true, 0, 99, Aim::Reveal(8.), 8.),
        (true, 120, 99, nearest, 0.),
        (true, 0, 98, nearest, 253.),
        (false, 0, 99, Aim::Reveal(8.), 8.),
        (false, 0, 238, Aim::Reveal(8.), 179.),
    ] {
        let mut view = Pointer::sized(&source(sticky), 200., 300.);
        for (row, aim) in [(from, Aim::Anchor(Anchor::Start, 0.)), (to, aim)] {
            view.page.request_scroll(ScrollRequest { id: format!("r{row}"), aim, animated: false, duration: None });
            view.step(&[], &[]);
        }
        assert_eq!(view.drawn(&format!("r{to}")).y, y, "{sticky} {from} {to} {aim:?}");
        if to == 238 {
            let last = view.drawn("r239");
            assert_eq!(last.y + last.height, 300.);
        }
    }
}

#[test]
fn an_instant_scroll_shows_the_whole_row_under_a_header_that_shrinks() {
    use loom_runtime::layout::request::Anchor;
    let source = |header| format!(r#"
        state y = 0
        VStack(spacing: 0) {{
            Rect().frame(height: {header}).fillWidth()
            ScrollView(offset: $y) {{ List(spacing: 0) {{ for i in range(60) key i {{
                Rect().frame(height: 40).fillWidth().id("r\(i)")
            }} }} }}.grow().id("s")
        }}.fillWidth().fillHeight()
    "#);
    let nearest = Aim::Anchor(Anchor::Nearest, 0.);
    for header in ["200 - 144 * clamp(y / 140, 0, 1)", "120 - clamp(y, 0, 60)", "200 - 100 * clamp(y / 50, 0, 1)", "120"] {
        for aim in [nearest, Aim::Reveal(0.)] {
            let mut view = Pointer::sized(&source(header), 400., 480.);
            for row in (1..20).chain((0..19).rev()) {
                view.page.request_scroll(ScrollRequest { id: format!("r{row}"), aim, animated: false, duration: None });
                view.step(&[], &[]);
                view.step(&[], &[]);
                let (row, list) = (view.drawn(&format!("r{row}")), view.drawn("s"));
                assert!(row.y >= list.y - 0.5 && row.y + row.height <= list.y + list.height + 0.5, "{header} {aim:?}: {row:?} in {list:?}");
            }
        }
    }
}
