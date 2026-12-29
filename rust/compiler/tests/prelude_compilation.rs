#![forbid(unsafe_code)]

mod prelude;

use loom_compiler::Prelude;
use prelude::{BADGE, CHAT, INLINE, INSETS, STARS, bundle, compile, families, prepared};

const LITERAL: &str = "component Inset() { VStack(spacing: 0) { content }.padding(h: 20) }";

fn bytes(source: &str, prelude: &str) -> Vec<u8> {
    compile(source, prelude).unwrap().document.encoded().unwrap()
}

#[test]
fn prelude_constants_compile_like_literals() {
    assert_eq!(
        bytes(r#"Inset { Text("a").frame(width: doubleInset).padding(leading: pageInset) }"#, INSETS),
        bytes(r#"Inset { Text("a").frame(width: 40).padding(leading: 20) }"#, LITERAL)
    );
}

#[test]
fn a_document_without_constants_compiles_unchanged() {
    let source = r#"Inset { Text("a") }"#;
    assert_eq!(bytes(source, INSETS), bytes(source, LITERAL));
}

#[test]
fn prelude_components_keep_their_constants_when_the_document_reuses_the_name() {
    for source in
        ["let pageInset = 5\nInset { Text(\"a\") }", "VStack { let pageInset = 3\nInset { Text(pageInset) } }"]
    {
        assert_eq!(bytes(source, INSETS), bytes(source, LITERAL), "{source}");
    }
}

#[test]
fn only_named_families_are_parsed() {
    let broken = bundle(CHAT, "component StarBadge(count) { Text(");
    compile(r#"Card(title: "x")"#, &broken).unwrap();
    compile(r#"ChatBubble(text: "x")"#, &broken).unwrap();
    assert!(compile("StarBadge(count: 1)", &broken).is_err());
}

#[test]
fn a_family_component_reaches_another_family_and_the_core() {
    let text = bundle("component ChatBubble(text) { HStack { Card(title: text); StarBadge(count: 2) } }", STARS);
    let prelude = Prelude::parse(&text).unwrap();
    let source = r#"ChatBubble(text: "x")"#;
    assert_eq!(families(&prelude, source), ["chat", "stars"]);
    assert!(families(&prelude, r#"Card(title: "x")"#).is_empty());
    assert_eq!(families(&prelude, r#"Text("\(starInk)")"#), ["stars"]);
    let split = prepared(source, Some(&prelude), None).unwrap();
    assert_eq!(split.document.encoded().unwrap(), bytes(source, &text.replace("//@family ", "// ")));
}

#[test]
fn only_reached_prelude_functions_are_compiled() {
    assert_eq!(bytes("Text(\"a\")", BADGE), bytes("Text(\"a\")", &format!("let unit = 4\n{INLINE}")));
    let reached = compile("Badge(count: 1)", BADGE).unwrap().symbols.unwrap();
    for name in ["badgeModel", "double"] {
        assert!(reached.expressions.values().any(|symbol| symbol.name == name && !symbol.is_lambda), "{name}");
    }
}

#[test]
fn a_document_function_cannot_reuse_a_prelude_function_name() {
    let error = compile("func double(x) = x\nText(\"\\(double(1))\")", BADGE).err().unwrap();
    assert!(error.message.contains("prelude func"), "{error}");
}

#[test]
fn prelude_functions_must_be_pure() {
    let error = compile("Text(\"a\")", "state n = 0\nfunc bump() { n = n + 1 }").err().unwrap();
    assert!(error.message.contains("must be pure"), "{error}");
}

#[test]
fn an_unused_constant_that_cannot_be_computed_is_still_an_error() {
    let error = compile("Text(\"a\")", "let good = 1\nlet bad = missing + 1").err().unwrap();
    assert_eq!(error.message, "unknown name missing");
}
