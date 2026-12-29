#![forbid(unsafe_code)]

use loom_compiler::{CompileError, Compiled, Options, Trust, compile, libraries::Libraries};

fn compiled(source: &str) -> Result<Compiled, CompileError> {
    let libraries = Libraries::standard();
    compile(
        source,
        &Options {
            trust: Trust::App,
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: true,
            pixels: false,
        },
    )
}

fn diagnostic(source: &str) -> CompileError {
    compiled(source).err().unwrap_or_else(|| panic!("expected compile diagnostic: {source}"))
}

#[test]
fn duplicate_assets_and_shaders_report_the_declaration() {
    for declaration in ["voxels a(1)", "pixels a(1)", "shader a \"\"\"\nx\n\"\"\""] {
        let source = format!("{declaration}\n{declaration}\nText(\"x\")");
        let failure = diagnostic(&source);
        assert_eq!(failure.line as usize, declaration.lines().count() + 1, "{declaration}: {failure}");
        assert_eq!(failure.column, 8, "{declaration}");
    }
}

#[test]
fn action_function_syntax_error_reports_its_own_location() {
    let source = r#"state n = 0
state items = [["id": 1, "n": 1]]
func bump() {
    n += 1
    if n > 3 { n = 0 }
    items[0].n == 1
}
Button("x") { bump() }"#;
    let failure = diagnostic(source);
    assert_eq!((failure.line, failure.column), (6, 16));
}

#[test]
fn nested_action_function_syntax_error_reports_its_own_line() {
    let source = r#"state n = 0
func bump(k) {
    if k > 0 {
        for i in range(k) {
            n = n + (i *
        }
    }
}
Button("x") { bump(2) }"#;
    assert_eq!(diagnostic(source).line, 6);
}

#[test]
fn pure_and_expression_function_errors_point_inside_body() {
    assert_eq!(diagnostic("func f(x) {\n    let a = x + 1\n    return a +\n}\nText(\"\\(f(1))\")").line, 4);
    assert_eq!(diagnostic("func f(x) { x + }\nText(\"\\(f(1))\")").column, 17);
    assert_eq!(
        diagnostic("state n = 0\nfunc f() {\n    let a = 1\n    n = a\n    n = (\n}\nButton(\"x\") { f() }").line,
        6
    );
    assert!(compiled("func f(x) { x + 1 }\nfunc g(x) {\n    let y = x * 2\n    return y\n}\nText(\"\\(f(1)) \\(g(2))\")").is_ok());
}

#[test]
fn interpolated_event_names_and_titles_are_errors() {
    for word in ["emit", "send"] {
        let source = format!(r#"state id = 1
Button("Open") {{ {word}("open-\(id)", id) }}"#);
        let failure = diagnostic(&source);
        assert_eq!((failure.line, failure.column), (2, 23), "{word}: {failure}");
        assert!(failure.message.contains("needs an event name as a string literal"), "{failure}");
    }
    let failure = diagnostic(r#"state unread = 3
title "Chats \(unread)"
Text("")"#);
    assert_eq!(failure.line, 2);
    assert_eq!(failure.message, r"title is plain text and cannot hold \(…)");
    assert!(compiled(r#"title "Chats"
Button("Open") { emit("open", "id-\(1)") }"#).is_ok());
}

#[test]
fn typed_record_presence_diagnostics_are_deterministic() {
    let source = |fields: &str| format!(r#"type Reading {{ zeta: int, b: int?, alpha: int, kept: int }}
state reading: Reading = [{fields}]
Text("sample")"#);
    for fields in [r#""kept": 1, "alpha": 2, "zeta": 3, "b": 4"#, r#""kept": 1, "alpha": 2, "zeta": 3"#] {
        assert!(compiled(&source(fields)).is_ok(), "{fields}");
    }
    let missing = diagnostic(&source(r#""kept": 1"#));
    assert_eq!(missing.message, "missing field alpha on Reading");
    assert_eq!(missing.line, 2);
    for (fields, message) in [
        (r#""kept": 1, "alpha": 2"#, "missing field zeta on Reading"),
        (r#""kept": 1, "typo": 4"#, "unknown field typo on Reading"),
        (r#""kept": 1, "kept": 4"#, "duplicate field kept on Reading"),
        (r#""kept": "four""#, "expected int, got string"),
    ] {
        assert_eq!(diagnostic(&source(fields)).message, message, "{fields}");
    }
}

#[test]
fn typed_record_spread_checks_required_literal_fields() {
    let failure = diagnostic(r#"type User { name: string, age: int }
state u: User = [...["name": "Ada"], "name": "Grace"]
Text("\(u.age)")"#);
    assert_eq!(failure.message, "missing field age on User");
    assert!(compiled(r#"type User { name: string, age: int }
state u: User = [...["name": "Ada"], "age": 36]
Text("\(u.age)")"#).is_ok());
}

#[test]
fn typed_dictionary_spread_checks_entries_and_leading_literals() {
    let source = |value: &str| format!(r#"state scores: [string: int] = ["ann": 1]
on add() {{ scores = {value} }}
Text("")"#);
    for value in [r#"["bob": 2, ...scores]"#, r#"[...scores, "bob": 2]"#] {
        assert!(compiled(&source(value)).is_ok(), "{value}");
    }
    assert_eq!(diagnostic(&source(r#"[...scores, "bob": "two"]"#)).message, "expected int, got string");
    let record = r#"type Pair { ann: int, bob: int }
state pair: Pair = ["ann": 1, "bob": 2]
"#;
    assert!(compiled(&format!("{record}{}", source(r#"[...pair, "cat": 3]"#))).is_ok());
}
