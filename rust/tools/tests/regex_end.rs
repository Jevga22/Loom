#![forbid(unsafe_code)]

use loom_compiler::{Options, compile, libraries::Libraries};
use loom_runtime::{
    model::{SlotId, Trust, Value},
    session::{Event, Input, Session},
};

#[test]
fn a_capture_can_start_at_the_end_of_input() {
    let source = r#"state input = "receipt 🧾"
state found = false
state extracted = nil
state all = []
state captured = []
state word = []
state atStart = []
on run {
    found = regexMatches(input, "$")
    extracted = regexExtract(input, "$")
    all = regexFindAll(input, "$")
    captured = regexFindAll(input, "($)", 32, 1)
    word = regexFindAll(input, "receipt")
    atStart = regexFindAll(input, "^$")
}
Text("")"#;
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let bytes = compile(source, &options).unwrap().document.encoded().unwrap();
    let mut page = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    let run = Event::Handler("run", &[]);
    page.step(&[run]).unwrap();
    let list = |page: &Session<'_>, slot: usize| {
        let Value::List(range) = page.state()[slot] else {
            panic!("slot {slot}")
        };
        let values = page.values();
        values
            .list(range)
            .unwrap()
            .iter()
            .map(|&v| values.text(v).unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(page.state()[1], Value::Bool(true));
    assert_eq!(page.values().text(page.state()[2]).unwrap(), "");
    assert_eq!(list(&page, 3), [""]);
    assert_eq!(list(&page, 4), [""]);
    assert_eq!(list(&page, 5), ["receipt"]);
    assert!(list(&page, 6).is_empty());

    page.step(&[Event::Set(SlotId(0), Input::Text(""))]).unwrap();
    page.step(&[Event::Handler("run", &[])]).unwrap();
    assert_eq!(list(&page, 3), [""]);
    assert_eq!(list(&page, 6), [""]);
}
