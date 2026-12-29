use super::{
    LivePage, Measurements, Reason,
    library::{Library, Replies},
    motion_tests::test_document,
    queries,
};
use loom_runtime::{
    access::AccessHost,
    display::{Grid, HostWallpaper},
    identity::InstanceId,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust, Value},
    page::{HostPlacement, Page, Surface},
    session::{Event, Input, ListOp},
};

const ITEMS: SlotId = SlotId(0);
const SHOW: SlotId = SlotId(1);
const FLAG: SlotId = SlotId(2);
const DAY_CHANGE: &str = "i == 0 || item.day != items[i - 1].day";

fn source(condition: &str, sticky: &str) -> String {
    format!(
        r#"state items = []
state show = true
state flag = false
ScrollView {{
    List(spacing: 0) {{
        for item, i in items key item.id {{
            if {condition} {{ Rect().frame(height: 24).sticky({sticky}) }}
            Rect().frame(height: 40)
        }}
    }}
}}"#
    )
}

struct Cell {
    id: i64,
    day: String,
    head: bool,
}

impl Cell {
    fn new(id: i64, head: bool) -> Self {
        Self { id, day: format!("d{}", id / 7), head }
    }
    fn day(id: i64, day: &str, head: bool) -> Self {
        Self { id, day: day.into(), head }
    }
    fn fields(&self) -> [(&'static str, Input<'_>); 4] {
        [
            ("id", Input::Int(self.id)),
            ("day", Input::Text(&self.day)),
            ("head", Input::Bool(self.head)),
            ("h", Input::Int(self.id)),
        ]
    }
}

struct Fixed;
impl AccessHost for Fixed {}
impl TextHost for Fixed {
    fn text(&mut self, item: TextItem<'_>, width: f64) -> TextAnswer {
        let w = item.text.chars().count() as f64 * 7.;
        let size = if width > 0. && w > width {
            Size { width, height: 16. * (w / width).ceil() }
        } else {
            Size { width: w, height: 16. }
        };
        TextAnswer { size, reusable: true }
    }
    fn image(&mut self, _: &str) -> Size {
        Size { width: 20., height: 20. }
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct Headers {
    pub(super) sections: Vec<usize>,
    pub(super) sticky: Vec<usize>,
    pub(super) fixed: bool,
}

fn counts(bytes: &[u8]) -> Vec<usize> {
    let count = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    assert_eq!(bytes.len(), 4 + 4 * count);
    bytes[4..].chunks_exact(4).map(|v| u32::from_le_bytes(v.try_into().unwrap()) as usize).collect()
}

pub(super) struct Screen(pub(super) Box<LivePage>);

impl Screen {
    fn open(document: &[u8], items: &[Cell], extra: &[(SlotId, Input<'_>)]) -> Self {
        let fields: Vec<_> = items.iter().map(Cell::fields).collect();
        let values: Vec<_> = fields.iter().map(|v| Input::Record(v)).collect();
        let mut slots = vec![(ITEMS, Input::List(&values))];
        slots.extend_from_slice(extra);
        let mut screen = Self::host(document, Trust::App, &slots);
        screen.layout();
        screen
    }

    pub(super) fn host(document: &[u8], trust: Trust, slots: &[(SlotId, Input<'_>)]) -> Self {
        let surface = Surface {
            viewport: Size { width: 320., height: 480. },
            grid: Grid { factor: 1., backing: 2. },
            ..Default::default()
        };
        let page = Page::prepare_hosted(
            document,
            trust,
            slots,
            None,
            &[],
            Default::default(),
            surface,
            None,
            vec![],
            (HostWallpaper::Plain, 0),
            true,
            false,
            false,
            Default::default(),
            &mut Fixed,
        )
        .unwrap();
        let library = Library::new(Replies::read(&[]).unwrap(), false).unwrap();
        Self(LivePage::boxed(page, surface, Measurements::default(), library.into()))
    }

    pub(super) fn layout(&mut self) {
        let options = HostPlacement {
            heights: vec![],
            curve: None,
            holds_hidden_pages: false,
            resize: false,
            reflow: false,
            fractional: false,
            margin: 250.,
            least_pass_limit: 16384,
            measures_per_view: 64,
        };
        self.0.page.place_host_frames(&mut Fixed, self.0.surface, options, &[], vec![], (false, 0, None)).unwrap();
        let view = self.0.page.snapshot().unwrap();
        let id = self.list();
        let at = view.session.instances().iter().position(|i| i.identity == id).unwrap();
        let rows = view.layout.element(at).unwrap();
        let facts = view.layout.row_facts(id, view.session.revision()).unwrap();
        assert_eq!(view.layout.layout.tree.rows(rows).headers, facts.sections);
    }

    pub(super) fn list(&self) -> InstanceId {
        let session = self.0.page.session();
        session.instances().iter().find(|i| session.lazy_rows(i.identity).is_some()).unwrap().identity
    }

    pub(super) fn ask(&mut self, query: &[Input<'_>]) -> Vec<u8> {
        queries::answer(0, &mut self.0, query, &mut Reason::Invalid).unwrap()
    }

    fn headers(&mut self, list: InstanceId) -> Headers {
        let mut read = |key| self.ask(&[Input::Text(key), Input::Int(list.0 as i64)]);
        let rows = read("stickyRows");
        let fixed = rows[0] != 0;
        let sticky = counts(&rows[1..]);
        let facts = read("listFacts");
        let heights = u32::from_le_bytes(facts[..4].try_into().unwrap()) as usize;
        let sections = counts(&facts[4 + 8 * heights..]);
        Headers { sections, sticky, fixed }
    }

    pub(super) fn current(&mut self) -> Headers {
        self.headers(self.list())
    }

    pub(super) fn work(&self) -> u64 {
        self.0.page.session().evaluations()
    }

    fn apply(&mut self, ops: &[ListOp<'_>]) {
        assert!(self.0.page.with_session(|s| s.apply_list_ops(ITEMS, None, ops)).unwrap());
        self.layout();
    }

    pub(super) fn set(&mut self, slot: SlotId, value: Input<'_>) {
        self.0.page.with_session(|s| s.step(&[Event::Set(slot, value)])).unwrap();
    }

    fn replace(&mut self, items: &[Cell]) {
        let fields: Vec<_> = items.iter().map(Cell::fields).collect();
        let values: Vec<_> = fields.iter().map(|v| Input::Record(v)).collect();
        self.set(ITEMS, Input::List(&values));
        self.layout();
    }

    fn check_items(&self, items: &[Cell]) {
        let session = self.0.page.session();
        let values = session.values();
        let Value::List(range) = session.state()[0] else { panic!("missing items") };
        let rows = values.list(range).unwrap();
        assert_eq!(rows.len(), items.len());
        for (&v, cell) in rows.iter().zip(items) {
            let Value::Record(id) = v else { panic!("missing record") };
            let (keys, fields) = values.record(id).unwrap();
            assert_eq!(keys.len(), 4);
            let field = |name: &str| fields[keys.iter().position(|&k| values.string(k).unwrap() == name).unwrap()];
            assert_eq!(field("id"), Value::Int(cell.id));
            assert_eq!(field("h"), Value::Int(cell.id));
            assert_eq!(field("head"), Value::Bool(cell.head));
            let Value::String(day) = field("day") else { panic!("missing day") };
            assert_eq!(values.string(day).unwrap(), cell.day);
        }
    }
}

struct Answers(std::str::Lines<'static>);

impl Answers {
    #[track_caller]
    fn check(&mut self, live: &mut Screen, document: &[u8], items: &[Cell], extra: &[(SlotId, Input<'_>)]) {
        let actual = live.current();
        let expected = Screen::open(document, items, extra).current();
        let indices = |values: &[usize]| values.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
        let sticky = if actual.sticky == actual.sections {
            "=".into()
        } else if actual.sticky.is_empty() {
            "-".into()
        } else {
            indices(&actual.sticky)
        };
        let line = format!("{}|{sticky}|{}", indices(&actual.sections), actual.fixed);
        assert_eq!(self.0.next().unwrap(), line);
        assert_eq!(actual, expected);
    }

    fn finish(mut self) {
        assert_eq!(self.0.next(), None);
    }
}

#[test]
fn mixed_operations_keep_header_work_local_after_long_moves() {
    let items: Vec<_> = (0..3000).map(|i| Cell::new(i, i == 2)).collect();
    let doc = test_document(&source("item.head", r#""fixed""#));
    let mut s = Screen::open(&doc, &items, &[]);
    let list = s.list();
    let before = s.work();
    s.apply(&[
        ListOp::Patch { key: Input::Int(1), fields: &[("head", Input::Bool(true))], at: Some(1) },
        ListOp::Remove { key: Input::Int(2), at: Some(2) },
        ListOp::Insert { at: 5, record: Input::Record(&Cell::new(4000, true).fields()) },
        ListOp::Move { key: Input::Int(1), to: 2999, from: Some(1) },
        ListOp::Patch { key: Input::Int(4000), fields: &[("head", Input::Bool(false))], at: Some(4) },
    ]);
    assert_eq!(s.headers(list), Headers { sticky: vec![2999], sections: vec![2999], fixed: true });
    assert!(s.work() - before < 1000);
}

#[test]
fn offscreen_page_skips_branches_without_headers() {
    let append = |body: &str| {
        let doc = test_document(&format!(
            r#"state items = []
ScrollView {{ List {{ for item in items key item.id {{
    if item.head {{ Text("Header").sticky() }} else {{ {body} }}
}} }} }}"#
        ));
        let items: Vec<_> = (0..1000).map(|i| Cell::new(i, i % 40 == 0)).collect();
        let page: Vec<_> = (1000..1040).map(|i| Cell::new(i, i % 40 == 0)).collect();
        let fields: Vec<_> = page.iter().map(Cell::fields).collect();
        let ops: Vec<_> = fields
            .iter()
            .enumerate()
            .map(|(i, f)| ListOp::Insert { at: 1000 + i as i64, record: Input::Record(f) })
            .collect();
        let mut s = Screen::open(&doc, &items, &[]);
        let before = s.work();
        s.apply(&ops);
        let work = s.work() - before;
        assert_eq!(s.current().sticky, Vec::from_iter((0..=1000).step_by(40)));
        work
    };
    let simple = append("Text(item.day)");
    let mixed = append(
        r#"if item.day == "link" { Text(item.day) } else if item.day == "media" { Text(item.id) } else { Text(item.day) }"#,
    );
    assert_eq!(mixed, simple);
}

#[test]
fn conditional_headers_stay_dynamic_in_both_branches() {
    let doc = test_document(
        r#"state items = []
state show = true
ScrollView { List { for item in items key item.id {
    if item.head { Text("Sticky").sticky(show) } else { Text("Section").section(!show) }
} } }"#,
    );
    let mut s = Screen::open(&doc, &[Cell::new(0, true), Cell::new(1, false)], &[]);
    let list = s.list();
    let before = s.headers(list);
    assert_eq!(before.sticky, [0]);
    assert_eq!(before.sections, [0]);
    s.set(SHOW, Input::Bool(false));
    let after = s.headers(list);
    assert!(after.sticky.is_empty());
    assert_eq!(after.sections, [1]);
}

fn index(items: &[Cell], id: i64) -> usize {
    items.iter().position(|c| c.id == id).unwrap()
}

#[test]
fn neighbour_headers_follow_operations_and_replacement() {
    let mut answers = Answers(
        include_str!("../../../../Tests/Fixtures/headers/testNeighbourHeadersFollowOpsAndReplacement.txt").lines(),
    );
    for condition in [
        DAY_CHANGE,
        "item.day != items[i + 1].day",
        "items[i - 2].day == items[i + 1].day",
        "i == 0",
        "i == 3 || items[i - 1].head",
        "item.head || flag",
        "show && (i == 0 || item.h != items[i - 1].h)",
    ] {
        let doc = test_document(&source(condition, "true"));
        let mut items: Vec<_> = (0..80).map(|i| Cell::new(i, i % 9 == 0)).collect();
        let mut s = Screen::open(&doc, &items, &[]);
        let mut apply = |items: &[Cell], op: ListOp<'_>| {
            s.apply(&[op]);
            s.check_items(items);
            answers.check(&mut s, &doc, items, &[]);
        };
        for (at, cell) in
            [(80, Cell::new(80, false)), (0, Cell::day(81, "start", false)), (40, Cell::day(82, "mid", true))]
        {
            items.insert(at, cell);
            apply(&items, ListOp::Insert { at: at as i64, record: Input::Record(&items[at].fields()) });
        }
        for id in [81, 82, 80] {
            let at = index(&items, id);
            items.remove(at);
            apply(&items, ListOp::Remove { key: Input::Int(id), at: Some(at) });
        }
        let from = index(&items, 10);
        let moved = items.remove(from);
        items.insert(50, moved);
        apply(&items, ListOp::Move { key: Input::Int(10), from: Some(from), to: 50 });
        let at = index(&items, 20);
        items[at] = Cell::day(20, "changed", true);
        apply(
            &items,
            ListOp::Update { key: Input::Int(20), record: Input::Record(&items[at].fields()), at: Some(at) },
        );
        items.push(Cell::day(90, "tail", false));
        s.replace(&items);
        answers.check(&mut s, &doc, &items, &[]);
        items.insert(12, Cell::day(91, "replace-mid", false));
        items[13] = Cell::day(items[13].id, "shifted", false);
        s.replace(&items);
        answers.check(&mut s, &doc, &items, &[]);
        s.set(FLAG, Input::Bool(true));
        s.layout();
        answers.check(&mut s, &doc, &items, &[(FLAG, Input::Bool(true)), (SHOW, Input::Bool(true))]);
        s.set(SHOW, Input::Bool(false));
        s.layout();
        answers.check(&mut s, &doc, &items, &[(FLAG, Input::Bool(true)), (SHOW, Input::Bool(false))]);
    }
    answers.finish();
}

#[test]
fn index_modulo_headers_survive_structural_edits() {
    let mut answers = Answers(
        include_str!(
            "../../../../Tests/Fixtures/headers/testIndexModuloHeadersStayIdenticalAfterStructuralEdits.txt"
        )
        .lines(),
    );
    let doc = test_document(&source("i % 3 == 0 && item.h % 2 == 0", "true"));
    let mut items: Vec<_> = (0..40).map(|i| Cell::new(i, false)).collect();
    let mut s = Screen::open(&doc, &items, &[]);
    items.insert(0, Cell::new(40, false));
    s.apply(&[ListOp::Insert { at: 0, record: Input::Record(&items[0].fields()) }]);
    answers.check(&mut s, &doc, &items, &[]);
    let at = index(&items, 10);
    items.remove(at);
    s.apply(&[ListOp::Remove { at: Some(at), key: Input::Int(10) }]);
    answers.check(&mut s, &doc, &items, &[]);
    let from = index(&items, 5);
    let moved = items.remove(from);
    items.insert(20, moved);
    s.replace(&items);
    answers.check(&mut s, &doc, &items, &[]);
    answers.finish();
}

#[test]
fn empty_and_single_row_lists_keep_headers() {
    let mut answers = Answers(
        include_str!("../../../../Tests/Fixtures/headers/testEmptyAndSingleRowListsKeepHeaders.txt").lines(),
    );
    let doc = test_document(&source(DAY_CHANGE, "true"));
    let mut s = Screen::open(&doc, &[], &[]);
    assert!(s.current().sticky.is_empty());
    let mut items = vec![Cell::day(0, "only", false)];
    s.replace(&items);
    answers.check(&mut s, &doc, &items, &[]);
    items.push(Cell::day(1, "only", false));
    s.apply(&[ListOp::Insert { at: 1, record: Input::Record(&items[1].fields()) }]);
    answers.check(&mut s, &doc, &items, &[]);
    items.remove(0);
    s.apply(&[ListOp::Remove { key: Input::Int(0), at: Some(0) }]);
    answers.check(&mut s, &doc, &items, &[]);
    s.apply(&[ListOp::Remove { key: Input::Int(1), at: Some(0) }]);
    assert!(s.current().sticky.is_empty());
    answers.finish();
}

#[test]
fn large_neighbour_list_evaluates_only_edited_rows() {
    let mut answers = Answers(
        include_str!("../../../../Tests/Fixtures/headers/testLargeNeighbourListEvaluatesOnlyEditedRows.txt")
            .lines(),
    );
    let doc = test_document(&source(DAY_CHANGE, "true"));
    let mut items: Vec<_> = (0..10_000).map(|i| Cell::new(i, false)).collect();
    let mut s = Screen::open(&doc, &items, &[]);
    for (at, cell) in [(10_000, Cell::new(10_000, false)), (0, Cell::day(10_001, "head", false))] {
        let before = s.work();
        items.insert(at, cell);
        s.apply(&[ListOp::Insert { at: at as i64, record: Input::Record(&items[at].fields()) }]);
        assert!(s.work() - before < 40, "{}", s.work() - before);
        answers.check(&mut s, &doc, &items, &[]);
    }
    let before = s.work();
    items.insert(4000, Cell::day(10_002, "mid", false));
    s.replace(&items);
    assert!(s.work() - before < 80, "{}", s.work() - before);
    answers.check(&mut s, &doc, &items, &[]);
    let before = s.work();
    items.remove(4000);
    s.replace(&items);
    assert!(s.work() - before < 80, "{}", s.work() - before);
    answers.check(&mut s, &doc, &items, &[]);
    answers.finish();
}

#[test]
fn arbitrary_offset_and_external_state_match_full_rebuild() {
    let mut answers = Answers(
        include_str!("../../../../Tests/Fixtures/headers/testArbitraryOffsetAndExternalStateMatchFullRebuild.txt")
            .lines(),
    );
    let doc = test_document(&source("items[i - 4].head || items[i + 3].day == item.day || flag", "true"));
    let mut items: Vec<_> = (0..60).map(|i| Cell::new(i, i % 11 == 0)).collect();
    let mut s = Screen::open(&doc, &items, &[]);
    items.insert(8, Cell::day(60, "d1", true));
    s.apply(&[ListOp::Insert { at: 8, record: Input::Record(&items[8].fields()) }]);
    answers.check(&mut s, &doc, &items, &[]);
    let flag = [(FLAG, Input::Bool(true))];
    s.set(FLAG, Input::Bool(true));
    s.layout();
    answers.check(&mut s, &doc, &items, &flag);
    items[2] = Cell::day(2, "zz", true);
    s.replace(&items);
    answers.check(&mut s, &doc, &items, &flag);
    answers.finish();
}

#[test]
fn an_edit_checks_only_its_rows_when_a_header_also_reads_other_state() {
    fn settings(shown: bool, label: &str) -> [(&'static str, Input<'_>); 2] {
        [("shown", Input::Bool(shown)), ("label", Input::Text(label))]
    }
    for condition in [
        "settings.shown && item.head",
        "headed(item)",
        "item.head && item.id != hidden[0]",
    ] {
        let doc = test_document(&format!(
            r#"state items = []
state settings = ["shown": true, "label": ""]
state hidden = [-1]
func headed(item) = settings.shown && item.head
ScrollView {{ List {{ for item in items key item.id {{
    if {condition} {{ Text(item.day + settings.label).sticky() }} else {{ Text(item.day) }}
}}.rowHeight(settings.shown ? 40 : 20) }} }}"#
        ));
        let mut items: Vec<_> = (0..3000).map(|i| Cell::new(i, i % 100 == 0)).collect();
        let mut s = Screen::open(&doc, &items, &[]);
        let edit = |s: &mut Screen, items: &[Cell], op: ListOp<'_>, label: &str| {
            let before = s.work();
            assert!(s.0.page.with_session(|s| s.apply_list_ops(ITEMS, None, &[op])).unwrap());
            s.set(SHOW, Input::Record(&settings(true, label)));
            s.layout();
            let work = s.work() - before;
            assert!(work < 100, "{condition} {label} {work}");
            assert_eq!(s.current(), Screen::open(&doc, items, &[]).current(), "{condition} {label}");
        };
        items.insert(150, Cell::new(3000, true));
        edit(&mut s, &items, ListOp::Insert { at: 150, record: Input::Record(&items[150].fields()) }, "added");
        items[201].head = false;
        let at = index(&items, 200);
        edit(&mut s, &items, ListOp::Patch { key: Input::Int(200), fields: &[("head", Input::Bool(false))], at: Some(at) }, "patched");
        items.remove(150);
        edit(&mut s, &items, ListOp::Remove { key: Input::Int(3000), at: Some(150) }, "removed");
        let moved = items.remove(300);
        items.insert(310, moved);
        edit(&mut s, &items, ListOp::Move { key: Input::Int(300), from: Some(300), to: 310 }, "moved");
        for (shown, hidden) in [(false, -1), (true, 400), (true, -1)] {
            let settings = settings(shown, "moved");
            let hidden = [Input::Int(hidden)];
            let state = [(SHOW, Input::Record(&settings)), (FLAG, Input::List(&hidden))];
            state.into_iter().for_each(|(slot, value)| s.set(slot, value));
            s.layout();
            assert_eq!(s.current(), Screen::open(&doc, &items, &state).current(), "{condition} {shown}");
        }
    }
}
