#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    controls::child_document::ChildValue,
    model::{SlotId, Trust, Value},
    session::{Event, HostRows, Input, Session},
};

const S: SlotId = SlotId(0);
const OTHER: SlotId = SlotId(1);

const FUNCTIONS: &str = r#"state s = ["a": 1, "b": 2, "c": ["x": 1, "y": 2], "list": [1, 2, 3], "flag": true]
state other = 0

func inner(r) = str(r.a + 1) + "/" + str(floor(r.a / 2)) + "/" + str(r.a * 3)
func outer(r) = inner(r) + ":" + str(max(1, r.a)) + ":" + str(min(9, r.a))
func lam(r) = sum(map([1, 2, 3], k => k * r.b + max(0, k - 1)))
func deep(r) = str(r.c.x) + "/" + str(r.c.x * 2) + "/" + str(r.c.x * 3)
func whole(r) = count(keys(r)) + count(keys(r)) + count(keys(r))
func rec(r, n) = n <= 0 ? r.a * 10 + floor(r.a / 3) : rec(r, n - 1) + 0 * floor(n / 3)
func pick(r, f) = f ? str(r.a) + "-" + str(r.a * 2) : str(r.b) + "-" + str(r.b * 2)
func merged(r) = (r.flag ? r : ["b": -1, "a": -1]).b + 0 * floor(r.a / 5)
func stored(r) {
    let q = r
    return str(q.c.y) + "/" + str(q.c.y * 2) + "/" + str(q.c.y * 3)
}
func items(r) = map(r.list, v => v * 2 + max(0, v - 1))
"#;

const DIRECT: &str = r#"VStack {
    Text(inner(s)).id("inner")
    Text(outer(s)).id("outer")
    Text(str(lam(s))).id("lam")
    Text(deep(s)).id("deep")
    Text(str(whole(s))).id("whole")
    Text(str(rec(s, 3))).id("rec")
    Text(pick(s, other > 0)).id("pick")
    Text(str(merged(s))).id("merged")
    Text(stored(s)).id("stored")
    Text(str(items(s))).id("items")
}"#;

const ALIASED: &str = r#"VStack {
    let r = s
    let t = [...r, "a": r.a + 100]
    Text(inner(r)).id("inner")
    Text(outer(r)).id("outer")
    Text(str(lam(r))).id("lam")
    Text(deep(r)).id("deep")
    Text(str(whole(r))).id("whole")
    Text(str(rec(r, 3))).id("rec")
    Text(pick(r, other > 0)).id("pick")
    Text(str(merged(r))).id("merged")
    Text(stored(r)).id("stored")
    Text(str(items(r))).id("items")
    Text(inner(t)).id("spread")
    for k in range(4) key k {
        Text(str(k + r.b)).id("row:" + str(k))
        Text(str(k)).id("plain:" + str(k))
    }
    if r.flag {
        VStack {
            let c = r.c
            Text(str(c.x)).id("cx")
            Text(str(c.y)).id("cy")
        }
    }
}"#;

const LAZY: &str = r#"VStack {
    let r = s
    List {
        for k in range(30) key k {
            Text(str(k) + ":" + str(r.b)).id("b" + str(k))
            Text(inner(r) + "/" + str(k)).id("a" + str(k))
        }
    }
}"#;

fn document(body: &str) -> Vec<u8> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile(&format!("{FUNCTIONS}{body}"), &options).unwrap().document.encoded().unwrap()
}

#[derive(Clone, Copy)]
struct Record {
    a: i64,
    b: i64,
    x: i64,
    y: i64,
    list: &'static [i64],
    flag: bool,
    extra: bool,
}

const BASE: Record = Record { a: 1, b: 2, x: 1, y: 2, list: &[1, 2, 3], flag: true, extra: false };

impl Record {
    fn with_input<T>(self, run: impl FnOnce(Input<'_>) -> T) -> T {
        let nested = [("x", Input::Int(self.x)), ("y", Input::Int(self.y))];
        let list: Vec<_> = self.list.iter().copied().map(Input::Int).collect();
        let mut fields = vec![
            ("a", Input::Int(self.a)),
            ("b", Input::Int(self.b)),
            ("c", Input::Record(&nested)),
            ("list", Input::List(&list)),
            ("flag", Input::Bool(self.flag)),
        ];
        if self.extra {
            fields.push(("extra", Input::Int(1)));
        }
        run(Input::Record(&fields))
    }
}

fn open<'a>(doc: &'a [u8], s: Input<'_>, other: i64) -> Session<'a> {
    Session::open_restricted(doc, Trust::Untrusted, &[(S, s), (OTHER, Input::Int(other))], &[]).unwrap()
}

fn start(doc: &[u8]) -> Session<'_> {
    BASE.with_input(|s| open(doc, s, 0))
}

fn update<'a>(page: &mut Session<'a>, write: impl FnOnce(&mut Session<'a>)) -> u64 {
    let before = snapshot(page);
    let revision = page.revision();
    page.host_changes(None);
    let evaluations = page.evaluations();
    write(page);
    let after = snapshot(page);
    if revision == page.revision() {
        assert_eq!(before, after);
    } else if let Some((changed, _)) = page.host_changes(Some(revision)) {
        for (i, view) in after.iter().enumerate() {
            if before.get(i).map(|old| &old.properties) != Some(&view.properties) {
                assert!(changed.contains(&(i as u32)), "host missed the change at {i}");
            }
        }
    }
    page.evaluations() - evaluations
}

fn set(page: &mut Session<'_>, input: Input<'_>) -> u64 {
    update(page, |page| page.step(&[Event::Set(S, input)]).unwrap())
}

fn text<'a>(page: &'a Session<'_>, id: &str) -> Option<&'a str> {
    let values = page.values();
    page.instances().iter().find_map(|item| {
        let props = item.properties.slice(page.properties()).unwrap();
        let name = props.iter().find(|p| p.key == 48)?;
        if values.text(name.value).unwrap() != id {
            return None;
        }
        let Value::String(label) = props.iter().find(|p| p.key == 0).unwrap().value else { panic!("missing text") };
        Some(values.string(label).unwrap())
    })
}

#[derive(Debug, PartialEq)]
struct View {
    parent: Option<u32>,
    node: u32,
    properties: Vec<(u16, ChildValue)>,
    locals: Vec<ChildValue>,
}

fn snapshot(page: &Session<'_>) -> Vec<View> {
    let read = |value| ChildValue::read(page.values(), value).unwrap();
    page.instances()
        .iter()
        .enumerate()
        .map(|(i, item)| View {
            parent: item.parent,
            node: item.node.0,
            properties: item
                .properties
                .slice(page.properties())
                .unwrap()
                .iter()
                .map(|p| (p.key, read(p.value)))
                .collect(),
            locals: page.instance_locals(i as u32).unwrap().iter().copied().map(read).collect(),
        })
        .collect()
}

fn change(doc: &[u8], page: &mut Session<'_>, state: Input<'_>) -> u64 {
    let cost = set(page, state);
    assert_eq!(snapshot(page), snapshot(&open(doc, state, 0)));
    cost
}

#[test]
fn functions_depend_on_the_fields_they_read() {
    let doc = document(DIRECT);
    let mut page = start(&doc);
    let mut record = Record { b: 3, ..BASE };
    let mut edit = |r: Record| r.with_input(|s| change(&doc, &mut page, s));
    assert_eq!(edit(record), 5);
    record.x = 5;
    assert_eq!(edit(record), 4);
    record.a = 4;
    assert_eq!(edit(record), 7);
    record.list = &[4];
    assert_eq!(edit(record), 4);
    record.flag = false;
    assert_eq!(edit(record), 3);
    record.extra = true;
    assert_eq!(edit(record), 3);
    change(&doc, &mut page, Input::Record(&[("a", Input::Int(1))]));
    change(&doc, &mut page, Input::Int(3));
    BASE.with_input(|s| change(&doc, &mut page, s));
    assert_eq!(text(&page, "inner"), Some("2/0/3"));
}

#[test]
fn record_lets_track_changed_fields() {
    let doc = document(ALIASED);
    let mut page = start(&doc);
    let mut record = Record { b: 3, ..BASE };
    assert_eq!(record.with_input(|s| change(&doc, &mut page, s)), 5 + 2 + 4);
    record.y = 7;
    assert_eq!(record.with_input(|s| change(&doc, &mut page, s)), 4 + 2 + 1 + 1);
    assert_eq!(text(&page, "cy"), Some("7"));
    assert_eq!(text(&page, "cx"), Some("1"));
    record.a = 2;
    record.flag = false;
    record.with_input(|s| change(&doc, &mut page, s));
    assert_eq!(text(&page, "cy"), None);
    assert_eq!(text(&page, "spread"), Some("103/51/306"));
    record.y = 9;
    record.flag = true;
    record.with_input(|s| change(&doc, &mut page, s));
    change(&doc, &mut page, Input::Text("x"));
    Record { a: 5, ..BASE }.with_input(|s| change(&doc, &mut page, s));
}

#[test]
fn lazy_rows_follow_record_lets() {
    let doc = document(LAZY);
    let mut page = start(&doc);
    let list = page.instances().iter().find(|item| page.lazy_rows(item.identity).is_some()).unwrap();
    let id = list.identity;
    let node = list.node.0;
    let mut rows = Vec::new();
    let mut realize = |page: &mut Session<'_>, index| {
        rows.push(index);
        update(page, |page| page.project_changes(&[HostRows::sparse(node, rows.clone()).unwrap()]).unwrap());
        let built: Vec<_> = page.instances().iter().filter_map(|item| item.row_index).collect();
        assert_eq!(built, rows);
        let (_, range) = page.lazy_rows(id).unwrap();
        let mut visible: Vec<_> = range.collect();
        visible.extend_from_slice(page.retained_rows(id).unwrap());
        visible.sort_unstable();
        assert_eq!(visible, rows);
    };
    for i in 0..5 {
        realize(&mut page, i);
    }
    let record = Record { b: 7, ..BASE };
    assert_eq!(record.with_input(|s| set(&mut page, s)), 1 + 5);
    assert_eq!(text(&page, "b3"), Some("3:7"));
    assert_eq!(text(&page, "a3"), Some("2/0/3/3"));
    assert_eq!(Record { a: 4, ..record }.with_input(|s| set(&mut page, s)), 1 + 5);
    assert_eq!(text(&page, "a4"), Some("5/2/12/4"));
    assert_eq!(text(&page, "b4"), Some("4:7"));
    realize(&mut page, 9);
    assert_eq!(text(&page, "a9"), Some("5/2/12/9"));
}

#[test]
fn scattered_changes_match_a_fresh_runtime() {
    let mut seed = 0x9E3779B97F4A7C15_u64;
    let mut next = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) % n) as i64
    };
    for body in [DIRECT, ALIASED] {
        let doc = document(body);
        let mut page = start(&doc);
        let mut other = 0;
        for step in 0..60 {
            let mut record = Record {
                a: next(4),
                b: next(4),
                x: next(3),
                y: next(3),
                list: &[0, 1, 2][..next(4) as usize],
                flag: next(2) == 0,
                extra: next(5) == 0,
            };
            update(&mut page, |page| {
                if next(4) == 0 {
                    other = next(3);
                    page.step(&[Event::Set(OTHER, Input::Int(other))]).unwrap();
                }
                record.with_input(|s| page.step(&[Event::Set(S, s)]).unwrap());
                if next(3) == 0 {
                    record = Record { a: next(4), b: next(4), ..BASE };
                    record.with_input(|s| page.step(&[Event::Set(S, s)]).unwrap());
                }
            });
            let fresh = record.with_input(|s| open(&doc, s, other));
            for current in [S, OTHER] {
                let read = |rt: &Session<'_>| ChildValue::read(rt.values(), rt.state()[current.0 as usize]).unwrap();
                assert_eq!(read(&page), read(&fresh), "step {step}");
            }
            assert_eq!(snapshot(&page), snapshot(&fresh), "step {step}");
        }
    }
}
