#![forbid(unsafe_code)]

use loom_compiler::{Options, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{Trust, Value},
    session::{Event, Input, Session},
};

#[test]
fn one_pattern_returns_different_capture_groups() {
    let source = r#"state output = nil
on lookup(input, pattern, group) { output = regexFindAll(input, pattern, 64, group) }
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
    let mut page = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let mut lookup = |input: &str, pattern: &str, group: i64, expected: &[&str]| {
        let args = [Input::Text(input), Input::Text(pattern), Input::Int(group)];
        page.step(&[Event::Handler("lookup", &args)]).unwrap();
        let Value::List(range) = page.state()[0] else {
            panic!("group {group}")
        };
        let values = page.values();
        let found: Vec<_> = values
            .list(range)
            .unwrap()
            .iter()
            .map(|&v| values.text(v).unwrap())
            .collect();
        assert_eq!(found, expected, "{pattern} group {group}");
    };
    let shipment = r"([A-Z]+)-(\d+) (\d+)/(\d+) (\d+)x(\d+) (\w+) (\w+)";
    let shipments = "PK-2050 8/14 5x3 sent WH1\nPK-2102 4/6 3x2 sent WH3";
    lookup(shipments, shipment, 8, &["WH1", "WH3"]);
    lookup(shipments, shipment, 0, &shipments.lines().collect::<Vec<_>>());
    lookup(shipments, shipment, 2, &["2050", "2102"]);
    lookup(shipments, shipment, 8, &["WH1", "WH3"]);
    lookup("café=é", "(café)=(é)", 2, &["é"]);
    lookup("A B", "(A)(Z)?|(B)", 2, &[]);
    lookup("A B", "(A)(Z)?|(B)", 3, &["B"]);
    lookup("ababa", "((ab)+)(a)", 2, &["ab"]);
}
