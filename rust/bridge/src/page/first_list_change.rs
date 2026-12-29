use super::{frame::Writer, motion_tests::test_document};
use loom_runtime::{
    access::AccessHost,
    display::{Grid, HostWallpaper},
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust, Value},
    page::{HostPlacement, LoopPause, Page, Surface},
    session::{Event, HostRows, Input, ListOp, Session},
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Layout {
    Plain,
    Lazy,
    Unplaced,
    Headers,
}
const LAYOUTS: [Layout; 4] = [Layout::Plain, Layout::Lazy, Layout::Unplaced, Layout::Headers];

struct Measurer;
impl AccessHost for Measurer {}
impl TextHost for Measurer {
    fn text(&mut self, item: TextItem<'_>, width: f64) -> TextAnswer {
        TextAnswer {
            size: Size { width: width.min((item.text.chars().count() * 7) as f64), height: 17. },
            reusable: true,
        }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    id: i64,
    name: String,
    note: String,
    on: bool,
    tags: &'static [&'static str],
}

fn item(id: i64, name: &str) -> Row {
    Row { id, name: name.into(), note: format!("n{name}"), on: true, tags: &["x", "y"] }
}

fn edited(id: i64) -> Row {
    Row { on: false, tags: &["z", "x"], ..item(id, "edited") }
}

fn with_records<T>(rows: &[Row], run: impl FnOnce(&[Input<'_>]) -> T) -> T {
    let tags: Vec<Vec<_>> = rows.iter().map(|r| r.tags.iter().map(|s| Input::Text(s)).collect()).collect();
    let fields: Vec<_> = rows
        .iter()
        .zip(&tags)
        .map(|(r, tags)| {
            [
                ("id", Input::Int(r.id)),
                ("name", Input::Text(&r.name)),
                ("note", Input::Text(&r.note)),
                ("on", Input::Bool(r.on)),
                ("tags", Input::List(tags)),
            ]
        })
        .collect();
    let records: Vec<_> = fields.iter().map(|f| Input::Record(f)).collect();
    run(&records)
}

#[derive(Clone, PartialEq)]
struct Model {
    items: Vec<Row>,
    tint: String,
    other: i64,
    made: i64,
}

impl Model {
    fn start() -> Self {
        Self {
            items: vec![
                item(1, "one"),
                Row { on: false, ..item(2, "two") },
                Row { tags: &["q"], ..item(3, "three") },
                item(4, "four"),
            ],
            tint: "a".into(),
            other: 0,
            made: 10,
        }
    }
    fn long() -> Self {
        Self {
            items: (1..=9).map(|i| Row { on: i % 2 == 1, ..item(i, &format!("row {i}")) }).collect(),
            tint: "a".into(),
            other: 0,
            made: 20,
        }
    }
    fn make(&mut self, name: &str) -> Row {
        self.made += 1;
        item(self.made, name)
    }

    fn append(&mut self, name: &str) {
        let row = self.make(name);
        self.items.push(row);
    }

    fn insert(&mut self, at: usize, row: Row) -> Op {
        self.items.insert(at, row.clone());
        Op::Insert(at, row)
    }
    fn remove(&mut self, at: usize) -> Op {
        Op::Remove(at, self.items.remove(at).id)
    }
    fn move_to(&mut self, from: usize, to: usize) -> Op {
        let row = self.items.remove(from);
        let id = row.id;
        self.items.insert(to, row);
        Op::Move(from, to, id)
    }
    fn update(&mut self, at: usize, row: Row) -> Op {
        self.items[at] = row.clone();
        Op::Update(at, row)
    }
    fn new_at(&mut self, at: usize, name: &str) -> Op {
        let row = self.make(name);
        self.insert(at, row)
    }
    fn push(&mut self, name: &str) -> Op {
        self.new_at(self.items.len(), name)
    }
    fn pop(&mut self) -> Op {
        self.remove(self.items.len() - 1)
    }
}

enum Op {
    Insert(usize, Row),
    Remove(usize, i64),
    Move(usize, usize, i64),
    Update(usize, Row),
}
const BODIES: [&str; 12] = [
    r#"HStack { Text(item.name); Text(item.note) }"#,
    r#"HStack { Text(item.name + shade); Text(item.note) }"#,
    r#"HStack { Text(str(i)); Text(item.name) }"#,
    r#"HStack { Text(item.name).onTap { picked = [i, item.name] } }"#,
    r#"HStack { Text(str(i) + item.name).onTap { picked = [i, item.name] } }"#,
    r#"HStack { let label = item.name + "!"; Text(label).onTap { picked = [label, shade, i] } }"#,
    r#"HStack { let label = item.name + shade; Text(label).onTap { picked = [label, i] } }"#,
    r#"VStack { for tag in item.tags { Text(tag).onTap { picked = [tag, item.name, shade, i] } } }"#,
    r#"VStack { for tag in item.tags key tag { HStack { let label = tag + shade; Text(label + str(i)) } } }"#,
    r#"VStack { if item.on { let label = item.name; Text(label).onTap { picked = [label, shade] } } else { Text(shade) } }"#,
    r#"VStack { for tag in item.tags { if other > 1 { Text(tag + str(other)) } else { Text(tag).onTap { picked = [tag, shade, i] } } } }"#,
    r#"HStack { Text(join(map(item.tags, tag => tag + shade), ",")); Text(item.name) }"#,
];

const CHANGES: [(&str, fn(&mut Model)); 14] = [
    ("append", |m| m.append("new")),
    ("insert first", |m| {
        let row = m.make("top");
        m.items.insert(0, row)
    }),
    ("edit", |m| m.items[1] = edited(2)),
    ("rename", |m| m.items[1] = Row { on: false, ..item(2, "renamed") }),
    ("move up", |m| {
        let row = m.items.pop().unwrap();
        m.items.insert(0, row)
    }),
    ("remove", |m| {
        m.items.remove(1);
    }),
    ("remove last", |m| {
        m.items.pop().unwrap();
    }),
    ("equal items", |m| m.items = m.items.clone()),
    ("outer value", |m| m.tint.push('b')),
    ("other state", |m| m.other += 2),
    ("append with outer value", |m| {
        m.append("late");
        m.tint.push('c')
    }),
    ("edit with outer value", |m| {
        m.items[0] = item(1, "both");
        m.tint.push('d')
    }),
    ("append with other state", |m| {
        m.append("late");
        m.other += 2
    }),
    ("move with other state", |m| {
        m.items.swap(0, 2);
        m.other += 1
    }),
];

const BATCHES: [(&str, fn(&mut Model) -> Vec<Op>); 22] = [
    ("append", |m| vec![m.push("new")]),
    ("insert first", |m| vec![m.new_at(0, "top")]),
    ("insert before the last", |m| vec![m.new_at(m.items.len() - 1, "late")]),
    ("remove first", |m| vec![m.remove(0)]),
    ("remove before the last", |m| vec![m.remove(m.items.len() - 2)]),
    ("remove last", |m| vec![m.pop()]),
    ("move up", |m| vec![m.move_to(m.items.len() - 1, 0)]),
    ("move down", |m| vec![m.move_to(1, 3)]),
    ("update", |m| vec![m.update(2, edited(3))]),
    ("replace", |m| vec![m.remove(1), m.insert(4, item(2, "again"))]),
    ("replace the last", |m| vec![m.pop(), m.push("new")]),
    ("insert and remove the last", |m| vec![m.new_at(m.items.len() - 1, "new"), m.pop()]),
    ("last up by one", |m| vec![m.pop(), m.pop(), m.insert(m.items.len(), item(9, "back"))]),
    ("last behind a new one", |m| vec![m.pop(), m.push("new"), m.insert(m.items.len(), item(9, "back"))]),
    ("append two", |m| vec![m.push("one"), m.push("two")]),
    ("append and update", |m| vec![m.push("new"), m.update(0, Row { tags: &["w"], ..item(1, "first") })]),
    ("move and update", |m| vec![m.move_to(5, 0), m.update(0, Row { on: false, ..item(6, "moved") })]),
    ("several", |m| {
        vec![m.new_at(0, "top"), m.remove(3), m.move_to(2, 6), m.update(1, item(1, "one more")), m.push("end")]
    }),
    ("append with outer value", |m| {
        m.tint.push('e');
        vec![m.push("new")]
    }),
    ("append with other state", |m| {
        m.other += 2;
        vec![m.push("new")]
    }),
    ("insert first with other state", |m| {
        m.other += 2;
        vec![m.new_at(0, "top")]
    }),
    ("outer value", |m| {
        m.tint.push('f');
        vec![]
    }),
];

fn document(body: &str, layout: Layout, items: &str) -> Vec<u8> {
    let header =
        if layout == Layout::Headers { r#"if i % 3 == 0 { Text("head " + str(item.id)).sticky() }"# } else { "" };
    let rows = format!("for item, i in {items} key item.id {{ VStack {{ {header}; {body} }} }}");
    let content = if layout == Layout::Plain { rows } else { format!("ScrollView {{ List {{ {rows} }} }}") };
    test_document(&format!(
        r#"state items = []
state tint = "a"
state other = 0
state picked = nil
VStack {{
    let shade = tint + "-"
    {content}
}}"#
    ))
}

const ITEMS: SlotId = SlotId(0);
const TINT: SlotId = SlotId(1);
const OTHER: SlotId = SlotId(2);
const PICKED: SlotId = SlotId(3);

struct Screen {
    page: Box<Page<'static>>,
    revision: Option<u64>,
    labels: Vec<String>,
}

impl Screen {
    fn observe(&mut self) {
        let session = self.page.snapshot().unwrap().session;
        if self.revision != Some(session.revision()) {
            if let Some(previous) = session.previous_elements(self.revision) {
                assert_eq!(previous.len(), session.instances().len());
            }
            let delta = session.host_changes(self.revision);
            let snap = self.page.snapshot().unwrap();
            self.labels.resize_with(session.instances().len(), String::new);
            for (i, label) in self.labels.iter_mut().enumerate() {
                let text = snap.layout.content(session, i as u32).unwrap().0;
                if let Some((changed, _)) = delta {
                    if *label != text {
                        assert!(changed.contains(&(i as u32)), "missing text update at {i}");
                    }
                }
                *label = text;
            }
            self.revision = Some(session.revision());
        }
    }
}

fn open(doc: &[u8], model: &Model, layout: Layout) -> Screen {
    let page = with_records(&model.items, |rows| {
        Page::prepare_hosted(
            doc,
            Trust::App,
            &[(ITEMS, Input::List(rows)), (TINT, Input::Text(&model.tint)), (OTHER, Input::Int(model.other))],
            None,
            &[],
            Default::default(),
            Surface::default(),
            None,
            vec![],
            (HostWallpaper::Plain, 0),
            true,
            false,
            false,
            LoopPause::FollowWindow,
            &mut Measurer,
        )
        .unwrap()
    });
    let mut screen = Screen { page, revision: None, labels: Vec::new() };
    settle(&mut screen, layout);
    screen
}

fn settle(screen: &mut Screen, layout: Layout) {
    screen.observe();
    let s = screen.page.snapshot().unwrap().session;
    let lists: Vec<_> = s
        .instances()
        .iter()
        .filter_map(|item| {
            let (count, range) = s.lazy_rows(item.identity)?;
            let mut built = range.collect::<Vec<_>>();
            built.extend_from_slice(s.retained_rows(item.identity).unwrap_or_default());
            Some((item.node.0, item.identity, count, built))
        })
        .collect();
    assert_eq!(!lists.is_empty(), layout != Layout::Plain);
    for (node, id, count, mut built) in lists {
        for row in 0..count {
            if built.contains(&row) {
                continue;
            }
            built.push(row);
            screen.page.project_changes(vec![HostRows::sparse(node, built.clone()).unwrap()], Some(id)).unwrap();
            screen.observe();
        }
        let session = screen.page.snapshot().unwrap().session;
        let (total, range) = session.lazy_rows(id).unwrap();
        assert_eq!(total, count);
        assert_eq!(range.len() + session.retained_rows(id).unwrap().len(), count as usize);
    }
    if layout != Layout::Unplaced {
        let surface = Surface {
            viewport: Size { width: 300., height: 400. },
            grid: Grid { factor: 1., backing: 2. },
            ..Default::default()
        };
        let placement = HostPlacement {
            curve: None,
            heights: vec![],
            holds_hidden_pages: false,
            resize: false,
            reflow: false,
            margin: 250.,
            least_pass_limit: 16384,
            measures_per_view: 64,
            fractional: false,
        };
        screen.page.place_host_frames(&mut Measurer, surface, placement, &[], vec![], (false, 0, None)).unwrap();
        screen.observe();
    }
}

fn set(page: &mut Page<'_>, slot: SlotId, value: Input<'_>) {
    page.with_session(|s| s.step(&[Event::Set(slot, value)])).unwrap();
}

fn finish(screen: &mut Screen, model: &Model, layout: Layout) {
    set(&mut screen.page, TINT, Input::Text(&model.tint));
    set(&mut screen.page, OTHER, Input::Int(model.other));
    settle(screen, layout);
}

fn change(screen: &mut Screen, old: &Model, new: &Model, layout: Layout) {
    if old.items != new.items || old == new {
        with_records(&new.items, |rows| set(&mut screen.page, ITEMS, Input::List(rows)));
    }
    finish(screen, new, layout);
}

fn check_items(session: &Session<'_>, model: &Model) {
    let values = session.values();
    let Value::List(range) = session.state()[0] else { panic!() };
    let got = values.list(range).unwrap();
    assert_eq!(got.len(), model.items.len());
    for (&item, row) in got.iter().zip(&model.items) {
        let Value::Record(id) = item else { panic!() };
        let (keys, fields) = values.record(id).unwrap();
        let names: Vec<_> = keys.iter().map(|&k| values.string(k).unwrap()).collect();
        assert_eq!(names, ["id", "name", "note", "on", "tags"]);
        let [id, Value::String(name), Value::String(note), on, Value::List(tags)] = fields else { panic!() };
        assert_eq!(*id, Value::Int(row.id));
        assert_eq!(values.string(*name).unwrap(), row.name);
        assert_eq!(values.string(*note).unwrap(), row.note);
        assert_eq!(*on, Value::Bool(row.on));
        let tags: Vec<_> = values
            .list(*tags)
            .unwrap()
            .iter()
            .map(|&t| {
                let Value::String(id) = t else { panic!() };
                values.string(id).unwrap()
            })
            .collect();
        assert_eq!(tags, row.tags);
    }
}

fn apply(screen: &mut Screen, ops: &[ListOp<'_>], model: &Model, layout: Layout) {
    let applied = screen.page.with_session(|s| s.apply_list_ops(ITEMS, None, ops)).unwrap();
    assert_eq!(applied, !ops.is_empty());
    check_items(screen.page.snapshot().unwrap().session, model);
    finish(screen, model, layout);
}

fn batch(screen: &mut Screen, ops: &[Op], model: &Model, layout: Layout) {
    let rows: Vec<_> = ops
        .iter()
        .filter_map(|op| match op {
            Op::Update(_, r) | Op::Insert(_, r) => Some(r.clone()),
            _ => None,
        })
        .collect();
    with_records(&rows, |records| {
        let mut next = records.iter().copied();
        let edits: Vec<_> = ops
            .iter()
            .map(|op| match *op {
                Op::Insert(at, _) => ListOp::Insert { at: at as i64, record: next.next().unwrap() },
                Op::Update(at, ref row) => {
                    ListOp::Update { at: Some(at), key: Input::Int(row.id), record: next.next().unwrap() }
                }
                Op::Move(from, to, id) => ListOp::Move { from: Some(from), to: to as i64, key: Input::Int(id) },
                Op::Remove(at, id) => ListOp::Remove { at: Some(at), key: Input::Int(id) },
            })
            .collect();
        apply(screen, &edits, model, layout);
    });
}

#[derive(Debug, PartialEq)]
struct View {
    kind: u8,
    parent: Option<u32>,
    key: String,
    text: String,
    frame: Option<loom_runtime::model::Frame>,
    locals: Vec<String>,
}

fn describe(page: &Page<'_>, layout: Layout, locals: bool) -> Vec<View> {
    let snap = page.snapshot().unwrap();
    let s = snap.session;
    let values = s.values();
    s.instances()
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let frame =
                (layout == Layout::Plain).then(|| snap.layout.layout.tree.n(snap.layout.element(i).unwrap()).frame);
            let scope = if locals { s.instance_locals(i as u32).unwrap() } else { &[] };
            View {
                kind: item.kind,
                parent: item.parent,
                key: values.text(item.row_key.unwrap_or(Value::Null)).unwrap(),
                text: snap.layout.content(s, i as u32).unwrap().0,
                frame,
                locals: scope.iter().map(|&v| values.text(v).unwrap()).collect(),
            }
        })
        .collect()
}

fn picks(page: &mut Page<'_>) -> Vec<Vec<u8>> {
    let s = page.snapshot().unwrap().session;
    let taps: Vec<_> = s
        .instances()
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let props = item.properties.slice(s.properties()).unwrap();
            props.iter().any(|p| p.key == 35 && p.action.is_some()).then_some(i as u32)
        })
        .collect();
    taps.into_iter()
        .map(|instance| {
            set(page, PICKED, Input::Null);
            page.with_session(|s| s.step(&[Event::Activate { instance, property: 35 }])).unwrap();
            let s = page.snapshot().unwrap().session;
            assert!(matches!(s.state()[PICKED.0 as usize], Value::List(_)));
            let mut out = Writer(Vec::new());
            out.value(s.values(), s.state()[PICKED.0 as usize], 0).unwrap();
            out.0
        })
        .collect()
}

fn check(screen: &mut Screen, doc: &[u8], model: &Model, layout: Layout, locals: bool, case: &str) -> usize {
    let mut fresh = open(doc, model, layout);
    assert_eq!(describe(&screen.page, layout, locals), describe(&fresh.page, layout, locals), "{case}");
    let picked = picks(&mut screen.page);
    assert_eq!(picked, picks(&mut fresh.page), "{case}");
    picked.len()
}

#[test]
fn two_changes_of_a_list_match_a_fresh_screen() {
    let later: Vec<_> =
        CHANGES.iter().filter(|(name, _)| matches!(*name, "append" | "edit" | "move up" | "outer value")).collect();
    assert_eq!(later.len(), 4);
    let start = Model::start();
    for layout in LAYOUTS {
        for body in BODIES {
            let doc = document(body, layout, "items");
            for (name, first) in CHANGES {
                let mut changed = start.clone();
                first(&mut changed);
                for (round, (second_name, second)) in later.iter().enumerate() {
                    let mut page = open(&doc, &start, layout);
                    change(&mut page, &start, &changed, layout);
                    let case = format!("{layout:?}, {body}, {name}");
                    if round == 0 {
                        check(&mut page, &doc, &changed, layout, true, &case);
                    }
                    let mut model = changed.clone();
                    second(&mut model);
                    change(&mut page, &changed, &model, layout);
                    check(&mut page, &doc, &model, layout, true, &format!("{case}, {second_name}"));
                }
            }
        }
    }
}

#[test]
fn two_batches_of_list_operations_match_a_fresh_screen() {
    let later: Vec<_> = BATCHES
        .iter()
        .filter(|(name, _)| matches!(*name, "append" | "insert first" | "move down" | "outer value"))
        .collect();
    assert_eq!(later.len(), 4);
    let long = Model::long();
    for layout in LAYOUTS {
        for body in BODIES {
            let doc = document(body, layout, "items");
            for (name, first) in BATCHES {
                let mut changed = long.clone();
                let ops = first(&mut changed);
                for (round, (second_name, second)) in later.iter().enumerate() {
                    let mut page = open(&doc, &long, layout);
                    batch(&mut page, &ops, &changed, layout);
                    let case = format!("{layout:?}, {body}, {name}");
                    if round == 0 {
                        check(&mut page, &doc, &changed, layout, false, &case);
                    }
                    let mut model = changed.clone();
                    let next = second(&mut model);
                    batch(&mut page, &next, &model, layout);
                    check(&mut page, &doc, &model, layout, false, &format!("{case}, {second_name}"));
                }
            }
        }
    }
}

fn evaluations(layout: Layout, labels: &str, sorted: bool) -> u64 {
    let body = format!(
        r#"VStack {{
    let label = item.name + "!"
    Text(label)
    Text(shade)
    Text(str(i))
    Text(item[other == 1 ? "note" : "name"])
    for tag in item.tags {{ Text(tag).onTap {{ picked = [item.name, i, shade, tag, label] }} }}
    {labels}
}}"#
    );
    let items = if sorted { "sortBy(items, row => row.name)" } else { "items" };
    let doc = document(&body, layout, items);
    let long = Model::long();
    let mut page = open(&doc, &long, layout);
    let mut model = long.clone();
    model.items[1] = Row { on: false, ..item(2, "edited") };
    let before = page.page.snapshot().unwrap().session.evaluations();
    if sorted {
        let op = ListOp::Patch {
            key: Input::Int(2),
            fields: &[("name", Input::Text("edited")), ("note", Input::Text("nedited"))],
            at: Some(1),
        };
        apply(&mut page, &[op], &model, layout);
    } else {
        model.items.swap(0, 1);
        model.tint = "b".into();
        model.other = 1;
        change(&mut page, &long, &model, layout);
    }
    let count = page.page.snapshot().unwrap().session.evaluations() - before;
    let taps = check(&mut page, &doc, &model, layout, true, &format!("{layout:?}, sorted: {sorted}"));
    assert_eq!(taps, 18);
    count
}

#[test]
fn a_changed_record_moving_by_key_skips_unchanged_fields() {
    let stable = (0..12).map(|i| format!("Text(str(item.id + {i}))")).collect::<Vec<_>>().join("\n");
    for layout in LAYOUTS {
        for sorted in [false, true] {
            assert_eq!(
                evaluations(layout, &stable, sorted),
                evaluations(layout, "", sorted),
                "{layout:?}, sorted: {sorted}"
            );
        }
    }
}
