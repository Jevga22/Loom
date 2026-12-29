#![forbid(unsafe_code)]

use loom_compiler::{Options, Trust, Value, compile, json, libraries::{Libraries, Library}};

fn compiled_json(text: &str) -> Value {
    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let quoted = text.replace('\\', "\\\\").replace('"', "\\\"");
    let source = format!("state n = jsonParse(\"{quoted}\")\nText(str(n))\n");
    compile(&source, &options).unwrap().document.state[0].initial.clone()
}

#[test]
fn canonical_duplicate_keys_keep_the_first_value_and_spelling() {
    for (text, first, equivalent) in [
        (r#"{"é":1,"e\u0301":2}"#, "é", "e\u{301}"),
        (r#"{"e\u0301":1,"é":2}"#, "e\u{301}", "é"),
        (r#"{"K":1,"K":2}"#, "K", "K"),
        (r#"{"K":1,"K":2}"#, "K", "K"),
        (r#"{"A\u030A":1,"Å":2}"#, "A\u{30a}", "Å"),
    ] {
        for value in [json::parse(text).unwrap(), compiled_json(text)] {
            let record = value.as_record().unwrap();
            assert_eq!(record.len(), 1, "{text}");
            assert_eq!(record.get(equivalent), Some(&Value::Int(1)), "{text}");
            let (key, value) = record.iter().next().unwrap();
            assert_eq!(key.as_ref(), first, "{text}");
            assert_eq!(value, &Value::Int(1), "{text}");
        }
    }
}

#[test]
fn strict_metadata_rejects_canonical_duplicate_keys() {
    for text in [r#"{"é":1,"e\u0301":2}"#, r#"{"K":1,"K":2}"#, r#"{"outer":{"Å":1,"A\u030A":2}}"#] {
        assert_eq!(json::read(text.as_bytes(), 32, 8, true), None, "{text}");
    }
    let valid = br#"{"name":"example","summary":"","functions":[],"metadata":{"a":1,"b":2}}"#;
    assert!(Library::from_manifest(valid).is_ok());
    let duplicate = r#"{"name":"example","summary":"","functions":[],"metadata":{"é":1,"e\u0301":2}}"#;
    assert!(Library::from_manifest(duplicate.as_bytes()).is_err());
}

#[test]
fn ordinary_json_and_distinct_nested_keys_are_unchanged() {
    let text = r#"{"same":1,"same":2,"left":{"é":3},"right":{"e\u0301":4},"é":5,"e":6}"#;
    for value in [json::parse(text).unwrap(), compiled_json(text)] {
        let record = value.as_record().unwrap();
        assert_eq!(record.get("same"), Some(&Value::Int(1)));
        assert_eq!(record.get("é"), Some(&Value::Int(5)));
        assert_eq!(record.get("e"), Some(&Value::Int(6)));
        for (key, expected) in [("left", 3), ("right", 4)] {
            assert_eq!(record.get(key).unwrap().as_record().unwrap().get("é"), Some(&Value::Int(expected)));
        }
    }
    assert!(json::read(r#"{"left":{"é":1},"right":{"e\u0301":2}}"#.as_bytes(), 32, 8, true).is_some());
    assert!(json::read(br#"{"same":1,"same":2}"#, 32, 8, true).is_none());
}
