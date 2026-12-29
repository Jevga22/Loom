#![forbid(unsafe_code)]

use loom_compiler::{
    Compiled, NodeKind, Options, Prelude, PropKey, PropValue, Record, Trust, Value, compile, json,
    libraries::Libraries, service,
};
use loom_runtime::{binary::DecodeProfile, document::decode};
use std::cell::RefCell;

const PILL: &str = r#"component Pill(title, tint = "accent") {
    Button { Text(title).color(tint) }.onTap { emit("pick", title) }.id("pill").accessibility(title, role: "button")
}"#;
fn obj<const N: usize>(pairs: [(&str, Value); N]) -> Value {
    Value::Record(Record::from_pairs(
        pairs.into_iter().map(|(k, v)| (k.into(), v)),
    ))
}
fn strv(s: &str) -> Value {
    Value::string(s)
}
fn list(values: &[&str]) -> Value {
    Value::list(values.iter().map(|s| strv(s)).collect())
}
fn empty() -> Value {
    Value::Record(Record::empty())
}
fn rec(v: &Value) -> &Record {
    v.as_record().unwrap()
}
fn field<'a>(v: &'a Value, key: &str) -> &'a Value {
    rec(v).get(key).unwrap()
}
fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    field(v, key).as_str().unwrap()
}
fn integer(v: &Value, key: &str) -> i64 {
    field(v, key).as_int().unwrap()
}
fn contract(protected: bool) -> Value {
    obj([
        ("name", strv("Pill")),
        ("family", strv("test")),
        ("version", Value::Int(1)),
        ("summary", strv("A pill")),
        ("parameters", list(&["title", "tint"])),
        ("events", obj([("pick", Value::list(vec![Value::Int(1)]))])),
        ("ids", list(&["pill"])),
        ("roles", list(&["button"])),
        ("protected", Value::Bool(protected)),
        ("sample", strv("title: \"Hi\"")),
    ])
}
fn changed(mut value: Value, key: &str, replacement: Value) -> Value {
    let Value::Record(r) = &mut value else {
        panic!()
    };
    r.set(key, replacement);
    value
}
fn layer(id: &str, body: &str, official: bool, version: i64) -> Value {
    let source = format!("component Pill(title, tint = \"accent\") {{\n{body}\n}}");
    obj([
        ("id", strv(id)),
        ("official", Value::Bool(official)),
        ("components", obj([("Pill", strv(&source))])),
        ("versions", obj([("Pill", Value::Int(version))])),
    ])
}
fn answer(value: Value) -> Option<Vec<u8>> {
    Some(json::encode(&value).unwrap().into_bytes())
}
fn valid_document(bytes: &[u8]) -> Option<Vec<u8>> {
    decode(bytes, DecodeProfile::Bundled).ok()?;
    Some(vec![])
}
fn call(request: Value, host: &dyn Fn(u32, Vec<u8>) -> Option<Vec<u8>>) -> Value {
    let bytes = service::request(json::encode(&request).unwrap().as_bytes(), host).unwrap();
    let line = bytes.iter().position(|&b| b == b'\n').unwrap();
    assert!(bytes[line + 1..].is_empty());
    json::read(&bytes[..line], 1 << 20, 32, true).unwrap()
}
fn compose_with(
    base: &str,
    protected_base: &str,
    contract: Value,
    layers: Vec<Value>,
    checking: bool,
    host: &dyn Fn(u32, Vec<u8>) -> Option<Vec<u8>>,
) -> Value {
    let response = call(
        obj([
            ("operation", strv("compose")),
            ("source", strv(base)),
            ("protectedBase", strv(protected_base)),
            ("contracts", obj([("Pill", contract)])),
            ("layers", Value::list(layers)),
            ("checking", Value::Bool(checking)),
        ]),
        host,
    );
    assert!(rec(&response).get("failure").is_none(), "{response:?}");
    field(&response, "composition").clone()
}
fn standard_host(kind: u32, bytes: Vec<u8>) -> Option<Vec<u8>> {
    if kind == 4 {
        return valid_document(&bytes);
    }
    assert_eq!(kind, 3);
    let request = json::read(&bytes, 64, 16, true).unwrap();
    let r = rec(&request);
    if r.get("legacy").is_some() {
        return answer(strv(""));
    }
    if r.get("bytes").is_some() {
        return answer(Value::Null);
    }
    answer(if text(&request, "name") == "Pill" {
        strv(PILL)
    } else {
        Value::Null
    })
}
fn compose(layers: Vec<Value>, protected: bool) -> Value {
    compose_with(
        PILL,
        PILL,
        contract(protected),
        layers,
        true,
        &standard_host,
    )
}
fn failure<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    rec(field(v, "failures")).get(key)?.as_str()
}
fn assert_implementations(v: &Value, expected: Option<&str>) {
    let entries = rec(field(v, "implementations"));
    assert_eq!(entries.len(), usize::from(expected.is_some()));
    assert_eq!(entries.get("Pill").and_then(Value::as_str), expected);
}
fn check(prelude: &str, contract: Value) -> Value {
    call(
        obj([
            ("operation", strv("checkContract")),
            ("source", strv(prelude)),
            ("contract", contract),
        ]),
        &|kind, bytes| {
            assert_eq!(kind, 4);
            valid_document(&bytes)
        },
    )
}
fn implement(source: &str, definition: &str, base: &str) -> String {
    let result = call(
        obj([
            ("operation", strv("implementation")),
            ("source", strv(source)),
            ("definition", strv(definition)),
            ("base", strv(base)),
        ]),
        &|_, _| panic!("implementation does not ask the host"),
    );
    text(&result, "text").into()
}
fn compile_with(prelude: &str, source: &str) -> Compiled {
    let prepared = Prelude::parse(prelude).unwrap();
    compile(
        source,
        &Options {
            trust: Trust::User,
            prelude: Some(&prepared),
            libraries: &Libraries::default(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        },
    )
    .unwrap()
}
fn good(v: &Value) {
    assert!(rec(field(v, "failures")).iter().next().is_none(), "{v:?}");
}

#[test]
fn stops_before_next_definition_and_counts_legacy_bytes() {
    let trace = RefCell::new(Vec::new());
    let previous = obj([
        ("id", strv("base")),
        ("official", Value::Bool(false)),
        (
            "components",
            obj([("Old", strv("🍎")), ("Bad", strv("bad"))]),
        ),
        ("versions", empty()),
    ]);
    let last = obj([
        ("id", strv("last")),
        ("official", Value::Bool(false)),
        (
            "components",
            obj([("Pill", strv(PILL)), ("Unused", strv(PILL))]),
        ),
        ("versions", empty()),
    ]);
    let result = compose_with(
        PILL,
        PILL,
        contract(false),
        vec![previous, last],
        true,
        &|kind, bytes| {
            if kind == 4 {
                return valid_document(&bytes);
            }
            assert_eq!(kind, 3);
            let value = json::read(&bytes, 64, 16, true).unwrap();
            let name = text(&value, "name");
            if let Some(legacy) = rec(&value).get("legacy") {
                return if name == "Bad" {
                    answer(obj([("error", strv("3:4: legacy refused"))]))
                } else {
                    answer(legacy.clone())
                };
            }
            if rec(&value).get("bytes").is_some() {
                trace.borrow_mut().push(format!(
                    "{}@{}",
                    integer(&value, "bytes"),
                    integer(&value, "steps")
                ));
                return answer(if name == "Pill" {
                    strv(name)
                } else {
                    Value::Null
                });
            }
            trace.borrow_mut().push(name.to_owned());
            answer(strv(PILL))
        },
    );
    assert_eq!(text(&result, "refusal"), "Pill");
    assert_eq!(text(&result, "prelude"), format!("{PILL}\n🍎\n"));
    assert_eq!(integer(&result, "probes"), 0);
    assert!(
        failure(&result, "component.base.Bad")
            .unwrap()
            .contains("legacy refused")
    );
    assert_eq!(
        *trace.borrow(),
        [
            "Bad".to_owned(),
            "0@0".into(),
            "Old".into(),
            "4@0".into(),
            "Pill".into(),
            format!("{}@0", integer(&result, "bytes"))
        ]
    );
}
#[test]
fn constant_identifiers_match_canonical_equivalence() {
    let c = changed(contract(false), "ids", list(&["café"]));
    let source = PILL.replace("pill", "cafe\u{301}");
    assert!(rec(&check(&source, c)).get("failure").is_none());
}
#[test]
fn protected_probe_rolls_back_both_candidates() {
    let base = format!("{PILL}\ncomponent Extra(title) {{ Text(title) }}");
    let candidate = layer(
        "first",
        r#"Button { Extra(title: title) }.id("pill").accessibility(title, role: "button")"#,
        true,
        1,
    );
    let result = compose_with(
        &base,
        PILL,
        contract(true),
        vec![candidate],
        true,
        &standard_host,
    );
    assert!(field(&result, "refusal").is_null());
    assert!(field(&result, "protectedPrelude").is_null());
    assert_implementations(&result, None);
    assert!(failure(&result, "component.Pill").is_some());
    assert_eq!(text(&result, "prelude"), base);
    assert_eq!(integer(&result, "probes"), 2);
    assert_eq!(integer(&result, "preludeParses"), 2);
    assert!(integer(&result, "steps") > 2000);
}
#[test]
fn changed_signature_events_ids_roles_fail() {
    let renamed = obj([
        ("id", strv("desk")),
        ("official", Value::Bool(false)),
        (
            "components",
            obj([(
                "Pill",
                strv("component Pill(label, tint = \"accent\") { Text(label) }"),
            )]),
        ),
        ("versions", obj([("Pill", Value::Int(1))])),
    ]);
    assert!(failure(&compose(vec![renamed], false), "component.Pill").is_some());
    let extra = compose(
        vec![layer(
            "desk",
            r#"Button { Text(title) }.onTap { emit("steal", title) }.id("pill").accessibility(title, role: "button")"#,
            false,
            1,
        )],
        false,
    );
    assert!(failure(&extra, "component.Pill").unwrap().contains("steal"));
    assert_eq!(text(&extra, "prelude"), PILL);
    for (body, expected) in [
        (
            r#"Button { Text(title) }.onTap { emit("pick", title) }.accessibility(title, role: "button")"#,
            "element id pill",
        ),
        (
            r#"Button { Text(title) }.onTap { emit("pick", title) }.id("pill")"#,
            "accessibility role button",
        ),
    ] {
        assert!(
            failure(
                &compose(vec![layer("desk", body, false, 1)], false),
                "component.Pill"
            )
            .unwrap()
            .contains(expected)
        );
    }
}
#[test]
fn wrong_contract_version_or_state_slot_refused() {
    assert!(
        failure(
            &compose(vec![layer("desk", "Text(title)", false, 2)], false),
            "component.Pill"
        )
        .unwrap()
        .contains("version 2")
    );
    let stateful = obj([
        ("id", strv("desk")),
        ("official", Value::Bool(false)),
        (
            "components",
            obj([(
                "Pill",
                strv("component Pill(title, tint = \"accent\") { Text(title) }\nstate x = 1"),
            )]),
        ),
        ("versions", obj([("Pill", Value::Int(1))])),
    ]);
    assert!(failure(&compose(vec![stateful], false), "component.Pill").is_some());
}
#[test]
fn root_requires_one_view() {
    assert!(
        failure(
            &compose(
                vec![layer(
                    "desk",
                    r#"if title == "" { Text("x") } else { Text(title) }"#,
                    false,
                    1
                )],
                false
            ),
            "component.Pill"
        )
        .unwrap()
        .contains("one root view")
    );
    assert!(
        failure(
            &compose(vec![layer("desk", "Group { BuiltIn() }", false, 1)], false),
            "component.Pill"
        )
        .is_some()
    );
}
#[test]
fn inherited_root_keeps_modifiers() {
    let result = compose(
        vec![
            layer("base", "BuiltIn()", false, 1),
            layer("child", "BuiltIn().opacity(0.3)", false, 1),
        ],
        false,
    );
    good(&result);
    let compiled = compile_with(
        text(&result, "prelude"),
        r#"Pill(title: "Go").offset(x: 7, y: 3).id("apply")"#,
    );
    let root = &compiled.document.nodes[compiled.document.root as usize];
    assert_eq!(root.kind, NodeKind::Button);
    assert_eq!(
        root.prop(PropKey::Opacity),
        Some(&PropValue::Constant(Value::Double(0.3)))
    );
    assert_eq!(
        root.prop(PropKey::Id),
        Some(&PropValue::Constant(strv("apply")))
    );
    assert!(root.prop(PropKey::OffsetX).is_some());
    assert!(root.prop(PropKey::OffsetY).is_some());
}
#[test]
fn builtin_expands_next_implementation_in_chain() {
    let layers = vec![
        layer("base", "VStack { BuiltIn() }", true, 1),
        layer("child", "ZStack { BuiltIn() }", false, 1),
    ];
    let result = compose(layers.clone(), false);
    good(&result);
    assert_implementations(&result, Some("child"));
    assert_eq!(integer(&result, "probes"), 2);
    assert_eq!(integer(&result, "preludeParses"), 1);
    let unchecked = compose_with(PILL, PILL, contract(false), layers, false, &standard_host);
    assert_eq!(integer(&unchecked, "probes"), 1);
    let prelude = text(&result, "prelude");
    let outer = prelude.find("ZStack { Group {").unwrap();
    let inner = prelude[outer..].find("VStack { Group {").unwrap() + outer;
    assert!(prelude[inner..].contains("emit(\"pick\", title)"));
    let source = r#"component Pill(title, tint = "accent") { VStack { Text("🌟 BuiltIn()") BuiltIn ( ) } } // BuiltIn()"#;
    assert_eq!(
        implement(source, PILL, "component Pill(title) { Text(title) }"),
        source.replace("BuiltIn ( )", "Group {\n Text(title) \n}")
    );
    assert!(
        failure(
            &compose(
                vec![layer(
                    "desk",
                    "VStack { BuiltIn()\nBuiltIn()\nBuiltIn() }",
                    false,
                    1
                )],
                false
            ),
            "component.Pill"
        )
        .is_some()
    );
}
#[test]
fn composition_stops_at_first_budget_refusal() {
    let layers = vec![
        layer("base", "ZStack { BuiltIn() }", false, 1),
        layer("child", "VStack { BuiltIn() }", false, 1),
    ];
    let all = compose(layers.clone(), false);
    assert!(integer(&all, "steps") > 2000);
    assert!(integer(&all, "bytes") > 2 * PILL.len() as i64);
    let limited = |by_bytes: bool| {
        compose_with(
            PILL,
            PILL,
            contract(false),
            layers.clone(),
            true,
            &|kind, bytes| {
                if kind == 3 {
                    let q = json::read(&bytes, 64, 16, true).unwrap();
                    if rec(&q).get("bytes").is_some() {
                        let refused = if by_bytes {
                            integer(&q, "bytes") >= integer(&all, "bytes")
                        } else {
                            integer(&q, "steps") > 0
                        };
                        return answer(if refused {
                            strv(text(&q, "name"))
                        } else {
                            Value::Null
                        });
                    }
                }
                standard_host(kind, bytes)
            },
        )
    };
    assert_eq!(integer(&limited(true), "probes"), 1);
    let slow = limited(false);
    assert_eq!(text(&slow, "refusal"), "Pill");
    assert_eq!(integer(&slow, "probes"), 1);
}
#[test]
fn protected_contracts_accept_only_official_layers() {
    let body = r#"Button { Text(title).font(size: 14, weight: "bold") }.onTap { emit("pick", title) }.id("pill").accessibility(title, role: "button")"#;
    let community = compose(vec![layer("user", body, false, 1)], true);
    assert!(
        failure(&community, "component.Pill")
            .unwrap()
            .contains("official")
    );
    assert!(field(&community, "protectedPrelude").is_null());
    assert_eq!(text(&community, "prelude"), PILL);
    let official = compose(
        vec![
            layer("desk", body, true, 1),
            layer("user", "Text(title)", false, 1),
        ],
        true,
    );
    assert_implementations(&official, Some("desk"));
    assert!(failure(&official, "component.Pill").is_some());
    assert!(text(&official, "protectedPrelude").contains("weight: \"bold\""));
}
#[test]
fn probe_supplies_only_sample_text_bindings() {
    let prelude = r#"component Field(text, copy, hint) { VStack { SearchField(hint, text: text).id("search"); TextField(hint, text: copy) } }"#;
    let initial = obj([
        ("name", strv("Field")),
        ("family", strv("test")),
        ("version", Value::Int(1)),
        ("summary", strv("Search")),
        ("parameters", list(&["text", "copy", "hint"])),
        ("events", empty()),
        ("ids", list(&["search"])),
        ("roles", list(&[])),
        (
            "sample",
            strv(r#"text: $query, copy: $query, hint: "$price""#),
        ),
    ]);
    assert!(
        rec(&check(prelude, initial.clone()))
            .get("failure")
            .is_none()
    );
    let changed_sample = changed(
        initial,
        "sample",
        strv(r#"text: $query, copy: $draft, hint: "$price""#),
    );
    assert!(
        rec(&check(prelude, changed_sample.clone()))
            .get("failure")
            .is_none()
    );
    assert!(
        rec(&check(
            prelude,
            changed(changed_sample.clone(), "ids", list(&["missing"]))
        ))
        .get("failure")
        .is_some()
    );
    let invalid = changed(
        changed(changed_sample, "ids", list(&[])),
        "sample",
        strv(r#"text: $query, copy: "", hint: "$price""#),
    );
    assert!(rec(&check(prelude, invalid)).get("failure").is_some());
}
#[test]
fn builtin_ignores_braces_in_comments() {
    let base_source = r#"// header { "ignored"
/* block { */
component Pill(
    // (unmatched in comment
    title,
    tint = "accent"
) {
    Button { Text(title).color(tint) }.onTap { emit("pick", title) }.id("pill").accessibility(title, role: "button")
} // trailer }"#;
    let base = obj([
        ("id", strv("base")),
        ("official", Value::Bool(false)),
        ("components", obj([("Pill", strv(base_source))])),
        ("versions", obj([("Pill", Value::Int(1))])),
    ]);
    let child = layer("child", "BuiltIn().opacity(0.5)", false, 1);
    let result = compose(vec![base, child.clone()], false);
    good(&result);
    assert_implementations(&result, Some("child"));
    let compiled = compile_with(text(&result, "prelude"), r#"Pill(title: "Go")"#);
    let root = &compiled.document.nodes[compiled.document.root as usize];
    assert_eq!(root.kind, NodeKind::Button);
    assert_eq!(
        root.prop(PropKey::Opacity),
        Some(&PropValue::Constant(Value::Double(0.5)))
    );
    let extracted = implement(text(field(&child, "components"), "Pill"), PILL, base_source);
    assert!(!extracted.contains("header"));
    assert!(!extracted.contains("trailer"));
}

#[test]
fn field_modifiers_reach_only_field_when_root_is_chrome() {
    let prelude = r#"component Framed(text) { ZStack(alignment: .leading) { Text("Search").opacity(0.5)
    SearchField("", text: text).padding(leading: 30) }.frame(minHeight: 30) }
component Bare(text) { SearchField("", text: text) }
component Twin(text) { VStack { SearchField("", text: text)
    SearchField("", text: text) } }"#;
    let compiled = |call: &str| {
        compile_with(
            prelude,
            &format!("state q = \"\"\nstate seen = \"\"\n{call}"),
        )
        .document
    };
    let node = |doc: &loom_compiler::Document, kind| {
        doc.nodes
            .iter()
            .find(|node| node.kind == kind)
            .cloned()
            .unwrap()
    };
    let framed = compiled(
        r#"Framed(text: $q).frame(height: 30).fillWidth().id("search").onChange { seen = newValue }.onFocus { seen = "focus" }"#,
    );
    let field = node(&framed, NodeKind::SearchField);
    let chrome = node(&framed, NodeKind::Zstack);
    assert_eq!(
        field.prop(PropKey::Id),
        Some(&PropValue::Constant(strv("search")))
    );
    assert!(field.prop(PropKey::OnChange).is_some());
    assert!(field.prop(PropKey::OnFocus).is_some());
    assert!(chrome.prop(PropKey::Id).is_none());
    assert!(chrome.prop(PropKey::OnChange).is_none());
    assert!(chrome.prop(PropKey::Height).is_some());
    let bare = node(
        &compiled(r#"Bare(text: $q).frame(height: 30).id("search").onChange { seen = newValue }"#),
        NodeKind::SearchField,
    );
    assert_eq!(
        bare.prop(PropKey::Id),
        Some(&PropValue::Constant(strv("search")))
    );
    assert!(bare.prop(PropKey::Height).is_some());
    let plain = compiled(r#"Framed(text: $q).id("search")"#);
    assert_eq!(
        node(&plain, NodeKind::Zstack).prop(PropKey::Id),
        Some(&PropValue::Constant(strv("search")))
    );
    let twin = compiled(r#"Twin(text: $q).id("pair").onChange { seen = newValue }"#);
    assert_eq!(
        node(&twin, NodeKind::Vstack).prop(PropKey::Id),
        Some(&PropValue::Constant(strv("pair")))
    );
}
