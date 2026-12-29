#![forbid(unsafe_code)]

use loom_compiler::{CompileError, Options, compile_with_source_map, libraries::Libraries};
use loom_runtime::{
    model::{Trust, Value},
    session::{
        Event,
        Input::{self, Double, Int, Null, Text},
        Session,
    },
};

fn compile(source: &str) -> Result<Vec<u8>, CompileError> {
    let options = Options {
        trust: loom_compiler::Trust::App,
        libraries: &Libraries::standard(),
        prelude: None,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let (compiled, _) = compile_with_source_map(source, &options, None, false)?;
    Ok(compiled.document.encoded().unwrap())
}

fn check(functions: &str, expression: &str, expected: Input<'_>) {
    let source =
        format!("{functions}\nstate out = nil\non run {{ out = {expression} }}\nText(\"\")");
    let bytes = compile(&source).unwrap();
    let mut page = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    assert!(page.has_handler("run"));
    page.step(&[Event::Handler("run", &[])]).unwrap();
    let values = page.values();
    let out = page
        .document()
        .slots
        .iter()
        .position(|slot| values.string(slot.name) == Ok("out"))
        .unwrap();
    let actual = page.state()[out];
    match (expected, actual) {
        (Double(want), _) => {
            let got = values.double(actual).unwrap();
            assert!((got - want).abs() <= 1e-12, "{expression}: {got} vs {want}");
        }
        (Text(want), Value::String(id)) => {
            assert_eq!(values.string(id).unwrap(), want, "{expression}")
        }
        (Int(want), Value::Int(got)) => assert_eq!(got, want, "{expression}"),
        (Null, Value::Null) => (),
        _ => panic!("{expression}: got {actual:?}, expected {expected:?}"),
    }
}

#[test]
fn luma_weighs_literal_colours_and_lists_with_rec709() {
    for (colour, expected) in [
        ("\"#ffffff\"", 1.0),
        ("\"#000000\"", 0.0),
        ("\"#ff0000\"", 0.2126),
        ("\"#00ff00ff\"", 0.7152),
        ("\"#00f\"", 0.0722),
        (
            "\"#3390ec\"",
            (0.2126 * 0x33 as f64 + 0.7152 * 0x90 as f64 + 0.0722 * 0xec as f64) / 255.0,
        ),
        ("\"#ffffff00\"", 1.0),
        ("[0.5, 0.5, 0.5]", 0.5),
        ("[2, -1, 0]", 0.2126),
        (".clear", 0.0),
    ] {
        check("", &format!("luma({colour})"), Double(expected));
    }
}

#[test]
fn luma_picks_ink_for_a_fill() {
    for (fill, ink) in [("#f5f5f5", "black"), ("#3390ec", "white")] {
        let expression = format!(r#"luma("{fill}") > 0.8 ? "black" : "white""#);
        check("", &expression, Text(ink));
    }
}

#[test]
fn luma_is_nil_for_tokens_and_non_colours() {
    for invalid in [
        "luma(.accent)",
        "luma(\"accent\")",
        "luma(\"#zzzzzz\")",
        "luma(1)",
        "luma(nil)",
        "luma([1, 2])",
        "luma(\"accent|#ffffff\")",
    ] {
        check("", invalid, Null);
    }
}

#[test]
fn luma_arity_and_shadowing() {
    assert!(compile("Text(str(luma()))").is_err());
    assert!(compile("Text(str(luma(\"#fff\", 1)))").is_err());
    compile("func luma(a, b) = a * b\nText(str(luma(3, 4)))").unwrap();
    check("func luma(a, b) = a * b", "luma(3, 4) + 1", Int(13));
    check(
        "func pick() {\n    let luma = [1, 2]\n    return luma\n}",
        "pick()[1]",
        Int(2),
    );
}
