#![forbid(unsafe_code)]

mod language;

use loom_compiler::{
    CompileError, Document, ModuleSource, Resolver, Trust, json,
    language::{
        Hints,
        completion::Data,
        entries::{Entry, Library},
        index::{Index, Item},
        symbols::{Scope, Symbols},
        units::Units,
    },
    libraries::Libraries,
};
use loom_runtime::{binary::DecodeProfile, document::decode, model, session::Session};
use loom_tools::docs::catalog;
use std::{collections::HashSet, sync::Arc};

fn build(source: &str, resolver: Option<Resolver<'_>>) -> Result<Document, CompileError> {
    language::compile(source, Trust::App, &Libraries::standard(), resolver)
}

fn query<T>(source: &str, cursor: usize, read: impl FnOnce(&Data<'_>) -> T) -> T {
    thread_local! {
        static INDEX: Index = catalog::with(|catalog| {
               let libraries = catalog.manifests.iter().map(|m| Arc::new(Library::read(m)));
               let entries = catalog.entries.iter().map(Entry::bundled).collect();
               Index::new("", "", "", libraries, entries)
           });
    }
    let units = Units::new(source);
    let symbols = Symbols::new(source, &units);
    INDEX.with(|index| {
        read(&Data {
            source,
            units: &units,
            symbols: &symbols,
            index,
            hints: &Hints::default(),
            localized_keys: &|| &[],
            trust: Trust::App,
            prelude: None,
            libraries: &Libraries::standard(),
            modules: &Default::default(),
            resolver: &|path, _| Err(path.into()),
            has_modules: false,
            source_id: None,
            cursor,
        })
    })
}

fn position(source: &str, marker: &str) -> usize {
    source
        .split_once(marker)
        .expect(marker)
        .0
        .encode_utf16()
        .count()
}

fn hover(source: &str, reference: &str, declaration: &str, offset: usize) -> String {
    let start = position(source, reference);
    let target = position(source, declaration);
    let (range, entry) = query(source, start + offset, |data| {
        data.documentation().expect(reference)
    });
    let length = reference
        .chars()
        .take_while(|c| c.is_alphanumeric())
        .count();
    assert_eq!(range, start..start + length, "{reference}");
    assert_eq!(
        entry.declaration,
        Some(target..target + length),
        "{reference}"
    );
    entry.signature.clone()
}

fn complete(start: &str, rest: &str) -> Vec<Item> {
    query(
        &format!("{start}{rest}"),
        start.encode_utf16().count(),
        |data| data.complete().1,
    )
}

fn labels(start: &str, rest: &str) -> Vec<String> {
    complete(start, rest).into_iter().map(|i| i.label).collect()
}

#[test]
fn hover_after_a_colon_in_a_one_line_component_uses_the_parameter() {
    let source = r#"enum tab { all, unread }
component Title(tab) { Text(tab == "all" ? "All chats" : tab) }"#;
    let at = source.rfind("tab)").unwrap();
    let (_, entry) = query(source, at, |data| data.documentation().unwrap());
    assert_eq!(entry.signature, "let tab");
}

#[test]
fn annotations_in_one_line_declarations_offer_types() {
    for annotation in [
        "func f(a: ",
        "func f(a: int, b: [string: ",
        "func f<T, U>(a: T, b: ",
        "func f(a: int) -> [",
        "async func f(a) -> ",
        "component C(a: int = max(0, 1), b: ",
        "component C(a = color(.text, opacity: 1), b: ",
        r#"component C(a = ")", b: ["#,
        "component C(a: int = 1) { let b: ",
        "component C { let a: int = 1; let b: [string: ",
        "func f(a: int) { var b: ",
    ] {
        for (before, after) in [("", ""), ("Text(\"Unclosed)\n", " = 1 }\nText(\"Unclosed)")] {
            let start = format!("{before}{annotation}st");
            assert_eq!(labels(&start, after), ["string"], "{start}{after}");
        }
    }
}

#[test]
fn hover_finds_a_timer_handle_inside_its_own_body() {
    let source = r#"state ticks = 0
on start(delay) {
    let ticker = every(1) {
        ticks += 1
        if ticks > 3 { ticker.cancel() }
    }
    let delay = after(delay + 1) { delay.cancel() }
}
Text("")"#;
    build(source, None).unwrap();
    for (reference, declaration) in [
        ("ticker.cancel()", "ticker = every"),
        ("delay + 1", "delay) {"),
        ("delay.cancel()", "delay = after"),
    ] {
        hover(source, reference, declaration, 1);
    }
}

#[test]
fn local_visibility_across_completed_nested_sibling_and_open_scopes() {
    let source = r#"state entries: [string] = ["A"]
async func refresh(seed: int) {
    for entry, position in entries {
        let label = str(position)
        emit inside(label)
    }
    emit outside(seed)
}
VStack {
    let outer = "A"
    HStack {
        let inner = outer
        Text(insideView)
    }
    Text(afterSibling)
}
VStack {
    let unfinished = "B"
    Text(atEnd)"#;
    let symbols = Symbols::new(source, &Units::new(source));
    for (marker, expected) in [
        ("inside(label)", vec!["seed", "entry", "position", "label"]),
        ("outside(seed)", vec!["seed"]),
        ("insideView", vec!["outer", "inner"]),
        ("afterSibling", vec!["outer"]),
        ("atEnd", vec!["unfinished"]),
    ] {
        let names = symbols
            .locals_at(position(source, marker))
            .into_iter()
            .map(|l| l.name.as_str())
            .collect::<HashSet<_>>();
        assert_eq!(names, expected.into_iter().collect(), "{marker}");
    }
}

#[test]
fn function_parameters_are_visible_only_in_their_expression() {
    let source = r#"import kit from "./kit.loom"
func area(width: int, height) -> kit.Size = kit.size(width, inExpression)

func caption(card: kit.Card, limit: int?) -> [kit.Card]? =
    limit > 3 ? card : onTheNextLine
func open(value) = max(value,
func next(other) { return afterOpenCall }
func empty() = withoutParameters
Text(afterBodies)"#;
    let symbols = Symbols::new(source, &Units::new(source));
    let visible = |offset| {
        symbols
            .locals_at(offset)
            .into_iter()
            .map(|l| Symbols::local_entry(l).signature)
            .collect::<Vec<_>>()
    };
    let end = position(source, "inExpression)") + "inExpression)".len();
    assert_eq!(visible(end), ["let width: int", "let height"]);
    assert!(visible(end + 1).is_empty());
    for (marker, expected) in [
        ("inExpression", vec!["let width: int", "let height"]),
        (
            "onTheNextLine",
            vec!["let card: kit.Card", "let limit: int?"],
        ),
        ("afterOpenCall", vec!["let other"]),
        ("withoutParameters", vec![]),
        ("afterBodies", vec![]),
    ] {
        assert_eq!(visible(position(source, marker)), expected, "{marker}");
    }
}

#[test]
fn comparing_a_function_parameter_offers_the_cases_of_its_enum() {
    let source = "enum Tab { all, unread }\nfunc isUnread(tab: Tab) = tab == .";
    assert_eq!(labels(source, ""), ["all", "unread"]);
}

#[test]
fn document_symbols_scan_components_functions_types_and_deepest_scope() {
    let source = r#"type Row {
    id: string,
    meta: [string: int]?
}
enum Status { idle, busy }
state items: [Row] = []
func helper(a: [string], b: int?) -> string {
    return "ok"
}
component Badge(label: string, config: [string: any] = ["n": fn(1, 2), "k": [3, 4]], active: bool = true) {
    VStack {
        Text(label).onTap {
            let tapped = active
        }
    }
}
VStack {
    Badge(label: "hi")
}"#;
    let units = Units::new(source);
    let symbols = Symbols::new(source, &units);
    assert_eq!(
        symbols.scope(position(source, "let tapped"), &units),
        Scope::Action
    );
    assert_eq!(
        symbols.scope(position(source, "Text(label)"), &units),
        Scope::View
    );
    assert_eq!(symbols.scope(0, &units), Scope::TopLevel);
    let nested = r#"state x: string
state y from store.
VStack {
    Text {
        Span("hi")
    }
    Scene3D {
        Box()
    }
}"#;
    let units = Units::new(nested);
    let symbols = Symbols::new(nested, &units);
    for (marker, delta, expected) in [
        ("string", 3, Scope::TypeAnnotation),
        ("store.", 6, Scope::Source),
        ("Span", 0, Scope::TextSpans),
        ("Box", 0, Scope::Scene3D),
    ] {
        assert_eq!(
            symbols.scope(position(nested, marker) + delta, &units),
            expected
        );
    }
}

#[test]
fn completion_offers_generic_functions() {
    let items = complete("func identity<T>(value: T) -> T = value\nText(iden", ")");
    assert_eq!(
        items
            .iter()
            .find(|i| i.label == "identity")
            .unwrap()
            .doc
            .signature,
        "func identity(value: T) -> T"
    );
}

#[test]
fn function_below_an_unclosed_block_keeps_parameters_and_actions() {
    let items = labels(
        "VStack {\n    Text(\"Chat\")\nfunc open(chat) {\n    ",
        "\n}",
    );
    assert_eq!(items.first().unwrap(), "chat");
    assert!(items.iter().any(|i| i == "emit"));
    assert!(!items.iter().any(|i| i == "VStack"));
}

#[test]
fn hover_finds_parameters_of_functions_with_return_types() {
    let source = r#"import kit from "./kit.loom"
func join(first: string, last: kit.Name?) -> kit.Name {
    return kit.name(first + " ", last)
}"#;
    for (reference, declaration, signature) in [
        ("first +", "first:", "let first: string"),
        ("last)", "last:", "let last: kit.Name?"),
    ] {
        assert_eq!(hover(source, reference, declaration, 0), signature);
    }
}

#[test]
fn completion_offers_enum_cases_without_their_payload_types() {
    let selection = r#"import parts from "./parts.loom"
type Ticket { title: string }
enum Selection { empty, date(date), ticket(Ticket?), tile(parts.Tile), notes([string: Ticket]), closed }
"#;
    let cases = ["empty", "date", "ticket", "tile", "notes", "closed"];
    for suffix in ["Text(Selection.", "state selection: Selection = ."] {
        assert_eq!(labels(&format!("{selection}{suffix}"), ""), cases);
    }
    for source in [
        "enum Tab { all, unread(int, archived }\nText(Tab.",
        "enum Tab { all, unread(int) archived }\nText(Tab.",
    ] {
        assert_eq!(labels(source, ""), ["all", "unread", "archived"]);
    }
}

#[test]
fn type_validation_and_module_remapping_pin_record_enum_and_import_semantics() {
    build(
        r#"type Card {
    title: string,
    subtitle: string?
}
enum Kind { plain, accent }
state kind: Kind = Kind.plain
state card: Card = ["title": "Hello"]
VStack {
    Text(card.title)
}"#,
        None,
    )
    .unwrap();
    for (source, message) in [
        (
            r#"type Card {
    title: string,
    count: int
}
state card: Card = ["title": "Hello"]
VStack { Text(card.title) }"#,
            "5:7: missing field count on Card",
        ),
        (
            r#"type Card { title: string }
state card: Card = ["title": "Hello", "extra": 1]
VStack { Text(card.title) }"#,
            "2:7: unknown field extra on Card",
        ),
        (
            r#"enum Kind { plain, accent }
state kind: Kind = Kind.missing
VStack { Text("x") }"#,
            "2:25: unknown case missing on Kind",
        ),
    ] {
        assert_eq!(build(source, None).unwrap_err().to_string(), message);
    }
    let resolve = |path: &str, _: Option<&str>| {
        assert_eq!(path, "./mod.loom");
        Ok(ModuleSource {
            id: "mod.loom".into(),
            text: r#"type Box { label: string }
let defaultLabel: string = "FromModule"
func formatLabel(box: Box) -> string {
    return box.label
}
component Pill(box: Box) {
    Text(formatLabel(box))
}"#
            .into(),
        })
    };
    let bytes = build(
        r#"import m from "./mod.loom"
state item: m.Box = ["label": m.defaultLabel]
VStack {
    m.Pill(box: item)
}"#,
        Some(&resolve),
    )
    .unwrap()
    .encoded()
    .unwrap();
    let page = Session::open(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        model::Trust::App,
    )
    .unwrap();
    assert_eq!(
        language::state(&page, "item"),
        json::parse(r#"{"label":"FromModule"}"#).unwrap()
    );
    let label = page
        .instances()
        .iter()
        .position(|i| i.kind == loom_compiler::NodeKind::Text as u8)
        .unwrap();
    assert_eq!(language::text(&page, label), "FromModule");
}
