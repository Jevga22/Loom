#![forbid(unsafe_code)]

mod prelude {
    include!("../../compiler/tests/prelude/mod.rs");
}

use loom_compiler::{Compiled, Instr, Prelude, PropKey, Record, Value};
use loom_runtime::layout::style::Input;
use loom_runtime::model::Trust;
use loom_runtime::session::{Instance, Session};
use prelude::{BADGE, CHAT, INLINE, INSETS, STARS, bundle, compile, families, prepared};
use std::collections::BTreeSet;

fn read<T>(compiled: &Compiled, inspect: impl FnOnce(&Session<'_>) -> T) -> T {
    let bytes = compiled.document.encoded().unwrap();
    let page = Session::open_restricted(&bytes, Trust::Untrusted, &[], &[]).unwrap();
    assert_eq!(page.instances()[0].parent, None);
    inspect(&page)
}

fn property(page: &Session<'_>, node: &Instance, key: PropKey) -> loom_runtime::model::Value {
    node.properties
        .slice(page.properties())
        .unwrap()
        .iter()
        .find(|p| p.key == key as u16)
        .unwrap()
        .value
}

fn text(page: &Session<'_>, node: &Instance) -> String {
    page.values()
        .text(property(page, node, PropKey::Text))
        .unwrap()
}

fn root_text(compiled: &Compiled) -> String {
    read(compiled, |page| text(page, &page.instances()[0]))
}

fn child_texts(compiled: &Compiled) -> Vec<String> {
    read(compiled, |page| {
        page.instances()
            .iter()
            .filter(|n| n.parent == Some(0))
            .map(|n| text(page, n))
            .collect()
    })
}

#[test]
fn document_names_win_over_prelude_constants() {
    let state = compile("let pageInset = 5\nText(pageInset)", INSETS).unwrap();
    assert_eq!(root_text(&state), "5");
    let local = compile("VStack { let pageInset = 3\nText(pageInset) }", INSETS).unwrap();
    assert_eq!(child_texts(&local).first().unwrap(), "3");
    let parameter = compile(
        "component Label(pageInset) { Text(pageInset) }\nLabel(pageInset: 7)",
        INSETS,
    )
    .unwrap();
    assert_eq!(root_text(&parameter), "7");
}

#[test]
fn prelude_constants_reach_documents_and_modules() {
    assert_eq!(
        root_text(&compile("Text(doubleInset)", INSETS).unwrap()),
        "40"
    );
    let source = "import parts from \"./parts.loom\"\nText(parts.inset())";
    for (module, expected) in [
        ("func inset() = pageInset + 1", "21"),
        ("let pageInset = 2\nfunc inset() = pageInset + 1", "3"),
    ] {
        let doc = prepared(source, Some(&Prelude::parse(INSETS).unwrap()), Some(module)).unwrap();
        assert_eq!(root_text(&doc), expected);
    }
}

#[test]
fn module_data_preserves_function_code_and_lambda_sites() {
    let source = r#"import cards from "./cards.loom"
state items = ["A", "B"]
Text(cards.titles(items, cards.style.suffixes[0]))"#;
    let build = |suffix: &str| {
        let module = format!(
            r#"let style = ["suffixes": [{suffix}, "?"]]
func titles(items, suffix) = join(map(items, x => x + suffix), ",")"#
        );
        prepared(source, None, Some(&module)).unwrap()
    };
    let literal = build(r#""!""#);
    let computed = build(r#"trim(" ! ")"#);
    assert_eq!(root_text(&literal), "A!,B!");
    assert_eq!(
        literal.document.encoded().unwrap(),
        computed.document.encoded().unwrap()
    );
    let symbols = literal.symbols.unwrap();
    assert!(symbols.expressions.values().any(|entry| entry.is_lambda));
    assert_eq!(symbols.expressions, computed.symbols.unwrap().expressions);
}

#[test]
fn a_function_reading_a_module_record_uses_the_folded_value() {
    let source = "import cards from \"./cards.loom\"\nText(cards.caption())";
    let module = "let style = [\"caption\": \"Inbox\"]\nfunc caption() = style.caption";
    let doc = prepared(source, None, Some(module)).unwrap();
    assert_eq!(root_text(&doc), "Inbox");
    let symbols = doc.symbols.unwrap();
    let (&index, _) = symbols
        .expressions
        .iter()
        .find(|(_, symbol)| symbol.name == "caption")
        .unwrap();
    let record = Record::from_pairs([("caption".into(), Value::string("Inbox"))]);
    assert_eq!(
        doc.document.exprs[index as usize].code.first(),
        Some(&Instr::Push(Value::Record(record)))
    );
}

#[test]
fn a_module_calling_a_family_component_loads_the_family() {
    let prelude = Prelude::parse(&bundle(CHAT, STARS)).unwrap();
    let module = "component Row(n) { StarBadge(count: n) }";
    let doc = prepared(
        "import rows from \"./rows.loom\"\nrows.Row(n: 4)",
        Some(&prelude),
        Some(module),
    )
    .unwrap();
    assert_eq!(root_text(&doc), "4");
}

#[test]
fn a_prelude_component_calls_prelude_functions() {
    let badge = |prelude| {
        let doc = compile("Badge(count: 120)", prelude).unwrap();
        read(&doc, |page| {
            let node = &page.instances()[0];
            let width = page
                .values()
                .double(property(page, node, PropKey::Width))
                .unwrap();
            (text(page, node), Input::Double(width).length())
        })
    };
    let (shown, width) = badge(BADGE);
    assert_eq!(shown, "99+");
    assert_eq!(width, 20.);
    assert_eq!(badge(INLINE).1, width);
}

#[test]
fn documents_and_modules_call_prelude_functions() {
    let direct = compile(r#"Text("\(double(21))")"#, BADGE).unwrap();
    assert_eq!(root_text(&direct), "42");
    let source = "import parts from \"./parts.loom\"\nText(\"\\(parts.quad(3))\")";
    let module = "func quad(x) = double(double(x))";
    let doc = prepared(source, Some(&Prelude::parse(BADGE).unwrap()), Some(module)).unwrap();
    assert_eq!(root_text(&doc), "12");
}

#[test]
fn family_functions_load_with_their_family() {
    let chat = "func shout(text) = upper(text) + \"!\"\ncomponent Shout(text) { Card(title: shout(text)) }";
    let source = format!("component Card(title) {{ Text(title) }}\n//@family chat\n{chat}");
    assert_eq!(
        Prelude::declared(chat).collect::<BTreeSet<_>>(),
        ["shout", "Shout"].into()
    );
    let prelude = Prelude::parse(&source).unwrap();
    assert_eq!(families(&prelude, r#"Text(shout("a"))"#), ["chat"]);
    let doc = prepared(r#"Shout(text: "hi")"#, Some(&prelude), None).unwrap();
    assert_eq!(root_text(&doc), "HI!");
}

#[test]
fn a_document_overriding_one_prelude_component_keeps_the_others() {
    let prelude = "type Entry { name: string }
component Name(entry: Entry) { Text(entry.name) }
component Card(entry: Entry) { VStack { Name(entry: entry) } }";
    let card = r#"Card(entry: ["name": "a"])"#;
    assert_eq!(child_texts(&compile(card, prelude).unwrap()), ["a"]);
    let own = format!("component Name(entry: Entry) {{ Text(\"own\") }}\n{card}");
    assert_eq!(child_texts(&compile(&own, prelude).unwrap()), ["own"]);
    let lacking = "component Name(entry: Entry) { Text(entry.name) }
component Card(name) { VStack { Text(name) } }";
    let error = compile(r#"Card(name: "a")"#, lacking).err().unwrap();
    assert_eq!(error.message, "unknown type Entry");
    let replacement = "component Name() { Text(\"own\") }\nCard(name: \"a\")";
    assert_eq!(child_texts(&compile(replacement, lacking).unwrap()), ["a"]);
}

#[test]
fn a_family_replaces_a_value_of_the_core() {
    let size = "let size = 8\nlet half = size / 2";
    let folded = "let size = 2 + 2\nlet half = size / 2";
    for (core, family, expected) in [
        (size, "let other = 1", "8 4"),
        (size, "let size = 6", "6 3"),
        (size, "let size = 2 + 2", "4 2"),
        (folded, "let size = 8", "8 4"),
    ] {
        let prelude = format!(
            "{core}\n//@family more\n{family}\ncomponent More() {{ Text(\"\\(size) \\(half)\") }}"
        );
        assert_eq!(root_text(&compile("More()", &prelude).unwrap()), expected);
    }
}

#[test]
fn a_missing_prelude_type_is_reported_until_the_document_declares_it() {
    let tag = "component Tag(entry: Entry) { Text(entry.name) }";
    let family = format!(
        "type Row {{ name: string }}\ncomponent Plain(row: Row) {{ Text(row.name) }}\n//@family tags\n{tag}"
    );
    let call = r#"Tag(entry: ["name": "a"])"#;
    for prelude in [tag, &family] {
        assert_eq!(
            compile(call, prelude).err().unwrap().message,
            "unknown type Entry"
        );
        let page = compile(&format!("type Entry {{ name: string }}\n{call}"), prelude).unwrap();
        assert_eq!(root_text(&page), "a");
    }
}
