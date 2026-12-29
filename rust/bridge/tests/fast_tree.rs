#![forbid(unsafe_code)]

use loom_compiler::{Options, PropKey, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    layout::tree::Kind,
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

fn labels<'a>(page: &'a Session<'_>) -> Vec<&'a str> {
    let values = page.values();
    page.instances()
        .iter()
        .filter(|node| node.kind == Kind::Text as u8)
        .map(|node| {
            let properties = node.properties.slice(page.properties()).unwrap();
            let label = properties.iter().find(|p| p.key == PropKey::Text as u16).unwrap();
            let Value::String(id) = label.value else { panic!("expected text") };
            values.string(id).unwrap()
        })
        .collect()
}

#[test]
fn runtime_keeps_results_after_warmup() {
    let bytes = document(
        r#"state phase = 0
VStack(spacing: 2) {
    for i in range(400) {
        Text("\((phase + i) % 3 == 0 ? "on" : "off") \(i)")
    }
}"#,
    );
    let mut page = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    for phase in 1..=12 {
        let value = Input::Int(phase);
        page.step(&[Event::Set(SlotId(0), value)]).unwrap();
        let fresh = Session::open_restricted(&bytes, Trust::Untrusted, &[(SlotId(0), value)], &[]).unwrap();
        let actual = labels(&page);
        assert_eq!(actual.len(), 400, "phase {phase}");
        assert_eq!(actual, labels(&fresh), "phase {phase}");
    }
}

#[test]
fn app_expressions_keep_their_step_budget_after_warmup() {
    let bytes = document(
        r#"state kind = "none"
on scan(text) {
    kind = regexMatches(text, "[0-9]+ (USD|EUR|GBP)$") ? "price" : regexMatches(text, "[a-z]+@[a-z]+[.]com$") ? "mail" : "text"
}
VStack { Text(kind) }"#,
    );
    let mut page = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let message = "Lorem ipsum dolor sit amet. ".repeat(90) + "write to someone@example.com";
    for round in 0..400 {
        for (input, expected) in [(message.as_str(), "mail"), ("12 USD", "price")] {
            page.step(&[Event::Handler("scan", &[Input::Text(input)])]).unwrap();
            let Value::String(id) = page.state()[0] else { panic!("expected kind at round {round}") };
            assert_eq!(page.values().string(id).unwrap(), expected, "round {round}");
        }
    }
}
