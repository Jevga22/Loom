#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    identity::InstanceId,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{PageLayout, TextHost, TextItem},
        tree::NIL,
    },
    model::{SlotId, Trust, Value},
    session::{Event, Input, Session},
};

const SIZE: Size = Size { width: 200., height: 400. };
const LIST: &str = r#"state items = []
ScrollView {
    List(spacing: 0) {
        for item in items key item.id { Rect().fillWidth().frame(height: item.head ? 30 : 44).sticky(item.head).id("row-\(item.id)") }
    }
}.fillWidth().fillHeight()"#;

const MIXED: &str = r#"state items = []
ScrollView {
    List(spacing: 0) {
        for item in items key item.id {
            if item.id < 0 { Rect().fillWidth().frame(height: 20) }
            if item.head { Rect().fillWidth().frame(height: 30).sticky() }
            Rect().fillWidth().frame(height: 44).id("row-\(item.id)")
        }
    }
}.fillWidth().fillHeight()"#;

struct Fixed;

impl TextHost for Fixed {
    fn text(&mut self, item: TextItem<'_>, max_width: f64) -> TextAnswer {
        let w = item.text.chars().count() as f64 * 7.;
        let size = if max_width > 0. && w > max_width {
            Size { width: max_width, height: 16. * (w / max_width).ceil() }
        } else {
            Size { width: w, height: 16. }
        };
        TextAnswer { size, reusable: true }
    }

    fn image(&mut self, _: &str) -> Size {
        Size { width: 20., height: 20. }
    }
}

fn compile(source: &str) -> Vec<u8> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap()
}

type Item = [(&'static str, Input<'static>); 2];

fn item(id: i64, head: bool) -> Item {
    [("id", Input::Int(id)), ("head", Input::Bool(head))]
}

fn sections(count: i64, rows: i64) -> Vec<Item> {
    (0..count).flat_map(|s| (0..=rows).map(move |i| item(s * 100 + i, i == 0))).collect()
}

fn days() -> Vec<Item> {
    (0..60).map(|i| item(i, i % 5 == 0)).collect()
}

struct Screen<'a> {
    session: Session<'a>,
    page: PageLayout,
    rows: u32,
}

impl<'a> Screen<'a> {
    fn open(bytes: &'a [u8], items: &[Item]) -> Self {
        let values: Vec<_> = items.iter().map(|r| Input::Record(r)).collect();
        let session =
            Session::open_restricted(bytes, Trust::Untrusted, &[(SlotId(0), Input::List(&values))], &[]).unwrap();
        let mut screen = Self { session, page: PageLayout::default(), rows: NIL };
        screen.layout();
        screen
    }

    fn layout(&mut self) {
        self.page.show(&mut self.session, &mut Fixed, SIZE).unwrap();
        let index =
            self.session.instances().iter().position(|i| self.session.lazy_rows(i.identity).is_some()).unwrap();
        self.rows = self.page.element(index).unwrap();
    }

    fn set(&mut self, items: &[Item]) {
        let values: Vec<_> = items.iter().map(|r| Input::Record(r)).collect();
        self.session.step(&[Event::Set(SlotId(0), Input::List(&values))]).unwrap();
        self.layout();
    }

    fn offset(&self) -> f64 {
        self.page.layout.offset(self.page.root()).y
    }

    fn scroll(&mut self, y: f64) {
        self.page.layout.tree.own_scroll(self.page.root()).offset.y = y;
        self.layout();
    }

    fn pin(&self) -> Option<(usize, f64)> {
        let pin = self.page.row_window(self.rows, SIZE).1.filter(|&(_, dy)| dy > 0.);
        let views = self.page.pinned_views(self.rows);
        assert_eq!(views.as_ref().map(|v| v.1), pin.map(|p| p.1));
        let (index, dy) = pin?;
        let row = self.page.layout.tree.rows(self.rows).elements[index as usize];
        let at = self.page.instance(row).unwrap();
        assert_eq!(self.session.instance_locals(at).unwrap().last(), Some(&Value::Int(index as i64)));
        Some((index as usize, dy))
    }

    fn identity(&self) -> InstanceId {
        let index = self.pin().unwrap().0;
        let row = self.page.layout.tree.rows(self.rows).elements[index];
        self.session.instances()[self.page.instance(row).unwrap() as usize].identity
    }

    fn check(&mut self, steps: &[(i32, Option<(usize, i32)>)]) {
        for &(offset, expected) in steps {
            self.scroll(offset as f64);
            assert_eq!(self.pin(), expected.map(|(i, y)| (i, y as f64)), "offset {offset}");
        }
    }
}

#[test]
fn next_header_pushes_the_previous_one_off() {
    let bytes = compile(LIST);
    let mut s = Screen::open(&bytes, &sections(12, 5));
    assert_eq!(s.pin(), None);
    s.check(&[
        (100, Some((0, 100))),
        (219, Some((0, 219))),
        (235, Some((0, 220))),
        (249, Some((0, 220))),
        (251, Some((6, 1))),
        (400, Some((6, 150))),
        (0, None),
    ]);
}

#[test]
fn only_the_header_of_a_mixed_row_moves() {
    let bytes = compile(MIXED);
    let mut s = Screen::open(&bytes, &days());
    assert_eq!(s.pin(), None);
    s.check(&[
        (10, Some((0, 10))),
        (100, Some((0, 100))),
        (219, Some((0, 219))),
        (235, Some((0, 220))),
        (251, Some((5, 1))),
        (400, Some((5, 150))),
        (480, Some((5, 220))),
        (100, Some((0, 100))),
    ]);
    let tree = &mut s.page.layout.tree;
    let row = tree.rows(s.rows).elements[0];
    let children = tree.laid(row);
    assert_eq!(children.len(), 2);
    let first = tree.id(children, 0);
    let second = tree.id(children, 1);
    let (views, dy) = s.page.pinned_views(s.rows).unwrap();
    assert_eq!(views, [first]);
    assert_eq!(dy, 100.);
    assert!(!views.contains(&second));
    assert!(!views.contains(&row));
}

#[test]
fn a_header_below_another_view_waits_for_the_top() {
    let bytes = compile(&MIXED.replace("item.id < 0", "item.head"));
    let mut s = Screen::open(&bytes, &days());
    s.check(&[
        (15, None),
        (25, Some((0, 5))),
        (230, Some((0, 210))),
        (275, Some((0, 240))),
        (285, Some((0, 240))),
        (295, Some((5, 5))),
    ]);
}

#[test]
fn a_fixed_header_is_not_pushed() {
    let bytes = compile(&LIST.replace(".sticky(item.head)", r#".sticky(item.head ? "fixed" : false)"#));
    Screen::open(&bytes, &sections(12, 5)).check(&[(245, Some((0, 245)))]);
}

#[test]
fn a_header_stays_below_the_inset() {
    for inset in ["", ".contentInsets(top: 50)"] {
        let bytes =
            compile(&LIST.replace("}.fillWidth().fillHeight()", &format!("}}{inset}.fillWidth().fillHeight()")));
        let mut s = Screen::open(&bytes, &sections(12, 5));
        assert_eq!(s.pin(), None);
        s.check(&[(40, Some((0, 40)))]);
    }
}

#[test]
fn a_far_header_is_realized_and_kept() {
    let bytes = compile(LIST);
    let mut s = Screen::open(&bytes, &sections(20, 400));
    let list = s.rows;
    for offset in [10_000, 100_000, 100_040, 101_000, 12_000, 300_000] {
        s.scroll(offset as f64);
        assert_eq!(s.rows, list);
        let (index, dy) = s.pin().unwrap();
        let header = s.identity();
        let tree = &s.page.layout.tree;
        let offsets = &tree.rows(s.rows).offsets;
        assert!((offsets[index] + dy - s.offset()).abs() <= 0.01, "offset {offset}");
        let id = s.session.instances()[s.page.instance(s.rows).unwrap() as usize].identity;
        let facts = s.page.row_facts(id, s.session.revision()).unwrap();
        assert_eq!(facts.sticky.iter().rev().find(|&&i| offsets[i] <= s.offset()), Some(&index));
        assert!(tree.children(s.rows).len() < 60);
        s.layout();
        assert_eq!(s.identity(), header);
    }
    s.scroll(0.);
    assert_eq!(s.pin(), None);
    assert!(s.page.layout.tree.children(s.rows).len() < 60);
}

const ROWS: &str =
    "for item in items key item.id { Rect().fillWidth().frame(height: item.head ? 30 : 44).sticky(item.head) }";
const INSIDE: &str = "List(spacing: 0) { LOOP; Rect().fillWidth().frame(height: 900) }";
const OUTSIDE: &str = "VStack(spacing: 0) { List(spacing: 0) { LOOP }; Rect().fillWidth().frame(height: 900) }";

fn footer(container: &str, rows: &str, inset: &str) -> Vec<u8> {
    let content = container.replace("LOOP", rows);
    compile(&format!("state items = []\nScrollView {{ {content} }}{inset}.fillWidth().fillHeight()"))
}

#[test]
fn the_last_header_leaves_with_its_list() {
    for container in [INSIDE, OUTSIDE] {
        let bytes = footer(container, ROWS, "");
        Screen::open(&bytes, &sections(2, 5)).check(&[
            (400, Some((6, 150))),
            (460, Some((6, 210))),
            (480, Some((6, 220))),
            (520, None),
        ]);
    }
}

#[test]
fn the_last_header_slides_out_below_the_inset() {
    let bytes = footer(INSIDE, ROWS, ".contentInsets(top: 50)");
    Screen::open(&bytes, &sections(2, 5)).check(&[
        (460, Some((6, 210))),
        (480, Some((6, 220))),
        (520, Some((6, 220))),
        (549, Some((6, 220))),
        (551, None),
    ]);
}

#[test]
fn a_fixed_header_stays_for_the_rest_of_its_list() {
    let rows = ROWS.replace("item.head)", r#"item.head ? "fixed" : false)"#);
    let bytes = footer(INSIDE, &rows, "");
    Screen::open(&bytes, &sections(2, 5)).check(&[
        (460, Some((6, 210))),
        (800, Some((6, 550))),
        (1000, Some((6, 750))),
    ]);
    let bytes = footer(OUTSIDE, &rows, "");
    Screen::open(&bytes, &sections(2, 5)).check(&[(460, Some((6, 210))), (480, Some((6, 220))), (520, None)]);
}

#[test]
fn inserting_under_a_pinned_header_keeps_the_visible_rows_still() {
    let bytes = compile(LIST);
    let mut items = sections(12, 5);
    let mut s = Screen::open(&bytes, &items);
    s.check(&[(10, Some((0, 10)))]);
    items.insert(1, item(900, false));
    s.set(&items);
    assert_eq!(s.offset(), 54.);
    assert_eq!(s.pin(), Some((0, 54.)));
}

#[test]
fn changed_rows_keep_the_right_header() {
    let bytes = compile(LIST);
    let mut items = sections(12, 5);
    let mut s = Screen::open(&bytes, &items);
    s.check(&[(400, Some((6, 150)))]);
    let header = s.identity();
    items.insert(8, item(900, false));
    s.set(&items);
    assert_eq!(s.identity(), header);
    items.retain(|row| matches!(row[1].1, Input::Bool(false)) || matches!(row[0].1, Input::Int(0)));
    s.set(&items);
    assert_eq!(s.pin().unwrap().0, 0);
}

#[test]
fn removing_rows_above_the_header_preserves_its_identity() {
    let bytes = compile(LIST);
    let mut items = sections(12, 5);
    let mut s = Screen::open(&bytes, &items);
    s.check(&[(400, Some((6, 150)))]);
    let header = s.identity();
    items.drain(1..3);
    s.set(&items);
    assert_eq!(s.offset(), 312.);
    assert_eq!(s.pin(), Some((4, 150.)));
    assert_eq!(s.identity(), header);
}

#[test]
fn a_grid_pins_its_section_header() {
    let bytes = compile("state items = []
ScrollView {
    LazyGrid(columns: 4, spacing: 0) {
        for item in items key item.id {
            if item.head { Rect().fillWidth().frame(height: 30).section().sticky() } else { Rect().fillWidth().frame(height: 50) }
        }
    }
}.fillWidth().fillHeight()");
    Screen::open(&bytes, &sections(20, 16)).check(&[(300, Some((17, 70))), (215, Some((0, 200)))]);
}

#[test]
fn only_loops_with_sticky_rows_can_pin() {
    let plain = LIST.replace(".sticky(item.head)", "");
    for (source, sticky) in [(LIST, true), (plain.as_str(), false)] {
        let bytes = compile(source);
        let mut s = Screen::open(&bytes, &sections(12, 5));
        for offset in [0., 100., 400., 1_000.] {
            if offset != 0. {
                s.scroll(offset);
            }
            assert_eq!(s.page.has_headers(s.rows), sticky);
            assert_eq!(s.page.row_window(s.rows, SIZE).1.is_some(), sticky);
        }
    }
}

#[test]
fn lists_without_headers_pin_nothing() {
    let bytes = compile(&LIST.replace(".sticky(item.head)", ""));
    let mut s = Screen::open(&bytes, &sections(12, 5));
    s.scroll(400.);
    assert_eq!(s.page.row_window(s.rows, SIZE).1, None);
}
