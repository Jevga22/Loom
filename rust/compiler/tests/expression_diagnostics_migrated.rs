#![forbid(unsafe_code)]

use loom_compiler::libraries::Libraries;
use loom_compiler::{CompileError, Compiled, Options, Trust, compile};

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
            lints: false,
            pixels: false,
        },
    )
}

#[test]
fn assigning_a_let_is_a_compile_error() {
    let source = r#"state x = 0
Text("a").onTap { let y = 1; y = 2 }"#;
    assert!(compiled(source).is_err(), "{source}");
}

#[test]
fn function_errors() {
    for source in [
        r#"func sum(a) = a
Text("")"#,
        r#"func f(a) = a
Text("\(f(1, 2))")"#,
        r#"func f(a) = a
func f(b) = b
Text("")"#,
        r#"func f(a) = zzz
Text("")"#,
    ] {
        assert!(compiled(source).is_err(), "{source}");
    }
}

#[test]
fn lambda_errors() {
    for source in [
        r#"Text(str(x => x))"#,
        r#"Text(str(map([1], (a, b, c) => a)))"#,
        r#"Text(str(map([1])))"#,
        r#"func map(x) = x
Text("")"#,
    ] {
        assert!(compiled(source).is_err(), "{source}");
    }
}

#[test]
fn action_function_in_expression_produces_expected_diagnostic() {
    let sync_source = r#"state n = 0
func bump() { n = n + 1 }
VStack {
    Text(str(bump()))
}"#;
    let async_source = r#"state n = 0
async func load() { n = 1 }
VStack {
    Text(str(load()))
}"#;
    for (source, message) in [(sync_source, "action function"), (async_source, "async")] {
        let error = compiled(source).err().expect("expected a compilation error");
        assert!(error.to_string().contains(message), "{error}");
    }
}

#[test]
fn an_argument_label_that_names_another_parameter_is_reported() {
    let libraries = Libraries::standard();
    let found = |source: &str| {
        let result = compile(source, &Options {
            trust: Trust::App,
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: true,
            pixels: false,
        });
        let compiled = result.unwrap_or_else(|e| panic!("{source}: {e}"));
        let named = compiled.warnings.iter().filter(|w| w.message.contains("arguments by position"));
        named.map(|w| (w.line, w.column, w.strict, w.message.clone())).collect::<Vec<_>>()
    };
    let swapped = |line, column, label: &str, parameter: &str| {
        let message = format!("less takes its arguments by position, so {label}: gives the value of {parameter}");
        (line, column, true, message)
    };
    let pure = "func less(a, b) = a - b\n";
    assert_eq!(found(&format!("{pure}Text(str(less(b: 1, a: 2)))")), [swapped(2, 15, "b", "a"), swapped(2, 21, "a", "b")]);
    assert_eq!(found(&format!("{pure}Text(\"n \\(less(1, c: 2))\")")), [swapped(2, 19, "c", "b")]);
    let action = "state n = 0\nfunc less(a, b) {\n    n = a\n    n -= b\n}\nButton(\"x\") { less(b: 1, 2) }\nText(str(n))";
    assert_eq!(found(action), [swapped(6, 20, "b", "a")]);
    let inside = "func less(a, b) = a - b\nfunc half(n) {\n    let c = less(1, a: n)\n    return c / 2\n}\nText(str(half(4)))";
    assert_eq!(found(inside), [swapped(3, 21, "a", "b")]);
    let method = "func chunk(a, b) = a - b\n";
    assert_eq!(found(&format!("{method}Text(str((2).chunk(b: 1)))")), []);
    let wrong = "chunk takes its arguments by position, so a: gives the value of b";
    assert_eq!(found(&format!("{method}Text(str((2).chunk(a: 1)))")), [(2, 20, true, wrong.to_owned())]);
    for shadowed in [
        "func f(q) = q + 1\nfunc apply(f, x) = f(v: x)\nText(str(apply((v) => v * 10, 3)))",
        "func f(q) = q + 1\nVStack {\n    let f = (v) => v * 10\n    Text(str(f(v: 3)))\n}",
        "func f(q) = q + 1\nstate n = 0\nButton(\"x\") {\n    let f = (v) => v * 10\n    n = f(v: 3)\n}\nText(str(n))",
        "func f(q) = q + 1\ncomponent Row(f) {\n    Text(str(f(v: 3)))\n}\nRow(f: (v) => v * 10)",
        "func f(q) = q + 1\nVStack {\n    inline for f in [(v) => v * 10] {\n        Text(str(f(v: 3)))\n    }\n}",
        "func f(q) = q + 1\nVStack {\n    inline for i in [1] {\n        Text(str([(v) => v * 10].any((f) => f(v: 3) > 5)))\n    }\n}",
        "func f(q) = q + 1\ncomponent Box() {\n    slot row((v) => v * 10)\n}\nBox() {\n    slot row(f) {\n        Text(str(f(v: 3)))\n    }\n}",
    ] {
        assert_eq!(found(shadowed), [], "{shadowed}");
    }
    for right in ["less(a: 1, b: 2)", "less(1, b: 2)", "less(1, 2)", "\"a,b\".split(on: \",\").count"] {
        assert_eq!(found(&format!("{pure}Text(str({right}))")), [], "{right}");
    }
}
