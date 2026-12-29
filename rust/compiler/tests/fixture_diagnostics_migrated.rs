#![forbid(unsafe_code)]

use loom_compiler::{Value, json, service};

fn request(input: &str, host: &dyn Fn(u32, Vec<u8>) -> Option<Vec<u8>>) -> Value {
    let bytes = service::request(input.as_bytes(), host).unwrap();
    let line = bytes.iter().position(|&b| b == b'\n').unwrap();
    assert!(bytes[line + 1..].is_empty());
    json::read(&bytes[..line], 1 << 20, 16, true).unwrap()
}

fn diagnostic(result: &Value, message: &str, line: i64, column: Option<i64>) {
    let failure = result.as_record().unwrap().get("failure").unwrap().as_record().unwrap();
    assert_eq!(failure.get("message").and_then(Value::as_str), Some(message));
    assert_eq!(failure.get("line").and_then(Value::as_int), Some(line));
    if let Some(column) = column {
        assert_eq!(failure.get("column").and_then(Value::as_int), Some(column));
    }
}

#[test]
fn mock_constant_reports_identifier_name_and_location() {
    let source = r#""source":"scenario \"default\" {\n    state(text: \"\", status: \"idle\")\n}\nscenario \"night\" {\n    theme(dark)\n}","keyword":"scenario""#;
    let no_host = |_, _| panic!("constant uses no host function");
    let parsed = request(&format!(r#"{{"operation":"fixtures",{source}}}"#), &no_host);
    let blocks = parsed.as_record().unwrap().get("blocks").unwrap().as_list().unwrap();
    assert_eq!(blocks.len(), 2);
    diagnostic(&request(&format!(r#"{{"operation":"constant",{source},"block":1,"step":0,"arg":0}}"#), &no_host), "expected a constant, got dark", 5, Some(11));
    let binding = r#"{"operation":"constant","source":"scenario \"b\" { state(rows: items) }","keyword":"scenario","block":0,"step":0,"arg":0}"#;
    diagnostic(&request(binding, &no_host), "expected a constant, got items", 1, Some(28));
}

#[test]
fn fixture_expression_checks_builtin_arity() {
    let host = |kind, question: Vec<u8>| {
        assert_eq!(kind, 3);
        assert_eq!(question, br#"["state","title"]"#);
        Some(br#""Draft""#.to_vec())
    };
    for (source, message) in [(r#"contains(state(\"title\"))"#, "contains takes two arguments"), ("round(1.25, 1)", "round takes one argument")] {
        let parse = format!(r#"{{"operation":"expression","source":"{source}"}}"#);
        assert!(request(&parse, &host).as_record().unwrap().get("text").is_some());
        let eval = format!(r#"{{"operation":"evaluate","source":"{source}","functions":[]}}"#);
        diagnostic(&request(&eval, &host), message, 1, None);
    }
}
