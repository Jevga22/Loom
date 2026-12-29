#![forbid(unsafe_code)]

use loom_compiler::{
    BinaryOp, CompileError, Compiled, Expr, Instr, Node, NodeKind, Options, PropKey, PropValue,
    libraries::Libraries,
};
use loom_runtime::{
    binary::DecodeProfile,
    document::{Instruction, decode},
    layout::tree::Kind,
    model::{PropertyValue, SlotId, Trust, Value},
    session::{
        Event,
        Input::{self, Int, List, Record, Text},
        Session,
    },
};

fn compile(source: &str, lints: bool) -> Compiled {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints,
        pixels: false,
    };
    loom_compiler::compile(source, &options).unwrap()
}

fn open(bytes: &[u8]) -> Session<'_> {
    Session::open(decode(bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap()
}

fn rows(page: &Session<'_>) -> Vec<usize> {
    let instances = page.instances();
    let parent = instances.iter().position(|i| i.kind == Kind::ForEach as u8).unwrap();
    instances
        .iter()
        .enumerate()
        .filter_map(|(index, item)| (item.parent == Some(parent as u32)).then_some(index))
        .collect()
}

fn check_keys(page: &Session<'_>, expected: &[Input<'_>]) {
    let indices = rows(page);
    assert_eq!(indices.len(), expected.len());
    for (&at, key) in indices.iter().zip(expected) {
        let value = page.instances()[at].row_key.unwrap();
        match (value, key) {
            (Value::String(id), Text(want)) => assert_eq!(page.values().string(id).unwrap(), *want),
            (Value::Int(i), Int(want)) => assert_eq!(i, *want),
            _ => panic!("wrong key type for row {at}"),
        }
    }
}

fn labels(page: &Session<'_>) -> Vec<String> {
    let mut labels = vec![];
    for row in rows(page) {
        for child in page.instances().iter().filter(|item| item.parent == Some(row as u32)) {
            let props = child.properties.slice(page.properties()).unwrap();
            let text = props.iter().find(|p| p.key == PropKey::Text as u16).unwrap().value;
            labels.push(page.values().text(text).unwrap());
        }
    }
    labels
}

fn key_without_fallback<'a>(node: &Node, exprs: &'a [Expr]) -> &'a Expr {
    let Some(PropValue::Expr(index)) = node.prop(PropKey::Key) else { panic!("missing loop key expression") };
    let expr = &exprs[*index as usize];
    assert!(
        !expr
            .code
            .iter()
            .any(|i| matches!(i, Instr::Binary(BinaryOp::Coalesce) | Instr::ShortCircuit(BinaryOp::Coalesce, _)))
    );
    expr
}

#[test]
fn records_use_the_key_field() {
    let bytes = compile(
        r#"state items = []
VStack { for item in items { Text(item.value) } }"#,
        false,
    )
    .document
    .encoded()
    .unwrap();
    let mut page = open(&bytes);
    let items =
        [Record(&[("key", Text("a")), ("value", Text("1"))]), Record(&[("key", Text("b")), ("value", Text("2"))])];
    page.step(&[Event::Set(SlotId(0), List(&items))]).unwrap();
    check_keys(&page, &[Text("a"), Text("b")]);
}

#[test]
fn explicit_key_wins_over_id() {
    let bytes = compile(
        r#"state items = []
VStack { for item in items key item.name { Text(item.name) } }"#,
        false,
    )
    .document
    .encoded()
    .unwrap();
    let mut page = open(&bytes);
    let items = [Record(&[("id", Int(1)), ("name", Text("x"))])];
    page.step(&[Event::Set(SlotId(0), List(&items))]).unwrap();
    check_keys(&page, &[Text("x")]);
}

#[test]
fn static_lists_and_ranges_compile_without_fallback() {
    let doc = compile(
        r#"VStack {
    for c in [["id": 1, "t": "a"], ["id": 2, "t": "b"]] { Text(c.t) }
    for c in [["t": "a"], ["t": "b"]] { Text(c.t) }
    for i in range(3) { Text("\(i)") }
}"#,
        false,
    )
    .document;
    let loops: Vec<_> = doc.nodes.iter().filter(|n| n.kind == NodeKind::ForEach).collect();
    assert_eq!(loops.len(), 3);
    for node in loops {
        key_without_fallback(node, &doc.exprs);
    }
}

#[test]
fn typed_records_use_id_without_fallback() {
    let doc = compile(
        r#"type Peer { id: int, name: string }
state peers: [Peer] = []
VStack { for p in peers { Text(p.name) } }"#,
        false,
    )
    .document;
    let bytes = doc.encoded().unwrap();
    let mut page = open(&bytes);
    let items = [Record(&[("id", Int(3)), ("name", Text("a"))])];
    page.step(&[Event::Set(SlotId(0), List(&items))]).unwrap();
    check_keys(&page, &[Int(3)]);
    let node = doc.nodes.iter().find(|n| n.kind == NodeKind::ForEach).unwrap();
    assert!(key_without_fallback(node, &doc.exprs).deps().is_empty());

    let decoded = page.document();
    let node = decoded.tree.nodes.iter().find(|n| n.kind == Kind::ForEach as u8).unwrap();
    let props = node.properties.slice(&decoded.tree.properties).unwrap();
    let key = props.iter().find(|p| p.key == PropKey::Key as u16).unwrap();
    let PropertyValue::Expression(id) = key.value else { panic!("missing encoded loop key") };
    let code = decoded.program.expressions[id.0 as usize].slice(&decoded.program.instructions).unwrap();
    assert!(!code.iter().any(|op| matches!(op, Instruction::Binary(b) | Instruction::ShortCircuit(b, _) if *b == BinaryOp::Coalesce as u8)));
}

#[test]
fn typed_list_literals_use_the_identity_of_their_type() {
    let types = r#"type Point { x: int, y: int }
type Tag { id: string, title: string }
state start: Point = ["x": 1, "y": 2]
state end: Point = ["x": 3, "y": 4]
state draft: Tag = ["id": "a", "title": "A"]
state sent: Tag = ["id": "b", "title": "B"]
"#;
    let points = compile(
        &format!("{types}VStack {{ for point in [start, end] {{ Text(str(point.x + point.y)) }} }}"),
        false,
    )
    .document
    .encoded()
    .unwrap();
    let page = open(&points);
    check_keys(&page, &[Int(0), Int(1)]);
    assert_eq!(labels(&page), ["3", "7"]);
    let tags = compile(&format!("{types}VStack {{ for tag in [draft, sent] {{ Text(tag.title) }} }}"), false)
        .document
        .encoded()
        .unwrap();
    let page = open(&tags);
    check_keys(&page, &[Text("a"), Text("b")]);
    assert_eq!(labels(&page), ["A", "B"]);
}

fn warnings(source: &str) -> Vec<CompileError> {
    compile(source, true).warnings.into_iter().filter(|w| w.strict).collect()
}

#[test]
fn positioned_records_without_id_warn_in_strict_mode() {
    let found = warnings(
        r#"state marks = []
ZStack {
    for m in marks { Image(m.n).offset(x: m.x, y: m.y) }
}"#,
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].line, 3);
    assert!(found[0].strict);
}

#[test]
fn components_passing_the_item_are_followed() {
    let found = warnings(
        r#"state boxes = []
component Box(x, m = null) { Rect().frame(width: x.w, height: x.h).offset(x: x.x, y: x.y).animation(m) }
ZStack {
    for x in boxes { Box(x: x, m: 0.2) }
}"#,
    );
    assert_eq!(found.iter().map(|w| w.line).collect::<Vec<_>>(), [4]);
}

#[test]
fn identity_and_static_loops_do_not_warn() {
    assert!(
        warnings(
            r#"state marks = []
state names = []
ZStack {
    for m in marks { Image(m.n).offset(x: m.x, y: m.y).id(m.id) }
    for m in marks key m.n { Image(m.n).offset(x: m.x, y: m.y) }
    for m, i in marks key i { Image(m.n).offset(x: m.x, y: m.y) }
    for m in marks { Text(m.title) }
    for name in names { Text(name).animation(0.2) }
}"#
        )
        .is_empty()
    );
}

#[test]
fn literal_records_without_id_warn() {
    assert_eq!(
        warnings(
            r#"ZStack {
    for p in [["x": 1], ["x": 2]] { Rect().offset(x: p.x, y: 0).transition(.fade) }
}"#
        )
        .len(),
        1
    );
}

#[test]
fn repeated_components_warn_once_per_loop() {
    assert_eq!(
        warnings(
            r#"state a = []
state b = []
component Marks(list) { ZStack { for m in list { Image(m.n).offset(x: m.x, y: 0) } } }
VStack { Marks(list: a); Marks(list: b) }"#
        )
        .len(),
        1
    );
}

#[test]
fn compile_without_a_warning_handler_succeeds() {
    compile(
        r#"state marks = []
ZStack { for m in marks { Image(m.n).offset(x: m.x, y: m.y) } }"#,
        false,
    );
}
