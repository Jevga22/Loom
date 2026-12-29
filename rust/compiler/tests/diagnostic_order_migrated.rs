#![forbid(unsafe_code)]

use loom_compiler::{Record, Value, json, service};

const LABEL: &str = r#"component Label(text) { Text(text) }"#;

fn record(fields: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    Value::Record(Record::from_pairs(fields.into_iter().map(|(key, value)| (key.into(), value))))
}

fn encode(value: &Value) -> Vec<u8> {
    json::encode(value).unwrap().into_bytes()
}

fn diagnostic(source: &str, module: Option<&str>) -> Record {
    let input = encode(&record([
        ("operation", "compile".into()),
        ("trust", "app".into()),
        ("source", source.into()),
        ("modules", module.is_some().into()),
        ("lints", false.into()),
        ("checks", false.into()),
        ("prune", false.into()),
        ("resources", false.into()),
    ]));
    let bytes = service::request(&input, &|kind, question| {
        assert_eq!(kind, 1);
        let request = json::read(&question, 8, 2, true).unwrap();
        let path = request.as_record().unwrap().get("path").unwrap().as_str().unwrap();
        let text = module.expect("unexpected module request");
        Some(encode(&record([("id", path.into()), ("text", text.into())])))
    }).unwrap();
    let newline = bytes.iter().position(|&byte| byte == b'\n').unwrap();
    assert!(bytes[newline + 1..].is_empty(), "{source}");
    let header = json::read(&bytes[..newline], 1 << 20, 16, true).unwrap();
    header.as_record().unwrap().get("failure").unwrap().as_record().unwrap().clone()
}

fn description(diagnostic: &Record) -> String {
    format!(
        "{}:{}: {}",
        diagnostic.get("line").unwrap().as_int().unwrap(),
        diagnostic.get("column").unwrap().as_int().unwrap(),
        diagnostic.get("message").unwrap().as_str().unwrap(),
    )
}

#[test]
fn a_state_declared_twice_is_reported_at_the_second_with_imports_too() {
    for header in [r#"import "./shared.loom""#, "import time"] {
        let source = format!("{header}\nstate query = \"\"\nstate query = \"a\"\nText(query)");
        let error = diagnostic(&source, Some(LABEL));
        assert_eq!(description(&error), "3:7: duplicate state query", "{header}");
    }
}

#[test]
fn a_duplicate_in_a_module_is_reported_in_its_file() {
    let module = format!("{LABEL}\nlet inset = 4\nlet inset = 8");
    let error = diagnostic("import \"./shared.loom\"\nLabel(\"a\")", Some(&module));
    assert_eq!(description(&error), "3:5: duplicate declaration inset");
    assert_eq!(error.get("file").unwrap().as_str(), Some("./shared.loom"));
}

#[test]
fn validation_order_and_call_sites_for_conflicting_properties() {
    let cases = [
        (r#"TextField("field").secretText("x").onTap { emit("tap", x) }"#, "the .onTap of a textField gets no pointer position"),
        (r#"Rect().secretText("x").secretField("y")"#, ".secretField belongs on a TextField or a CodeField"),
        (r#"TextField("field", text: $t).secretField("x")"#, ".secretField keeps the text out of state"),
        (r#"Text("").secretText("x").markdown().selectable()"#, ".secretText draws the host's plain text: leave out .selectable"),
        (r#"Rect().scrollerInsets(top: 8).contentInsets(top: 4)"#, ".contentInsets belongs on a vertical ScrollView"),
        (r#"Label().scrollerInsets(top: 3).secretText("s")"#, ".secretText draws the host's plain text: leave out .markdown"),
        (r#"Label().scrollerInsets(top: 1)"#, ".scrollerInsets belongs on a vertical ScrollView"),
    ];
    for (view, message) in cases {
        let source = format!("state t = \"\"\ncomponent Label() {{ Text(\"test\").markdown() }}\nVStack {{\n    {view}\n}}");
        let error = diagnostic(&source, None);
        assert_eq!(error.get("line").unwrap().as_int(), Some(4), "{view}");
        assert_eq!(error.get("column").unwrap().as_int(), Some(5), "{view}");
        assert!(error.get("message").unwrap().as_str().unwrap().starts_with(message), "{view}: {}", description(&error));
    }
}
