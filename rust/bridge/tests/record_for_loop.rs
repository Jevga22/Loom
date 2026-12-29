#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    layout::tree::Kind,
    model::{Trust, Value},
    session::{Event, HostRows, Session},
};

fn document(source: &str) -> Vec<u8> {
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

fn open(bytes: &[u8]) -> Session<'_> {
    Session::open_restricted(bytes, Trust::Untrusted, &[], &[]).unwrap()
}

fn handle(page: &mut Session<'_>, name: &str) {
    let doc = page.document();
    let handler = doc.handlers.iter().find(|h| doc.constants.string(h.name) == Some(name)).unwrap();
    page.step(&[Event::ActionFor(handler.action, &[], "")]).unwrap();
}

fn texts<'a>(page: &'a Session<'_>) -> Vec<&'a str> {
    let values = page.values();
    page.instances()
        .iter()
        .filter(|i| i.kind == Kind::Text as u8)
        .map(|item| {
            let properties = item.properties.slice(page.properties()).unwrap();
            let Value::String(id) = properties.iter().find(|p| p.key == 0).unwrap().value else {
                panic!("expected text");
            };
            values.string(id).unwrap()
        })
        .collect()
}

#[test]
fn view_loop_shows_grouped_entries_in_key_order() {
    let bytes = document(
        r#"state groups = groupBy([["s": "b"], ["s": "a"]], item => item.s)
VStack { for group in groups { Text(group.key) } }"#,
    );
    assert_eq!(texts(&open(&bytes)), ["a", "b"]);
}

#[test]
fn action_loop_reads_entries_in_key_order() {
    let bytes = document(
        r#"state counts = ["b": 1, "a": 2]
state out = ""
on run { for entry in counts { out += "\(entry.key)=\(entry.value);" } }
Text(out)"#,
    );
    let mut page = open(&bytes);
    handle(&mut page, "run");
    let Value::String(id) = page.state()[1] else { panic!("expected a string") };
    assert_eq!(page.values().string(id).unwrap(), "a=2;b=1;");
}

#[test]
fn view_loop_follows_a_typed_dictionary_change() {
    let bytes = document(
        r#"state counts: [string: int] = ["b": 1]
on add { counts["a"] = 2 }
VStack { for entry in counts key entry.key { Text(entry.key) } }"#,
    );
    let mut page = open(&bytes);
    assert_eq!(texts(&page), ["b"]);
    handle(&mut page, "add");
    assert_eq!(texts(&page), ["a", "b"]);
    let counts = page.state()[0];
    assert_eq!(page.values().lookup(counts, "a").unwrap(), Value::Int(2));
    assert_eq!(page.values().lookup(counts, "b").unwrap(), Value::Int(1));
}

#[test]
fn lazy_list_builds_a_row_for_each_entry() {
    let bytes = document(
        r#"state counts = ["b": 1, "a": 2]
on add { counts.c = 3 }
ScrollView { List { for entry, i in counts { Text("\(i) \(entry.key) \(entry.value)") } } }"#,
    );
    let mut page = open(&bytes);
    let list = page.instances().iter().find(|item| page.lazy_rows(item.identity).is_some()).unwrap();
    let id = list.identity;
    let node = list.node.0;
    assert_eq!(page.lazy_rows(id).unwrap().0, 2);
    let realize = |page: &mut Session<'_>, rows: &[u32]| {
        page.project_changes(&[HostRows::sparse(node, rows.to_vec()).unwrap()]).unwrap();
        let items = page.instances();
        let indices: Vec<_> = items
            .iter()
            .filter(|item| item.kind == Kind::Text as u8)
            .map(|item| {
                let mut owner = item;
                while owner.row_index.is_none() {
                    owner = &items[owner.parent.expect("text outside a row") as usize];
                }
                assert_eq!(items[owner.parent.unwrap() as usize].identity, id);
                owner.row_index.unwrap()
            })
            .collect();
        assert_eq!(indices, rows);
    };
    realize(&mut page, &[0]);
    assert_eq!(texts(&page), ["0 a 2"]);
    realize(&mut page, &[0, 1]);
    assert_eq!(texts(&page), ["0 a 2", "1 b 1"]);
    handle(&mut page, "add");
    assert_eq!(page.lazy_rows(id).unwrap().0, 3);
    realize(&mut page, &[0, 1, 2]);
    assert_eq!(texts(&page), ["0 a 2", "1 b 1", "2 c 3"]);
}

#[test]
fn action_loop_returns_on_the_first_iteration_of_a_long_range() {
    let bytes = document(
        r#"state out = 0
on run {
    let filter = x => x
    let keys = x => x
    for i in range(100000) {
        out = i + 1
        return
    }
}
Text("\(out)")"#,
    );
    let mut page = open(&bytes);
    handle(&mut page, "run");
    assert_eq!(page.state()[0], Value::Int(1));
}
