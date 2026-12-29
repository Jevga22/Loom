#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, compile, libraries::Libraries};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    model::{Trust as RuntimeTrust, Value},
    session::{Event, Input, Session},
    values::COLLECTION_LIMIT,
};

fn split(text: &str, delimiter: &str) -> Option<Vec<String>> {
    let source = r#"state output = []
on run(body, delimiter) { output = split(body, delimiter) }
Text("x")"#;
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        libraries: &libraries,
        prelude: None,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let document = compile(source, &options).unwrap().document;
    let bytes = document.encoded().unwrap();
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), RuntimeTrust::App).unwrap();
    assert!(session.has_handler("run"));
    session.step(&[Event::Handler("run", &[Input::Text(text), Input::Text(delimiter)])]).unwrap();
    assert_eq!(session.state().len(), 1);
    match session.state()[0] {
        Value::Null => None,
        Value::List(range) => Some(session.values().list(range).unwrap().iter()
            .map(|&value| match value {
                Value::String(id) => session.values().string(id).unwrap().to_owned(),
                other => panic!("expected a string: {other:?}"),
            }).collect()),
        other => panic!("expected a list or null: {other:?}"),
    }
}

#[test]
fn crlf_separators_preserve_empty_fields_and_bare_line_endings() {
    for (text, delimiter, expected) in [
        ("", "\r\n", vec![""]),
        ("\r\n", "\r\n", vec!["", ""]),
        ("\r\n\r\n", "\r\n", vec!["", "", ""]),
        ("\r\na\nb\r\r\nc\r\n", "\r\n", vec!["", "a\nb\r", "c", ""]),
        ("a\nb\rc", "\r\n", vec!["a\nb\rc"]),
        ("a\r\nb\n", "\n", vec!["a\r", "b", ""]),
        ("a, b, ", ", ", vec!["a", "b", ""]),
    ] {
        assert_eq!(split(text, delimiter).unwrap(), expected);
    }
}

#[test]
fn crlf_split_keeps_exact_utf8() {
    let actual = split("cafe\u{301}\r\nCafé\r\n昭和 🗺️\r\n", "\r\n").unwrap();
    let expected = ["cafe\u{301}", "Café", "昭和 🗺️", ""];
    assert_eq!(actual.iter().map(|text| text.as_bytes()).collect::<Vec<_>>(), expected.map(str::as_bytes));
}

#[test]
fn single_byte_separator_counts_empty_fields_towards_the_limit() {
    assert_eq!(COLLECTION_LIMIT, 100_000);
    let admitted = " ".repeat(COLLECTION_LIMIT - 1);
    assert_eq!(split(&admitted, " ").unwrap().len(), COLLECTION_LIMIT);
    assert_eq!(split(&(admitted + " "), " "), None);
}
