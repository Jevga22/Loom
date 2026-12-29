use super::motion_tests::test_document;
use loom_runtime::{
    access::AccessHost,
    controls::Point,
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

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn frame(x: f64, y: f64, width: f64, height: f64) -> Frame {
    Frame { x, y, width, height }
}

const STILL: [f64; 9] = [1., 0., 0., 0., 1., 0., 0., 0., 1.];

struct Shown {
    page: Page<'static>,
    surface: Surface,
    moved: Vec<(u32, [f64; 9])>,
}

impl Shown {
    fn open(source: &str, width: f64, height: f64) -> Self {
        Self::on(source, Surface { viewport: Size { width, height }, ..Surface::default() })
    }

    fn on(source: &str, surface: Surface) -> Self {
        let page = Page::open_bytes(test_document(source).leak(), Trust::App, &[], &[], surface, &mut Host).unwrap();
        Self { page, surface, moved: Vec::new() }
    }

    fn set(&mut self, slot: u32, value: Input<'_>) {
        self.page.step(&[Event::Set(SlotId(slot), value)], &[], self.surface, &mut Host).unwrap();
    }

    fn scroll(&mut self, name: &str, distance: f64) {
        let instance = self.named(name);
        self.page.step(&[], &[Scroll { instance, distance }], self.surface, &mut Host).unwrap();
    }

    fn pin(&mut self, name: &str, shift: Option<f64>) {
        let identity = self.page.session().instances()[self.named(name) as usize].identity;
        self.page.position_pins(shift.map(|shift| (identity, shift)).into_iter().collect()).unwrap();
    }

    fn named(&self, name: &str) -> u32 {
        self.page.named_instance(name).unwrap()
    }

    fn placed(&mut self, name: &str) -> Frame {
        self.page.unposed_frame(self.named(name)).unwrap()
    }

    fn hits(&mut self, x: f64, y: f64) -> Vec<(String, Point)> {
        let hits = self.page.transformed_hits_at(at(x, y), &self.moved).unwrap();
        let shown = self.page.snapshot().unwrap();
        hits.iter().map(|hit| {
            let element = shown.layout.element(hit.instance as usize).unwrap();
            (shown.layout.id(shown.session, element).to_string(), hit.point)
        }).collect()
    }

    fn all(&mut self, x: f64, y: f64) -> Vec<String> {
        self.hits(x, y).into_iter().map(|(name, _)| name).collect()
    }

    fn named_hits(&mut self, x: f64, y: f64) -> Vec<String> {
        self.all(x, y).into_iter().filter(|name| !name.is_empty()).collect()
    }

    fn hit(&mut self, x: f64, y: f64) -> String {
        let front = self.hits(x, y).into_iter().find(|(name, _)| !name.is_empty());
        front.map_or(String::new(), |(name, point)| format!("{name} {},{}", point.x, point.y))
    }
}

fn stack() -> Shown {
    let mut page = Shown::open(r#"
        state shown = true
        state hidden = false
        state depth = 0
        state x = 0
        state y = 0
        state stretch = 1
        state shift = 0
        HStack(alignment: .top, spacing: 0) {
            ZStack(alignment: .topLeading) {
                Rect().frame(width: 100, height: 100).zIndex(depth).id("back")
                if shown {
                    ZStack(alignment: .bottomTrailing) {
                        Rect().frame(width: 20, height: 20).offset(x: x, y: y).scale(x: stretch, y: 1).id("inner")
                    }.frame(width: 60, height: 60).offset(x: shift, y: 0).hidden(hidden).id("box")
                }
            }.frame(width: 100, height: 100).id("cell")
            Circle().frame(width: 40, height: 40).hitShape("circle").id("round")
        }.id("root")
    "#, 140., 200.);
    for (name, place) in [
        ("root", frame(0., 0., 140., 200.)), ("cell", frame(0., 0., 100., 100.)), ("back", frame(0., 0., 100., 100.)),
        ("box", frame(0., 0., 60., 60.)), ("inner", frame(40., 40., 20., 20.)), ("round", frame(100., 0., 40., 40.)),
    ] {
        assert_eq!(page.placed(name), place, "{name}");
    }
    page
}

#[test]
fn the_frontmost_element_under_the_point_is_found() {
    let mut page = stack();
    assert_eq!(page.hit(43., 44.), "inner 3,4");
    assert_eq!(page.named_hits(43., 44.), ["inner", "box", "back", "cell", "root"]);
    assert_eq!(page.hit(30., 50.), "box 30,50");
    assert_eq!(page.hit(90., 90.), "back 90,90");
    assert_eq!(page.hit(130., 180.), "root 130,180");
    assert_eq!(page.hits(141., 10.), []);
    assert_eq!(page.hits(43., 44.)[2], ("back".into(), at(43., 44.)));
    page.set(2, Input::Int(1));
    assert_eq!(page.hit(43., 44.), "back 43,44");
}

#[test]
fn hidden_elements_and_the_corners_of_round_ones_are_missed() {
    let mut page = stack();
    assert_eq!(page.hit(120., 20.), "round 20,20");
    assert_eq!(page.hit(101., 1.), "root 101,1");
    page.set(1, Input::Bool(true));
    assert_eq!(page.hit(43., 44.), "back 43,44");
    page.set(0, Input::Bool(false));
    assert_eq!(page.named_hits(43., 44.), ["back", "cell", "root"]);
}

#[test]
fn scrolled_content_is_hit_where_it_is_shown() {
    let mut page = Shown::open(r#"
        ScrollView { VStack(alignment: .leading, spacing: 0) {
            Rect().frame(width: 200, height: 150).id("first")
            ScrollView(.horizontal) { HStack(spacing: 0) {
                Rect().frame(width: 150, height: 50).id("left")
                Rect().frame(width: 150, height: 50).id("right")
            } }.frame(width: 200, height: 50).id("strip")
            Rect().frame(width: 200, height: 400).id("last")
        } }.fillWidth().fillHeight().id("list")
    "#, 200., 200.);
    page.scroll("list", 100.);
    page.scroll("strip", 60.);
    assert_eq!(page.hit(10., 20.), "first 10,120");
    assert_eq!(page.hit(10., 60.), "left 70,10");
    assert_eq!(page.hit(100., 60.), "right 10,10");
    assert_eq!(page.hit(10., 120.), "last 10,20");
    let [list, strip] = ["list", "strip"].map(|name| page.named(name));
    let slide = Some(Scroll { instance: list, distance: 30. });
    let point = Some(at(10., 20.));
    assert_eq!(page.page.wheel_hit(point, true, false, None).unwrap(), None);
    assert_eq!(page.page.wheel_hit(point, true, false, slide).unwrap(), Some(strip));
    assert_eq!(page.page.wheel_hit(point, false, false, slide).unwrap(), Some(list));
}

#[test]
fn rows_are_hit_where_they_are_shown() {
    let mut page = Shown::open(r#"
        state lift = 0
        ScrollView { List(spacing: 0) {
            for i in range(0, 12) key i { Rect().frame(width: 200, height: 20).offset(x: 0, y: i == 4 ? lift : 0).id("r\(i)") }
        } }.id("list")
    "#, 200., 200.);
    assert_eq!(page.hit(10., 65.), "r3 10,5");
    assert_eq!(page.hit(10., 125.), "r6 10,5");
    page.set(0, Input::Int(40));
    assert_eq!(page.all(10., 125.), ["r6", "r4", "", "list"]);
    assert_eq!(page.hit(10., 85.), "list 10,85");
    page.set(0, Input::Int(0));
    assert_eq!(page.hit(10., 85.), "r4 10,5");
}

#[test]
fn a_long_list_is_searched_among_the_rows_in_view() {
    let mut page = Shown::open(r#"
        ScrollView { List(spacing: 0) { for i in range(0, 3000) key i { Rect().frame(width: 200, height: 20).id("r\(i)") } } }.id("list")
    "#, 200., 200.);
    for (scrolled, expected) in [(0., "r3 10,5"), (40000., "r2003 10,5"), (-39900., "r8 10,5")] {
        page.scroll("list", scrolled);
        assert_eq!(page.hit(10., 65.), expected);
        assert!(page.page.session().instances().len() < 200);
    }
}

#[test]
fn a_pinned_row_is_hit_where_it_is_pinned_and_before_the_row_behind_it() {
    let mut page = Shown::open(r#"
        ScrollView { List(spacing: 0) {
            for i in range(0, 12) key i { Rect().frame(width: 200, height: 20).sticky(i == 1).id("r\(i)") }
        } }.frame(width: 200, height: 100).id("list")
    "#, 200., 100.);
    assert_eq!(page.hit(10., 25.), "r1 10,5");
    page.scroll("list", 120.);
    assert_eq!(page.hit(10., 5.), "r1 10,5");
    assert_eq!(page.all(10., 5.)[..2], ["r1", "r6"]);
    assert_eq!(page.hit(10., 25.), "r7 10,5");
    page.scroll("list", -120.);
    page.pin("r1", Some(60.));
    assert_eq!(page.hit(10., 25.), "list 10,25");
    page.pin("r1", None);
    assert_eq!(page.hit(10., 25.), "r1 10,5");
}

#[test]
fn only_the_header_of_a_pinned_row_is_hit_where_it_is_pinned() {
    let mut page = Shown::open(r#"
        ScrollView { List(spacing: 0) { for i in range(0, 6) key i {
            if i == 0 { Rect().frame(width: 200, height: 20).sticky().id("head") }
            Rect().frame(width: 200, height: 20).id("r\(i)")
        } } }.frame(width: 200, height: 60).id("list")
    "#, 200., 60.);
    page.scroll("list", 10.);
    assert_eq!(page.hit(10., 5.), "head 10,5");
    assert_eq!(page.hit(10., 25.), "r0 10,15");
    page.scroll("list", 50.);
    assert_eq!(page.named_hits(10., 5.), ["head", "r2", "list"]);
    assert_eq!(page.hit(10., 25.), "r3 10,5");
    page.scroll("list", -60.);
    page.pin("head", Some(60.));
    assert_eq!(page.hit(10., 5.), "list 10,5");
    assert_eq!(page.hit(10., 25.), "r0 10,5");
}

#[test]
fn a_moved_element_is_hit_where_it_is_drawn() {
    let mut page = stack();
    page.set(3, Input::Int(-25));
    page.set(4, Input::Int(-5));
    assert_eq!(page.hit(18., 39.), "inner 3,4");
    assert_eq!(page.hit(43., 44.), "box 43,44");
    page.set(3, Input::Int(0));
    page.set(4, Input::Int(0));
    assert_eq!(page.hit(43., 44.), "inner 3,4");
    page.set(5, Input::Int(0));
    assert_eq!(page.hit(50., 50.), "box 50,50");
}

#[test]
fn a_plugin_moves_an_element_and_its_content() {
    let mut page = stack();
    let view = page.named("box");
    let holder = page.page.session().instances()[view as usize].parent.unwrap();
    for moved in [view, holder] {
        page.moved = vec![(moved, [1., 0., 0., 0., 1., 0., 30., 0., 1.])];
        assert_eq!(page.hit(73., 44.), "inner 3,4");
        assert_eq!(page.hit(63., 44.), "box 33,44");
        assert_eq!(page.hit(20., 44.), "back 20,44");
    }
    page.moved = vec![(view, STILL)];
    assert_eq!(page.hit(43., 44.), "inner 3,4");
}

#[test]
fn only_attached_pages_and_the_chosen_alternative_are_hit() {
    let mut pages = Shown::open(r#"
        state page = 0
        Pager(selection: $page) { for i in range(4) key i { Rect().id("page-\(i)") } }.frame(width: 100, height: 40).id("pager")
    "#, 100., 40.);
    assert_eq!(pages.hit(10., 5.), "page-0 10,5");
    pages.scroll("pager", 200.);
    assert_eq!(pages.hit(10., 5.), "pager 10,5");
    let mut fits = Shown::open(r#"
        ViewThatFits { Rect().frame(width: 900, height: 40).id("wide"); Rect().frame(width: 50, height: 40).id("narrow") }
    "#, 200., 200.);
    let narrow = fits.placed("narrow");
    let names = fits.named_hits(narrow.x + narrow.width / 2., narrow.y + narrow.height / 2.);
    assert_eq!(names, ["narrow"]);
}

#[test]
fn an_element_that_left_its_parent_is_still_hit() {
    let mut page = stack();
    page.set(4, Input::Int(100));
    assert_eq!(page.hit(43., 144.), "inner 3,4");
    assert_eq!(page.named_hits(43., 144.), ["inner", "root"]);
    page.set(6, Input::Int(50));
    assert_eq!(page.hit(93., 144.), "inner 3,4");
    assert_eq!(page.hit(43., 144.), "root 43,144");
}

fn assert_rows(page: &mut Shown, sizes: &[f64], gap: f64, mirrored: bool, point: impl Fn(f64) -> Point) {
    let mut rows = Vec::new();
    let mut end = 0.;
    for &size in sizes {
        rows.push((end, end + size));
        end += size + gap;
    }
    for step in (0..).map(|n| f64::from(n) * 3.7 - 30.).take_while(|&step| step <= end + 60.) {
        let inside = |&(start, end): &(f64, f64)| if mirrored { step > start && step <= end } else { step >= start && step < end };
        let expected: Vec<_> = rows.iter().position(inside).map(|row| format!("r{row}")).into_iter().collect();
        let at = point(step);
        assert_eq!(page.named_hits(at.x, at.y), expected, "{step}");
    }
}

#[test]
fn every_point_of_a_padded_list_finds_the_row_drawn_there() {
    let mut page = Shown::open(r#"
        ScrollView { List(spacing: 3) {
            for i in range(0, 30) key i { Rect().frame(width: 80, height: 10 + (i % 4) * 12).id("r\(i)") }
        }.padding(top: 25, leading: 7) }
    "#, 200., 1200.);
    let sizes: Vec<_> = (0..30).map(|i| 10. + f64::from(i % 4) * 12.).collect();
    assert_rows(&mut page, &sizes, 3., false, |step| at(10., step + 25.));
    assert_eq!(page.hit(5., 30.), "");
    assert_eq!(page.hit(10., 30.), "r0 3,5");
}

#[test]
fn a_strip_counts_from_its_leading_edge() {
    let sizes: Vec<_> = (0..20).map(|i| 10. + f64::from(i % 3) * 20.).collect();
    let width = 12. + sizes.iter().sum::<f64>() + 19. * 2. + 40.;
    for right_to_left in [false, true] {
        let surface = Surface { viewport: Size { width, height: 40. }, right_to_left, ..Surface::default() };
        let mut page = Shown::on(&format!(r#"
            ScrollView(.horizontal) {{ HList(spacing: 2) {{
                for i in range(0, 20) key i {{ Rect().frame(width: 10 + (i % 3) * 20, height: 30).id("r\(i)") }}
            }}.padding(leading: 12, trailing: 40) }}.frame(width: {width}, height: 40)
        "#), surface);
        let y = page.placed("r0").y + 5.;
        assert_rows(&mut page, &sizes, 2., right_to_left, |step| at(if right_to_left { width - step - 12. } else { step + 12. }, y));
    }
}

#[test]
fn a_grid_finds_the_cell_of_a_point() {
    let mut page = Shown::open(r#"
        ScrollView { LazyGrid(columns: 3, spacing: 4, rowSpacing: 6) {
            for i in range(0, 25) key i { Rect().frame(height: 20).id("r\(i)") }
        } }
    "#, 200., 300.);
    for (y, first) in [(-5., None), (10., Some(0)), (22., None), (36., Some(3)), (62., Some(6)), (218., Some(24)), (5000., None)] {
        for (column, x) in [5., 73., 141.].into_iter().enumerate() {
            let cell = first.map(|first| first + column).filter(|&cell| cell < 25);
            let expected: Vec<_> = cell.map(|cell| format!("r{cell}")).into_iter().collect();
            assert_eq!(page.named_hits(x, y), expected, "{x} {y}");
        }
    }
}

#[test]
fn children_are_hit_in_the_order_of_their_depth() {
    let mut page = Shown::open(r#"
        state back = 0
        state count = 4
        ZStack { for i in range(0, count) key i { Rect().id("r\(i)").zIndex(i == 2 ? back : [3, 1, 0, 1, 1][i]) } }
    "#, 200., 200.);
    let mut order = |set: Option<(u32, i64)>, expected: &[&str]| {
        if let Some((slot, value)) = set { page.set(slot, Input::Int(value)); }
        let mut names = page.named_hits(100., 100.);
        names.reverse();
        assert_eq!(names, expected);
    };
    order(None, &["r2", "r1", "r3", "r0"]);
    order(Some((0, 2)), &["r1", "r3", "r2", "r0"]);
    order(Some((1, 5)), &["r1", "r3", "r4", "r2", "r0"]);
    order(Some((1, 1)), &["r0"]);
    order(Some((1, 0)), &[]);
}

#[test]
fn children_in_order_stay_as_they_are() {
    let mut page = Shown::open(r#"
        state front = 0
        ZStack { Rect().id("a").zIndex(front); Rect().id("b").zIndex(1); Rect().id("c").zIndex(1) }
    "#, 200., 200.);
    for (front, order) in [(0, ["c", "b", "a"]), (2, ["a", "c", "b"]), (0, ["c", "b", "a"])] {
        page.set(0, Input::Int(front));
        assert_eq!(page.named_hits(100., 100.), order);
    }
}

fn leaf() -> Shown {
    Shown::open(r#"
        state x = 0
        state y = 0
        state width = 1
        state height = 1
        state turn = 0
        state boxX = 0
        state boxY = 0
        ZStack(alignment: .topLeading) {
            ZStack(alignment: .topLeading) {
                Rect().frame(width: 20, height: 10).offset(x: x, y: y).scale(x: width, y: height).rotation(turn).id("leaf")
            }.frame(width: 100, height: 100).padding(leading: 40).offset(x: boxX, y: boxY).id("box")
        }.frame(width: 200, height: 200).id("root")
    "#, 200., 200.)
}

#[test]
fn a_point_follows_the_offset_the_scale_and_the_turn_around_the_center() {
    let mut page = leaf();
    let rest = page.placed("leaf");
    let center = at(rest.x + 10., rest.y + 5.);
    assert_eq!(page.hit(rest.x + 3., rest.y + 4.), "leaf 3,4");
    page.set(0, Input::Int(30));
    page.set(1, Input::Int(-5));
    assert_eq!(page.hit(rest.x + 33., rest.y + 4.), "leaf 3,9");
    page.set(0, Input::Int(0));
    page.set(1, Input::Int(0));
    page.set(2, Input::Int(2));
    page.set(3, Input::Int(4));
    assert_eq!(page.hit(center.x + 10., center.y + 8.), "leaf 15,7");
    page.set(2, Input::Int(1));
    page.set(3, Input::Int(1));
    page.set(4, Input::Int(90));
    let (name, point) = page.hits(center.x, center.y + 6.).swap_remove(0);
    assert_eq!(name, "leaf");
    assert!((point.x - 16.).abs() < 1e-9 && (point.y - 5.).abs() < 1e-9, "{point:?}");
    page.set(4, Input::Int(0));
    page.set(2, Input::Int(0));
    assert!(!page.all(center.x, center.y).contains(&"leaf".to_string()));
}

#[test]
fn the_drawn_frame_and_a_point_follow_moved_ancestors() {
    let mut page = leaf();
    let leaf = page.named("leaf");
    let rest = page.placed("leaf");
    assert_eq!(page.page.inspected_frame(leaf).unwrap(), rest);
    for (slot, value) in [(0, 5), (1, 7), (5, 11), (6, 13)] {
        page.set(slot, Input::Int(value));
    }
    assert_eq!(page.page.inspected_frame(leaf).unwrap(), frame(rest.x + 16., rest.y + 20., rest.width, rest.height));
    assert_eq!(page.placed("leaf"), rest);
    let corner = at(rest.x + 16., rest.y + 20.);
    assert_eq!(page.page.text_point(corner, leaf), Some(at(0., 0.)));
    assert_eq!(page.hit(corner.x, corner.y), "leaf 0,0");
    assert_ne!(page.named_hits(rest.x, rest.y).first().map(String::as_str), Some("leaf"));
}

#[test]
fn a_round_element_is_as_wide_as_its_shorter_side() {
    let mut page = Shown::open(r#"Rect().frame(width: 40, height: 20).hitShape("circle").id("round")"#, 40., 20.);
    assert_eq!(page.hit(20., 0.), "round 20,0");
    assert_eq!(page.hit(5., 10.), "");
}

#[test]
fn hosted_pointer_uses_the_drawn_plane_and_skips_disabled_drags() {
    use super::{motion_tests::test_page, pointer::takes_pointer};
    let page = test_page(r#"
        VStack(spacing: 0) {
            Rect().fillWidth().frame(height: 50).onTap { emit("under") }.belowNatives()
            ZStack { Rect().fillWidth().frame(height: 50).onDrag { emit("drag") } }.aboveNatives()
            Rect().fillWidth().frame(height: 50).onDrag { emit("disabled") }.disabled(true).aboveNatives()
            Rect().fillWidth().frame(height: 50).onTap { emit("tap") }.aboveNatives()
            Spacer()
        }.fillWidth().fillHeight()
    "#);
    let hits = |y| [0, 1, 2, 3].map(|part| takes_pointer(page, 25., y, part).unwrap());
    assert_eq!(hits(25.), [true, false, false, false]);
    assert_eq!(hits(75.), [false, true, true, false]);
    assert_eq!(hits(125.), [false; 4]);
    assert_eq!(hits(175.), [true, true, true, false]);
    assert_eq!(hits(225.), [false; 4]);
    assert!(crate::free(page));
    assert_eq!(takes_pointer(page, 25., 25., 0), None);
}

#[test]
fn hosted_pointer_follows_scroll_without_materializing_more_rows() {
    use super::{Output, motion_tests, request_scroll, step, pointer::takes_pointer, with_page_snapshot};
    use loom_runtime::layout::request::{Aim, ScrollRequest};
    let page = motion_tests::test_page(r#"ScrollView {
        List(spacing: 0) { for i in range(10000) key i {
            Rect().fillWidth().frame(height: 50).onDrag { emit("drag", i) }.disabled(i % 2 == 0)
        } }
    }.fillWidth().fillHeight().id("feed")"#);
    let read = || with_page_snapshot(page, |snapshot| {
        let session = snapshot.session;
        (snapshot.revision, session.instances().len(), session.evaluations(), session.row_updates())
    }).unwrap();
    for row in [0, 1, 400, 8001] {
        request_scroll(page, ScrollRequest { id: "feed".into(), aim: Aim::Offset(50. * row as f64), animated: false }, None, true).unwrap();
        assert_eq!(step(page, Some(&motion_tests::packet(None, None)), Output::Advance).state, crate::DONE);
        let before = read();
        assert!(before.1 < 500);
        assert_eq!(takes_pointer(page, 40., 10., 1), Some(row % 2 != 0));
        assert_eq!(takes_pointer(page, 40., 60., 1), Some(row % 2 == 0));
        assert_eq!(read(), before);
    }
    assert!(crate::free(page));
}

#[test]
fn child_targets_stop_under_controls_and_carry_the_wheel_owner() {
    let mut shown = Shown::open(r#"
        ZStack(alignment: .topLeading) {
            Media("back").fillWidth().fillHeight().id("back")
            ScrollView { VStack(spacing: 0) {
                Media("front").fillWidth().frame(height: 100).id("front")
                Rect().fillWidth().frame(height: 600)
            } }.fillWidth().fillHeight()
            Rect().frame(width: 30, height: 30).onTap { emit("tap") }
        }.fillWidth().fillHeight()
    "#, 200., 200.);
    let id = |name| shown.page.session().instances()[shown.named(name) as usize].identity;
    let front = id("front");
    let back = id("back");
    assert!(super::pointer::targets(&mut shown.page, at(10., 10.), None, &[]).unwrap().children.is_empty());
    let hits = super::pointer::targets(&mut shown.page, at(80., 75.), None, &[]).unwrap().children;
    assert_eq!(hits.len(), 2);
    assert_eq!((hits[0].id, hits[0].wheel), (front, true));
    assert_eq!((hits[1].id, hits[1].wheel), (back, false));
    assert_eq!(super::pointer::targets(&mut shown.page, at(80., 175.), None, &[]).unwrap().children[0].id, back);
}

#[test]
fn child_targets_recheck_a_blocking_scroll_handler_and_busy_ancestors() {
    let mut shown = Shown::open(r#"
        ZStack(alignment: .topLeading) {
            ZStack { Media("back").fillWidth().fillHeight() }.busy(true)
            Rect().fillWidth().fillHeight().onScroll { emit("wheel") }.id("handler")
        }.fillWidth().fillHeight()
    "#, 200., 200.);
    let handler = shown.page.session().instances()[shown.named("handler") as usize].identity;
    for owner in [None, Some(handler)] {
        let hits = super::pointer::targets(&mut shown.page, at(10., 10.), owner, &[]).unwrap().children;
        assert_eq!(hits.len(), 1);
        assert!(hits[0].busy);
        assert_eq!(hits[0].wheel, owner.is_none());
    }
}

#[test]
fn an_opening_in_a_hosted_drag_layer_passes_the_press_to_the_child() {
    let mut shown = Shown::open(r#"
        ZStack {
            Media("kid").fillWidth().fillHeight().id("kid")
            ZStack {
                Media("gifts").fillWidth().fillHeight().id("gifts").onPress { emit("press") }.onDrag { emit("drag") }
            }.fillWidth().fillHeight().aboveNatives().hitThrough()
        }.fillWidth().fillHeight()
    "#, 200., 200.);
    let id = |name| shown.page.session().instances()[shown.named(name) as usize].identity;
    let gifts = id("gifts");
    let kid = id("kid");
    let front = super::pointer::targets(&mut shown.page, at(20., 50.), None, &[]).unwrap();
    assert_ne!(front.planes & 4, 0);
    let through = super::pointer::targets(&mut shown.page, at(80., 50.), None, &[gifts]).unwrap();
    assert_eq!(through.planes & 4, 0);
    assert_eq!(through.children[0].id, kid);
}
