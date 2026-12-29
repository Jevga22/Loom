#![forbid(unsafe_code)]

use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    controls::child_document::ChildValue as Output,
    document::decode,
    model::Trust,
    session::{
        Event,
        Input::{self, Bool, Double, Int, List, Record, Text},
        Session,
    },
};

const LARGE: i64 = 1 << 53;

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

fn app(bytes: &[u8]) -> Session<'_> {
    Session::open(decode(bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap()
}

fn handle(page: &mut Session<'_>, name: &str, args: &[Input<'_>]) -> Output {
    let doc = page.document();
    let handler = doc.handlers.iter().find(|h| doc.constants.string(h.name) == Some(name)).unwrap();
    page.step(&[Event::ActionFor(handler.action, args, "")]).unwrap();
    Output::read(page.values(), page.state()[0]).unwrap()
}

#[test]
fn merged_numeric_lists_keep_the_first_exact_value() {
    let bytes = document(
        r#"state items = []
on merge(left, right) { items = unique(left + right) }
Text("")"#,
    );
    let mut page = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    let left = [Double(3.), Int(0), Text("3"), Bool(true), Int(LARGE + 1), Int(i64::MAX)];
    let right = [Int(3), Double(-0.), Double(3.5), Double(LARGE as f64), Double(i64::MAX as f64), Int(i64::MAX)];
    assert_eq!(
        handle(&mut page, "merge", &[List(&left), List(&right)]),
        Output::List(vec![
            Output::Double(3.),
            Output::Int(0),
            Output::String("3".into()),
            Output::Bool(true),
            Output::Int(LARGE + 1),
            Output::Int(i64::MAX),
            Output::Double(3.5),
            Output::Double(LARGE as f64),
            Output::Double(i64::MAX as f64),
        ])
    );
}

#[test]
fn integer_first_and_double_first_retain_their_representations() {
    let bytes = document(
        r#"state items = []
on run(values) { items = unique(values) }
Text("")"#,
    );
    let mut page = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    assert_eq!(handle(&mut page, "run", &[List(&[Int(1), Double(1.)])]), Output::List(vec![Output::Int(1)]));
    assert_eq!(handle(&mut page, "run", &[List(&[Double(1.), Int(1)])]), Output::List(vec![Output::Double(1.)]));
    assert_eq!(handle(&mut page, "run", &[List(&[])]), Output::List(vec![]));
}

#[test]
fn ordering_and_selection_of_large_identifiers() {
    let bytes = document(
        r#"state output = nil
on run(ids, rows) {
    output = [sort(ids), sortBy(rows, r => r.id), minBy(rows, r => r.id), maxBy(rows, r => r.id)]
}
Text("")"#,
    );
    let mut page = app(&bytes);
    let ids = [Int(i64::MAX), Int(i64::MAX - 1), Int(LARGE + 1), Int(LARGE), Double(9_007_199_254_740_991.)];
    let lo = [("id", Int(LARGE)), ("name", Text("earlier"))];
    let hi = [("id", Int(LARGE + 1)), ("name", Text("later"))];
    let row = |id, name: &str| {
        Output::Record(vec![("id".into(), Output::Int(id)), ("name".into(), Output::String(name.into()))])
    };
    let earlier = row(LARGE, "earlier");
    let later = row(LARGE + 1, "later");
    assert_eq!(
        handle(&mut page, "run", &[List(&ids), List(&[Record(&hi), Record(&lo)])]),
        Output::List(vec![
            Output::List(vec![
                Output::Double(9_007_199_254_740_991.),
                Output::Int(LARGE),
                Output::Int(LARGE + 1),
                Output::Int(i64::MAX - 1),
                Output::Int(i64::MAX),
            ]),
            Output::List(vec![earlier.clone(), later.clone()]),
            earlier,
            later,
        ])
    );
}

#[test]
fn runtime_keeps_mixed_numeric_ordering() {
    let bytes = document(
        r#"state output = nil
on run(low, high) {
    output = [low < high, low <= high, low > high, low >= high, low == high, low != high,
              min(high, low), max(low, high)]
}
Text("")"#,
    );
    let mut page = app(&bytes);
    let pairs = [
        (Int(LARGE), Int(LARGE + 1)),
        (Double(LARGE as f64), Int(LARGE + 1)),
        (Int(-LARGE - 1), Double(-LARGE as f64)),
        (Int(i64::MAX), Double(i64::MAX as f64)),
        (Int(i64::MIN), Int(i64::MIN + 1)),
        (Int(-2), Double(-1.5)),
        (Double(1.5), Int(2)),
    ];
    let number = |value| match value {
        Int(i) => Output::Int(i),
        Double(d) => Output::Double(d),
        _ => unreachable!(),
    };
    for (low, high) in pairs {
        assert_eq!(
            handle(&mut page, "run", &[low, high]),
            Output::List(vec![
                Output::Bool(true),
                Output::Bool(true),
                Output::Bool(false),
                Output::Bool(false),
                Output::Bool(false),
                Output::Bool(true),
                number(low),
                number(high),
            ])
        );
    }
}

#[test]
fn warmed_runtime_keeps_integer_comparisons_exact() {
    let bytes = document(
        r#"state output = nil
on run(low, high) {
    output = low < high && high > low && !(low >= high) && !(high <= low)
}
Text("")"#,
    );
    let mut page = app(&bytes);
    for low in (0..320).chain([i64::MIN, -LARGE - 1, LARGE, i64::MAX - 1]) {
        assert_eq!(handle(&mut page, "run", &[Int(low), Int(low + 1)]), Output::Bool(true), "pair starting at {low}");
    }
}
