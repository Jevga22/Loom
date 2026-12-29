#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    model::{SlotId, Trust, Value},
    session::{Event, Input, Session},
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

fn handle(page: &mut Session<'_>, name: &str, arguments: &[Input<'_>]) {
    let doc = page.document();
    let handler = doc.handlers.iter().find(|h| doc.constants.string(h.name) == Some(name)).unwrap();
    page.step(&[Event::ActionFor(handler.action, arguments, "")]).unwrap();
}

fn state(page: &Session<'_>, slot: usize) -> String {
    page.values().text(page.state()[slot]).unwrap()
}

#[test]
fn field_reads_in_documents_follow_host_records_in_any_field_order() {
    let bytes = document(
        r#"state items = [["id": 1, "name": "a", "n": 2], ["name": "b", "id": 2, "n": 3, "extra": true]]
state total = 0
on calc() { total = sum(items, "n") * 100 + items[1].n * 10 + count(filter(items, it => it.extra ?? false)) }
VStack {
    for it in items key it.id { Text("\(it.name) \(it.n * 2) \(it.extra ?? false)") }
    Text("\(total) \(count(items[0])) \(keys(items[1]))")
}"#,
    );
    let mut page = open(&bytes);
    handle(&mut page, "calc", &[]);
    assert_eq!(state(&page, 1), "531");
    let x = [("name", Input::Text("x")), ("id", Input::Int(7)), ("n", Input::Int(1))];
    let y = [("name", Input::Text("y")), ("id", Input::Int(8)), ("n", Input::Int(4))];
    let rows = [Input::Record(&x), Input::Record(&y)];
    page.step(&[Event::Set(SlotId(0), Input::List(&rows))]).unwrap();
    handle(&mut page, "calc", &[]);
    assert_eq!(state(&page, 1), "540");
}

#[test]
fn record_literals_and_field_writes_keep_their_values() {
    let bytes = document(
        r#"state rows = [["id": 1, "on": false]]
state last = ["k": 0]
Text("\(last)")
on flip(i) { rows[i].on = true; last = ["k": rows[i].id, "j": i]; last["z"] = 3 }"#,
    );
    let mut page = open(&bytes);
    handle(&mut page, "flip", &[Input::Int(0)]);
    let values = page.values();
    let Value::Record(last) = page.state()[1] else { panic!("expected a record") };
    assert_eq!(values.record(last).unwrap().1, [Value::Int(0), Value::Int(1), Value::Int(3)]);
    let Value::List(rows) = page.state()[0] else { panic!("expected a list") };
    let [Value::Record(row)] = values.list(rows).unwrap() else { panic!("expected one record") };
    assert_eq!(values.record(*row).unwrap().1, [Value::Int(1), Value::Bool(true)]);
    assert_eq!(state(&page, 1), "{j: 0, k: 1, z: 3}");
    assert_eq!(state(&page, 0), "[{id: 1, on: true}]");
}
