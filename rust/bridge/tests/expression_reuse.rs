#![forbid(unsafe_code)]

use loom_compiler::{Compiled, NodeKind, Options, PropKey, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{SlotId, Trust},
    session::{Event, Input, Session},
};

fn compile_with_map(source: &str) -> Compiled {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    loom_compiler::compile_with_source_map(source, &options, None, false)
        .unwrap()
        .0
}

fn labels(page: &Session<'_>) -> Vec<String> {
    page.instances()
        .iter()
        .filter(|item| item.kind == NodeKind::Text as u8)
        .map(|item| {
            let props = item.properties.slice(page.properties()).unwrap();
            let text = props
                .iter()
                .find(|p| p.key == PropKey::Text as u16)
                .unwrap();
            page.values().text(text.value).unwrap()
        })
        .collect()
}

#[test]
fn repeated_maps_over_the_fold_budget_keep_their_lambda() {
    let compiled = compile_with_map(
        r#"VStack {
    Text("\(count(map(range(20000), i => ["id": i])))")
    Text("\(count(map(range(20000), i => ["id": i])))")
    Text("After")
}"#,
    );
    assert_eq!(compiled.document.exprs.len(), 1);
    assert!(compiled.symbols.unwrap().expressions[&0].is_lambda);
    let bytes = compiled.document.encoded().unwrap();
    let page = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    assert_eq!(labels(&page), ["20000", "20000", "After"]);
}

#[test]
fn branch_locals_shadow_the_outer_label_without_rebinding_it() {
    let compiled = compile_with_map(
        r#"state name = "First"
state visible = true
state rows = [["score": 2], ["score": 5]]
VStack {
    let label = name + "!"
    let scores = map(rows, row => row.score)
    let countAbove = count(scores, score => score > 2)
    let show = visible && countAbove > 0
    if show {
        let label = label + "?"
        Text(label)
        if any(scores, score => score > 4) { Text("High") }
    } else {
        Text("Off")
    }
    if true { Text(label) }
    if false { Text("Never") }
}"#,
    );
    let bytes = compiled.document.encoded().unwrap();
    let (name, visible, rows) = (SlotId(0), SlotId(1), SlotId(2));
    let mut page = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    assert_eq!(labels(&page), ["First!?", "High", "First!"]);
    page.step(&[Event::Set(name, Input::Text("Next"))]).unwrap();
    let row = Input::Record(&[("score", Input::Int(3))]);
    page.step(&[Event::Set(rows, Input::List(&[row]))]).unwrap();
    assert_eq!(labels(&page), ["Next!?", "Next!"]);
    page.step(&[Event::Set(visible, Input::Bool(false))])
        .unwrap();
    assert_eq!(labels(&page), ["Off", "Next!"]);
}

#[test]
fn matching_in_a_local_and_a_condition_keeps_helper_and_symbol_indices() {
    let compiled = compile_with_map(
        r#"enum Result { empty, ok(int) }
state value: Result = Result.ok(3)
VStack {
    let score = match(value, Result.ok, n => n, 0)
    if match(value, Result.ok, n => n > 0, false) {
        Text(score)
    }
}"#,
    );
    assert_eq!(compiled.document.exprs.len(), 8);
    let symbols = compiled.symbols.unwrap();
    assert_eq!(
        symbols.expressions.keys().copied().collect::<Vec<_>>(),
        [0, 1, 4, 5, 6]
    );
    let bytes = compiled.document.encoded().unwrap();
    let page = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    assert_eq!(labels(&page), ["3"]);
}
